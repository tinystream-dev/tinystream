// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { ListenClient } = await import('../src/music/listen')
const player = await import('../src/music/player')

afterEach(() => mock.restore())

test('reports ready after removing the current track at the same queue index', async () => {
  const first = { id: 1 } as MusicTrack
  const next = { id: 2 } as MusicTrack
  const replacement = Promise.withResolvers<void>()
  let state = player.getState()
  spyOn(player, 'getState').mockImplementation(() => state)
  spyOn(player.music, 'follow').mockImplementation(async (tracks, index) => {
    state = { ...state, queue: tracks.map((track) => ({ uid: String(track.id), track })), index }
    if (tracks[index] === next) await replacement.promise
  })
  const clock = { paused: false, running: false, position: 0, at: 0, rate: 1 }
  const room = { type: 'state', queue: [first.id, next.id], current: 0, clock }
  const client = new ListenClient('room', async (ids) => ids.map((id) => (id === first.id ? first : next)))
  const sent: { type: string; status: string }[] = []
  client['ws'] = {
    readyState: WebSocket.OPEN,
    send: (frame: string) => sent.push(JSON.parse(frame)),
  } as unknown as WebSocket
  client['receive']({ type: 'welcome', you: 1, serverTime: 0 })

  client['receive']({ ...room, members: [{ id: 1, status: 'joining' }] })
  await client['following']
  expect(sent).toEqual([{ type: 'status', status: 'ready' }])

  client['receive']({ ...room, members: [{ id: 1, status: 'ready' }] })
  client['receive']({ ...room, queue: [next.id], members: [{ id: 1, status: 'loading' }] })
  await Promise.resolve()
  await Promise.resolve()
  expect(state.queue[0]?.track.id).toBe(next.id)
  expect(sent).toHaveLength(1)
  replacement.resolve()
  await client['following']
  expect(sent).toEqual([{ type: 'status', status: 'ready' }, { type: 'status', status: 'ready' }])

  client['receive']({ ...room, queue: [next.id], members: [{ id: 1, status: 'ready' }] })
  client['sync']()
  await client['following']
  expect(sent).toHaveLength(2)
})
