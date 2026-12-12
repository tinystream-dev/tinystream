// SPDX-License-Identifier: AGPL-3.0-or-later
// Plays a video (web's player/Player.tsx, which is the spec): the same
// stream, tracks, chapters, next episode and screenshots, with a phone's
// gestures. Tap shows or hides the controls; double-tap a side to skip 10 s
// (more taps, more seconds); drag sideways to scrub, up or down on the left
// for brightness and on the right for volume; pinch to fill the screen.

import { useMusic } from '../music/context'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useRouter } from 'expo-router'
import { useCallback, useEffect, useRef, useState } from 'react'
import { StyleSheet, Text, View } from 'react-native'
import { GestureDetector } from 'react-native-gesture-handler'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { haptic } from '../../modules/haptics'
import { VideoView } from '../../modules/player'
import { Img } from '../components/Img'
import type { SeriesGlimpse } from '../components/SeriesPanel'
import { Spinner } from '../components/ui'
import { useMe, useStatus } from '../queries'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { HudView } from './Hud'
import { Failure, Finale, Resting, type Shot, ShotCard, SkipPill, UpNext } from './Overlays'
import { type Rotation, ROTATIONS, PlayerChrome, PlayerSheets } from './PlayerChrome'
import { OverviewQuery, ScheduleQuery, TakeScreenshot } from './queries'
import { SKIPPABLE, skipLabel } from './tracks'
import { playerTuning } from './tuning'
import { useAutoHide } from './useAutoHide'
import { usePlaybackSession } from './usePlaybackSession'
import { usePlayerGestures } from './usePlayerGestures'

export type { Rotation } from './PlayerChrome'

