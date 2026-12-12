// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AppState } from 'react-native'
import { type PlaybackError, type Progress, type Status, type VideoViewHandle, canDecode } from '../../modules/player'
import { resolve } from '../lib/address'
import { authHeaders } from '../lib/graphql'
import { useApi, useConnection } from '../session'
import type { Hud } from './Hud'
import { type Playback, type Quality, plan, supportFor } from './plan'
import { pref } from './prefs'
import { PlaybackQuery, SaveProgress } from './queries'
import { defaultAudio, defaultSubtitle } from './tracks'
import { playerTuning } from './tuning'

export function usePlaybackSession(mediaId: number, startAt: number | undefined, poke: () => void, flash: (h: Omit<Hud, 'key'>) => void) {
  const api = useApi()
  const connection = useConnection()
  const origin = connection?.origin
  const token = connection?.token ?? null
  const qc = useQueryClient()
  const video = useRef<VideoViewHandle>(null)

  const { data: pb, error: infoError, refetch } = useQuery({
    queryKey: ['playback', mediaId],
    queryFn: async (): Promise<Playback> => {
      const r = await api.request(PlaybackQuery, { id: mediaId })
      if (!r.video) throw new Error('This video isn’t here anymore.')
      return { ...r.video, transcoding: r.server.transcoding }
    },
    staleTime: Infinity,
    gcTime: 0,
  })
  const { data: supported } = useQuery({
    queryKey: ['decoders', mediaId],
    queryFn: () => supportFor(pb!, canDecode),
    enabled: !!pb,
    staleTime: Infinity,
    gcTime: 0,
  })

  const [status, setStatus] = useState<Status>({ state: 'idle', playing: false, paused: false })
  const [time, setTime] = useState(0)
  const [buffered, setBuffered] = useState<[number, number] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [retrying, setRetrying] = useState(false)
  /** Whether the video has shown a frame yet. */
  const [started, setStarted] = useState(false)
  // undefined until the initial tracks are picked, so the stream is built once.
  const [audioIndex, setAudioIndex] = useState<number | null | undefined>(undefined)
  const [subtitle, setSubtitle] = useState<string | null>(null)
  const [quality, setQuality] = useState<Quality>('auto')
  const [rate, setRate] = useState(() => Number(pref.get('rate') ?? 1))
  const [muted, setMuted] = useState(false)
  const [countdown, setCountdown] = useState<number | null>(null)
  const [attempt, setAttempt] = useState(0)

  const playing = status.playing
  const ended = status.state === 'ended'
  const waiting = !error && (status.state === 'buffering' || status.state === 'idle' || retrying)
  const duration = pb?.media.duration ?? 0

  // What callbacks from native and timers need now, not when they were made.
  const now = useRef({ time: 0, playing: false, paused: true, loaded: false })
  now.current.time = time
  now.current.playing = playing
  now.current.paused = status.paused

  // Pick initial tracks once the file's info arrives.
  useEffect(() => {
    if (!pb) return
    setAudioIndex(defaultAudio(pb, pref.get('audioLanguage')))
    setSubtitle(defaultSubtitle(pb, pref.get('subtitles') === 'off', pref.get('subtitleLanguage')))
  }, [pb])

  const streamPlan = useMemo(
    () => (pb && supported && audioIndex !== undefined ? plan(pb, audioIndex, quality, supported) : null),
    [pb, supported, audioIndex, quality],
  )

  // (Re)build the stream whenever the plan changes, keeping our place.
  const resumeAt = useRef<number | null>(startAt ?? null)
  const resumePaused = useRef(false)
  useEffect(() => {
    const v = video.current
    if (!pb || !streamPlan || !v || !origin) return
    const start = resumeAt.current ?? (!pb.finished && pb.position && pb.position > 5 ? pb.position : 0)
    const paused = resumeAt.current !== null && resumePaused.current
    setError(null)
    setRetrying(false)
    now.current.loaded = false
    const show = pb.title.kind === 'SHOW'
    void v.load({
      url: resolve(origin, `/api/media/${pb.id}`),
      headers: authHeaders(token),
      plan: { video: streamPlan.video, height: streamPlan.height, audio: streamPlan.audio, audioMode: streamPlan.audioMode },
      startAt: start,
      duration: pb.media.duration ?? 0,
      paused,
      title: show ? [pb.label, pb.name].filter(Boolean).join(' · ') || pb.title.name : pb.title.name,
      subtitle: show ? pb.title.name : null,
      artwork: pb.still ? resolve(origin, pb.still) : null,
      hasPrevious: !!pb.previous,
      hasNext: !!pb.next,
    })
    return () => {
      // Until the stream has loaded, where playback is doesn't say where we meant to be, so carry the intent over instead.
      const loaded = now.current.loaded
      resumeAt.current = loaded ? now.current.time : start
      resumePaused.current = loaded ? now.current.paused : paused
    }
  }, [pb, streamPlan, origin, token, attempt])

  useEffect(() => {
    if (!pb || !origin) return
    const base = resolve(origin, `/api/media/${pb.id}`)
    const track = subtitle ? { url: `${base}/subtitles/${subtitle}`, fonts: pb.media.fonts.map((f) => `${base}/fonts/${f.index}`), headers: authHeaders(token) } : null
    video.current?.selectSubtitles(track).catch((e) => console.warn('subtitles:', e))
  }, [subtitle, pb, origin, token])

  useEffect(() => void video.current?.setRate(rate), [rate, streamPlan])
  useEffect(() => void video.current?.setMuted(muted), [muted, streamPlan])

  // Save progress regularly, when pausing, when the app goes away, and when leaving.
  const save = useCallback(() => {
    const t = now.current.time
    if (!duration || t < 1) return
    void api
      .request(SaveProgress, { videoId: mediaId, position: t, duration })
      .then(() => {
        // So pages behind the player show where we are now.
        void qc.invalidateQueries({ queryKey: ['home'] })
        void qc.invalidateQueries({ queryKey: ['item'] })
        void qc.invalidateQueries({ queryKey: ['library'] })
      })
      .catch(() => {})
  }, [api, mediaId, duration, qc])
  useEffect(() => {
    const id = setInterval(() => now.current.playing && save(), playerTuning.progressMs)
    const sub = AppState.addEventListener('change', (state) => state !== 'active' && save())
    return () => {
      clearInterval(id)
      sub.remove()
      save()
    }
  }, [save])

  const onStatus = (s: Status) => {
    if (s.playing && !status.playing) {
      setCountdown(null)
      poke()
    }
    if (!s.playing && status.playing && s.paused) save()
    if (s.state === 'ready' || s.playing) {
      now.current.loaded = true
      setStarted(true)
      setRetrying(false)
    }
    setStatus(s)
  }
  const onProgress = (p: Progress) => {
    setTime(p.position)
    setBuffered(p.buffered ?? null)
  }
  const [problem, setProblem] = useState<string | null>(null)
  const onError = (e: PlaybackError) => {
    console.warn('player:', e.retrying ? 'retrying after' : 'gave up:', e.detail ?? e.message)
    setRetrying(e.retrying)
    setProblem(e.retrying ? e.message : null)
    if (!e.retrying) setError(e.message)
  }

  /** Plays or pauses (toggles without `play`); returns whether it's now playing. */
  const setPlayback = useCallback((play?: boolean) => {
    const want = play ?? now.current.paused
    if (want) void video.current?.play()
    else void video.current?.pause()
    return want
  }, [])

  const seek = useCallback(
    (t: number) => {
      const to = Math.max(0, Math.min(duration || Infinity, t))
      void video.current?.seek(to)
      setTime(to)
      now.current.time = to
      poke()
    },
    [duration, poke],
  )

  const changeRate = useCallback(
    (r: number) => {
      const next = Math.max(0.25, Math.min(3, Math.round(r * 100) / 100))
      setRate(next)
      pref.set('rate', String(next))
      flash({ kind: 'speed', text: `${next}×` })
    },
    [flash],
  )
  const chooseAudio = (index: number) => {
    resumeAt.current = now.current.time
    resumePaused.current = now.current.paused
    setAudioIndex(index)
    const lang = pb?.media.audio.find((a) => a.index === index)?.language
    if (lang) pref.set('audioLanguage', lang)
  }
  const chooseSubtitle = (id: string | null) => {
    setSubtitle(id)
    pref.set('subtitles', id ? 'on' : 'off')
    const lang = id && pb?.media.subtitles.find((s) => s.id === id)?.language
    if (lang) pref.set('subtitleLanguage', lang)
  }
  const chooseQuality = (q: Quality) => {
    resumeAt.current = now.current.time
    resumePaused.current = now.current.paused
    setQuality(q)
  }

  const retry = () => {
    if (infoError) void refetch()
    else {
      resumeAt.current = now.current.time
      setAttempt((a) => a + 1)
    }
  }
  const failure = error ?? (infoError ? (infoError as Error).message : null)
  return {
    pb, streamPlan, video, status, time, buffered, playing, ended, started, duration,
    onStatus, onProgress, onError, retrying, waiting, failure, problem, retry,
    setPlayback, seek, save, now, countdown, setCountdown, muted, setMuted,
    quality, rate, subtitle, chooseAudio, chooseSubtitle, chooseQuality, changeRate,
  }
}

export type PlaybackSession = ReturnType<typeof usePlaybackSession>
