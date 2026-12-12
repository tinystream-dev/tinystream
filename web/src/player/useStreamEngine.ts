// SPDX-License-Identifier: AGPL-3.0-or-later

import { type RefObject, useEffect, useEffectEvent, useRef } from 'react'
import type { Playback } from '../lib/api'
import { type Failure, StreamEngine, type StreamPlan } from './engine'
import type { RoomContext } from './Room'
import { SubtitleRenderer } from './subtitles'

type Video = RefObject<HTMLVideoElement | null>

export function useStreamEngine(videoRef: Video, pb: Playback | undefined, mediaBase: string, streamPlan: StreamPlan | null, options: {
  room?: RoomContext
  resumeAt: RefObject<number | null>
  paused?: boolean
  onLoad: () => void
  onFailure: (failure: Failure, engine: StreamEngine) => void
  onPlayBlocked?: () => void
}) {
  const { room, resumeAt } = options
  const onLoad = useEffectEvent(options.onLoad)
  const onFailure = useEffectEvent(options.onFailure)
  const onPlayBlocked = useEffectEvent(() => options.onPlayBlocked?.())
  const engine = useRef<StreamEngine | null>(null)
  const resumePaused = useRef(options.paused ?? false)
  useEffect(() => {
    const video = videoRef.current
    if (!pb || !streamPlan || !video) return
    // In a room, start wherever the room is; it takes over from there.
    const start = room ? room.client.target() : (resumeAt.current ?? (!pb.finished && pb.position && pb.position > 5 ? pb.position : 0))
    const wasPaused = !!room || (resumeAt.current !== null && resumePaused.current)
    onLoad()
    const e = new StreamEngine(video, mediaBase, pb.media.duration, streamPlan, (ev) => {
      if (ev.failure) onFailure(ev.failure, e)
    })
    engine.current = e
    void e.start(start).then(() => {
      if (!wasPaused && engine.current === e) void video.play().catch(() => {
        if (engine.current === e) onPlayBlocked()
      })
    }).catch(() => {})
    return () => {
      engine.current = null
      // Until the stream has loaded, the video's own time and paused state
      // don't reflect where we meant to be, so carry the intent over instead.
      const loaded = video.readyState > 0
      resumeAt.current = loaded ? video.currentTime : start
      resumePaused.current = loaded ? video.paused : wasPaused
      e.destroy()
    }
  }, [pb, streamPlan, room, mediaBase, videoRef, resumeAt])

  // Hand the video to the room to steer.
  useEffect(() => {
    const video = videoRef.current
    if (!room || !pb || !video) return
    room.client.attach(video, pb.id, pb.media.duration ?? 0)
    return () => room.client.detach()
  }, [room, pb, videoRef])
  return engine
}

export function useSubtitles(videoRef: Video, pb: Playback | undefined, base: string, subtitle: string | null) {
  const subs = useRef<SubtitleRenderer | null>(null)
  useEffect(() => {
    const video = videoRef.current
    if (!pb || !video) return
    const fonts = pb.media.fonts.map((f) => `${base}/fonts/${f.index}`)
    const r = new SubtitleRenderer(video, base, fonts)
    subs.current = r
    return () => {
      subs.current = null
      r.destroy()
    }
  }, [pb, base, videoRef])

  useEffect(() => {
    void subs.current?.show(subtitle).catch((e) => console.warn('subtitles', e))
  }, [subtitle, pb, base, videoRef])
}
