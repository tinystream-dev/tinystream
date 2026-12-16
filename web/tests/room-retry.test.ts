// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, test } from 'bun:test'
import { SyncClient, type Clock } from '../src/player/sync'

const original = { WebSocket: globalThis.WebSocket, location: globalThis.location, fetch: globalThis.fetch, setTimeout, clearTimeout }
const now = 10_000
let socket: Socket
let client: SyncClient
const timers = new Map<number, () => void>()
class Socket {
  onclose!: () => void
  onopen!: () => void
  onmessage!: (event: { data: string }) => void
  join() {
    this.onopen()
    this.state(1, 0)
  }
  state(mediaId: number, position: number, running = false) {
    const clock: Clock = { position, running, paused: !running, at: now, rate: 1 }
    this.onmessage({ data: JSON.stringify({ type: 'state', code: 'room', mediaId, clock, members: [] }) })
  }
  constructor() { socket = this }
  close() { this.onclose() }
}

beforeEach(() => {
  Object.assign(globalThis, {
    WebSocket: Socket,
    location: new URL('https://example.test'),
    setTimeout: (callback: () => void, delay: number) => {
      timers.set(delay, callback)
      return delay
    },
    clearTimeout: (id: number) => timers.delete(id),
  })
  client = new SyncClient('room', () => null)
  client.now = () => now
  client.connect()
})

afterEach(() => {
  client.close()
  timers.clear()
  Object.assign(globalThis, original)
})

function retry(delay: number) {
  const open = timers.get(delay)!
  timers.delete(delay)
  open()
}

async function disconnect() {
  socket.join()
  timers.clear()
  socket.close()
  retry(400)
  socket.close()
  retry(800)
  socket.close()
  await Bun.sleep(0)
}

const missing = () => Response.json({ errors: [{ message: 'room not found', extensions: { code: 'NOT_FOUND' } }] })

test('a guest who missed the ended message stops retrying a missing room', async () => {
  globalThis.fetch = (async () => missing()) as typeof fetch
  await disconnect()
  expect(client.getSnapshot().ended).toBe(true)
  expect(timers.size).toBe(0)
})

test('an open room keeps retrying after failed upgrades', async () => {
  let checks = 0
  globalThis.fetch = (async () => {
    checks++
    return Response.json({ data: { room: { code: 'room' } } })
  }) as typeof fetch
  await disconnect()
  expect(checks).toBe(1)
  expect(client.getSnapshot().ended).toBe(false)
  retry(1600)
  socket.join()
  expect(client.getSnapshot().connected).toBe(true)
})

test('a network error while checking the room leaves the retry scheduled', async () => {
  globalThis.fetch = (async () => { throw new TypeError('offline') }) as typeof fetch
  await disconnect()
  expect(client.getSnapshot().ended).toBe(false)
  expect(timers.has(1600)).toBe(true)
})

test('a late room lookup cannot end a recovered connection', async () => {
  const lookup = Promise.withResolvers<Response>()
  globalThis.fetch = (() => lookup.promise) as typeof fetch
  await disconnect()
  retry(1600)
  socket.join()
  lookup.resolve(missing())
  await Bun.sleep(0)
  expect(client.getSnapshot().connected).toBe(true)
  expect(client.getSnapshot().ended).toBe(false)
})

test('the room target uses the duration of the attached media only', () => {
  const video = { readyState: 0 } as HTMLVideoElement
  client.attach(video, 1, 20)
  socket.state(1, 70)
  expect(client.target()).toBe(20)

  socket.state(2, 70)
  expect(client.target()).toBe(70)
  client.detach()
  expect(client.target()).toBe(70)

  client.attach(video, 2, 120)
  expect(client.target()).toBe(70)
})
