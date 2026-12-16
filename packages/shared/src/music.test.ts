// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, test } from 'bun:test'
import { type AudioEngine, DEFAULT_SETTINGS, type EngineEvents, type Item, type MusicTrack, type QueueInput, type RoomControl, createPlayer, fadeAfter, gainOf } from './music'

const track = (id: number, more: Partial<MusicTrack> = {}): MusicTrack => ({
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
  gains: { trackGain: -6, trackPeak: 0.5, albumGain: -3, albumPeak: 0.9, pending: false },
  ...more,
})

const entries = (...tracks: MusicTrack[]) => tracks.map((t, i) => ({ uid: `u${i}`, track: t }))

test('album gain while an album plays in order', () => {
  const q = entries(track(1), track(2), track(3, { albumId: 9 }))
  expect(gainOf(0, q, DEFAULT_SETTINGS, false)).toBeCloseTo(10 ** (-3 / 20))
  expect(gainOf(2, q, DEFAULT_SETTINGS, false)).toBeCloseTo(10 ** (-6 / 20))
  expect(gainOf(0, q, DEFAULT_SETTINGS, true)).toBeCloseTo(10 ** (-6 / 20))
  expect(gainOf(0, q, { ...DEFAULT_SETTINGS, gain: 'off' }, false)).toBe(1)
})

test('gain never clips', () => {
  const q = entries(track(1, { gains: { trackGain: 6, trackPeak: 0.9, albumGain: null, albumPeak: null, pending: false } }))
  expect(gainOf(0, q, { ...DEFAULT_SETTINGS, gain: 'track' }, false)).toBeCloseTo(1 / 0.9)
})

test('no crossfade from one track of an album into the next', () => {
  const settings = { ...DEFAULT_SETTINGS, crossfade: 5 }
  const q = entries(track(1), track(2), track(7, { albumId: 2 }), track(4))
  expect(fadeAfter(0, q, settings)).toBe(0)
  expect(fadeAfter(1, q, settings)).toBe(5)
  expect(fadeAfter(2, q, settings)).toBe(5)
  expect(fadeAfter(3, q, settings)).toBe(0)
  expect(fadeAfter(1, q, DEFAULT_SETTINGS)).toBe(0)
})

class FakeEngine implements AudioEngine {
  rate = 48000
  loaded: { items: Item[]; start: number }[] = []
  lined: { after: string; items: Item[] }[] = []
  playing = false
  playCalls = 0
  here: { key: string; time: number } | null = null
  listeners = new Map<string, ((...args: never[]) => void)[]>()
  onLoad?: (items: Item[], start: number) => Promise<void> | void
  onPlay?: () => Promise<void> | void
  on<K extends keyof EngineEvents>(event: K, fn: EngineEvents[K]) {
    this.listeners.set(event, [...(this.listeners.get(event) ?? []), fn])
    return () => {}
  }
  emit<K extends keyof EngineEvents>(event: K, ...args: Parameters<EngineEvents[K]>) {
    for (const fn of this.listeners.get(event) ?? []) (fn as (...a: Parameters<EngineEvents[K]>) => void)(...args)
  }
  position() {
    return this.here
  }
  async load(items: Item[], start = 0) {
    this.loaded.push({ items, start })
    await this.onLoad?.(items, start)
    this.here = { key: items[0].key, time: start }
  }
  upcoming(after: string, items: Item[]) {
    this.lined.push({ after, items })
  }
  gain() {}
  async play() {
    this.playCalls++
    await this.onPlay?.()
    this.playing = true
  }
  pause() {
    this.playing = false
  }
  volume() {}
  stop() {
    this.playing = false
    this.here = null
  }
}

let players: { dispose(): void }[] = []
afterEach(() => {
  players.forEach((p) => p.dispose())
  players = []
})

