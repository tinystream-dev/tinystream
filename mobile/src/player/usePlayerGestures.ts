// SPDX-License-Identifier: AGPL-3.0-or-later

import { useCallback, useEffect, useRef, useState } from 'react'
import { useWindowDimensions } from 'react-native'
import { Gesture } from 'react-native-gesture-handler'
import { haptic } from '../../modules/haptics'
import { brightness, mediaVolume, setBrightness, setMediaVolume } from '../../modules/player'
import { playerTuning } from './tuning'
import type { useAutoHide } from './useAutoHide'
import type { PlaybackSession } from './usePlaybackSession'

/** Scrubbing across the whole screen moves this far (but at most the whole video). */
const SCRUB_SPAN = { min: 60, max: 300 }
/** The levels change over this much of the screen's height. */
const LEVEL_SPAN = 0.7
const BRIGHTNESS_DETENT = 0.1

type Drag = { mode: 'scrub'; from: number } | { mode: 'brightness'; from: number; step: number } | { mode: 'volume'; from: number; max: number }

export function usePlayerGestures(
  { pb, now, playing, duration, seek }: Pick<PlaybackSession, 'pb' | 'now' | 'playing' | 'duration' | 'seek'>,
  { idle, hide, poke, flash }: ReturnType<typeof useAutoHide>,
) {
  const { width, height } = useWindowDimensions()
  const [fill, setFill] = useState(false)
  const [scrub, setScrub] = useState<number | null>(null)
  /** Where double taps are taking playback, while they keep coming. */
  const target = useRef<{ at: number; until: number } | null>(null)
  const seekBy = useCallback(
    (delta: number) => {
      const base = target.current && target.current.until > Date.now() ? target.current.at : now.current.time
      const to = Math.max(0, Math.min(duration || Infinity, base + delta))
      target.current = { at: to, until: Date.now() + playerTuning.seekTargetMs }
      seek(to)
      flash({ kind: 'seek', amount: delta })
    },
    [seek, flash, duration, now],
  )

  const toggleFill = useCallback(
    (on: boolean) => {
      setFill(on)
      haptic('tick')
      flash({ kind: 'text', text: on ? 'Filling the screen' : 'Fitting the screen' })
    },
    [flash],
  )
  const chapters = pb?.media.chapters ?? []
  // Scrubbing, on the bar or across the screen: ticks every 10 s and at chapters, a thud at either end.
  const scrubbed = useRef<number | null>(null)
  const frame = useRef<number | null>(null)
  const pending = useRef<number | null>(null)
  useEffect(() => () => {
    if (frame.current !== null) cancelAnimationFrame(frame.current)
  }, [])
  const onScrub = useCallback(
    (at: number | null) => {
      const prev = scrubbed.current
      scrubbed.current = at
      if (at !== null && prev !== null && at !== prev) {
        const [lo, hi] = prev < at ? [prev, at] : [at, prev]
        const crossed = Math.floor(hi / 10) !== Math.floor(lo / 10) || chapters.some((c) => c.start > lo && c.start <= hi)
        if ((at <= 0 || at >= duration) && prev > 0 && prev < duration) haptic('edge')
        else if (crossed) haptic('tick')
      }
      if (at !== null) poke()
      // At most once a frame: the finger moves more often than that.
      pending.current = at
      if (at === null) {
        if (frame.current !== null) cancelAnimationFrame(frame.current)
        frame.current = null
        setScrub(null)
      } else if (frame.current === null) {
        frame.current = requestAnimationFrame(() => {
          frame.current = null
          setScrub(pending.current)
        })
      }
    },
    [chapters, duration, poke],
  )
  const onBarSeek = (at: number) => {
    seek(at)
    target.current = null
  }

  // Touch: tap shows or hides the controls; double-tap a side to skip.
  const lastTap = useRef<{ t: number; side: number; skipping: boolean } | null>(null)
  const tapTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  useEffect(() => () => clearTimeout(tapTimer.current), [])
  const onTap = (x: number) => {
    const t = Date.now()
    const prev = lastTap.current
    const side = x < width / 3 ? -1 : x > (width * 2) / 3 ? 1 : 0
    if (prev && side !== 0 && t - prev.t < (prev.skipping ? playerTuning.stackTapMs : playerTuning.doubleTapMs)) {
      clearTimeout(tapTimer.current)
      lastTap.current = { t, side, skipping: true }
      haptic('tick')
      seekBy(side * 10)
      return
    }
    lastTap.current = { t, side, skipping: false }
    clearTimeout(tapTimer.current)
    tapTimer.current = setTimeout(() => {
      if (!idle && playing) hide()
      else poke()
    }, playerTuning.tapDelayMs)
  }

  // Dragging: sideways scrubs; up and down sets brightness (left half) or volume (right half).
  const drag = useRef<Drag | null>(null)
  const level = useRef(0.5)
  useEffect(() => {
    void brightness().then((b) => (level.current = b))
  }, [])
  const span = Math.max(SCRUB_SPAN.min, Math.min(SCRUB_SPAN.max, duration * 0.5, duration || Infinity))
  const onDragStart = (x: number, dx: number, dy: number) => {
    if (Math.abs(dx) > Math.abs(dy)) {
      if (!duration) return
      drag.current = { mode: 'scrub', from: now.current.time }
    } else if (x < width / 2) {
      drag.current = { mode: 'brightness', from: level.current, step: Math.round(level.current / BRIGHTNESS_DETENT) }
    } else {
      const v = mediaVolume()
      drag.current = { mode: 'volume', from: v.level, max: v.max }
    }
  }
  const onDragMove = (dx: number, dy: number) => {
    const d = drag.current
    if (!d) return
    if (d.mode === 'scrub') {
      onScrub(Math.max(0, Math.min(duration, d.from + (dx / width) * span)))
    } else if (d.mode === 'brightness') {
      const b = Math.max(0.01, Math.min(1, d.from - dy / (height * LEVEL_SPAN)))
      const step = Math.round(b / BRIGHTNESS_DETENT)
      if (step !== d.step) {
        d.step = step
        haptic(b <= 0.01 || b >= 1 ? 'edge' : 'tick')
      }
      level.current = b
      void setBrightness(b)
      flash({ kind: 'brightness', amount: b }, 900)
    } else {
      const v = Math.round(Math.max(0, Math.min(d.max, d.from - (dy / (height * LEVEL_SPAN)) * d.max)))
      if (v !== mediaVolume().level) {
        setMediaVolume(v)
        haptic(v === 0 || v === d.max ? 'edge' : 'tick')
      }
      flash({ kind: 'volume', amount: v / d.max }, 900)
    }
  }
  const onDragEnd = () => {
    const d = drag.current
    drag.current = null
    if (d?.mode === 'scrub' && scrubbed.current !== null) {
      const at = scrubbed.current
      onScrub(null)
      seek(at)
    }
  }

  // Pinching out fills the screen, in fits it again.
  const pinched = useRef(false)
  const onPinch = (scale: number) => {
    if (pinched.current) return
    if (scale > 1.12 && !fill) (pinched.current = true), toggleFill(true)
    else if (scale < 0.88 && fill) (pinched.current = true), toggleFill(false)
  }

  const gestures = Gesture.Race(
    Gesture.Pinch()
      .runOnJS(true)
      .onUpdate((e) => onPinch(e.scale))
      .onFinalize(() => (pinched.current = false)),
    Gesture.Pan()
      .runOnJS(true)
      .maxPointers(1)
      .minDistance(14)
      .onStart((e) => onDragStart(e.x - e.translationX, e.translationX, e.translationY))
      .onUpdate((e) => onDragMove(e.translationX, e.translationY))
      .onFinalize(onDragEnd),
    Gesture.Tap()
      .runOnJS(true)
      .maxDuration(250)
      .onEnd((e, ok) => ok && onTap(e.x)),
  )
  return { gestures, scrub, onScrub, onBarSeek, fill, toggleFill }
}

export type PlayerGestures = ReturnType<typeof usePlayerGestures>
