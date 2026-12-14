// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'
import type { ListenState } from '../src/music/listen'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))

const { ListenClient } = await import('../src/music/listen')
const { music } = await import('../src/music/player')
const original = { WebSocket: globalThis.WebSocket, location: globalThis.location }
const sockets: Socket[] = []
const clients = new Set<InstanceType<typeof ListenClient>>()

class Socket {
  static OPEN = 1
  readyState = Socket.OPEN
  onmessage?: (event: { data: string }) => void
  onclose?: () => void
  sent: string[] = []

  constructor() {
    sockets.push(this)
  }

  send(data: string) {
    this.sent.push(data)
  }

  close() {
    this.readyState = 3
    this.onclose?.()
  }

  state(code: string, track: number) {
    const room: ListenState = {
      code, queue: [track], current: 0, host: { id: 1, name: 'Host' }, public: true, invited: [],
      settings: { control: 'everyone', waitForAll: false },
      clock: { position: 0, at: 0, paused: false, running: true, rate: 1 }, members: [], action: null,
    }
    this.onmessage?.({ data: JSON.stringify({ type: 'state', ...room }) })
  }
}

afterEach(() => {
  for (const client of clients) client.leave()
  clients.clear()
  sockets.length = 0
  mock.restore()
  Object.assign(globalThis, original)
})

async function join(code: string, lookup: (ids: number[]) => Promise<MusicTrack[]>) {
  const client = new ListenClient(code, lookup)
  clients.add(client)
  await client.join()
  return { client, socket: sockets.at(-1)! }
}

function setup() {
  Object.assign(globalThis, { WebSocket: Socket, location: new URL('https://example.test') })
  spyOn(music, 'enterRoom').mockResolvedValue(undefined)
  spyOn(music, 'leaveRoom').mockResolvedValue(undefined)
  return spyOn(music, 'follow').mockResolvedValue(undefined)
}

function track(id: number) {
  return { id } as MusicTrack
}

test.each([false, true])('leaving discards a pending track lookup (new room: %s)', async (rejoin) => {
  const follow = setup()
  const lookup = Promise.withResolvers<MusicTrack[]>()
  const started = Promise.withResolvers<void>()
  const { client, socket } = await join('first', () => {
    started.resolve()
    return lookup.promise
  })
  socket.state('first', 1)
  await started.promise
  client.leave()
  if (rejoin) {
    const next = await join('second', async () => [track(2)])
    next.socket.state('second', 2)
    await Bun.sleep(0)
  }

  lookup.resolve([track(1)])
  await Bun.sleep(0)

  expect(follow.mock.calls.map(([tracks]) => tracks.map((t) => t.id))).toEqual(rejoin ? [[2]] : [])
  expect(socket.sent).toEqual([])
})

test('a follow that finishes after leave does not report status for the next socket', async () => {
  const follow = setup()
  const pending = Promise.withResolvers<void>()
  const started = Promise.withResolvers<void>()
  follow.mockImplementationOnce(() => {
    started.resolve()
    return pending.promise
  })
  const { client, socket } = await join('room', async () => [track(1)])
  socket.state('room', 1)
  await started.promise
  client.leave()
  await client.join()
  const replacement = sockets.at(-1)!

  pending.resolve()
  await Bun.sleep(0)

  expect(replacement.sent).toEqual([])
})