function setup(queue: MusicTrack[] = [], overrides: { measure?: (id: number) => Promise<MusicTrack> } = {}) {
  const engine = new FakeEngine()
  const store = new Map<string, string>()
  const saved: QueueInput[] = []
  const player = createPlayer<MusicTrack>({
    engine: () => engine,
    storage: { get: (k) => store.get(k) ?? null, set: (k, v) => (v == null ? store.delete(k) : store.set(k, v)) },
    queue: async () => ({ tracks: queue, current: 1, position: 42, shuffled: false, repeat: 'OFF' }),
    track: async (id) => track(id),
    measure: overrides.measure ?? (async (id) => track(id)),
    save: async (input) => saved.push(input),
    played: async () => {},
    nowPlaying: async () => {},
  })
  players.push(player)
  return { engine, player, saved, store }
}

test('plays from the track asked for, with what comes next lined up', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2, { codec: 'wavpack', suffix: 'wv' }), track(3)], 0)
  const [{ items }] = engine.loaded
  expect(items.map((i) => i.url)).toEqual(['/file/1', '/flac/2', '/file/3'])
  expect(items[1]).toMatchObject({ ext: 'flac', size: 0 })
  expect(player.getState().playing).toBe(true)
  expect(engine.playing).toBe(true)
})

test('follows the engine to the next track', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)], 0)
  engine.emit('track', engine.loaded[0].items[1].key)
  expect(player.getState().index).toBe(1)
})

test('keeps lining up as each track starts', async () => {
  const { engine, player } = setup()
  await player.music.play([1, 2, 3, 4, 5, 6].map((id) => track(id)), 0)
  const [{ items }] = engine.loaded
  expect(items).toHaveLength(4)
  engine.emit('track', items[1].key)
  const last = engine.lined.at(-1)!
  expect(last.after).toBe(items[1].key)
  expect(last.items.map((i) => i.url)).toEqual(['/file/3', '/file/4', '/file/5'])
})

test('personal Repeat One does not change room order and survives leaving', async () => {
  const { player, engine } = setup()
  await player.music.play([track(1), track(2)])
  player.music.repeat('ONE')
  await player.music.enterRoom('room', { play() {}, pause() {}, seek() {}, skip() {}, add() {}, remove() {}, move() {} })
  await player.music.follow([track(4), track(5)], 0, 10, true)
  expect(engine.loaded.at(-1)!.items.map((i) => i.url)).toEqual(['/file/4', '/file/5'])
  await player.music.leaveRoom()
  expect(player.getState().repeat).toBe('ONE')
  await player.music.play([track(1), track(2)])
  expect(engine.loaded.at(-1)!.items.map((i) => i.url)).toEqual(['/file/1', '/file/1'])
})

test('repeating one track plays it again', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)], 0)
  player.music.repeat('ONE')
  engine.emit('ended')
  await Bun.sleep(0)
  expect(engine.loaded.at(-1)!.items[0].url).toBe('/file/1')
  expect(player.getState().playing).toBe(true)
})

test('falls back to FLAC when the decoder can’t read a file', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1, { codec: 'mp3', suffix: 'mp3' })], 0)
  engine.emit('error', engine.loaded[0].items[0].key, 'bad')
  await Bun.sleep(0)
  expect(engine.loaded[1].items[0]).toMatchObject({ url: '/flac/1', ext: 'flac' })
  engine.emit('error', engine.loaded[1].items[0].key, 'bad')
  expect(player.getState().error).toContain('Track 1')
})

test('lines up again when the queue changes', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)], 0)
  player.music.playNext([track(5)])
  const last = engine.lined.at(-1)!
  expect(last.items.map((i) => i.url)).toEqual(['/file/5', '/file/2'])
})

test('picks up the queue where it was left, paused', async () => {
  const { engine, player } = setup([track(1), track(2)])
  await player.restore()
  const s = player.getState()
  expect([s.index, s.resumeAt, s.playing]).toEqual([1, 42, false])
  await player.music.resume()
  expect(engine.loaded[0].start).toBe(42)
  expect(engine.loaded[0].items[0].url).toBe('/file/2')
})

test('remembers settings', () => {
  const { player, store } = setup()
  player.music.settings({ crossfade: 4 })
  expect(JSON.parse(store.get('cobia.music')!).crossfade).toBe(4)
})

