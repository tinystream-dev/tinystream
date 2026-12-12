// SPDX-License-Identifier: AGPL-3.0-or-later
// web's form pieces (web/src/components/ui.tsx): the same sizes, radii and
// colours, with web's hover states as pressed ones.

import { fonts } from '../theme/type'
import { Check, ChevronDown, ChevronRight, Minus, Plus } from 'lucide-react-native'
import {
  Children,
  Fragment,
  type ReactNode,
  forwardRef,
  isValidElement,
  startTransition,
  useEffect,
  useOptimistic,
  useRef,
  useState,
} from 'react'
import {
  Pressable,
  type PressableProps,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  type TextInputProps,
  View,
  type ViewStyle,
} from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import Animated, {
  Easing,
  clamp,
  useAnimatedStyle,
  useReducedMotion,
  useSharedValue,
  withRepeat,
  withSpring,
  withTiming,
} from 'react-native-reanimated'
import Svg, { Circle, Path } from 'react-native-svg'
import { scheduleOnRN } from 'react-native-worklets'
import { type HapticEvent, haptic } from '../../modules/haptics'
import { Glass } from '../effects/Glass'
import { Squircle } from '../effects/Squircle'
import { lead, trail, useMotion } from '../effects/motion'
import { chip as chipShadow, DISABLED_OPACITY } from '../theme/materials'
import { useTheme } from '../theme/ThemeProvider'
import { Sheet } from './Sheet'

export type PressProps = Omit<PressableProps, 'children' | 'style'> & {
  /** Squircle corners the pressed fill is clipped to, for something standing alone. Inside a clipped box (a Group), leave it off. */
  radius?: number
  /** A hairline edge, like a field's. */
  edge?: boolean
  /** The pressed fill: `press`, or the fainter `hover`. */
  tint?: 'press' | 'hover'
  /** What it feels like; none with `null`. */
  feel?: HapticEvent | null
  /** The pressable's own box, for where it sits (`flex-1`, margins). */
  style?: PressableProps['style']
  /** The surface the fill and the children are on: padding, rows, a background. */
  contentStyle?: ViewStyle
  children?: ReactNode
}

/**
 * Something to tap. The pressed fill lies under its children and covers all
 * of the surface, edge to edge, clipped to `radius` when it has one; so a row
 * in a card lights up across the card's width and follows its corners.
 */
export function Press({ radius, edge, tint = 'press', feel = 'press', style, contentStyle, onPress, onLongPress, onPressIn, onPressOut, children, ...rest }: PressProps) {
  const { tokens } = useTheme()
  const reduced = useReducedMotion()
  const down = useSharedValue(0)
  const fill = useAnimatedStyle(() => ({ opacity: down.value }))
  const body = (
    <>
      <Animated.View pointerEvents="none" style={[StyleSheet.absoluteFill, { backgroundColor: tokens[tint] }, fill]} />
      {children}
    </>
  )
  return (
    <Pressable
      accessibilityRole="button"
      style={style}
      onPress={
        onPress &&
        ((e) => {
          if (feel) haptic(feel)
          onPress(e)
        })
      }
      onLongPress={
        onLongPress &&
        ((e) => {
          haptic('longPressOpen')
          onLongPress(e)
        })
      }
      onPressIn={(e) => {
        down.value = reduced ? 1 : withTiming(1, { duration: 60 })
        onPressIn?.(e)
      }}
      onPressOut={(e) => {
        down.value = reduced ? 0 : withTiming(0, { duration: 160 })
        onPressOut?.(e)
      }}
      {...rest}
    >
      {radius ? (
        <Squircle radius={radius} edge={edge} style={contentStyle}>
          {body}
        </Squircle>
      ) : (
        <View style={contentStyle}>{body}</View>
      )}
    </Pressable>
  )
}

type Variant = 'primary' | 'quiet' | 'plain' | 'danger' | 'danger-solid'

const variants: Record<Variant, { idle: string; pressed: string; text: string; textPressed?: string }> = {
  primary: { idle: 'bg-accent', pressed: 'bg-accent/85', text: 'text-on-accent' },
  quiet: { idle: 'bg-panel', pressed: 'bg-float', text: 'text-ink' },
  plain: { idle: '', pressed: 'bg-press', text: 'text-ink-2', textPressed: 'text-ink' },
  danger: { idle: '', pressed: 'bg-danger/15', text: 'text-danger' },
  'danger-solid': { idle: 'bg-danger', pressed: 'bg-danger/85', text: 'text-canvas' },
}

