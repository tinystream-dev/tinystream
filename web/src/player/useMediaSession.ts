// SPDX-License-Identifier: AGPL-3.0-or-later

import { useEffect, useEffectEvent } from 'react'
import type { Playback } from '../lib/api'

export function useMediaSession(pb: Playback | undefined, time: number, shownRate: number, {
  seek, seekBy, goTo, setPlayback,
}: {
  seek: (time: number) => void
  seekBy: (delta: number) => void
  goTo: (id: number) => void
  setPlayback: (play: boolean) => void
}) {
  // The OS's media controls: keyboard media keys, lock screen, headphones.
  useEffect(() => {
    if (!pb || !('mediaSession' in navigator)) return
    const ms = navigator.mediaSession
    ms.metadata = new MediaMetadata({
      title: pb.title.kind === 'SHOW' ? [pb.label, pb.name].filter(Boolean).join(' · ') || pb.title.name : pb.title.name,
      artist: pb.title.kind === 'SHOW' ? pb.title.name : '',
      artwork: [
        ...(pb.title.kind === 'SHOW' ? [{ src: pb.still, sizes: '640x360' }] : []),
        ...(pb.title.backdrop ? [{ src: pb.title.backdrop, sizes: '1280x720' }] : []),
      ],
    })
    const set = (a: MediaSessionAction, h: MediaSessionActionHandler | null) => {
      try {
        ms.setActionHandler(a, h)
      } catch {}
    }
    set('play', () => void setPlayback(true))
    set('pause', () => void setPlayback(false))
    set('seekbackward', (d) => seekBy(-(d.seekOffset ?? 10)))
    set('seekforward', (d) => seekBy(d.seekOffset ?? 10))
    set('seekto', (d) => d.seekTime != null && seek(d.seekTime))
    set('nexttrack', pb.next ? () => goTo(pb.next!.id) : null)
    set('previoustrack', pb.previous ? () => goTo(pb.previous!.id) : null)
    return () => {
      for (const a of ['play', 'pause', 'seekbackward', 'seekforward', 'seekto', 'nexttrack', 'previoustrack'] as const) set(a, null)
    }
  }, [pb, seek, seekBy, goTo, setPlayback])

  const duration = pb?.media.duration ?? 0
  const position = useEffectEvent(() => Math.min(time, duration))
  // The OS extrapolates in between updates.
  const interval = Math.floor(time / 5)
  useEffect(() => {
    if (!duration || !('mediaSession' in navigator) || !navigator.mediaSession.setPositionState) return
    try {
      navigator.mediaSession.setPositionState({ duration, position: position(), playbackRate: shownRate })
    } catch {}
  }, [interval, duration, shownRate])
}
