// SPDX-License-Identifier: AGPL-3.0-or-later

import { createPlayer, type AudioEngine, type Item, type MusicTrack, type Player } from '@cobia/shared/music'
import { expect, test } from 'bun:test'
import type { Engine } from './engine'
import { observeMediaSession, repeatFromCommand } from './media-session'

const track = (id: number): MusicTrack => ({
  id,
  title: `Track ${id}`,
  artist: 'Artist',
  album: 'Album',
  albumId: 1,
  number: id,
  duration: 200,
  codec: 'flac',
  suffix: 'flac',
  size: 1000,
  file: `/file/${id}`,
  flac: `/flac/${id}`,
  sampleRate: 44100,
  cover: null,
  starred: false,
  gains: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null, pending: false },
})

test('publishes in-place music changes to Android media controls', async () => {
  const first = track(1)
  const second = track(2)
  let loaded: Item | undefined
  const updates: Parameters<Engine['metadata']>[0][] = []
  const engine: AudioEngine & Pick<Engine, 'metadata'> = {
    rate: 48000,
    on: () => () => {},
    position: () => (loaded ? { key: loaded.key, time: 0 } : null),
    load: async (items) => {
      loaded = items[0]
    },
    play: async () => {},
    pause: () => {},
    stop: () => {
      loaded = undefined
    },
    upcoming: () => {},
    gain: () => {},
    volume: () => {},
    metadata: (data) => updates.push(data),
  }
  const player: Player = createPlayer<MusicTrack>({
    engine: () => engine,
    storage: { get: () => null, set: () => {} },
    queue: async () => ({ tracks: [first], current: 0, position: 0, repeat: 'OFF', shuffled: false }),
    track: async () => null,
    measure: async (id) => track(id),
    save: async () => {},
    played: async () => {},
    nowPlaying: async () => {},
    started: () => session.started(),
  })
  const session = observeMediaSession(player, () => engine)
  try {
    await player.restore()
    expect(updates).toHaveLength(0)
    await player.music.play([first, second])
    expect(updates).toHaveLength(1)
    const key = updates[0].key

    player.music.shuffle(true)
    expect(updates.at(-1)).toMatchObject({ key, index: 0, shuffled: true })
    player.music.repeat('ALL')
    expect(updates.at(-1)).toMatchObject({ key, repeat: 2 })
    player.music.update({ ...first, starred: true })
    expect(updates.at(-1)).toMatchObject({ key, starred: true })
    player.music.move(0, 1)
    expect(updates.at(-1)).toMatchObject({ key, index: 1 })
    expect(updates.at(-1)?.queue[1].key).toBe(key)
    player.music.move(1, 0)
    player.music.remove(player.getState().queue[1].uid)
    expect(updates.at(-1)?.queue.map((e) => e.key)).toEqual([key])
    player.music.pause()
    player.music.repeat('OFF')
    expect(updates.at(-1)).toMatchObject({ key, repeat: 0 })

    const count = updates.length
    player.music.settings({ volume: 0.5 })
    player.music.clear()
    expect(updates).toHaveLength(count)
  } finally {
    session.dispose()
    player.dispose()
  }
})

test('setting Android repeat off is distinct from cycling the repeat button', () => {
  expect(repeatFromCommand(0, 'OFF')).toBe('OFF')
  expect(repeatFromCommand(0, 'ALL')).toBe('OFF')
  expect(repeatFromCommand(1, 'OFF')).toBe('ONE')
  expect(repeatFromCommand(2, 'OFF')).toBe('ALL')
  expect(repeatFromCommand(null, 'OFF')).toBe('ALL')
  expect(repeatFromCommand(undefined, 'ALL')).toBe('ONE')
})
