// SPDX-License-Identifier: AGPL-3.0-or-later
// The shared player's AudioEngine (packages/shared/src/music.ts) over the
// native one in modules/audio, with requests kept to the connected server.

import type { AudioEngine, EngineEvents, Item } from '@tinystream/shared/music'
import { Audio, type Metadata } from '../../modules/audio'
import { resolve } from '../lib/address'
import type { Connection } from '../session'
import { authHeaders } from '../lib/graphql'

export class Engine implements AudioEngine {
  private listeners: { remove(): void }[] = []
  private here: { key: string; time: number } | null = null
  constructor(private connection: Connection) {
    this.listeners.push(
      Audio.addListener('position', (p) => {
        this.here = p.key ? { key: p.key, time: p.time } : null
      }),
    )
  }
  get rate() {
    return Audio.rate()
  }
  on<K extends keyof EngineEvents>(event: K, fn: EngineEvents[K]): () => void {
    const sub =
      event === 'track'
        ? Audio.addListener('track', (e) => (fn as EngineEvents['track'])(e.key))
        : event === 'ended'
          ? Audio.addListener('ended', () => (fn as EngineEvents['ended'])())
          : event === 'error'
            ? Audio.addListener('error', (e) => (fn as EngineEvents['error'])(e.key, e.message))
            : Audio.addListener('starved', (e) => (fn as EngineEvents['starved'])(e.waiting))
    this.listeners.push(sub)
    return () => sub.remove()
  }
  private items(items: Item[]) {
    return items.map((i) => {
      const url = new URL(resolve(this.connection.origin, i.url))
      if (url.origin !== new URL(this.connection.origin).origin || url.username || url.password) throw new Error('Audio must come from the connected server')
      return {
        ...i,
        url: url.toString(),
        headers: authHeaders(this.connection.token),
      }
    })
  }
  async load(items: Item[], start = 0) {
    this.here = items[0] ? { key: items[0].key, time: start } : null
    await Audio.load(this.items(items), start)
  }
  play() {
    return Audio.play()
  }
  pause() {
    Audio.pause()
  }
  stop() {
    Audio.stop()
    this.here = null
  }
  upcoming(after: string, items: Item[]) {
    Audio.upcoming(after, this.items(items))
  }
  gain(key: string, gain: number) {
    Audio.gain(key, gain)
  }
  volume(gain: number) {
    Audio.volume(Math.max(0, Math.min(1, gain)) ** 2)
  }
  position() {
    return this.here
  }
  metadata(data: Omit<Metadata, 'headers' | 'artwork'> & { artwork: string | null }) {
    Audio.metadata({
      ...data,
      artwork: data.artwork ? resolve(this.connection.origin, data.artwork) : null,
      headers: authHeaders(this.connection.token),
    })
  }
  dispose() {
    this.stop()
    this.listeners.forEach((s) => s.remove())
  }
}
