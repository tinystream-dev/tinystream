// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, test } from 'bun:test'
import { SyncClient, type Clock } from '../src/player/sync'

const original = { WebSocket: globalThis.WebSocket, location: globalThis.location, fetch: globalThis.fetch, setTimeout, clearTimeout, setInterval, clearInterval }
const now = 10_000
let socket: Socket
let client: SyncClient
const timers = new Map<number, () => void>()
const intervals = new Map<number, () => void>()
class Socket {
  static OPEN = 1
  readyState = Socket.OPEN
  sent: string[] = []
  onclose!: () => void
  onopen!: () => void
  onmessage!: (event: { data: string }) => void
  join() {
    this.onopen()
    this.state(1, 0)
  }
  state(mediaId: number, position: number, running = false) {
    const clock: Clock = { position, running, paused: !running, at: now, rate: 1 }
    this.message({ type: 'state', code: 'room', mediaId, clock, members: [] })
  }
  message(data: object) { this.onmessage({ data: JSON.stringify(data) }) }
  send(data: string) { this.sent.push(data) }
  constructor() { socket = this }
  close() { this.onclose() }
}

class Video {
  readyState = 4
  paused = true
  seeking = false
  playbackRate = 1
  buffered = { length: 0 }

  constructor(public currentTime: number, public duration: number) {}

  get ended() { return this.currentTime >= this.duration }
  pause() { this.paused = true }
  async play() {
    if (this.ended) this.currentTime = 0
    this.paused = false
  }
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
    setInterval: (callback: () => void, delay: number) => {
      intervals.set(delay, callback)
      return delay
    },
    clearInterval: (id: number) => intervals.delete(id),
  })
  client = new SyncClient('room', () => null)
  client.now = () => now
  client.connect()
})

afterEach(() => {
  client.close()
  timers.clear()
  intervals.clear()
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

test('a late close leaves the replacement connected and only the active socket retries', () => {
  const first = socket
  first.join()
  first.close = () => {}
  client.close()
  expect(client.getSnapshot().connected).toBe(false)
  client.connect()

  const replacement = socket
  replacement.join()
  timers.clear()
  first.onclose()

  expect(client.getSnapshot().connected).toBe(true)
  expect(intervals.has(4000)).toBe(true)
  expect(timers.size).toBe(0)

  replacement.onclose()
  replacement.onclose()
  expect(client.getSnapshot().connected).toBe(false)
  expect(intervals.size).toBe(0)
  expect([...timers.keys()]).toEqual([400])
  retry(400)
  expect(socket).not.toBe(replacement)
  expect(timers.size).toBe(0)
  socket.join()
  expect(client.getSnapshot().connected).toBe(true)
})

test('late open and message events cannot update the replacement connection', () => {
  const first = socket
  first.close = () => {}
  client.close()
  client.connect()

  first.onopen()
  expect(client.getSnapshot().connected).toBe(false)
  expect(intervals.size).toBe(0)
  expect(timers.size).toBe(0)

  socket.join()
  first.message({ type: 'ended' })
  expect(client.getSnapshot().ended).toBe(false)
  expect(client.getSnapshot().connected).toBe(true)
})

test('scheduled pings belong to the socket that opened', () => {
  socket.join()
  const oldPing = timers.get(120)!
  client.close()
  client.connect()
  socket.join()

  oldPing()
  expect(socket.sent).toEqual([])

  retry(120)
  expect(socket.sent).toHaveLength(1)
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

test.each([10, 89.9])('an ended video seeks to %s before resuming with the room', (position) => {
  const video = new Video(90, 90)
  client.attach(video as unknown as HTMLVideoElement, 1, 90)

  socket.state(1, position, true)

  expect(video.currentTime).toBe(position)
  expect(video.paused).toBe(false)
})

test.each([90, 0])('an ended video stays parked when the room reaches the end (duration %s)', (duration) => {
  const video = new Video(90, 90)
  client.attach(video as unknown as HTMLVideoElement, 1, duration)

  socket.state(1, 90, true)

  expect(video.currentTime).toBe(90)
  expect(video.paused).toBe(true)
})

const autoplayDenied = () => new DOMException('Autoplay denied', 'NotAllowedError')

test('a late autoplay denial leaves the next episode playing', async () => {
  const pending = Promise.withResolvers<void>()
  const first = new Video(0, 20)
  first.play = () => pending.promise
  client.attach(first as unknown as HTMLVideoElement, 1, 20)
  socket.state(1, 0, true)
  client.detach()

  const next = new Video(0, 120)
  socket.state(2, 0, true)
  client.attach(next as unknown as HTMLVideoElement, 2, 120)

  pending.reject(autoplayDenied())
  await Promise.resolve()

  expect(next.paused).toBe(false)
  expect(client.getSnapshot().blocked).toBe(false)
})

test('a late autoplay denial is ignored after reattaching the same element', async () => {
  const pending = Promise.withResolvers<void>()
  const video = new Video(0, 20)
  const element = video as unknown as HTMLVideoElement
  video.play = () => pending.promise
  client.attach(element, 1, 20)
  socket.state(1, 0, true)

  video.play = Video.prototype.play
  client.attach(element, 1, 20)
  pending.reject(autoplayDenied())
  await Promise.resolve()

  expect(client.getSnapshot().blocked).toBe(false)
})

test('a late autoplay denial is ignored while the next episode loads', async () => {
  const pending = Promise.withResolvers<void>()
  const video = new Video(0, 20)
  video.play = () => pending.promise
  client.attach(video as unknown as HTMLVideoElement, 1, 20)
  socket.state(1, 0, true)
  socket.state(2, 70, true)
  pending.reject(autoplayDenied())
  await Promise.resolve()

  expect(client.getSnapshot().blocked).toBe(false)
})

test('an autoplay denial for the current attachment requests a tap', async () => {
  const video = new Video(0, 20)
  video.play = async () => { throw autoplayDenied() }
  client.attach(video as unknown as HTMLVideoElement, 1, 20)
  socket.state(1, 0, true)
  await Promise.resolve()

  expect(client.getSnapshot().blocked).toBe(true)
})
