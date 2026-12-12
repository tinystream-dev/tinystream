// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useCanGoBack, useNavigate, useRouter } from '@tanstack/react-router'
import {
  ArrowLeft,
  Camera,
  Captions,
  PictureInPicture2,
  Maximize,
  Minimize,
  Pause,
  Play,
  Scissors,
  Settings2,
  SkipBack,
  SkipForward,
  Users,
} from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { clock, language } from '@tinystream/shared/format'
import { Shortcuts } from '../components/Shortcuts'
import { MenuItem, Panel, Popover, Segmented, Spinner } from '../components/ui'
import { toast, toastError } from '../components/feedback'
import { graphql } from '../gql'
import { type Chapter, type Clip, type Playback, request } from '../lib/api'
import { fetchClip } from '../lib/clips'
import type { SeriesGlimpse } from '../components/SeriesPanel'
import { useCanClip, useMe } from '../lib/hooks'
import { ClipEditor } from './ClipEditor'
import { FAILED, type Failure, directVideo, forgetFailure, plan, rememberFailure, videoKind } from './engine'
import { type RoomContext, RoomButton, RoomNotices, TapToJoin, controlledBy, useRoomSnapshot } from './Room'
import { canControl, roomAudio, roomSubtitle, showable } from './sync'
import { pref } from './storage'
import {
  Ambilight, ChromeButton, Finale, FrameCount, type Hud, HudView, Resting, type Shot, ShotCard,
  SkipPill, Timeline, TrackHeading, UpNext, VolumeControl,
} from './controls'
import { useMediaSession } from './useMediaSession'
import { usePlaybackProgress } from './usePlaybackProgress'
import { usePlayerKeys } from './usePlayerKeys'
import { useResting } from './useResting'
import { useStreamEngine, useSubtitles } from './useStreamEngine'
import { type Quality, useTrackChoice } from './useTrackChoice'

// Not "intro": releases often call the cold open that, and it's part of the episode.
const SKIPPABLE = /^(op|opening|ed|ending|credits|preview|next episode|recap)\b/i

function skipLabel(title: string) {
  const t = title.toLowerCase()
  if (/^(op|opening)/.test(t)) return 'Skip opening'
  if (/^(ed|ending|credits)/.test(t)) return 'Skip credits'
  if (/^recap/.test(t)) return 'Skip recap'
  return 'Skip preview'
}

function trackName(t: { title: string | null; language: string | null; codec: string }, fallback: string) {
  const lang = language(t.language)
  if (t.title && lang && !t.title.toLowerCase().includes(lang.toLowerCase())) return `${lang} · ${t.title}`
  return t.title || lang || fallback
}

const PlaybackQuery = graphql(`
  query Playback($id: Int!) {
    video(id: $id) {
      ...Playback
    }
    server {
      transcoding {
        ...TranscodingFields
      }
    }
  }
`)

const RoomPlaybackQuery = graphql(`
  query RoomPlayback($code: String!, $id: Int!) {
    room(code: $code) {
      video(id: $id) {
        ...Playback
      }
    }
    server {
      transcoding {
        ...TranscodingFields
      }
    }
  }
`)

const TakeScreenshot = graphql(`
  mutation TakeScreenshot($input: NewScreenshot!) {
    takeScreenshot(input: $input) {
      ...ClipFields
    }
  }
`)

const StartRoom = graphql(`
  mutation StartRoom($input: NewRoom!) {
    startRoom(input: $input) {
      code
    }
  }
`)

const ScheduleQuery = graphql(`
  query PlayerSchedule($id: Int!) {
    title(id: $id) {
      series {
        id
        monitor
        status
        next {
          ...SeriesEpisodeFields
        }
      }
    }
  }
`)

/** What the player needs about a video, alone or through a room. */
async function playback(mediaId: number, room: string | null): Promise<Playback> {
  const r = room
    ? await request(RoomPlaybackQuery, { code: room, id: mediaId }).then((r) => ({ video: r.room.video, server: r.server }))
    : await request(PlaybackQuery, { id: mediaId })
  if (!r.video) throw new Error('This video isn’t here anymore.')
  return { ...r.video, transcoding: r.server.transcoding }
}

export const playbackQuery = (mediaId: number, room: string | null) => ({
  queryKey: ['playback', room, mediaId],
  queryFn: () => playback(mediaId, room),
  staleTime: Infinity,
  gcTime: 0,
})

