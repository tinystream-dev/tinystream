// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { ListenClient } = await import('../src/music/listen')

test('a late disconnect keeps the host in the room until End succeeds after reconnect', () => {
  const client = new ListenClient('room', async () => [])
  const sent: string[] = []
  const ws = { readyState: WebSocket.CLOSED, send: (frame: string) => sent.push(frame) }
  Object.assign(client, { ws })
  expect(client.command({ type: 'end' })).toBe(false)
  expect(sent).toEqual([])
  expect(client.get().ended).toBe(false)

  Object.assign(ws, { readyState: WebSocket.OPEN })
  expect(client.command({ type: 'end' })).toBe(true)
  expect(sent.map((frame) => JSON.parse(frame))).toEqual([{ type: 'end' }])
  expect(client.get().ended).toBe(false)
})