function deferred<T = void>() {
  let resolve!: (v: T) => void
  const promise = new Promise<T>((r) => (resolve = r))
  return { promise, resolve }
}

const pending = (id: number) => track(id, { gains: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null, pending: true } })

const noopRoom: RoomControl<MusicTrack> = {
  play() {},
  pause() {},
  seek() {},
  skip() {},
  add() {},
  remove() {},
  move() {},
}

test('rapid skips cancel stale in-flight jump during measure', async () => {
  const measures = new Map<number, ReturnType<typeof deferred<MusicTrack>>>()
  const { engine, player } = setup([], {
    measure: (id) => {
      const d = deferred<MusicTrack>()
      measures.set(id, d)
      return d.promise
    },
  })
  const first = player.music.play([pending(1), track(2), track(3)], 0)
  player.music.next()
  await Bun.sleep(0)
  expect(engine.loaded).toHaveLength(1)
  expect(engine.loaded[0].items[0].url).toBe('/file/2')
  expect(engine.playCalls).toBe(1)

  measures.get(1)!.resolve(track(1))
  await first
  expect(engine.loaded).toHaveLength(1)
  expect(engine.playCalls).toBe(1)
  expect(player.getState().index).toBe(1)
  expect(player.getState().playing).toBe(true)
})

test('rapid skips cancel stale in-flight jump during load', async () => {
  const loads: ReturnType<typeof deferred<void>>[] = []
  const { engine, player } = setup()
  engine.onLoad = () => {
    const d = deferred()
    loads.push(d)
    return d.promise
  }
  const first = player.music.play([track(1), track(2)], 0)
  player.music.next()
  expect(loads).toHaveLength(2)

  loads[0].resolve()
  await first
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)

  loads[1].resolve()
  await Bun.sleep(0)
  expect(engine.playCalls).toBe(1)
  expect(player.getState().index).toBe(1)
  expect(player.getState().playing).toBe(true)
})

test('pause cancels in-flight jump during measure and load', async () => {
  const m = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m.promise })
  const p1 = player.music.play([pending(1), track(2)], 0)
  player.music.pause()
  expect(player.getState().waiting).toBe(false)
  m.resolve(track(1))
  await p1
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)

  const l = deferred()
  engine.onLoad = () => l.promise
  const p2 = player.music.play([track(1), track(2)], 0)
  player.music.pause()
  l.resolve()
  await p2
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)
  expect(player.getState().waiting).toBe(false)
})

test('clear cancels in-flight jump', async () => {
  const m = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m.promise })
  const p = player.music.play([pending(1)], 0)
  player.music.clear()
  m.resolve(track(1))
  await p
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().queue).toHaveLength(0)
  expect(player.getState().playing).toBe(false)
})

test('enterRoom and leaveRoom cancel in-flight jump', async () => {
  const m1 = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m1.promise })
  const p1 = player.music.play([pending(1)], 0)
  await player.music.enterRoom('ABC', noopRoom)
  m1.resolve(track(1))
  await p1
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().room).toBe('ABC')
  expect(player.getState().playing).toBe(false)

  const l = deferred()
  engine.onLoad = () => l.promise
  const p2 = player.music.follow([track(2)], 0, 5, true)
  await player.music.leaveRoom()
  l.resolve()
  await p2
  expect(engine.loaded).toHaveLength(1)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().room).toBeNull()
  expect(player.getState().playing).toBe(false)
})

test('followRemote cancels in-flight jump', async () => {
  const m = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m.promise })
  const p = player.music.play([pending(1)], 0)
  await player.followRemote('Feishin', 9, 15, false)
  m.resolve(track(1))
  await p
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)
  expect(player.getState().remote?.client).toBe('Feishin')
})

test('pause during play silences the engine when it finishes starting', async () => {
  const { engine, player } = setup()
  const gate = deferred()
  engine.onPlay = () => gate.promise
  const playing = player.music.play([track(1)], 0)
  await Bun.sleep(0)
  expect(engine.playCalls).toBe(1)
  player.music.pause()
  gate.resolve()
  await playing
  expect(player.getState().playing).toBe(false)
  expect(engine.playing).toBe(false)
})