/**
 * Plays a video on its own, or, given a room, in step with everyone in it.
 * In a room, the room decides where playback is and what the audio and
 * subtitles are (though anyone can pick their own tracks).
 */
export function Player({ mediaId, room, editClip, startAt }: { mediaId: number; room?: RoomContext; editClip?: number; startAt?: number }) {
  const navigate = useNavigate()
  const router = useRouter()
  const canGoBack = useCanGoBack()
  const qc = useQueryClient()
  const me = useMe()
  // Rooms have their own copies of the media endpoints, so guests can play.
  const apiBase = room ? `/together/${room.info.code}` : ''
  const mediaBase = `/api${apiBase}/media/${mediaId}`
  const playbackOptions = playbackQuery(mediaId, room?.info.code ?? null)
  const { data: pb, error: infoError } = useQuery(playbackOptions)
  // Where to resume changes as it plays, so the next time it opens asks again.
  useEffect(() => () => qc.removeQueries({ queryKey: playbackOptions.queryKey, exact: true }), [qc, mediaId, room?.info.code])
  const snap = useRoomSnapshot(room)
  const rs = snap?.room ?? null
  /** Whether we may play, pause, seek and change episodes. */
  const controls = !room || (!!rs && canControl(rs, snap!.you))
  const controller = controlledBy(rs, snap?.you ?? null)
  const signedIn = !room || room.info.signedIn

  const stage = useRef<HTMLDivElement>(null)
  const videoRef = useRef<HTMLVideoElement>(null)
  const resumeAt = useRef<number | null>(startAt ?? null)

  const [playing, setPlaying] = useState(false)
  const [time, setTime] = useState(0)
  const [buffered, setBuffered] = useState<[number, number][]>([])
  const [waiting, setWaiting] = useState(true)
  const [failure, setFailure] = useState<Failure | null>(null)
  const [volume, setVolume] = useState(() => Number(pref.get('volume') ?? 1))
  const [muted, setMuted] = useState(false)
  const [fullscreen, setFullscreen] = useState(false)
  const [idle, setIdle] = useState(false)
  const rememberPosition = () => {
    resumeAt.current = videoRef.current?.currentTime ?? null
  }
  const {
    audioIndex, subtitle, quality, chooseAudio, chooseSubtitle, chooseQuality,
    ownAudio, ownSubtitle, setOwnAudio, setOwnSubtitle, trackScope, setTrackScope,
  } = useTrackChoice(pb, room, rs, controls, rememberPosition)
  const [ended, setEnded] = useState(false)
  const [countdown, setCountdown] = useState<number | null>(null)
  const [rate, setRate] = useState(() => Number(pref.get('rate') ?? 1))
  const [hud, setHud] = useState<Hud | null>(null)
  /** Whether the video has shown a frame yet. */
  const [started, setStarted] = useState(false)
  const [help, setHelp] = useState(false)
  /** Making a clip: where playback was when it started. */
  const [clipping, setClipping] = useState<{ at: number; editing?: Clip } | null>(null)
  /** The screenshot just taken: being taken, saved, or why it wasn't. */
  const [shot, setShot] = useState<Shot | null>(null)
  /** The room's sound steps back while a clip's preview plays over it. */
  const [ducked, setDucked] = useState(false)
  const canClip = useCanClip() && signedIn
  const hudTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  /** Briefly shows what a key or gesture just did. Repeated seeks add up. */
  const flash = useCallback((h: Omit<Hud, 'key'>) => {
    clearTimeout(hudTimer.current)
    setHud((prev) => {
      const add = h.kind === 'seek' && prev?.kind === 'seek' && Math.sign(prev.amount ?? 0) === Math.sign(h.amount ?? 0)
      return { ...h, amount: add ? (prev!.amount ?? 0) + (h.amount ?? 0) : h.amount, key: (prev?.key ?? 0) + 1 }
    })
    hudTimer.current = setTimeout(() => setHud(null), 700)
  }, [])
  useEffect(() => () => clearTimeout(hudTimer.current), [])

  const duration = pb?.media.duration ?? 0
  const { data: directIssue } = useQuery({
    queryKey: ['direct', mediaId],
    queryFn: () => directVideo(pb!.media.video),
    enabled: !!pb,
    staleTime: Infinity,
  })
  const streamPlan = useMemo(
    () =>
      pb && audioIndex !== undefined && quality !== undefined && directIssue !== undefined
        ? plan(pb, audioIndex, quality, directIssue)
        : null,
    [pb, audioIndex, quality, directIssue],
  )

  /** Forgets that this kind of video failed to play directly, and tries again. */
  const retryDirect = () => {
    if (!pb?.media.video) return
    rememberPosition()
    forgetFailure(pb.media.video)
    void qc.invalidateQueries({ queryKey: ['direct', mediaId] })
  }

  const engine = useStreamEngine(videoRef, pb, mediaBase, streamPlan, {
    room,
    resumeAt,
    onLoad() {
      setFailure(null)
      setWaiting(true)
    },
    onPlayBlocked: () => setPlaying(false),
    onFailure(f, e) {
      if (!pb || !streamPlan) return
      console.warn('playback', f.kind, f.message, streamPlan, e.stats())
      // Converting may well work where the browser couldn't take the video as it is.
      const v = pb.media.video
      if (streamPlan.video === 'copy' && f.kind !== 'network' && v) {
        rememberFailure(v, f.kind)
        qc.setQueryData(['direct', pb.id], f.kind)
        toast({ title: 'Converting this video', body: `${videoKind(v)} didn’t play directly here: ${f.message}`, tone: 'quiet' })
      } else setFailure(f)
    },
  })
  useSubtitles(videoRef, pb, mediaBase, subtitle)
  const save = usePlaybackProgress(videoRef, mediaId, pb, signedIn)

  // Hide controls and cursor when idle during playback.
  const idleTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const poke = useCallback(() => {
    setIdle(false)
    clearTimeout(idleTimer.current)
    idleTimer.current = setTimeout(() => setIdle(true), 2600)
  }, [])
  useEffect(() => {
    poke()
    return () => clearTimeout(idleTimer.current)
  }, [poke])

  /** Plays or pauses (toggles without `play`); returns whether it's now playing. */
  const setPlayback = useCallback(
    (play?: boolean): boolean | undefined => {
      const v = videoRef.current
      if (!v) return
      if (room) {
        const s = room.client.getSnapshot()
        if (!s.room || !canControl(s.room, s.you)) return
        const want = play ?? s.room.clock.paused
        if (want) room.client.play(v.currentTime)
        else room.client.pause(v.currentTime)
        return want
      }
      const want = play ?? v.paused
      if (want) void v.play()
      else v.pause()
      return want
    },
    [room],
  )
  const togglePlay = useCallback(() => setPlayback(), [setPlayback])
  const seek = useCallback(
    (t: number) => {
      const v = videoRef.current
      if (!v) return false
      const to = Math.max(0, Math.min(duration || Infinity, t))
      if (room) {
        const s = room.client.getSnapshot()
        if (!s.room || !canControl(s.room, s.you)) return false
        room.client.seek(to)
      }
      v.currentTime = to
      setTime(to)
      poke()
      return true
    },
    [duration, poke, room],
  )
  const seekBy = useCallback(
    (delta: number) => {
      const v = videoRef.current
      if (!v) return
      if (seek(v.currentTime + delta)) flash({ kind: 'seek', amount: delta })
    },
    [seek, flash],
  )
  const togglePip = useCallback(() => {
    const v = videoRef.current
    if (!v || !document.pictureInPictureEnabled) return
    if (document.pictureInPictureElement) void document.exitPictureInPicture()
    else void v.requestPictureInPicture().catch(() => {})
  }, [])
  const changeRate = useCallback(
    (r: number) => {
      const next = Math.max(0.25, Math.min(3, Math.round(r * 100) / 100))
      if (room) {
        const s = room.client.getSnapshot()
        if (!s.room || !canControl(s.room, s.you)) return
        room.client.setRate(next)
      } else {
        setRate(next)
        pref.set('rate', String(next))
      }
      flash({ kind: 'speed', text: `${next}×` })
    },
    [flash, room],
  )
  const toggleFullscreen = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen()
    else void stage.current?.requestFullscreen()
  }, [])

  const goTo = useCallback(
    (id: number) => {
      save()
      resumeAt.current = null
      // Everyone moves together; the room puts the new episode on.
      if (room) room.client.changeMedia(id, mediaId)
      else void navigate({ to: '/watch/$id', params: { id: String(id) }, replace: true })
    },
    [navigate, save, room, mediaId],
  )
  // Guests have nowhere to go back to.
  const canLeave = signedIn
  const back = useCallback(() => {
    if (!canLeave) return
    save()
    if (document.fullscreenElement) void document.exitFullscreen()
    // Return to wherever playback was started from; episode changes replace
    // history, so this skips over them.
    if (canGoBack) router.history.back()
    else if (room) void navigate({ to: '/' })
    else void navigate({ to: '/title/$id', params: { id: String(pb?.title.id ?? '') } })
  }, [navigate, router, canGoBack, pb, save, room, canLeave])

  /** Opens the clip editor on what's playing (a room plays on meanwhile). */
  const startClip = useCallback(() => {
    const v = videoRef.current
    if (!pb || !v) return
    if (!room) setPlayback(false)
    setClipping({ at: v.currentTime })
  }, [pb, room, setPlayback])
  const closeClip = useCallback(() => {
    setClipping(null)
    setDucked(false)
  }, [])
  /** Screenshots what's on screen (with the subtitles showing), and plays on. */
  const shooting = useRef(false)
  const takeScreenshot = useCallback(async () => {
    const v = videoRef.current
    if (!pb || !v || shooting.current) return
    shooting.current = true
    const key = Date.now()
    setShot({ key })
    try {
      const clip = (await request(TakeScreenshot, { input: { videoId: pb.id, at: v.currentTime, subtitles: subtitle, room: room?.info.code } })).takeScreenshot
      setShot((s) => (s?.key === key ? { key, clip } : s))
      void qc.invalidateQueries({ queryKey: ['clips'] })
    } catch (e) {
      setShot((s) => (s?.key === key ? { key, error: (e as Error)?.message ?? String(e) } : s))
    } finally {
      shooting.current = false
    }
  }, [pb, subtitle, room, qc])
  useEffect(() => {
    if (!shot?.clip && !shot?.error) return
    const t = setTimeout(() => setShot(null), shot.error ? 6000 : 4000)
    return () => clearTimeout(t)
  }, [shot])

  // Opened to change a clip: straight into the editor with it.
  useEffect(() => {
    if (!editClip || !pb) return
    fetchClip(editClip)
      .then((c) => {
        if (!c) throw new Error('That clip isn’t here anymore.')
        setClipping({ at: c.start, editing: c })
      })
      .catch(toastError)
  }, [editClip, pb])

  /** Moves this video into a new room, right where it is. */
  const [starting, setStarting] = useState(false)
  const startTogether = async () => {
    const v = videoRef.current
    if (!pb || !v || starting) return
    setStarting(true)
    try {
      const { code } = (
        await request(StartRoom, {
          input: {
            videoId: mediaId,
            position: v.currentTime,
            paused: v.paused,
            tracks: {
              audio: audioIndex ?? null,
              ...roomAudio(pb.media.audio.find((a) => a.index === audioIndex)),
              subtitle,
              ...roomSubtitle(pb.media.subtitles.find((s) => s.id === subtitle)),
            },
          },
        })
      ).startRoom
      save()
      void navigate({ to: '/together/$code', params: { code }, replace: true })
    } catch (e) {
      toastError(e)
      setStarting(false)
    }
  }

  const chapter: Chapter | undefined = pb?.media.chapters.find((c) => time >= c.start && time < c.end)
  const skippable = chapter?.title && SKIPPABLE.test(chapter.title) && chapter.end - time > 3 ? chapter : null
  const nearEnd =
    !!pb?.next && duration > 0 && (time > duration - 25 || (!!chapter?.title && /^(ed|ending|credits)/i.test(chapter.title)))

  // Autoplay the next episode a few seconds after this one ends.
  useEffect(() => {
    if (!ended || !pb?.next) return
    setCountdown(5)
    const id = setInterval(() => setCountdown((c) => (c === null ? null : c - 1)), 1000)
    return () => {
      clearInterval(id)
      setCountdown(null)
    }
  }, [ended, pb])
  useEffect(() => {
    if (countdown !== null && countdown <= 0 && pb?.next && controls) goTo(pb.next.id)
  }, [countdown, pb, goTo, controls])

  const playPause = () => flash({ kind: togglePlay() ? 'play' : 'pause' })
  const adjustVolume = (delta: number) => {
    const x = Math.max(0, Math.min(1, videoRef.current!.volume + delta))
    setVolume(x)
    setMuted(false)
    flash({ kind: 'volume', amount: x })
  }
  usePlayerKeys(videoRef, !help && !clipping, poke, back, duration, seek, {
    ' ': playPause,
    k: playPause,
    arrowleft: () => seekBy(-5),
    arrowright: () => seekBy(5),
    j: () => seekBy(-10),
    l: () => seekBy(10),
    arrowup: () => adjustVolume(0.05),
    arrowdown: () => adjustVolume(-0.05),
    m: () => {
      const v = videoRef.current!
      setMuted((x) => !x)
      flash({ kind: 'volume', amount: v.muted ? v.volume : 0 })
    },
    '?': () => setHelp(true),
    '>': () => changeRate(videoRef.current!.playbackRate + 0.25),
    '<': () => changeRate(videoRef.current!.playbackRate - 0.25),
    p: togglePip,
    x: canClip ? startClip : undefined,
    S: canClip ? takeScreenshot : undefined,
    f: toggleFullscreen,
    n: pb?.next ? () => goTo(pb.next!.id) : undefined,
    s: skippable ? () => seek(skippable.end) : undefined,
    c: pb ? () => {
      const usable = pb.media.subtitles.filter(showable)
      const i = usable.findIndex((s) => s.id === subtitle)
      chooseSubtitle(i + 1 < usable.length ? usable[i + 1].id : null)
    } : undefined,
  })

  // In a room, the room sets the pace (and bends it a little to keep us in step).
  const shownRate = room ? (rs?.clock.rate ?? 1) : rate
  useEffect(() => {
    if (videoRef.current && !room) videoRef.current.playbackRate = rate
  }, [rate, streamPlan, room])

  useMediaSession(pb, time, shownRate, { seek, seekBy, goTo, setPlayback })

  // What's next once the last episode ends.
  const { data: seriesInfo } = useQuery({
    queryKey: ['series', 'item', pb?.title.id, 'glimpse'],
    queryFn: async (): Promise<SeriesGlimpse | null> => (await request(ScheduleQuery, { id: pb!.title.id })).title?.series ?? null,
    enabled: !!pb && pb.title.kind === 'SHOW' && !pb.next && ended && signedIn,
  })

  // Touch: tap shows or hides the controls; double-tap a side to skip.
  const lastTap = useRef<{ t: number; x: number } | null>(null)
  const tapTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const onTouchTap = (x: number, width: number) => {
    const now = Date.now()
    const prev = lastTap.current
    const side = x < width / 3 ? -1 : x > (width * 2) / 3 ? 1 : 0
    if (prev && now - prev.t < 300 && side !== 0) {
      clearTimeout(tapTimer.current)
      lastTap.current = { t: now, x }
      seekBy(side * 10)
      return
    }
    lastTap.current = { t: now, x }
    clearTimeout(tapTimer.current)
    tapTimer.current = setTimeout(() => {
      if (!idle && playing) {
        clearTimeout(idleTimer.current)
        setIdle(true)
      } else poke()
    }, 260)
  }
  const pointerType = useRef('mouse')

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.volume = volume
    v.muted = muted || ducked
    pref.set('volume', String(volume))
  }, [volume, muted, ducked])

  useEffect(() => {
    const onFs = () => setFullscreen(!!document.fullscreenElement)
    document.addEventListener('fullscreenchange', onFs)
    return () => document.removeEventListener('fullscreenchange', onFs)
  }, [])

  // Paused and left alone for a while: the frame recedes and what's playing steps forward.
  const resting = !playing && idle && started && !ended && !waiting && !failure && !!pb && !snap?.blocked
  const { rested, overview } = useResting(resting, mediaId, pb, !!room)

  const showChrome = ((!playing && !rested) || !idle || !!failure) && !clipping
  // The skip button shows for a while as its chapter starts, then only with the controls.
  const skipAt = skippable?.start ?? null
  const [skipFresh, setSkipFresh] = useState<number | null>(null)
  useEffect(() => {
    if (skipAt === null) return
    setSkipFresh(skipAt)
    const t = setTimeout(() => setSkipFresh(null), 6000)
    return () => clearTimeout(t)
  }, [skipAt])
  const showSkip = skipFresh === skipAt || showChrome
  const title = pb?.title.name ?? ''
  const subtitleLine = pb?.title.kind === 'SHOW' ? [pb.label, pb.name].filter(Boolean).join(' · ') : null

  return (
    <div
      ref={stage}
      onPointerMove={(e) => e.pointerType === 'mouse' && poke()}
      onPointerDown={(e) => {
        pointerType.current = e.pointerType
        if (e.pointerType === 'mouse') poke()
      }}
      className={`fixed inset-0 bg-media-shade select-none ${showChrome || clipping ? '' : 'cursor-none'}`}
    >
      <Ambilight video={videoRef} />
      <video
        ref={videoRef}
        className={
          clipping && room
            ? 'absolute top-5 right-5 z-30 aspect-video w-64 rounded-xl bg-media-shade object-cover shadow-[0_0_0_1px_color-mix(in_srgb,var(--color-media-ink)_12%,transparent),0_12px_32px_color-mix(in_srgb,var(--color-media-shade)_60%,transparent)] transition-all duration-300 md:w-80'
            : 'recede absolute inset-0 size-full'
        }
        data-receded={rested || undefined}
        playsInline
        onClick={(e) => {
          if (pointerType.current === 'touch') onTouchTap(e.nativeEvent.offsetX, e.currentTarget.clientWidth)
          else {
            const on = togglePlay()
            if (on !== undefined) flash({ kind: on ? 'play' : 'pause' })
          }
        }}
        onDoubleClick={() => pointerType.current !== 'touch' && toggleFullscreen()}
        onPlay={() => (setPlaying(true), setEnded(false), setCountdown(null))}
        onPause={() => (setPlaying(false), save())}
        onWaiting={() => {
          // Some files end a little short of their stated length, and the browser waits there instead of ending.
          if (engine.current?.exhausted()) (setEnded(true), save())
          else setWaiting(true)
        }}
        onPlaying={() => (setWaiting(false), setStarted(true))}
        onCanPlay={() => (setWaiting(false), setStarted(true))}
        onStalled={() => engine.current?.recover()}
        onEnded={() => (setEnded(true), save())}
        onSeeking={() => {
          // A paused video doesn't play again on seeking back, so ending has to be undone here.
          setEnded(false)
        }}
        onRateChange={(e) => !room && setRate(e.currentTarget.playbackRate)}
        onTimeUpdate={(e) => {
          const v = e.currentTarget
          setTime(v.currentTime)
          // Seeking to the end while paused doesn't always fire "ended".
          if (v.ended) setEnded(true)
          const b = v.buffered
          const r: [number, number][] = []
          for (let i = 0; i < b.length; i++) r.push([b.start(i), b.end(i)])
          setBuffered(r)
        }}
      />

      {/* The still holds the frame until the video has one of its own; the one clicked grows into it. */}
      <img
        src={pb?.still}
        alt=""
        onError={(e) => (e.currentTarget.style.display = 'none')}
        style={{ viewTransitionName: 'still' }}
        className={`pointer-events-none absolute inset-0 size-full object-contain transition-opacity duration-700 ${started ? 'opacity-0' : ''}`}
      />

      {pb && <Resting pb={pb} line={subtitleLine} overview={overview} time={time} duration={duration} shown={rested} />}

      {(waiting || !pb) && !failure && (
        <div className="pointer-events-none absolute inset-0 grid place-items-center text-media-ink/80">
          <Spinner className="size-9" />
        </div>
      )}

      {hud && <HudView hud={hud} />}
      {shot && <ShotCard shot={shot} onClose={() => setShot(null)} />}
      {room && <RoomNotices client={room.client} />}
      {room && snap?.blocked && <TapToJoin client={room.client} title={[pb?.title.name, pb?.label].filter(Boolean).join(' · ')} />}

      {(failure || infoError) && (
        <div className="absolute inset-0 grid place-items-center p-6">
          <Panel className="max-w-md p-5">
            <p className="text-[15px] font-medium">{failure ? FAILED[failure.kind] : "This video can't play right now"}</p>
            <p className="mt-1.5 text-sm leading-relaxed text-ink-2">{failure?.message ?? (infoError as Error).message}</p>
            <div className="mt-4 flex gap-2">
              <button className="text-sm text-ink underline-offset-4 hover:underline" onClick={() => location.reload()}>
                Try again
              </button>
              <span className="text-ink-3">or</span>
              <button className="text-sm text-ink underline-offset-4 hover:underline" onClick={() => chooseQuality(720)}>
                convert it to 720p
              </button>
            </div>
          </Panel>
        </div>
      )}

      <div
        className={`absolute inset-x-0 top-0 flex items-start gap-3 bg-linear-to-b from-media-shade/70 to-transparent px-5 pt-4 pb-16 transition-opacity duration-300 ${showChrome ? 'opacity-100' : 'pointer-events-none opacity-0'}`}
      >
        {canLeave && (
          <ChromeButton label="Back" onClick={back}>
            <ArrowLeft className="size-5" />
          </ChromeButton>
        )}
        <div className="min-w-0 flex-1 pt-1">
          <p className="truncate text-[15px] font-medium text-media-ink">{title}</p>
          {subtitleLine && <p className="truncate text-[13px] text-media-ink/60">{subtitleLine}</p>}
        </div>
        {room && <RoomButton ctx={room} />}
      </div>

      <div className="absolute right-6 bottom-28 z-10 flex flex-col items-end gap-3">
        {skippable && !nearEnd && controls && (
          <SkipPill shown={showSkip} onClick={() => seek(skippable.end)}>
            {skipLabel(skippable.title!)}
          </SkipPill>
        )}
        {pb?.next && (nearEnd || ended) && (
          <UpNext
            next={pb.next}
            still={pb.next.still}
            countdown={controls ? countdown : null}
            onPlay={controls ? () => goTo(pb.next!.id) : undefined}
          />
        )}
      </div>

      {/* The last episode there is, for now. */}
      {ended && pb && pb.title.kind === 'SHOW' && !pb.next && (
        <Finale pb={pb} series={seriesInfo ?? null} onBack={canLeave ? back : undefined} />
      )}

      <div
        className={`absolute inset-x-0 bottom-0 bg-linear-to-t from-media-shade/80 via-media-shade/40 to-transparent px-5 pt-20 pb-4 transition-opacity duration-300 ${showChrome ? 'opacity-100' : 'pointer-events-none opacity-0'}`}
      >
        <Timeline
          base={mediaBase}
          time={time}
          duration={duration}
          buffered={buffered}
          chapters={pb?.media.chapters ?? []}
          onSeek={seek}
        />
        <div className="mt-2 flex items-center gap-1">
          <ChromeButton label={playing ? 'Pause (k)' : 'Play (k)'} onClick={togglePlay} disabled={!controls}>
            {playing ? <Pause className="size-5 fill-current" /> : <Play className="size-5 fill-current" />}
          </ChromeButton>
          {pb?.previous && controls && (
            <ChromeButton label={`Previous: ${pb.previous.label ?? ''}`} onClick={() => goTo(pb.previous!.id)}>
              <SkipBack className="size-4.5 fill-current" />
            </ChromeButton>
          )}
          {pb?.next && controls && (
            <ChromeButton label={`Next: ${pb.next.label ?? ''} (n)`} onClick={() => goTo(pb.next!.id)}>
              <SkipForward className="size-4.5 fill-current" />
            </ChromeButton>
          )}
          <VolumeControl volume={volume} muted={muted} setVolume={setVolume} setMuted={setMuted} />
          <span className="ml-2 text-[13px] text-media-ink/80 tabular">
            {clock(time)} <span className="text-media-ink/40">/ {clock(duration)}</span>
          </span>
          {chapter?.title && <span className="ml-3 hidden truncate text-[13px] text-media-ink/50 sm:inline">{chapter.title}</span>}
          {shownRate !== 1 && <span className="ml-3 rounded-md bg-media-ink/10 px-1.5 py-0.5 text-2xs text-media-ink/80 tabular">{shownRate}×</span>}
          {controller && <span className="ml-3 hidden truncate text-[13px] text-media-ink/50 sm:inline">{controller} is in control</span>}
          <div className="flex-1" />

          {pb && (
            <Popover
              side="top"
              trigger={({ toggle, open }) => (
                <ChromeButton label="Audio & subtitles (c)" onClick={toggle} active={open}>
                  <Captions className="size-5" />
                </ChromeButton>
              )}
            >
              {(close) => (
                <Panel className="w-[34rem] max-w-[calc(100vw-2.5rem)] p-1.5">
                  {room && (
                    <div className="flex items-center gap-3 px-1.5 pt-1 pb-2">
                      {controls ? (
                        <Segmented
                          size="sm"
                          value={trackScope}
                          onChange={setTrackScope}
                          options={[
                            { value: 'everyone', label: 'For everyone' },
                            { value: 'me', label: 'Just for me' },
                          ]}
                        />
                      ) : (
                        <p className="text-xs text-ink-3">Just for you</p>
                      )}
                    </div>
                  )}
                  <div className="flex gap-1">
                  <div className="min-w-0 flex-1">
                    <TrackHeading label="Audio" own={!!room && ownAudio} onFollow={() => setOwnAudio(false)} />
                    {pb.media.audio.map((a) => (
                      <MenuItem
                        key={a.index}
                        active={a.index === audioIndex}
                        hint={a.channels > 2 ? `${a.channels} ch` : undefined}
                        onClick={() => {
                          chooseAudio(a.index)
                          close()
                        }}
                      >
                        {trackName(a, `Track ${a.index}`)}
                      </MenuItem>
                    ))}
                  </div>
                  <div className="min-w-0 flex-1">
                    <TrackHeading label="Subtitles" own={!!room && ownSubtitle} onFollow={() => setOwnSubtitle(false)} />
                    <MenuItem
                      active={subtitle === null}
                      onClick={() => {
                        chooseSubtitle(null)
                        close()
                      }}
                    >
                      Off
                    </MenuItem>
                    {pb.media.subtitles.map((s) => (
                      <MenuItem
                        key={s.id}
                        active={s.id === subtitle}
                        hint={!showable(s) ? 'unsupported' : s.forced ? 'forced' : undefined}
                        onClick={() => {
                          if (!showable(s)) return
                          chooseSubtitle(s.id)
                          close()
                        }}
                      >
                        {trackName(s, s.id.startsWith('x') ? 'External' : `Track ${s.id.slice(1)}`)}
                      </MenuItem>
                    ))}
                  </div>
                  </div>
                </Panel>
              )}
            </Popover>
          )}

          {pb && streamPlan && (
            <Popover
              side="top"
              trigger={({ toggle, open }) => (
                <ChromeButton label="Quality" onClick={toggle} active={open}>
                  <Settings2 className="size-5" />
                </ChromeButton>
              )}
            >
              {(close) => (
                <Panel className="w-64 p-1.5">
                  <p className="px-2.5 pt-1.5 pb-1 text-xs text-ink-3">Speed</p>
                  <div className="mb-1.5 px-1">
                    <Segmented
                      size="sm"
                      fill
                      disabled={!controls}
                      value={String(shownRate)}
                      onChange={(v) => changeRate(Number(v))}
                      options={[0.75, 1, 1.25, 1.5, 2].map((r) => ({ value: String(r), label: <span className="tabular">{r}×</span> }))}
                    />
                  </div>
                  <div className="my-1 h-px bg-line" />
                  <p className="px-2.5 pt-1.5 text-xs leading-relaxed text-ink-3">{streamPlan.describe}</p>
                  <FrameCount engine={engine} label={pb.media.video ? videoKind(pb.media.video) : null} />
                  {(['auto', 1080, 720, 480] as Quality[]).map((q) => (
                    <MenuItem
                      key={q}
                      active={quality === q}
                      hint={q === 'auto' ? 'best for this browser' : undefined}
                      onClick={() => {
                        chooseQuality(q)
                        close()
                      }}
                    >
                      {q === 'auto' ? 'Automatic' : `${q}p`}
                    </MenuItem>
                  ))}
                  {quality === 'auto' && directIssue && directIssue !== 'unsupported' && (
                    <MenuItem
                      onClick={() => {
                        retryDirect()
                        close()
                      }}
                    >
                      Try playing it directly again
                    </MenuItem>
                  )}
                </Panel>
              )}
            </Popover>
          )}

          {canClip && pb && (
            <ChromeButton label="Screenshot (shift+s)" onClick={() => void takeScreenshot()}>
              <Camera className="size-5" />
            </ChromeButton>
          )}
          {canClip && pb && (
            <ChromeButton label="Clip (x)" onClick={startClip}>
              <Scissors className="size-5" />
            </ChromeButton>
          )}
          {!room && me?.permissions.watchTogether && pb && (
            <ChromeButton label="Watch together" onClick={() => void startTogether()} disabled={starting}>
              <Users className="size-5" />
            </ChromeButton>
          )}
          {typeof document !== 'undefined' && document.pictureInPictureEnabled && (
            <ChromeButton label="Picture in picture (p)" onClick={togglePip}>
              <PictureInPicture2 className="size-5" />
            </ChromeButton>
          )}
          <ChromeButton label={fullscreen ? 'Exit full screen (f)' : 'Full screen (f)'} onClick={toggleFullscreen}>
            {fullscreen ? <Minimize className="size-5" /> : <Maximize className="size-5" />}
          </ChromeButton>
        </div>
      </div>
      {help && <Shortcuts onClose={() => setHelp(false)} />}
      {clipping && pb && (
        <ClipEditor
          pb={pb}
          mediaBase={mediaBase}
          room={room?.info.code}
          at={clipping.at}
          audio={audioIndex ?? null}
          subtitle={subtitle}
          directIssue={directIssue ?? null}
          editing={clipping.editing}
          onClose={closeClip}
          onPreviewPlaying={room ? setDucked : undefined}
        />
      )}
    </div>
  )
}
