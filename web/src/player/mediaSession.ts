// SPDX-License-Identifier: AGPL-3.0-or-later
// The OS's media controls for what's playing: keyboard media keys, the lock
// screen, headphones.

import { useEffect, useRef } from 'react'
import type { Playback } from '../lib/api'

type Controls = {
  setPlayback: (playing: boolean) => unknown
  seek: (to: number) => unknown
  seekBy: (by: number) => unknown
  goTo: (mediaId: number) => unknown
}

const ACTIONS = ['play', 'pause', 'seekbackward', 'seekforward', 'seekto', 'nexttrack', 'previoustrack'] as const

/** Shows `pb` to the OS's media controls, and lets them drive the player. */
export function useMediaSession(pb: Playback | null | undefined, { setPlayback, seek, seekBy, goTo }: Controls) {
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
    set('seekbackward', (d) => void seekBy(-(d.seekOffset ?? 10)))
    set('seekforward', (d) => void seekBy(d.seekOffset ?? 10))
    set('seekto', (d) => void (d.seekTime != null && seek(d.seekTime)))
    set('nexttrack', pb.next ? () => void goTo(pb.next!.id) : null)
    set('previoustrack', pb.previous ? () => void goTo(pb.previous!.id) : null)
    return () => {
      for (const a of ACTIONS) set(a, null)
    }
  }, [pb, seek, seekBy, goTo, setPlayback])
}

/** Keeps the OS's idea of where playback is current, every few seconds: it extrapolates between. */
export function useMediaPosition(time: number, duration: number, rate: number) {
  const now = useRef(time)
  now.current = time
  const tick = Math.floor(time / 5)
  useEffect(() => {
    if (!duration || !('mediaSession' in navigator) || !navigator.mediaSession.setPositionState) return
    try {
      navigator.mediaSession.setPositionState({ duration, position: Math.min(now.current, duration), playbackRate: rate })
    } catch {}
  }, [tick, duration, rate])
}
