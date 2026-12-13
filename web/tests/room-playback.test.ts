// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { SyncClient } from '../src/player/sync'

test('the host follows the guest clock until the reconnected socket receives state', async () => {
  const sockets: Socket[] = []
  const reconnect = Promise.withResolvers<Socket>()
  class Socket {
    static OPEN = 1
    onopen!: () => void
    onclose!: () => void
    onmessage!: (event: { data: string }) => void
    readyState = 1
    sent: string[] = []
    constructor() {
      sockets.push(this)
      if (sockets.length === 3) reconnect.resolve(this)
    }
    send(data: string) {
      this.sent.push(JSON.parse(data).type)
    }
    close() {
      this.readyState = 3
      this.onclose()
    }
    state(position: number) {
      const clock = { paused: false, running: true, position, at: 1000, rate: 1 }
      this.onmessage({ data: JSON.stringify({ type: 'state', settings: { control: 'everyone' }, clock }) })
    }
  }

  const original = globalThis.WebSocket
  const location = globalThis.location
  Object.assign(globalThis, { WebSocket: Socket, location: new URL('https://example.test') })
  const host = new SyncClient('room', () => null)
  const guest = new SyncClient('room', () => null)
  try {
    host.connect()
    guest.connect()
    for (const socket of sockets) {
      socket.onopen()
      socket.state(30)
    }
    sockets[0].close()
    expect(host.pause(32)).toBe(false)
    expect(host.getSnapshot().room?.clock).toEqual(guest.getSnapshot().room?.clock)
    const replacement = await reconnect.promise
    replacement.onopen()
    host.play(10)
    expect(host.seek(50)).toBe(false)
    host.setRate(2)
    expect(replacement.sent).toEqual([])
    expect(host.getSnapshot().room?.clock).toEqual(guest.getSnapshot().room?.clock)
    replacement.state(34)
    sockets[1].state(34)
    expect(host.getSnapshot().room?.clock).toEqual(guest.getSnapshot().room?.clock)
    expect(host.pause(35)).toBe(true)
    expect(replacement.sent).toEqual(['pause'])
    expect(host.getSnapshot().room?.clock.paused).toBe(true)
  } finally {
    host.close()
    guest.close()
    Object.assign(globalThis, { WebSocket: original, location })
  }
})