const sizes = {
  sm: { box: 'h-7 px-2.5 gap-1.5', text: 'text-small', radius: 9 },
  md: { box: 'h-8 px-3 gap-2', text: 'text-sm', radius: 9 },
  lg: { box: 'h-11 px-5 gap-2.5', text: 'text-body font-medium', radius: 14 },
  square: { box: 'h-11 w-11', text: 'text-body font-medium', radius: 14 },
}

export function Button({
  variant = 'quiet',
  size = 'md',
  icon,
  children,
  disabled,
  onPress,
  fit = false,
  radius,
  className = '',
  ...rest
}: Omit<PressableProps, 'children'> & {
  variant?: Variant
  size?: keyof typeof sizes
  icon?: ReactNode
  children?: ReactNode
  className?: string
  /** Only as wide as what's in it, instead of the width it's given. */
  fit?: boolean
  radius?: number
}) {
  const v = variants[variant]
  const s = sizes[size]
  return (
    <Pressable
      accessibilityRole="button"
      disabled={disabled}
      hitSlop={size === 'sm' || size === 'md' ? 8 : undefined}
      onPress={(e) => {
        haptic('press')
        onPress?.(e)
      }}
      className={className}
      style={{ opacity: disabled ? DISABLED_OPACITY : 1, alignSelf: fit ? 'flex-start' : undefined }}
      {...rest}
    >
      {({ pressed }) => (
        <Squircle radius={radius ?? s.radius} edge={variant === 'quiet'} className={`flex-row items-center justify-center ${s.box} ${pressed ? v.pressed : v.idle}`}>
          {icon}
          {typeof children === 'string' ? <Text className={`font-sans ${s.text} ${pressed && v.textPressed ? v.textPressed : v.text}`}>{children}</Text> : children}
        </Squircle>
      )}
    </Pressable>
  )
}

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <View>
      <Text className="font-sans mb-1.5 text-small text-ink-2">{label}</Text>
      {children}
      {hint && <Text className="font-sans mt-1.5 text-xs leading-[19px] text-ink-3">{hint}</Text>}
    </View>
  )
}

export const Input = forwardRef<TextInput, TextInputProps>(function Input({ style, multiline, ...rest }, ref) {
  const { tokens } = useTheme()
  return (
    <Squircle radius={9} edge className="bg-raised" style={{ alignSelf: 'stretch' }}>
      <TextInput
        ref={ref}
        multiline={multiline}
        placeholderTextColor={tokens['ink-3']}
        selectionColor={tokens.accent}
        cursorColor={tokens.ink}
        style={[
          multiline
            ? { minHeight: 36, paddingVertical: 8, textAlignVertical: 'top' }
            : { height: 36, paddingVertical: 0 },
          { paddingHorizontal: 12, color: tokens.ink, fontFamily: fonts.sans, fontSize: 14 },
          style,
        ]}
        {...rest}
      />
    </Squircle>
  )
})

/** A floating layer: squircle panel, lit edge, deep shadow; see-through in the Glass style. */
export function Panel({ radius = 14, className = '', children }: { radius?: number; className?: string; children: ReactNode }) {
  return (
    <Glass radius={radius} className={className}>
      {children}
    </Glass>
  )
}

export function Spinner({ size = 'small' }: { size?: 'small' | 'large' }) {
  const { tokens } = useTheme()
  const reduced = useReducedMotion()
  const px = size === 'large' ? 36 : 20
  const turn = useSharedValue(0)
  useEffect(() => {
    if (reduced) return
    turn.value = withRepeat(withTiming(1, { duration: 1000, easing: Easing.linear }), -1)
  }, [reduced, turn])
  const spin = useAnimatedStyle(() => ({ transform: [{ rotate: `${turn.value * 360}deg` }] }))
  return (
    <Animated.View accessibilityLabel="Loading" style={[{ width: px, height: px }, spin]}>
      <Svg width={px} height={px} viewBox="0 0 24 24">
        <Circle cx="12" cy="12" r="9.5" fill="none" stroke={tokens['ink-2']} strokeOpacity={0.15} strokeWidth={2.5} />
        <Path d="M21.5 12A9.5 9.5 0 0 0 12 2.5" fill="none" stroke={tokens['ink-2']} strokeWidth={2.5} strokeLinecap="round" />
      </Svg>
    </Animated.View>
  )
}

export function ErrorText({ children }: { children: ReactNode }) {
  return <Text className="font-sans text-sm text-danger">{children}</Text>
}

