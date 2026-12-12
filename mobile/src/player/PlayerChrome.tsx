// SPDX-License-Identifier: AGPL-3.0-or-later

import { clock } from '@tinystream/shared/format'
import {
  ArrowLeft,
  Camera,
  Captions,
  Lock,
  Pause,
  PictureInPicture2,
  Play,
  RotateCw,
  Settings2,
  Smartphone,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from 'lucide-react-native'
import { StyleSheet, Text, View } from 'react-native'
import Animated, { useAnimatedStyle, withTiming } from 'react-native-reanimated'
import { Shade } from '../components/media'
import { Segmented } from '../components/ui'
import { useTheme } from '../theme/ThemeProvider'
import { ChromeButton, PlayerSheet, SheetHeading, SheetItem } from './Overlays'
import type { Quality } from './plan'
import { Timeline } from './Timeline'
import { trackName } from './tracks'
import type { PlaybackSession } from './usePlaybackSession'
import type { PlayerGestures } from './usePlayerGestures'

export type Rotation = 'auto' | 'locked' | 'portrait'

/** What the rotation button does: landscape following the sensor, then locked as it is, then portrait. */
export const ROTATIONS: { [r in Rotation]: { next: Rotation; label: string } } = {
  auto: { next: 'locked', label: 'Rotates with the phone' },
  locked: { next: 'portrait', label: 'Rotation locked' },
  portrait: { next: 'auto', label: 'Portrait' },
}

const QUALITIES: Quality[] = ['auto', 1080, 720, 480]
const RATES = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3]

type Sheet = 'tracks' | 'settings' | null

type SheetProps = {
  session: PlaybackSession
  gestures: PlayerGestures
  sheet: Sheet
  setSheet: (sheet: Sheet) => void
}

export function PlayerSheets({ session, gestures, sheet, setSheet }: SheetProps) {
  const { pb, streamPlan, subtitle, quality, rate, chooseAudio, chooseSubtitle, chooseQuality, changeRate } = session
  const { fill, toggleFill } = gestures
  return (
    <>
      <PlayerSheet open={sheet === 'tracks'} onClose={() => setSheet(null)}>
        {pb && (
          <>
            <SheetHeading>Audio</SheetHeading>
            {pb.media.audio.map((a) => (
              <SheetItem
                key={a.index}
                label={trackName(a, `Track ${a.index}`)}
                hint={a.channels > 2 ? `${a.channels} ch` : undefined}
                active={a.index === streamPlan?.audio}
                onPress={() => {
                  chooseAudio(a.index)
                  setSheet(null)
                }}
              />
            ))}
            <SheetHeading>Subtitles</SheetHeading>
            <SheetItem
              label="Off"
              active={subtitle === null}
              onPress={() => {
                chooseSubtitle(null)
                setSheet(null)
              }}
            />
            {pb.media.subtitles.map((s) => (
              <SheetItem
                key={s.id}
                label={trackName(s, s.id.startsWith('x') ? 'External' : `Track ${s.id.slice(1)}`)}
                hint={!s.supported ? 'image' : s.forced ? 'forced' : undefined}
                active={s.id === subtitle}
                disabled={!s.supported}
                onPress={() => {
                  chooseSubtitle(s.id)
                  setSheet(null)
                }}
              />
            ))}
          </>
        )}
      </PlayerSheet>

      <PlayerSheet open={sheet === 'settings'} onClose={() => setSheet(null)}>
        <SheetHeading>Speed</SheetHeading>
        <View className="px-1 pb-2">
          <Segmented
            size="sm"
            value={String(rate)}
            onChange={(v) => changeRate(Number(v))}
            options={RATES.map((r) => ({ value: String(r), label: `${r}×` }))}
          />
        </View>
        <SheetHeading>Picture</SheetHeading>
        <View className="px-1 pb-2">
          <Segmented
            size="sm"
            value={fill ? 'fill' : 'fit'}
            onChange={(v) => toggleFill(v === 'fill')}
            options={[
              { value: 'fit', label: 'Fit' },
              { value: 'fill', label: 'Fill' },
            ]}
          />
        </View>
        <SheetHeading>Quality</SheetHeading>
        {streamPlan && <Text className="font-sans px-2.5 pb-2 text-xs leading-5 text-ink-3">{streamPlan.describe}</Text>}
        {QUALITIES.map((q) => (
          <SheetItem
            key={q}
            label={q === 'auto' ? 'Automatic' : `${q}p`}
            hint={q === 'auto' ? 'best for this device' : undefined}
            active={quality === q}
            onPress={() => {
              chooseQuality(q)
              setSheet(null)
            }}
          />
        ))}
      </PlayerSheet>
    </>
  )
}

