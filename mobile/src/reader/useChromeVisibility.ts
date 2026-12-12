// SPDX-License-Identifier: AGPL-3.0-or-later

import { useCallback, useEffect, useState } from 'react'
import { Easing, useAnimatedScrollHandler, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import { scheduleOnRN } from 'react-native-worklets'
import { setImmersive } from '../../modules/player'

const SETTLE = Easing.bezier(0.16, 1, 0.3, 1)

export function useChromeVisibility(onScrolled: (offset: number) => void) {
  const [chrome, setChrome] = useState(true)
  useEffect(() => {
    void setImmersive(!chrome)
  }, [chrome])
  useEffect(() => () => void setImmersive(false), [])

  // Scrolling on hides the chrome; scrolling back shows it.
  const shown = useSharedValue(1)
  const last = useSharedValue(0)
  const onChrome = useCallback((on: boolean) => setChrome(on), [])
  // Only a finger (or the fling after it) moves the chrome: not a jump, or blocks added or
  // dropped above, which move the offset by far more than a scroll would.
  const touched = useSharedValue(false)
  const onScroll = useAnimatedScrollHandler({
    onBeginDrag: () => {
      touched.value = true
    },
    onEndDrag: () => {
      touched.value = false
    },
    onMomentumBegin: () => {
      touched.value = true
    },
    onMomentumEnd: () => {
      touched.value = false
    },
    onScroll: (e) => {
      const y = e.contentOffset.y
      const dy = y - last.value
      if (!touched.value || Math.abs(dy) > 400) last.value = y
      else if (dy > 8 && shown.value === 1) {
        shown.value = 0
        scheduleOnRN(onChrome, false)
      } else if (dy < -14 && shown.value === 0) {
        shown.value = 1
        scheduleOnRN(onChrome, true)
      }
      if (Math.abs(dy) > 8) last.value = y
      scheduleOnRN(onScrolled, y)
    },
  })

  const toggle = useCallback(() => {
    const on = shown.value === 0
    shown.value = on ? 1 : 0
    setChrome(on)
  }, [shown])

  const top = useAnimatedStyle(() => ({
    opacity: withTiming(shown.value, { duration: 220, easing: SETTLE }),
    transform: [{ translateY: withTiming(shown.value ? 0 : -24, { duration: 260, easing: SETTLE }) }],
  }))
  const bottom = useAnimatedStyle(() => ({
    opacity: withTiming(shown.value, { duration: 220, easing: SETTLE }),
    transform: [{ translateY: withTiming(shown.value ? 0 : 24, { duration: 260, easing: SETTLE }) }],
  }))
  return { chrome, onScroll, toggle, top, bottom }
}