/** A button holding just an icon (web's IconButton). */
export function IconButton({
  label,
  onPress,
  disabled,
  children,
  size = 32,
  tone = 'plain',
}: {
  label: string
  onPress: () => void
  disabled?: boolean
  children: ReactNode
  size?: number
  tone?: 'plain' | 'raised'
}) {
  const { tokens } = useTheme()
  return (
    <Press
      accessibilityLabel={label}
      hitSlop={8}
      disabled={disabled}
      onPress={onPress}
      radius={8}
      style={{ opacity: disabled ? DISABLED_OPACITY : 1 }}
      contentStyle={{ width: size, height: size, alignItems: 'center', justifyContent: 'center', backgroundColor: tone === 'raised' ? tokens.raised : undefined }}
    >
      {children}
    </Press>
  )
}

export type Option<T> = { value: T; label: string }

/**
 * A choice that shows the moment it's made, while what it changes renders
 * after (a transition): until `value` catches up, or back to it if `onChange`
 * (which can be async) doesn't change it.
 */
export function usePick<T>(value: T, onChange: (v: T) => unknown) {
  const [shown, show] = useOptimistic(value)
  const pick = (v: T) =>
    startTransition(async () => {
      show(v)
      await onChange(v)
    })
  return [shown, pick] as const
}

const SNAP = { stiffness: 360, damping: 32, mass: 1 }

