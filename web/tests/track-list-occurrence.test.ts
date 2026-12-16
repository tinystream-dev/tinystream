// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { activeTrackIndex } = await import('../src/music/components')

test('only the playing occurrence in the originating list is active', () => {
  const a = { id: 1 } as MusicTrack
  const b = { id: 2 } as MusicTrack
  const tracks = [a, b, a]
  const first = { uid: 'first', track: a, source: { list: 'playlist:7', index: 0 } }
  const last = { uid: 'last', track: a, source: { list: 'playlist:7', index: 2 } }

  expect(activeTrackIndex(tracks, 'playlist:7', first)).toBe(0)
  expect(activeTrackIndex(tracks, 'playlist:7', last)).toBe(2)
  expect(activeTrackIndex(tracks, 'playlist:8', last)).toBe(-1)
  expect(activeTrackIndex([a, b, b], 'playlist:7', last)).toBe(-1)
  expect(activeTrackIndex(tracks, 'playlist:7', { uid: 'restored', track: a })).toBe(-1)
  expect(activeTrackIndex(tracks, 'playlist:7', { uid: 'restored', track: b })).toBe(1)
})