export function Player({ mediaId, startAt, rotation, onRotation }: { mediaId: number; startAt?: number; rotation: Rotation; onRotation: (r: Rotation) => void }) {
  const { music } = useMusic()
  useEffect(() => { music.suspend(); return () => music.unsuspend() }, [music])
  const api = useApi()
  const router = useRouter()
  const qc = useQueryClient()
  const insets = useSafeAreaInsets()
  const { tokens } = useTheme()
  const me = useMe()
  const server = useStatus().data?.server
  const canClip = !!server?.clips && !!me?.permissions.clip
  const mediaBase = `/api/media/${mediaId}`

  const [pip, setPip] = useState(false)
  const [sheet, setSheet] = useState<'tracks' | 'settings' | null>(null)
  const [shot, setShot] = useState<Shot | null>(null)
  const autoHide = useAutoHide()
  const { idle, hud, flash, poke } = autoHide
  const session = usePlaybackSession(mediaId, startAt, poke, flash)
  const {
    pb, video, time, playing, ended, started, duration, onStatus, onProgress, onError,
    waiting, retrying, failure, problem, retry, seek, save, now, countdown, setCountdown, subtitle, chooseQuality,
  } = session
  const touch = usePlayerGestures(session, autoHide)
  const { gestures, fill, scrub } = touch

  const goTo = useCallback(
    (id: number) => {
      save()
      router.setParams({ id: String(id), t: undefined })
    },
    [router, save],
  )
  const back = useCallback(() => {
    if (router.canGoBack()) router.back()
    else router.replace('/')
  }, [router])

  const rotate = () => {
    const next = ROTATIONS[rotation].next
    onRotation(next)
    flash({ kind: 'text', text: ROTATIONS[next].label }, 1200)
  }
  const enterPip = async () => {
    if (!(await video.current?.enterPip())) flash({ kind: 'text', text: 'Picture-in-picture is turned off for tinystream' }, 2000)
  }

  /** Screenshots what's on screen (with the subtitles showing), and plays on. */
  const shooting = useRef(false)
  const takeScreenshot = async () => {
    if (!pb || shooting.current) return
    shooting.current = true
    const key = Date.now()
    setShot({ key })
    haptic('press')
    try {
      const clip = (await api.request(TakeScreenshot, { input: { videoId: pb.id, at: now.current.time, subtitles: subtitle } })).takeScreenshot
      setShot((s) => (s?.key === key ? { key, clip } : s))
      haptic('success')
      void qc.invalidateQueries({ queryKey: ['clips'] })
    } catch (e) {
      setShot((s) => (s?.key === key ? { key, error: (e as Error)?.message ?? String(e) } : s))
      haptic('error')
    } finally {
      shooting.current = false
    }
  }
  useEffect(() => {
    if (!shot?.clip && !shot?.error) return
    const t = setTimeout(() => setShot(null), shot.error ? 6000 : 4000)
    return () => clearTimeout(t)
  }, [shot])

  const chapters = pb?.media.chapters ?? []
  const chapter = chapters.find((c) => time >= c.start && time < c.end)
  const skippable = chapter?.title && SKIPPABLE.test(chapter.title) && chapter.end - time > 3 ? chapter : null
  const nearEnd = !!pb?.next && duration > 0 && (time > duration - 25 || (!!chapter?.title && /^(ed|ending|credits)/i.test(chapter.title)))

  // Autoplay the next episode a few seconds after this one ends.
  useEffect(() => {
    if (!ended || !pb?.next) return
    setCountdown(playerTuning.countdownSeconds)
    const id = setInterval(() => setCountdown((c) => (c === null ? null : c - 1)), 1000)
    return () => clearInterval(id)
  }, [ended, pb])
  useEffect(() => {
    if (countdown !== null && countdown <= 0 && pb?.next) goTo(pb.next.id)
  }, [countdown, pb, goTo])

  // What's next once the last episode ends.
  const { data: seriesInfo } = useQuery({
    queryKey: ['series', 'item', pb?.title.id, 'glimpse'],
    queryFn: async (): Promise<SeriesGlimpse | null> => (await api.request(ScheduleQuery, { id: pb!.title.id })).title?.series ?? null,
    enabled: !!pb && pb.title.kind === 'SHOW' && !pb.next && ended,
  })

  // Paused and left alone for a while: the frame recedes and what's playing steps forward.
  const resting = !playing && idle && started && !ended && !waiting && !failure && !!pb && !pip && !sheet
  const [rested, setRested] = useState(false)
  useEffect(() => {
    setRested(false)
    if (!resting) return
    const t = setTimeout(() => setRested(true), playerTuning.restingMs)
    return () => clearTimeout(t)
  }, [resting])
  const { data: details } = useQuery({
    queryKey: ['overview', pb?.title.id, mediaId],
    queryFn: () => api.request(OverviewQuery, { id: pb!.title.id, videoId: mediaId }),
    enabled: resting && !!pb,
  })
  const overview = details?.video?.overview ?? details?.title?.overview ?? null

  const chrome = ((!playing && !rested) || !idle || !!failure || scrub !== null || !!sheet) && !pip
  const line = pb?.title.kind === 'SHOW' ? [pb.label, pb.name].filter(Boolean).join(' · ') : null
  const pad = { left: Math.max(insets.left, 16), right: Math.max(insets.right, 16), top: Math.max(insets.top, 12), bottom: Math.max(insets.bottom, 10) }

  return (
    <View style={{ flex: 1, backgroundColor: tokens['media-shade'] }}>
      <GestureDetector gesture={gestures}>
        <View style={StyleSheet.absoluteFill} collapsable={false}>
          <VideoView
            ref={video}
            style={StyleSheet.absoluteFill}
            fill={fill}
            onStatus={(e) => onStatus(e.nativeEvent)}
            onProgress={(e) => onProgress(e.nativeEvent)}
            onPlaybackError={(e) => onError(e.nativeEvent)}
            onPip={(e) => setPip(e.nativeEvent.active)}
            onRemote={(e) => {
              const to = e.nativeEvent.action === 'next' ? pb?.next : pb?.previous
              if (to) goTo(to.id)
            }}
          />
          {/* The still holds the frame until the video has one of its own. */}
          {pb && !started && <Img src={pb.still} contentFit="contain" style={StyleSheet.absoluteFill} pointerEvents="none" />}
          {pb && rested && <Resting pb={pb} line={line} overview={overview} time={time} duration={duration} />}
        </View>
      </GestureDetector>

      {waiting && !pip && (
        <View pointerEvents="none" style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center' }]}>
          <Spinner size="large" />
          {retrying && <Text className="font-sans mt-3 text-sm text-media-ink/70">Reconnecting…</Text>}
          {retrying && problem && (
            <Text className="font-sans mt-1 px-10 text-center text-xs text-media-ink/45" numberOfLines={3}>
              {problem}
            </Text>
          )}
        </View>
      )}

      {hud && !pip && <HudView hud={hud} />}

      <PlayerChrome
        session={session}
        gestures={touch}
        sheet={sheet}
        setSheet={setSheet}
        chrome={chrome}
        pad={pad}
        line={line}
        mediaBase={mediaBase}
        rotation={rotation}
        rotate={rotate}
        enterPip={enterPip}
        back={back}
        goTo={goTo}
        canClip={canClip}
        takeScreenshot={takeScreenshot}
      />

      {!pip && (
        <View pointerEvents="box-none" style={{ position: 'absolute', right: pad.right, bottom: pad.bottom + 92, alignItems: 'flex-end', gap: 12 }}>
          {skippable && !nearEnd && <SkipPill onPress={() => seek(skippable.end)}>{skipLabel(skippable.title!)}</SkipPill>}
          {pb?.next && (nearEnd || ended) && <UpNext next={pb.next} countdown={countdown} onPlay={() => goTo(pb.next!.id)} />}
        </View>
      )}

      {/* The last episode there is, for now. */}
      {ended && pb && pb.title.kind === 'SHOW' && !pb.next && !pip && <Finale pb={pb} series={seriesInfo ?? null} onBack={back} />}

      {shot && !pip && (
        <ShotCard
          shot={shot}
          style={{ right: pad.right, bottom: pad.bottom + 92 }}
          onPress={() => {
            setShot(null)
            router.push('/(tabs)/(home)/clips')
          }}
        />
      )}

      {failure && !pip && (
        <Failure
          message={failure}
          onRetry={retry}
          onConvert={() => chooseQuality(720)}
        />
      )}

      <PlayerSheets session={session} gestures={touch} sheet={sheet} setSheet={setSheet} />
    </View>
  )
}
