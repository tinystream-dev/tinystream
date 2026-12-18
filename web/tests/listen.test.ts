// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterAll, afterEach, beforeEach, expect, mock, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'

let state = { queue: [] as { track: MusicTrack }[], index: 0, waiting: false, playing: false }
let enterRoomImpl: () => Promise<void> = async () => {}
let followImpl: (tracks: MusicTrack[], index: number, time: number, playing: boolean) => Promise<void> = async () => {}
let leaveRoomCalls = 0
let followCalls: { ids: number[]; index: number; playing: boolean }[] = []

mock.module('../src/music/player', () => ({
  getState: () => state,
  position: () => ({ time: 0 }),
  music: {
    enterRoom: () => enterRoomImpl(),
    leaveRoom: async () => {
      leaveRoomCalls++
    },
    follow: async (tracks: MusicTrack[], index: number, time: number, playing: boolean) => {
      await followImpl(tracks, index, time, playing)
      followCalls.push({ ids: tracks.map((t) => t.id), index, playing })
    },
  },
}))

const { ListenClient } = await import('../src/music/listen')

const original = {
  WebSocket: globalThis.WebSocket,
  location: globalThis.location,
  setTimeout: globalThis.setTimeout,
  clearTimeout: globalThis.clearTimeout,
  setInterval: globalThis.setInterval,
  clearInterval: globalThis.clearInterval,
  warn: console.warn,
}

class SocketStub {
  static OPEN = 1
  static instances: SocketStub[] = []
  readyState = SocketStub.OPEN
  sent: unknown[] = []
  closed = false
  onopen: (() => void) | null = null
  onmessage: ((e: { data: string }) => void) | null = null
  onclose: (() => void) | null = null

  constructor(public url: string) {
    SocketStub.instances.push(this)
  }

  send(data: string) {
    this.sent.push(JSON.parse(data))
  }

  close() {
    this.closed = true
    this.readyState = 3
  }

  emit(msg: Record<string, unknown>) {
    this.onmessage?.({ data: JSON.stringify(msg) })
  }
}

let nextId = 1
const timeouts = new Map<number, { fn: () => void; delay: number }>()
const intervals = new Map<number, { fn: () => void; delay: number }>()

const track = (id: number) => ({ id, title: `Track ${id}` }) as unknown as MusicTrack

const roomState = (queue: number[], current = 0, position = 0) => ({
  type: 'state',
  code: 'room1',
  queue,
  current,
  host: { id: 1, name: 'Host' },
  public: true,
  invited: [],
  settings: { control: 'everyone', waitForAll: false },
  clock: { paused: false, running: true, position, at: performance.timeOrigin + performance.now(), rate: 1 },
  members: [],
  action: null,
})

const flush = () => new Promise((r) => original.setTimeout(r, 0))

beforeEach(() => {
  state = { queue: [], index: 0, waiting: false, playing: false }
  enterRoomImpl = async () => {}
  followImpl = async () => {}
  leaveRoomCalls = 0
  followCalls = []
  SocketStub.instances = []
  timeouts.clear()
  intervals.clear()
  globalThis.WebSocket = SocketStub as never
  globalThis.location = { protocol: 'http:', host: 'localhost:5173' } as never
  globalThis.setTimeout = ((fn: () => void, delay = 0) => {
    const id = nextId++
    timeouts.set(id, { fn, delay })
    return id
  }) as never
  globalThis.clearTimeout = ((id: number) => {
    timeouts.delete(id)
  }) as never
  globalThis.setInterval = ((fn: () => void, delay = 0) => {
    const id = nextId++
    intervals.set(id, { fn, delay })
    return id
  }) as never
  globalThis.clearInterval = ((id: number) => {
    intervals.delete(id)
  }) as never
  console.warn = () => {}
})

afterEach(() => {
  Object.assign(globalThis, {
    WebSocket: original.WebSocket,
    location: original.location,
    setTimeout: original.setTimeout,
    clearTimeout: original.clearTimeout,
    setInterval: original.setInterval,
    clearInterval: original.clearInterval,
  })
  console.warn = original.warn
})

afterAll(() => {
  Object.assign(globalThis, {
    WebSocket: original.WebSocket,
    location: original.location,
    setTimeout: original.setTimeout,
    clearTimeout: original.clearTimeout,
    setInterval: original.setInterval,
    clearInterval: original.clearInterval,
  })
  console.warn = original.warn
})

test('a transient tracks() error does not halt subsequent syncs', async () => {
  let attempts = 0
  const client = new ListenClient('room1', async (ids) => {
    attempts++
    if (attempts === 1) throw new Error('network blip')
    return ids.map(track)
  })

  await client.join()
  const ws = SocketStub.instances[0]
  ws.onopen?.()
  ws.emit(roomState([10]))
  await flush()

  expect(attempts).toBe(1)
  expect(followCalls).toHaveLength(0)

  const syncTick = [...intervals.values()].find((t) => t.delay === 1000)
  expect(syncTick).toBeDefined()
  syncTick!.fn()
  await flush()

  expect(attempts).toBe(2)
  expect(followCalls).toEqual([{ ids: [10], index: 0, playing: true }])
  client.leave()
})

test('a transient music.follow() error does not halt subsequent syncs', async () => {
  let followAttempts = 0
  followImpl = async () => {
    followAttempts++
    if (followAttempts === 1) throw new Error('decoder busy')
  }

  const client = new ListenClient('room1', async (ids) => ids.map(track))
  await client.join()
  const ws = SocketStub.instances[0]
  ws.onopen?.()
  ws.emit(roomState([10]))
  await flush()

  expect(followAttempts).toBe(1)
  expect(followCalls).toHaveLength(0)

  ws.emit(roomState([10, 20], 1, 5))
  await flush()

  expect(followAttempts).toBe(2)
  expect(followCalls).toEqual([{ ids: [10, 20], index: 1, playing: true }])
  expect(ws.sent).toContainEqual({ type: 'status', status: 'ready' })
  client.leave()
})

test('leave() clears pending reconnect and error timers', async () => {
  const client = new ListenClient('room1', async (ids) => ids.map(track))
  await client.join()
  const ws = SocketStub.instances[0]
  ws.onopen?.()

  ws.emit({ type: 'error', message: 'not allowed' })
  expect(client.get().error).toBe('not allowed')
  expect(timeouts.size).toBe(1)

  ws.onclose?.()
  expect(timeouts.size).toBe(2)

  client.leave()

  expect(timeouts.size).toBe(0)
  expect(intervals.size).toBe(0)
  expect(client.get().connected).toBe(false)
  expect(leaveRoomCalls).toBe(1)
  expect(SocketStub.instances).toHaveLength(1)
})

test('leave() during an in-flight join() prevents opening the socket or starting intervals', async () => {
  let finishEnter!: () => void
  enterRoomImpl = () =>
    new Promise<void>((resolve) => {
      finishEnter = resolve
    })

  const client = new ListenClient('room1', async (ids) => ids.map(track))
  const joining = client.join()

  client.leave()
  finishEnter()
  await joining

  expect(SocketStub.instances).toHaveLength(0)
  expect(intervals.size).toBe(0)
  expect(timeouts.size).toBe(0)
})