/**
 * web's Segmented: a row of choices with the picked one raised, on a thumb
 * that slides over as soon as one is pressed (its leading edge springs
 * ahead, the trailing one catches up) and can be held and dragged straight to
 * another choice. It's as wide as the space it's in, and scrolls only when its
 * choices don't fit there. What the choice changes renders after, unless
 * `optimistic` is off: then `value` is what's shown, and the parent changes it
 * along with everything else it renders from it.
 */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  size = 'md',
  optimistic = true,
}: {
  value: T
  options: { value: T; label: ReactNode }[]
  onChange: (v: T) => void
  size?: 'sm' | 'md'
  /** Show a pick before `value` follows it. Off, for a parent that changes `value` together with what's shown beside it. */
  optimistic?: boolean
}) {
  const reduced = useReducedMotion()
  const { tokens, style: look, material } = useTheme()
  const [shown, show] = usePick(value, onChange)
  const picked = optimistic ? shown : value
  const pick = optimistic ? show : onChange
  const index = options.findIndex((o) => o.value === picked)

  // The thumb's edges, in dp from the row's left and right.
  const [boxes, setBoxes] = useState<{ x: number; width: number }[]>([])
  const [row, setRow] = useState(0)
  const [room, setRoom] = useState(0)
  const [width, setWidth] = useState(0)
  const scroller = useRef<ScrollView>(null)
  const left = useSharedValue(0)
  const right = useSharedValue(0)
  const lift = useSharedValue(0)
  const at = useRef(-1)
  const placed = boxes.length === options.length && boxes.every(Boolean) && row > 0
  const scrolls = width > room + 0.5

  const reveal = (box: { x: number }, animated: boolean) => {
    if (scrolls) scroller.current?.scrollTo({ x: Math.max(0, box.x - 40), animated })
  }
  const move = (i: number, glide = true) => {
    const box = boxes[i]
    if (!placed || !box) return
    const [l, r] = [box.x, row - box.x - box.width]
    const dir = Math.sign(i - at.current)
    at.current = i
    if (reduced || !glide || !dir) {
      left.value = l
      right.value = r
    } else {
      left.value = dir > 0 ? trail(l) : lead(l)
      right.value = dir > 0 ? lead(r) : trail(r)
    }
    reveal(box, !reduced && glide)
  }
  // Put in place when (re)measured; moved over when the value changes from outside, not by a press.
  const laid = useRef<unknown[]>([])
  useEffect(() => {
    const remeasured = laid.current[0] !== boxes || laid.current[1] !== row
    laid.current = [boxes, row]
    if (remeasured) move(index, false)
    else if (at.current !== index) move(index)
  })

  // What the drag reads on the UI thread.
  const shared = useSharedValue({ boxes, row, index, values: options.map((o) => o.value as string), placed })
  useEffect(() => {
    shared.value = { boxes, row, index, values: options.map((o) => o.value), placed }
  }, [boxes, row, index, options, placed, shared])

  // Where a drag lets go: the choice it was over, found by value, since the choices can change during it.
  const latest = useRef({ boxes, row, index, options, pick, scrolls })
  latest.current = { boxes, row, index, options, pick, scrolls }
  const land = (target: string | null) => {
    const { boxes: b, row: w, index: current, options: choices, pick: choose } = latest.current
    const found = choices.findIndex((o) => o.value === target)
    const i = found >= 0 ? found : current
    const box = b[i]
    if (box && w > 0) {
      at.current = i
      left.value = reduced ? box.x : withSpring(box.x, SNAP)
      right.value = reduced ? w - box.x - box.width : withSpring(w - box.x - box.width, SNAP)
      reveal(box, !reduced)
    }
    if (i !== current && choices[i]) choose(choices[i].value)
  }

  const armed = useSharedValue(false)
  const dragging = useSharedValue(false)
  const start = useSharedValue({ x: 0, y: 0, grab: 0, width: 0 })
  const over = useSharedValue('')
  const bumped = useSharedValue(false)
  const drag = Gesture.Pan()
    .manualActivation(true)
    .onTouchesDown((e, manager) => {
      const { boxes: b, index: i, values, placed: ready } = shared.value
      const held = b[i]
      const t = e.allTouches[0]
      if (e.allTouches.length !== 1 || !ready || !held || t.x < held.x || t.x > held.x + held.width) {
        manager.fail()
        return
      }
      start.value = { x: t.x, y: t.y, grab: t.x - (held.x + held.width / 2), width: held.width }
      over.value = values[i]
      bumped.value = false
      armed.value = true
    })
    .onTouchesMove((e, manager) => {
      if (!armed.value) return
      const t = e.allTouches[0]
      const dx = Math.abs(t.x - start.value.x)
      const dy = Math.abs(t.y - start.value.y)
      if (dy > 10 && dy > dx) {
        armed.value = false
        manager.fail()
      } else if (dx > 6 && dx >= dy) {
        armed.value = false
        manager.activate()
      }
    })
    .onTouchesUp((_, manager) => {
      if (armed.value) {
        armed.value = false
        manager.fail()
      }
    })
    .onTouchesCancelled((_, manager) => {
      if (armed.value) {
        armed.value = false
        manager.fail()
      }
    })
    .onStart(() => {
      dragging.value = true
      if (!reduced) lift.value = withSpring(1, { stiffness: 420, damping: 30, mass: 1 })
      scheduleOnRN(haptic, 'press')
    })
    .onUpdate((e) => {
      const { boxes: b, row: w, values } = shared.value
      const half = start.value.width / 2
      const centre = e.x - start.value.grab
      // The thumb stays in the row, squeezing against its ends; the choice follows the pointer.
      const kept = clamp(centre, half, Math.max(half, w - half))
      const past = centre - kept
      const thumb = start.value.width * (1 - 0.25 * (1 - Math.exp(-Math.abs(past) / 90)))
      const l = past > 0 ? w - thumb : past < 0 ? 0 : kept - half
      left.value = l
      right.value = w - l - thumb
      if (Math.abs(past) > 8) {
        if (!bumped.value) {
          bumped.value = true
          scheduleOnRN(haptic, 'edge')
        }
      } else bumped.value = false
      const probe = clamp(centre, 0, w)
      let target = b.length - 1
      for (let i = 0; i < b.length; i++) {
        if (probe < b[i].x + b[i].width) {
          target = i
          break
        }
      }
      if (target >= 0 && values[target] !== over.value) {
        over.value = values[target]
        scheduleOnRN(haptic, 'tick')
      }
    })
    .onFinalize((_, success) => {
      if (!dragging.value) return
      dragging.value = false
      lift.value = reduced ? 0 : withSpring(0, { stiffness: 380, damping: 30, mass: 1 })
      // Cancelled, it goes back to what's chosen.
      scheduleOnRN(land, success ? over.value : null)
    })

  const thumb = useAnimatedStyle(() => ({
    left: Math.max(0, left.value),
    right: Math.max(0, right.value),
    transform: [{ scale: 1 + 0.03 * lift.value }],
  }))

  return (
    <View style={{ alignSelf: 'stretch', flexGrow: 1, opacity: room > 0 ? 1 : 0 }} onLayout={(e) => setRoom(e.nativeEvent.layout.width)}>
      <ScrollView ref={scroller} horizontal scrollEnabled={scrolls} bounces={false} overScrollMode="never" showsHorizontalScrollIndicator={false} style={{ flexGrow: 0 }}>
        <Squircle radius={11} edge className="bg-raised p-0.5" style={{ minWidth: room }} onLayout={(e) => setWidth(e.nativeEvent.layout.width)}>
          <GestureDetector gesture={drag}>
            <View className="flex-row" onLayout={(e) => setRow(e.nativeEvent.layout.width)}>
              {placed && index >= 0 && (
                <Animated.View
                  pointerEvents="none"
                  style={[{ position: 'absolute', top: 0, bottom: 0, borderRadius: Math.round(9 * material.corners.scale), boxShadow: chipShadow(look, tokens) }, thumb]}
                >
                  <Squircle radius={9} className="flex-1 bg-float" />
                </Animated.View>
              )}
              {options.map((o, i) => {
                const on = o.value === picked
                return (
                  <SegmentedOption
                    key={o.value}
                    on={on}
                    raised={on && !placed}
                    size={size}
                    onLayout={(box) => setBoxes((b) => (b[i]?.x === box.x && b[i]?.width === box.width ? b : Object.assign([...b], { [i]: box })))}
                    onPress={() => {
                      if (on) return
                      haptic('tick')
                      move(i)
                      pick(o.value)
                    }}
                  >
                    {o.label}
                  </SegmentedOption>
                )
              })}
            </View>
          </GestureDetector>
        </Squircle>
      </ScrollView>
    </View>
  )
}

