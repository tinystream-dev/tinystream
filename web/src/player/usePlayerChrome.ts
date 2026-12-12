// SPDX-License-Identifier: AGPL-3.0-or-later

import { useCallback, useEffect, useRef, useState } from 'react'
import type { Hud } from './controls'

export function usePlayerChrome(delay: number) {
  const [idle, setIdle] = useState(false)
  const [hud, setHud] = useState<Hud | null>(null)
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

  const idleTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const hide = useCallback(() => {
    clearTimeout(idleTimer.current)
    setIdle(true)
  }, [])
  const poke = useCallback(() => {
    setIdle(false)
    clearTimeout(idleTimer.current)
    idleTimer.current = setTimeout(hide, delay)
  }, [delay, hide])
  useEffect(() => () => clearTimeout(idleTimer.current), [])
  return { hud, flash, idle, hide, poke }
}

export function useTouchTap(playing: boolean, { idle, hide, poke }: ReturnType<typeof usePlayerChrome>, seekBy: (delta: number) => void) {
  // Touch: tap shows or hides the controls; double-tap a side to skip.
  const lastTap = useRef<{ t: number; x: number } | null>(null)
  const tapTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  useEffect(() => () => clearTimeout(tapTimer.current), [])
  return (x: number, width: number) => {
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
      if (!idle && playing) hide()
      else poke()
    }, 260)
  }
}
