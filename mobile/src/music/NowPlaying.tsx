// SPDX-License-Identifier: AGPL-3.0-or-later
import { useQuery } from '@tanstack/react-query'
import { ChevronDown, GripVertical, Moon, Pause, Play, Repeat, Shuffle, SkipBack, SkipForward, Trash2 } from 'lucide-react-native'
import { useEffect, useRef, useState } from 'react'
import { FlatList, Modal, Pressable, StyleSheet, Text, View, type ViewStyle, useWindowDimensions } from 'react-native'
import { Gesture, GestureDetector, GestureHandlerRootView } from 'react-native-gesture-handler'
import Animated, { Easing, useAnimatedStyle, useSharedValue, withSpring, withTiming, interpolate, useReducedMotion } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { scheduleOnRN } from 'react-native-worklets'
import { haptic } from '../../modules/haptics'
import { useTabBarSpace } from '../components/TabBar'
import { Squircle } from '../effects/Squircle'
import { IconButton, Press, Segmented, ErrorText } from '../components/ui'
import { Menu } from '../components/Menu'
import { SwipeRow } from '../components/SwipeRow'
import { useApi } from '../session'
import { rgba } from '../lib/tint'
import { GUTTER as MARGIN } from '../theme/layout'
import { lift } from '../theme/materials'
import { useTheme } from '../theme/ThemeProvider'
import { Artwork, StarButton, TrackRow } from './components'
import { type MusicTrack, duration, LyricsQuery, quality } from './api'
import { useMusic } from './context'
import { SLEEP_MINUTES, gainOf, sleepLabel } from '@cobia/shared/music'
import type { Entry } from '@cobia/shared/music'

const glide = Easing.bezier(0.2, 0.8, 0.2, 1)

type Point = { x: number; y: number }

const GUTTER = 24