function SegmentedOption({
  on,
  raised,
  size,
  onLayout,
  onPress,
  children,
}: {
  on: boolean
  raised: boolean
  size: 'sm' | 'md'
  onLayout: (box: { x: number; width: number }) => void
  onPress: () => void
  children: ReactNode
}) {
  const scale = useSharedValue(1)
  const pressed = useAnimatedStyle(() => ({ transform: [{ scale: scale.value }] }))
  const small = size === 'sm'
  return (
    <Pressable
      style={{ flexGrow: 1 }}
      onLayout={(e) => onLayout({ x: e.nativeEvent.layout.x, width: e.nativeEvent.layout.width })}
      onPress={onPress}
      onPressIn={() => (scale.value = withTiming(0.96, { duration: 200 }))}
      onPressOut={() => (scale.value = withTiming(1, { duration: 200 }))}
      accessibilityRole="button"
      accessibilityState={{ selected: on }}
    >
      <Animated.View style={pressed}>
        <Squircle
          radius={9}
          className={raised ? 'bg-float' : ''}
          style={{ height: small ? 28 : 32, paddingHorizontal: small ? 10 : 12, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 6 }}
        >
          {typeof children === 'string' ? (
            <Text className={`font-sans ${small ? 'text-xs' : 'text-small'} ${on ? 'text-ink' : 'text-ink-2'}`} numberOfLines={1}>
              {children}
            </Text>
          ) : (
            children
          )}
        </Squircle>
      </Animated.View>
    </Pressable>
  )
}

/** What a `Segmented` switches between: a new choice slides in from the side it was picked toward. */
export function Swap<T extends string>({ value, order, style, children }: { value: T; order: readonly T[]; style?: ViewStyle; children: ReactNode }) {
  const motion = useMotion()
  const [seen, setSeen] = useState({ value, dir: 0 })
  if (value !== seen.value) setSeen({ value, dir: Math.sign(order.indexOf(value) - order.indexOf(seen.value)) })
  return (
    <Animated.View key={value} style={[style, seen.dir ? motion.swapIn(seen.dir * 32) : undefined]}>
      {children}
    </Animated.View>
  )
}

