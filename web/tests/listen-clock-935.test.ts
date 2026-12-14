// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { ListenClient } = await import('../src/music/listen')
const { music } = await import('../src/music/player')

afterEach(() => mock.restore())

function setup() {
  const track = { id: 1 } as MusicTrack
  const lookup = Promise.withResolvers<MusicTrack[]>()
  const load = mock(() => lookup.promise)
  const follow = spyOn(music, 'follow').mockResolvedValue(undefined)
  const client = new ListenClient('room', load)
  const now = spyOn(performance, 'now').mockReturnValue(0)
  const clock = { paused: false, running: true, position: 0, at: performance.timeOrigin, rate: 1 }
  const state = { type: 'state', queue: [track.id], current: 0, clock }
  return { client, clock, follow, load, lookup, now, state, track }
}

test('follows the current room position when a slow track lookup finishes', async () => {
  const { client, follow, load, lookup, now, state, track } = setup()
  client['receive'](state)
  await Promise.resolve()
  expect(load).toHaveBeenCalledTimes(1)

  now.mockReturnValue(3000)
  lookup.resolve([track])
  await client['following']

  expect(follow.mock.calls).toEqual([[[track], 0, 3, true]])
})

test('discards the pending playback target when the room pauses', async () => {
  const { client, clock, follow, load, lookup, state, track } = setup()
  client['receive'](state)
  await Promise.resolve()
  expect(load).toHaveBeenCalledTimes(1)

  client['receive']({ ...state, clock: { ...clock, paused: true, running: false, position: 2 } })
  lookup.resolve([track])
  await client['following']

  expect(follow.mock.calls).toEqual([[[track], 0, 2, false]])
})

test('keeps a pending lookup when only member status changes', async () => {
  const { client, follow, load, lookup, now, state, track } = setup()
  client['receive'](state)
  await Promise.resolve()

  client['receive']({ ...state, members: [{ id: 2, status: 'ready' }] })
  now.mockReturnValue(3000)
  lookup.resolve([track])
  await client['following']

  expect(load).toHaveBeenCalledTimes(1)
  expect(follow.mock.calls).toEqual([[[track], 0, 3, true]])
})
