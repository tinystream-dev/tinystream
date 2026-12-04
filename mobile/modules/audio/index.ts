// SPDX-License-Identifier: AGPL-3.0-or-later
// The music player's native side: ExoPlayer in a media service, so music keeps playing in the
// background and the system's media controls drive it.

import { requireNativeModule } from 'expo'
import type { Item } from '@tinystream/shared/music'

export type NativeItem = Item & { headers: Record<string, string> }

/** What the media session shows: the queue, what's playing, and the state of its buttons. */
export type Metadata = {
  queue: {
    key: string
    title: string
    artist: string
    album: string
    duration: number
  }[]
  index: number
  key: string
  title: string
  artist: string
  album: string
  artwork: string | null
  headers: Record<string, string>
  duration: number
  starred: boolean
  shuffled: boolean
  repeat: number
}

/** A press on the system's media controls, a headset button, or losing audio focus. */
export type Command =
  | { action: 'play' | 'pause' | 'next' | 'previous' | 'stop' | 'star' | 'shuffle'; time: null }
  | { action: 'jump' | 'seek' | 'repeat'; time: number }

type Events = {
  track: { key: string }
  ended: Record<string, never>
  error: { key: string; message: string }
  starved: { waiting: boolean }
  position: { key: string; time: number }
  command: Command
}

export const Audio = requireNativeModule<{
  load(items: NativeItem[], start: number): Promise<void>
  play(): Promise<void>
  pause(): void
  stop(): void
  upcoming(after: string, items: NativeItem[]): void
  gain(key: string, gain: number): void
  volume(value: number): void
  metadata(value: Metadata): void
  playTheme(url: string, headers: Record<string, string>): void
  stopTheme(): void
  rate(): number
  addListener<E extends keyof Events>(event: E, listener: (event: Events[E]) => void): { remove(): void }
}>('TinystreamAudio')