/** web's Toggle: a 34 by 20 track, its knob sliding over, with the toggle haptics. */
export function Toggle({ value, onChange, label, disabled }: { value: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  const { tokens } = useTheme()
  const reduced = useReducedMotion()
  const on = useSharedValue(value ? 1 : 0)
  useEffect(() => {
    on.value = reduced ? (value ? 1 : 0) : withTiming(value ? 1 : 0, { duration: 150 })
  }, [value, reduced, on])
  const lit = useAnimatedStyle(() => ({ opacity: on.value }))
  const knob = useAnimatedStyle(() => ({ transform: [{ translateX: on.value * 14 }] }))
  return (
    <Pressable
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityState={{ checked: value, disabled }}
      hitSlop={{ top: 12, bottom: 12, left: 8, right: 8 }}
      disabled={disabled}
      onPress={() => {
        haptic(value ? 'toggleOff' : 'toggleOn')
        onChange(!value)
      }}
      style={{ opacity: disabled ? DISABLED_OPACITY : 1 }}
    >
      <View style={{ width: 34, height: 20, borderRadius: 10, overflow: 'hidden', backgroundColor: tokens.press }}>
        <Animated.View style={[StyleSheet.absoluteFill, { backgroundColor: tokens.accent }, lit]} />
        <Animated.View style={[{ position: 'absolute', top: 2, left: 2, width: 16, height: 16 }, knob]}>
          <View style={{ flex: 1, borderRadius: 8, backgroundColor: tokens['ink-2'] }} />
          <Animated.View style={[StyleSheet.absoluteFill, { borderRadius: 8, backgroundColor: tokens['on-accent'] }, lit]} />
        </Animated.View>
      </View>
    </Pressable>
  )
}

/** A choice that opens a sheet of its options (web's Select). */
export function Select<T extends string>({
  value,
  options,
  onChange,
  title,
  placeholder = 'Choose…',
}: {
  value: T
  options: Option<T>[]
  onChange: (v: T) => void
  title?: string
  placeholder?: string
}) {
  const [open, setOpen] = useState(false)
  const { tokens } = useTheme()
  const current = options.find((o) => o.value === value)
  return (
    <>
      <Press
        radius={9}
        edge
        onPress={() => setOpen(true)}
        accessibilityLabel={title}
        style={{ alignSelf: 'stretch' }}
        contentStyle={{ height: 36, paddingLeft: 12, paddingRight: 10, flexDirection: 'row', alignItems: 'center', gap: 8, backgroundColor: tokens.raised }}
      >
        <Text className={`font-sans flex-1 text-sm ${current ? 'text-ink' : 'text-ink-3'}`} numberOfLines={1}>
          {current?.label ?? placeholder}
        </Text>
        <ChevronDown size={16} color={tokens['ink-3']} />
      </Press>
      <Sheet open={open} onClose={() => setOpen(false)} inset={8}>
        {title && <Text className="font-sans px-3 pb-2 pt-2 text-body font-medium text-ink">{title}</Text>}
        <ScrollView style={{ maxHeight: 420 }}>
          {options.map((o) => (
            <Press
              key={o.value}
              radius={8}
              feel="tick"
              onPress={() => {
                setOpen(false)
                if (o.value !== value) onChange(o.value)
              }}
              contentStyle={menuRowStyle}
            >
              <View style={{ width: 16, opacity: o.value === value ? 1 : 0 }}>
                <Check size={16} color={tokens.ink} />
              </View>
              <Text className={`font-sans flex-1 text-body ${o.value === value ? 'text-ink' : 'text-ink-2'}`} numberOfLines={1}>
                {o.label}
              </Text>
            </Press>
          ))}
        </ScrollView>
      </Sheet>
    </>
  )
}

export type Tone = 'quiet' | 'ok' | 'live' | 'warn' | 'danger' | 'strong'

const badgeTones: Record<Tone, { box: string; text: string }> = {
  quiet: { box: 'bg-panel', text: 'text-ink-2' },
  ok: { box: 'bg-ok/[0.12]', text: 'text-ok' },
  live: { box: 'bg-info-deep/[0.12]', text: 'text-info' },
  warn: { box: 'bg-warn-deep/[0.12]', text: 'text-warn' },
  danger: { box: 'bg-danger/[0.12]', text: 'text-danger' },
  strong: { box: 'bg-ink', text: 'text-canvas' },
}

export function Badge({ tone = 'quiet', icon, children }: { tone?: Tone; icon?: ReactNode; children: ReactNode }) {
  const t = badgeTones[tone]
  return (
    <View className={`h-5 flex-row items-center gap-1 rounded-md px-1.5 ${t.box}`}>
      {icon}
      <Text className={`font-sans text-2xs font-medium ${t.text}`} style={{ fontVariant: ['tabular-nums'] }} numberOfLines={1}>
        {children}
      </Text>
    </View>
  )
}

const fills = { live: 'bg-info', ok: 'bg-ok', quiet: 'bg-ink-3', ink: 'bg-ink' }

/** A thin bar, filled `value` (0–1) of the way, gliding as it changes; `null` for when there's no number yet. */
export function Progress({ value, tone = 'live', duration = 700 }: { value: number | null; tone?: keyof typeof fills; duration?: number }) {
  return value === null ? <Indeterminate fill={fills[tone]} /> : <Filled value={value} fill={fills[tone]} duration={duration} />
}

function Filled({ value, fill, duration }: { value: number; fill: string; duration: number }) {
  const style = useAnimatedStyle(() => ({ width: withTiming(`${Math.max(0, Math.min(1, value)) * 100}%`, { duration, easing: Easing.out(Easing.ease) }) }), [value, duration])
  return (
    <View className="h-1 overflow-hidden rounded-full bg-press">
      <Animated.View className={`h-full rounded-full ${fill}`} style={style} />
    </View>
  )
}

function Indeterminate({ fill }: { fill: string }) {
  const reduced = useReducedMotion()
  const [width, setWidth] = useState(0)
  const t = useSharedValue(0)
  useEffect(() => {
    if (reduced) return
    t.value = withRepeat(withTiming(1, { duration: 1200, easing: Easing.inOut(Easing.ease) }), -1)
  }, [reduced, t])
  const slide = useAnimatedStyle(() => ({ transform: [{ translateX: (-0.33 + 1.33 * t.value) * width }] }))
  return (
    <View className="h-1 overflow-hidden rounded-full bg-press" onLayout={(e) => setWidth(e.nativeEvent.layout.width)}>
      <Animated.View className={`absolute inset-y-0 rounded-full ${fill}`} style={[{ width: width / 3 }, slide]} />
    </View>
  )
}

/** One of several filters that can be on at once (web's ToggleChip). */
export function ToggleChip({ on, onPress, children }: { on: boolean; onPress: () => void; children: ReactNode; soft?: boolean }) {
  const { tokens } = useTheme()
  return (
    <Press
      radius={9}
      feel="tick"
      tint="hover"
      onPress={onPress}
      accessibilityState={{ selected: on }}
      contentStyle={{ height: 30, paddingHorizontal: 12, flexDirection: 'row', alignItems: 'center', gap: 6, backgroundColor: on ? tokens.press : undefined }}
    >
      {typeof children === 'string' ? <Text className={`font-sans text-small ${on ? 'text-ink' : 'text-ink-2'}`}>{children}</Text> : children}
    </Press>
  )
}

/** A number, where 0 (shown as ∞) is no limit. */
export function Stepper({ value, onChange, step = 1, max = 999, label }: { value: number; onChange: (n: number) => void; step?: number; max?: number; label: string }) {
  const { tokens } = useTheme()
  const [text, setText] = useState(String(value || ''))
  useEffect(() => setText(String(value || '')), [value])
  const set = (n: number) => {
    const next = Math.max(0, Math.min(max, n))
    if (next === value) return
    haptic(next === 0 || next === max ? 'edge' : 'tick')
    onChange(next)
  }
  const commit = () => {
    const n = Math.max(0, Math.min(max, Number.parseInt(text, 10) || 0))
    if (n !== value) onChange(n)
    else setText(String(value || ''))
  }
  return (
    <Squircle radius={9} edge className="bg-raised" style={{ height: 36, flexDirection: 'row', alignItems: 'center' }}>
      <Pressable accessibilityLabel="Fewer" hitSlop={6} onPress={() => set(value - step)} disabled={value === 0} style={{ width: 36, height: 36, alignItems: 'center', justifyContent: 'center', opacity: value === 0 ? DISABLED_OPACITY : 1 }}>
        <Minus size={16} color={tokens['ink-2']} />
      </Pressable>
      <TextInput
        accessibilityLabel={label}
        value={text}
        placeholder="∞"
        keyboardType="number-pad"
        placeholderTextColor={tokens['ink-3']}
        onChangeText={(t) => setText(t.replace(/\D/g, ''))}
        onBlur={commit}
        onSubmitEditing={commit}
        style={{ width: 48, textAlign: 'center', color: tokens.ink, fontFamily: fonts.sans, fontSize: 14, padding: 0 }}
      />
      <Pressable accessibilityLabel="More" hitSlop={6} onPress={() => set(value + step)} style={{ width: 36, height: 36, alignItems: 'center', justifyContent: 'center' }}>
        <Plus size={16} color={tokens['ink-2']} />
      </Pressable>
    </Squircle>
  )
}

export function Checkbox({ checked }: { checked: boolean }) {
  const { tokens } = useTheme()
  return (
    <Squircle radius={5} className={checked ? 'bg-accent' : 'bg-press'} edge style={{ width: 16, height: 16, alignItems: 'center', justifyContent: 'center' }}>
      {checked && <Check size={12} color={tokens['on-accent']} strokeWidth={3} />}
    </Squircle>
  )
}

/** Nothing to show, said plainly (web's Empty). */
export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  const motion = useMotion()
  return (
    <Animated.View style={motion.fade} className="items-center px-6 py-24">
      <Text className="font-sans text-center text-body font-medium text-ink">{title}</Text>
      {typeof children === 'string' ? <Text className="font-sans mt-2 text-center text-sm leading-[23px] text-ink-2">{children}</Text> : children}
    </Animated.View>
  )
}

