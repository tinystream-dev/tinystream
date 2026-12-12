// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQueryClient } from '@tanstack/react-query'
import { type RefObject, useCallback, useEffect, useRef, useState } from 'react'
import { toastError } from '../components/feedback'
import { graphql } from '../gql'
import { type Clip, type Playback, request } from '../lib/api'
import { fetchClip } from '../lib/clips'
import type { Shot } from './controls'
import type { RoomContext } from './Room'

const TakeScreenshot = graphql(`
  mutation TakeScreenshot($input: NewScreenshot!) {
    takeScreenshot(input: $input) {
      ...ClipFields
    }
  }
`)

export function usePlayerClips(
  videoRef: RefObject<HTMLVideoElement | null>,
  pb: Playback | undefined,
  room: RoomContext | undefined,
  subtitle: string | null,
  editClip: number | undefined,
  setPlayback: (play: boolean) => void,
) {
  const qc = useQueryClient()
  /** Making a clip: where playback was when it started. */
  const [clipping, setClipping] = useState<{ at: number; editing?: Clip } | null>(null)
  /** The screenshot just taken: being taken, saved, or why it wasn't. */
  const [shot, setShot] = useState<Shot | null>(null)
  /** The room's sound steps back while a clip's preview plays over it. */
  const [ducked, setDucked] = useState(false)

  /** Opens the clip editor on what's playing (a room plays on meanwhile). */
  const startClip = useCallback(() => {
    const v = videoRef.current
    if (!pb || !v) return
    if (!room) setPlayback(false)
    setClipping({ at: v.currentTime })
  }, [videoRef, pb, room, setPlayback])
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
  }, [videoRef, pb, subtitle, room, qc])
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

  return { clipping, startClip, closeClip, shot, setShot, takeScreenshot, ducked, setDucked }
}