export function PlayerChrome({
  session, gestures, sheet, setSheet, chrome, pad, line, mediaBase, rotation, rotate, enterPip, back, goTo, canClip, takeScreenshot,
}: SheetProps & {
  chrome: boolean
  pad: { left: number; right: number; top: number; bottom: number }
  line: string | null
  mediaBase: string
  rotation: Rotation
  rotate: () => void
  enterPip: () => void
  back: () => void
  goTo: (id: number) => void
  canClip: boolean
  takeScreenshot: () => void
}) {
  const { pb, time, duration, buffered, streamPlan, status, waiting, failure, setPlayback, muted, setMuted, rate } = session
  const { scrub, onScrub, onBarSeek } = gestures
  const { tokens } = useTheme()
  const ink = tokens['media-ink']
  const chapters = pb?.media.chapters ?? []
  const chapter = chapters.find((c) => time >= c.start && time < c.end)
  const chromeStyle = useAnimatedStyle(() => ({ opacity: withTiming(chrome ? 1 : 0, { duration: 220 }) }), [chrome])
  const title = pb?.title.name ?? ''
  return (
    <Animated.View pointerEvents={chrome ? 'box-none' : 'none'} style={[StyleSheet.absoluteFill, chromeStyle]}>
      <View pointerEvents="none" style={{ position: 'absolute', left: 0, right: 0, top: 0, height: 140 }}>
        <Shade to="bottom" stops={[0.7, 0.3, 0]} media />
      </View>
      <View pointerEvents="none" style={{ position: 'absolute', left: 0, right: 0, bottom: 0, height: 180 }}>
        <Shade to="top" stops={[0.85, 0.4, 0]} media />
      </View>

      <View className="flex-row items-start gap-2" style={{ position: 'absolute', left: pad.left - 8, right: pad.right - 8, top: pad.top }}>
        <ChromeButton label="Back" onPress={back}>
          <ArrowLeft size={22} color={ink} />
        </ChromeButton>
        <View className="min-w-0 flex-1 pt-1.5">
          <Text className="font-sans text-[15px] font-medium text-media-ink" numberOfLines={1}>
            {title}
          </Text>
          {line ? (
            <Text className="font-sans text-[13px] text-media-ink/60" numberOfLines={1}>
              {line}
            </Text>
          ) : null}
        </View>
        <ChromeButton label={`Rotation: ${ROTATIONS[rotation].label}`} onPress={rotate} active={rotation !== 'auto'}>
          {rotation === 'auto' ? <RotateCw size={20} color={ink} /> : rotation === 'locked' ? <Lock size={20} color={ink} /> : <Smartphone size={20} color={ink} />}
        </ChromeButton>
        <ChromeButton label="Picture in picture" onPress={() => void enterPip()}>
          <PictureInPicture2 size={20} color={ink} />
        </ChromeButton>
      </View>

      {!failure && (
        <View pointerEvents="box-none" style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center', flexDirection: 'row', gap: 28 }]}>
          {pb?.previous ? (
            <ChromeButton label={`Previous: ${pb.previous.label ?? ''}`} onPress={() => goTo(pb.previous!.id)} size={52}>
              <SkipBack size={24} color={ink} fill={ink} />
            </ChromeButton>
          ) : (
            <View style={{ width: 52 }} />
          )}
          {!waiting ? (
            <ChromeButton label={status.paused ? 'Play' : 'Pause'} onPress={() => setPlayback()} size={72}>
              {status.paused ? <Play size={36} color={ink} fill={ink} /> : <Pause size={36} color={ink} fill={ink} />}
            </ChromeButton>
          ) : (
            <View style={{ width: 72 }} />
          )}
          {pb?.next ? (
            <ChromeButton label={`Next: ${pb.next.label ?? ''}`} onPress={() => goTo(pb.next!.id)} size={52}>
              <SkipForward size={24} color={ink} fill={ink} />
            </ChromeButton>
          ) : (
            <View style={{ width: 52 }} />
          )}
        </View>
      )}

      <View style={{ position: 'absolute', left: pad.left, right: pad.right, bottom: pad.bottom }}>
        <Timeline base={mediaBase} time={time} duration={duration} buffered={buffered} chapters={chapters} scrubbing={scrub} onScrub={onScrub} onSeek={onBarSeek} />
        <View className="mt-1 flex-row items-center" style={{ marginHorizontal: -8 }}>
          <ChromeButton label={muted ? 'Unmute' : 'Mute'} onPress={() => setMuted((m) => !m)}>
            {muted ? <VolumeX size={20} color={ink} /> : <Volume2 size={20} color={ink} />}
          </ChromeButton>
          <Text className="font-sans ml-1 text-[13px] text-media-ink/80" style={{ fontVariant: ['tabular-nums'] }}>
            {clock(time)} <Text className="text-media-ink/40">/ {clock(duration)}</Text>
          </Text>
          {chapter?.title ? (
            <Text className="font-sans ml-3 shrink text-[13px] text-media-ink/50" numberOfLines={1}>
              {chapter.title}
            </Text>
          ) : null}
          {rate !== 1 && (
            <Text className="font-sans ml-3 overflow-hidden rounded-md bg-media-ink/10 px-1.5 py-0.5 text-2xs text-media-ink/80" style={{ fontVariant: ['tabular-nums'] }}>
              {rate}×
            </Text>
          )}
          <View className="flex-1" />
          {pb && (
            <ChromeButton label="Audio & subtitles" onPress={() => setSheet('tracks')} active={sheet === 'tracks'}>
              <Captions size={20} color={ink} />
            </ChromeButton>
          )}
          {streamPlan && (
            <ChromeButton label="Quality & speed" onPress={() => setSheet('settings')} active={sheet === 'settings'}>
              <Settings2 size={20} color={ink} />
            </ChromeButton>
          )}
          {canClip && pb && (
            <ChromeButton label="Screenshot" onPress={() => void takeScreenshot()}>
              <Camera size={20} color={ink} />
            </ChromeButton>
          )}
        </View>
      </View>
    </Animated.View>
  )
}