/** A group's rows: fragments opened up, and anything that isn't there dropped. */
function rowsOf(children: ReactNode): ReactNode[] {
  return Children.toArray(children).flatMap((c) => (isValidElement<{ children?: ReactNode }>(c) && c.type === Fragment ? rowsOf(c.props.children) : [c]))
}

/**
 * A titled card of rows (settings, lists). The rows run edge to edge, so
 * a pressed one fills the card's width and follows its corners; `divided`
 * puts a hairline between them, starting `dividerInset` in.
 */
export function Group({
  title,
  description,
  aside,
  children,
  className = '',
  divided = false,
  dividerInset = 16,
}: {
  title?: string
  description?: ReactNode
  aside?: ReactNode
  children: ReactNode
  className?: string
  divided?: boolean
  dividerInset?: number
}) {
  return (
    <View className={className}>
      {(title || aside) && (
        <View className="mb-3 flex-row items-end gap-3">
          <View className="flex-1">{title && <Text className="font-sans text-body font-semibold tracking-tight text-ink">{title}</Text>}</View>
          {aside}
        </View>
      )}
      <Squircle radius={16} edge className="bg-raised">
        {divided
          ? rowsOf(children).map((row, i) => (
              <Fragment key={i}>
                {i > 0 && <Divider inset={dividerInset} />}
                {row}
              </Fragment>
            ))
          : children}
      </Squircle>
      {description ? (
        typeof description === 'string' ? (
          <Text className="font-sans mt-2 text-xs leading-4 text-ink-3">{description}</Text>
        ) : (
          <View className="mt-2">{description}</View>
        )
      ) : null}
    </View>
  )
}

