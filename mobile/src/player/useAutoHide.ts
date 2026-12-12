// SPDX-License-Identifier: AGPL-3.0-or-later

import { useCallback, useEffect, useRef, useState } from 'react'
import type { Hud } from './Hud'
import { playerTuning } from './tuning'

export function useAutoHide() {
  const [idle, setIdle] = useState(false)
  const [hud, setHud] = useState<Hud | null>(null)
  const hudTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  /** Briefly shows what a gesture just did. Repeated seeks the same way add up. */
  const flash = useCallback((h: Omit<Hud, 'key'>, ms = playerTuning.hudMs) => {
    clearTimeout(hudTimer.current)
    setHud((prev) => {
      const add = h.kind === 'seek' && prev?.kind === 'seek' && Math.sign(prev.amount ?? 0) === Math.sign(h.amount ?? 0)
      return { ...h, amount: add ? (prev!.amount ?? 0) + (h.amount ?? 0) : h.amount, key: (prev?.key ?? 0) + 1 }
    })
    hudTimer.current = setTimeout(() => setHud(null), ms)
  }, [])

  // The controls hide when left alone while playing.
  const idleTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const poke = useCallback(() => {
    setIdle(false)
    clearTimeout(idleTimer.current)
    idleTimer.current = setTimeout(() => setIdle(true), playerTuning.idleMs)
  }, [])
  useEffect(() => {
    poke()
    return () => {
      clearTimeout(idleTimer.current)
      clearTimeout(hudTimer.current)
    }
  }, [poke])

  const hide = () => {
    clearTimeout(idleTimer.current)
    setIdle(true)
  }
  return { idle, hud, flash, poke, hide }
}
