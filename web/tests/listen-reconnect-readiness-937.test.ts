// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { ListenClient } = await import('../src/music/listen')
const { getState, music } = await import('../src/music/player')

const original = { WebSocket: globalThis.WebSocket, location: globalThis.location }

afterEach(() => {
  mock.restore()
  Object.assign(globalThis, original)
})

function setup() {
  const sockets: Socket[] = []
  const retry = Promise.withResolvers<() => void>()
  class Socket {
    static OPEN = 1
    readyState = 0
    sent: { type: string; status?: string }[] = []
    onopen!: () => void
    onclose!: () => void
    onmessage!: (event: { data: string }) => void

    constructor() { sockets.push(this) }
    send(frame: string) { this.sent.push(JSON.parse(frame)) }
    receive(message: object) { this.onmessage({ data: JSON.stringify(message) }) }
    close() {
      this.readyState = 3
      this.onclose()
    }
    open(you: number) {
      this.readyState = Socket.OPEN
      this.onopen()
      this.receive({ type: 'welcome', you, serverTime: 0 })
    }
    get statuses() { return this.sent.filter((message) => message.type === 'status').map((message) => message.status) }
  }
  Object.assign(globalThis, { WebSocket: Socket, location: new URL('https://example.test') })
  spyOn(globalThis, 'setTimeout').mockImplementation(((callback: () => void) => {
    retry.resolve(callback)
    return 0
  }) as typeof setTimeout)
  spyOn(music, 'enterRoom').mockResolvedValue(undefined)
  spyOn(music, 'leaveRoom').mockResolvedValue(undefined)
  spyOn(music, 'follow').mockResolvedValue(undefined)
  const track = { id: 1 } as MusicTrack
  const room = {
    type: 'state', queue: [track.id], current: getState().index,
    clock: { paused: true, running: false, position: 0, at: 0, rate: 1 },
  }
  const client = new ListenClient('room', async () => [track])
  const snapshot = (id: number) => ({ ...room, members: [{ id, status: 'joining' }] })
  return { client, retry: retry.promise, snapshot, sockets }
}

test('reports readiness on a replacement connection with the same playback state', async () => {
  const { client, retry, snapshot, sockets } = setup()
  await client.join()
  try {
    const first = sockets[0]
    first.open(1)
    first.receive(snapshot(1))
    await client['following']
    expect(first.statuses).toEqual(['ready'])

    first.close()
    const reconnect = await retry
    reconnect()
    const replacement = sockets[1]
    replacement.open(2)
    client['sync']()
    await client['following']
    expect(replacement.statuses).toEqual([])

    replacement.receive(snapshot(2))
    await client['following']
    expect(replacement.statuses).toEqual(['ready'])
  } finally {
    client.leave()
  }
})

test('a sync finishing while the socket is closed does not cache readiness', async () => {
  const { client, snapshot, sockets } = setup()
  const pending = Promise.withResolvers<void>()
  const started = Promise.withResolvers<void>()
  spyOn(music, 'follow').mockImplementationOnce(() => {
    started.resolve()
    return pending.promise
  })
  await client.join()
  try {
    const socket = sockets[0]
    socket.open(1)
    socket.receive(snapshot(1))
    await started.promise
    socket.close()
    pending.resolve()
    await client['following']
    expect(socket.statuses).toEqual([])
    expect(client['status']).toBeNull()
  } finally {
    client.leave()
  }
})