/** One line in a Group: an icon, a label and its hint, and something at the end (a switch, a value, a chevron). */
export function ListRow({
  icon,
  label,
  hint,
  value,
  right,
  onPress,
  onLongPress,
  danger,
  chevron = !!onPress && !right,
  children,
}: {
  icon?: ReactNode
  label: ReactNode
  hint?: ReactNode
  value?: string
  right?: ReactNode
  onPress?: () => void
  onLongPress?: () => void
  danger?: boolean
  chevron?: boolean
  children?: ReactNode
}) {
  const { tokens } = useTheme()
  const body = (
    <>
      {icon && <View style={{ width: 22, alignItems: 'center' }}>{icon}</View>}
      <View className="min-w-0 flex-1">
        {typeof label === 'string' ? (
          <Text className={`font-sans text-body ${danger ? 'text-danger' : 'text-ink'}`} numberOfLines={1}>
            {label}
          </Text>
        ) : (
          label
        )}
        {hint ? (
          typeof hint === 'string' ? (
            <Text className="font-sans mt-0.5 text-xs leading-4 text-ink-3" numberOfLines={3}>
              {hint}
            </Text>
          ) : (
            hint
          )
        ) : null}
        {children}
      </View>
      {value ? (
        <Text className="font-sans max-w-[45%] text-sm text-ink-3" numberOfLines={1}>
          {value}
        </Text>
      ) : null}
      {right}
      {chevron && <ChevronRight size={18} color={tokens['ink-3']} />}
    </>
  )
  if (!onPress && !onLongPress) return <View style={rowStyle}>{body}</View>
  return (
    <Press onPress={onPress} onLongPress={onLongPress} feel={onPress ? 'press' : null} contentStyle={rowStyle}>
      {body}
    </Press>
  )
}

const row: ViewStyle = { flexDirection: 'row', alignItems: 'center', gap: 12 }
export const compactRowStyle: ViewStyle = { ...row, paddingHorizontal: 12, paddingVertical: 10 }
export const rowStyle: ViewStyle = { ...compactRowStyle, paddingHorizontal: 16, minHeight: 48 }
export const menuRowStyle: ViewStyle = { ...row, paddingHorizontal: 12, height: 44 }
export const checkRowStyle: ViewStyle = { ...row, paddingVertical: 8 }

/**
 * A hairline between rows in a Group. It takes no room of its own, lying under
 * the top pixel of the row below, so the fill of a pressed row meets its
 * neighbours with nothing in between.
 */
export function Divider({ inset = 16 }: { inset?: number }) {
  return <View pointerEvents="none" className="h-px bg-line" style={{ marginLeft: inset, marginBottom: -1 }} />
}

/** A hairline across a sheet or menu (web's `my-2 h-px bg-line`). */
export function Rule() {
  return <View className="my-2 h-px bg-line" />
}
