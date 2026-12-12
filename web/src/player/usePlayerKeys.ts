// SPDX-License-Identifier: AGPL-3.0-or-later

import { type RefObject, useEffect, useEffectEvent } from 'react'

type Actions = Record<string, (() => void) | undefined>

export function usePlayerKeys(
  video: RefObject<HTMLVideoElement | null>,
  enabled: boolean,
  poke: () => void,
  back: () => void,
  duration: number,
  seek: (time: number) => void,
  actions: Actions,
) {
  const onKey = useEffectEvent((e: KeyboardEvent) => {
    if (!video.current || !enabled || e.target instanceof HTMLInputElement || e.metaKey || e.ctrlKey || e.altKey) return
    if (e.key === 'Escape' && !document.fullscreenElement) return back()
    const key = e.key === 'S' ? 'S' : e.key.toLowerCase()
    const action = duration && /^[0-9]$/.test(key) ? () => seek(duration * Number(key) / 10) : Object.hasOwn(actions, key) && actions[key]
    if (!action) return
    e.preventDefault()
    poke()
    action()
  })
  useEffect(() => {
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
}