export function MusicOverlay() {
  const player = useMusic(),
    s = player.usePlayer((s) => s),
    current = player.current(),
    [open, setOpen] = useState(false),
    [from, setFrom] = useState<Point | null>(null),
    leave = useRef<(() => void) | null>(null)
  const { tokens, style: look, material } = useTheme(),
    bottom = useTabBarSpace(),
    { height } = useWindowDimensions(),
    art = useRef<View>(null),
    { music } = player
  const visible = !!current && !s.dismissed && !s.suspended
  useEffect(() => {
    if (!visible) setOpen(false)
  }, [visible])
  const show = () => {
    const guess = { x: MARGIN + 10, y: height - bottom - 68 }
    if (!art.current) {
      setFrom(guess)
      setOpen(true)
      return
    }
    art.current.measureInWindow((x, y) => {
      setFrom(Number.isFinite(x) && Number.isFinite(y) ? { x, y } : guess)
      setOpen(true)
    })
  }
  const slide = Gesture.Pan().onEnd((e) => {
    if (e.translationY < -35) scheduleOnRN(show)
    else if (e.translationY > 35 && !s.playing) {
      scheduleOnRN(haptic, 'dismissThreshold')
      scheduleOnRN(music.dismiss)
    } else if (Math.abs(e.translationX) > 60) {
      scheduleOnRN(haptic, 'tick')
      scheduleOnRN(e.translationX < 0 ? music.next : music.previous)
    }
  })
  if (!current || !visible) return null
  const t = current.track
  return (
    <>
      <GestureDetector gesture={slide}>
        <View
          style={{
            position: 'absolute',
            left: MARGIN,
            right: MARGIN,
            bottom: bottom + 10,
            borderRadius: Math.round(24 * material.corners.scale),
            boxShadow: lift(look, tokens),
          }}
        >
          <Squircle radius={24} edge style={{ backgroundColor: tokens.float, padding: 10 }}>
            {t.coverTint && <View pointerEvents="none" style={[StyleSheet.absoluteFill, { backgroundColor: rgba(t.coverTint, 0.18) }]} />}
            <Pressable onPress={show} className="flex-row items-center gap-3" accessibilityLabel="Open Now Playing">
              <View ref={art} collapsable={false}>
                <Artwork src={t.cover} size={48} />
              </View>
              <View className="flex-1">
                <Text className="font-sans text-sm font-medium text-ink" numberOfLines={1}>
                  {t.title}
                </Text>
                <Text className="font-sans text-xs text-ink-2" numberOfLines={1}>
                  {t.artist}
                </Text>
              </View>
              <IconButton label={s.playing ? 'Pause' : 'Play'} onPress={() => void music.toggle()}>
                {s.playing ? <Pause size={24} color={tokens.ink} /> : <Play size={24} color={tokens.ink} />}
              </IconButton>
              <IconButton label="Next" onPress={music.next}>
                <SkipForward size={22} color={tokens.ink} />
              </IconButton>
            </Pressable>
          </Squircle>
        </View>
      </GestureDetector>
      <Modal visible={open} transparent animationType="none" onRequestClose={() => (leave.current ? leave.current() : setOpen(false))} statusBarTranslucent navigationBarTranslucent>
        <GestureHandlerRootView style={{ flex: 1 }}>
          <Full from={from} close={() => setOpen(false)} leave={leave} />
        </GestureHandlerRootView>
      </Modal>
    </>
  )
}
function Full({ from, close, leave }: { from: Point | null; close: () => void; leave: { current: (() => void) | null } }) {
  const player = useMusic(),
    s = player.usePlayer((s) => s),
    t = player.current()!.track,
    { tokens } = useTheme(),
    insets = useSafeAreaInsets(),
    { width, height } = useWindowDimensions(),
    art = Math.min(width - GUTTER * 2, height * 0.3)
  const [tab, setTab] = useState<'lyrics' | 'queue' | 'info'>('lyrics'),
    time = player.usePosition(),
    { music } = player
  const [timerOpen, setTimerOpen] = useState(false)
  const expansion = useSharedValue(0),
    offset = useSharedValue(0),
    ready = useSharedValue(0),
    dx = useSharedValue(0),
    dy = useSharedValue(0),
    slot = useRef<View>(null),
    started = useRef(false),
    reduced = useReducedMotion()
  const measure = () =>
    slot.current?.measureInWindow((x, y) => {
      if (!Number.isFinite(x) || !Number.isFinite(y)) return
      dx.value = (from?.x ?? x) - x
      dy.value = (from?.y ?? y) - y
      if (started.current) return
      started.current = true
      ready.value = 1
      expansion.value = reduced ? 1 : withTiming(1, { duration: 460, easing: glide })
    })
  const sheet = useAnimatedStyle(() => ({
    transform: [{ translateY: offset.value }],
  }))
  const backdrop = useAnimatedStyle(() => ({
    opacity: interpolate(expansion.value, [0, 0.5], [0, 1], 'clamp'),
  }))
  const top = useAnimatedStyle(() => ({
    opacity: interpolate(expansion.value, [0.3, 1], [0, 1], 'clamp'),
  }))
  const body = useAnimatedStyle(() => ({
    opacity: interpolate(expansion.value, [0.3, 1], [0, 1], 'clamp'),
    transform: [{ translateY: interpolate(expansion.value, [0, 1], [24, 0], 'clamp') }],
  }))
  const artwork = useAnimatedStyle(() => {
    const p = Math.min(1, Math.max(0, expansion.value))
    return {
      opacity: ready.value,
      transformOrigin: 'top left',
      transform: [{ translateX: dx.value * (1 - p) }, { translateY: dy.value * (1 - p) }, { scale: 48 / art + (1 - 48 / art) * p }],
    }
  })
  const collapse = () => {
    if (reduced) return close()
    offset.value = withTiming(0, { duration: 260, easing: glide })
    expansion.value = withTiming(0, { duration: 260, easing: glide }, (finished) => {
      if (finished) scheduleOnRN(close)
    })
  }
  useEffect(() => {
    leave.current = collapse
    return () => {
      leave.current = null
    }
  })
  const swipe = Gesture.Pan()
    .activeOffsetY(20)
    .onUpdate((e) => {
      offset.value = Math.max(0, e.translationY)
    })
    .onEnd((e) => {
      if (e.translationY > 100) {
        scheduleOnRN(haptic, 'dismissThreshold')
        scheduleOnRN(collapse)
      } else offset.value = withSpring(0)
    })
  return (
    <Animated.View style={[{ flex: 1 }, sheet]}>
      <Animated.View pointerEvents="none" style={[StyleSheet.absoluteFill, { backgroundColor: tokens.canvas }, backdrop]}>
        {t.coverTint && (
          <View
            style={[StyleSheet.absoluteFill, { experimental_backgroundImage: `linear-gradient(to bottom, ${rgba(t.coverTint, 0.16)}, ${rgba(t.coverTint, 0)})` } as ViewStyle]}
          />
        )}
      </Animated.View>
      <View style={{ flex: 1, paddingTop: insets.top, paddingBottom: insets.bottom }}>
        <Menu
          open={timerOpen}
          onClose={() => setTimerOpen(false)}
          header={<Text className="font-sans text-lg font-semibold text-ink">{sleepLabel(s.sleepTimer)}</Text>}
          items={[
            s.sleepTimer !== null && { label: 'Cancel timer', onPress: () => music.sleep(null) },
            { label: 'End of track', onPress: () => music.sleep('track') },
            ...SLEEP_MINUTES.map((minutes) => ({ label: `${minutes} minutes`, onPress: () => music.sleep(minutes) })),
          ]}
        />
        <Animated.View style={top}>
          <GestureDetector gesture={swipe}>
            <View className="flex-row items-center justify-between" style={{ paddingLeft: GUTTER, paddingRight: GUTTER - 8, height: 48 }}>
              <Text className="font-sans flex-1 text-sm text-ink-2" numberOfLines={1}>
                {s.sleepTimer === null ? 'Now playing' : sleepLabel(s.sleepTimer)}
              </Text>
              {!s.remote && (
                <IconButton label="Sleep timer" onPress={() => setTimerOpen(true)}>
                  <Moon size={20} color={s.sleepTimer === null ? tokens['ink-2'] : tokens.accent} />
                </IconButton>
              )}
              <IconButton label="Collapse" onPress={collapse}>
                <ChevronDown size={24} color={tokens.ink} />
              </IconButton>
            </View>
          </GestureDetector>
        </Animated.View>
        <View className="items-center" style={{ zIndex: 2, paddingHorizontal: GUTTER }}>
          <View ref={slot} collapsable={false} onLayout={measure} style={{ width: art, height: art }}>
            <Animated.View style={artwork}>
              <Artwork src={t.cover} size={art} preview={48} gyro />
            </Animated.View>
          </View>
        </View>
        <Animated.View style={[{ flex: 1 }, body]}>
          <View className="items-center gap-3" style={{ paddingHorizontal: GUTTER, paddingTop: 20 }}>
            <Text className="font-sans self-stretch text-center text-xl font-semibold text-ink" numberOfLines={2}>
              {t.title}
            </Text>
            <Text className="font-sans self-stretch text-center text-sm text-ink-2" numberOfLines={1}>
              {t.artist} · {t.album}
            </Text>
            <Scrubber duration={t.duration} time={time} seek={music.seek} />
            <View className="flex-row items-center justify-between self-stretch" style={{ marginHorizontal: -9 }}>
              <IconButton label="Shuffle" onPress={() => music.shuffle()}>
                <Shuffle size={22} color={s.shuffled ? tokens.accent : tokens['ink-2']} />
              </IconButton>
              <IconButton label="Previous" onPress={music.previous}>
                <SkipBack size={28} color={tokens.ink} />
              </IconButton>
              <Press
                accessibilityLabel={s.playing ? 'Pause' : 'Play'}
                radius={32}
                tint="hover"
                contentStyle={{ width: 64, height: 64, alignItems: 'center', justifyContent: 'center', backgroundColor: tokens.ink }}
                onPress={() => void music.toggle()}
              >
                {s.playing ? (
                  <Pause size={28} color={tokens.canvas} fill={tokens.canvas} />
                ) : (
                  <View style={{ marginLeft: 3 }}>
                    <Play size={28} color={tokens.canvas} fill={tokens.canvas} />
                  </View>
                )}
              </Press>
              <IconButton label="Next" onPress={music.next}>
                <SkipForward size={28} color={tokens.ink} />
              </IconButton>
              <IconButton label={`Repeat ${s.repeat}`} onPress={() => music.repeat(s.repeat === 'OFF' ? 'ALL' : s.repeat === 'ALL' ? 'ONE' : 'OFF')}>
                <View>
                  <Repeat size={22} color={s.repeat === 'OFF' ? tokens['ink-2'] : tokens.accent} />
                  {s.repeat === 'ONE' && <Text className="font-sans absolute -right-1 -top-1 text-xs text-accent">1</Text>}
                </View>
              </IconButton>
            </View>
            {!!s.error && <ErrorText>{s.error}</ErrorText>}
            <Segmented
              value={tab}
              onChange={setTab}
              options={[
                { value: 'lyrics', label: 'Lyrics' },
                { value: 'queue', label: 'Queue' },
                { value: 'info', label: 'Info' },
              ]}
            />
          </View>
          <View className="flex-1 pt-3" style={{ paddingHorizontal: GUTTER }}>
            {tab === 'lyrics' ? (
              <Lyrics id={t.id} time={time} seek={music.seek} />
            ) : tab === 'queue' ? (
              <FlatList data={s.queue} keyExtractor={(e) => e.uid} renderItem={({ item, index }) => <QueueRow entry={item} index={index} count={s.queue.length} />} />
            ) : (
              <View className="gap-3">
                <Text className="font-sans text-sm text-ink">
                  {quality(t)} · {t.channels ?? 2} channels
                </Text>
                <Text className="font-sans text-sm text-ink-2">
                  Output: {player.outputRate()} Hz · ReplayGain: {s.settings.gain} ({(20 * Math.log10(gainOf(s.index, s.queue, s.settings, s.shuffled))).toFixed(1)} dB)
                </Text>
                <Text className="font-sans text-sm text-ink-2">
                  Source: {player.source()} · {t.bitrate ?? '—'} kbps
                </Text>
                <StarButton kind="TRACK" id={t.id} starred={t.starred} />
              </View>
            )}
          </View>
        </Animated.View>
      </View>
    </Animated.View>
  )
}
function Scrubber({ time, duration: total, seek }: { time: number; duration: number; seek: (t: number) => void }) {
  const { tokens } = useTheme(),
    [width, setWidth] = useState(1),
    [draft, setDraft] = useState<number | null>(null),
    step = useSharedValue(-1)
  const update = (x: number) => setDraft(Math.max(0, Math.min(total, (x / width) * total)))
  const gesture = Gesture.Pan()
    .minDistance(0)
    .onBegin((e) => {
      scheduleOnRN(update, e.x)
    })
    .onUpdate((e) => {
      const next = Math.floor(Math.max(0, Math.min(total, (e.x / width) * total)) / 10)
      if (next !== step.value) {
        step.value = next
        scheduleOnRN(haptic, 'tick')
      }
      scheduleOnRN(update, e.x)
    })
    .onEnd((e) => {
      scheduleOnRN(seek, Math.max(0, Math.min(total, (e.x / width) * total)))
      scheduleOnRN(setDraft, null)
    })
  const at = draft ?? time
  return (
    <View className="self-stretch">
      <GestureDetector gesture={gesture}>
        <View
          accessibilityRole="adjustable"
          accessibilityLabel="Playback position"
          accessibilityValue={{
            min: 0,
            max: total,
            now: at,
            text: duration(at),
          }}
          accessibilityActions={[{ name: 'increment' }, { name: 'decrement' }]}
          onAccessibilityAction={(e) => seek(at + (e.nativeEvent.actionName === 'increment' ? 10 : -10))}
          style={{ height: 32, justifyContent: 'center' }}
          onLayout={(e) => setWidth(e.nativeEvent.layout.width)}
        >
          <View style={{ height: 5, borderRadius: 3, backgroundColor: tokens.line }}>
            <View
              style={{
                height: 5,
                width: `${Math.max(0, Math.min(100, (at / Math.max(1, total)) * 100))}%`,
                borderRadius: 3,
                backgroundColor: tokens.ink,
              }}
            />
          </View>
        </View>
      </GestureDetector>
      <View className="flex-row justify-between">
        <Text className="font-sans text-xs text-ink-3">{duration(at)}</Text>
        <Text className="font-sans text-xs text-ink-3">{duration(total)}</Text>
      </View>
    </View>
  )
}
function Lyrics({ id, time, seek }: { id: number; time: number; seek: (time: number) => void }) {
  const api = useApi(),
    ref = useRef<FlatList>(null)
  const { data } = useQuery({
    queryKey: ['music', 'lyrics', id],
    queryFn: async () => (await api.request(LyricsQuery, { trackId: id })).lyrics,
  })
  const index = data?.synced ? data.lines.findLastIndex((l) => l.start != null && l.start <= time * 1000 + 150) : -1
  useEffect(() => {
    if (index != null && index >= 0) ref.current?.scrollToIndex({ index, viewPosition: 0.3, animated: true })
  }, [index])
  return (
    <FlatList
      ref={ref}
      data={data?.lines ?? []}
      keyExtractor={(_, i) => String(i)}
      getItemLayout={(_, i) => ({ index: i, length: 64, offset: 64 * i })}
      renderItem={({ item, index: i }) => (
        <Pressable
          style={{ height: 64, justifyContent: 'center' }}
          onPress={() => {
            if (data?.synced && item.start != null) {
              haptic('tick')
              seek(item.start / 1000)
            }
          }}
        >
          <Text className={`font-sans text-lg font-medium ${i === index ? 'text-ink' : 'text-ink-3'}`} numberOfLines={2}>
            {item.text}
          </Text>
        </Pressable>
      )}
      ListEmptyComponent={<Text className="font-sans text-sm text-ink-3">No lyrics available</Text>}
    />
  )
}
function QueueRow({ entry, index, count }: { entry: Entry<MusicTrack>; index: number; count: number }) {
  const { music } = useMusic(),
    { tokens } = useTheme(),
    drag = useSharedValue(0),
    slot = useSharedValue(index)
  const gesture = Gesture.Pan()
    .activateAfterLongPress(250)
    .onUpdate((e) => {
      drag.value = e.translationY
      const next = Math.max(0, Math.min(count - 1, index + Math.round(e.translationY / 64)))
      if (next !== slot.value) {
        slot.value = next
        scheduleOnRN(haptic, 'tick')
      }
    })
    .onEnd(() => {
      scheduleOnRN(music.move, index, slot.value)
      drag.value = withSpring(0)
    })
  const style = useAnimatedStyle(() => ({
    transform: [{ translateY: drag.value }],
    zIndex: drag.value ? 2 : 0,
  }))
  return (
    <SwipeRow
      right={{
        label: 'Remove',
        icon: <Trash2 size={20} color={tokens.canvas} />,
        color: tokens.danger,
        run: () => music.remove(entry.uid),
      }}
    >
      <Animated.View
        style={[
          {
            flexDirection: 'row',
            height: 64,
            alignItems: 'center',
            backgroundColor: tokens.canvas,
          },
          style,
        ]}
      >
        <GestureDetector gesture={gesture}>
          <View style={{ paddingRight: 12, height: 64, justifyContent: 'center' }} accessibilityLabel="Drag to reorder">
            <GripVertical size={20} color={tokens['ink-3']} />
          </View>
        </GestureDetector>
        <View className="flex-1">
          <TrackRow track={entry.track} onPress={() => music.jumpTo(index)} />
        </View>
      </Animated.View>
    </SwipeRow>
  )
}
