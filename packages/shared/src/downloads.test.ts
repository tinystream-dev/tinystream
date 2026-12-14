// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { bytes, countdown, downloadsForCategory, duration, episodeCode, episodeRange, relative, speed } from './downloads'
import type { Download } from './schema'

test('bulk actions select only eligible downloads in the visible category', () => {
  const downloads: Pick<Download, 'id' | 'category' | 'state'>[] = [
    { id: 1, category: 'EPISODES', state: 'DOWNLOADING' },
    { id: 2, category: 'EPISODES', state: 'SEEDING' },
    { id: 3, category: 'EPISODES', state: 'PAUSED' },
    { id: 4, category: 'MOVIES', state: 'SEEDING' },
    { id: 5, category: 'MOVIES', state: 'PAUSED' },
    { id: 6, category: 'EPISODES', state: 'DONE' },
    { id: 7, category: 'SPECIALS', state: 'FAILED' },
  ]

  const { filtered, runningIds, pausedIds } = downloadsForCategory(downloads, 'EPISODES')
  expect(filtered.map((d) => d.id)).toEqual([1, 2, 3, 6])
  expect(runningIds).toEqual([1, 2])
  expect(pausedIds).toEqual([3])

  expect(downloadsForCategory(downloads, '')).toEqual({ filtered: downloads, runningIds: [1, 2, 4], pausedIds: [3, 5] })
  expect(downloadsForCategory(downloads, 'SPECIALS')).toEqual({ filtered: [downloads[6]], runningIds: [], pausedIds: [] })
  expect(downloadsForCategory(downloads, 'OTHER')).toEqual({ filtered: [], runningIds: [], pausedIds: [] })
})

test('sizes and speeds', () => {
  expect(bytes(null)).toBe('—')
  expect(bytes(512)).toBe('512 B')
  expect(bytes(1_500_000)).toBe('1.5 MB')
  expect(bytes(250_000_000)).toBe('250 MB')
  expect(speed(0)).toBe('0 KB/s')
  expect(speed(2_000_000)).toBe('2.0 MB/s')
})

test('durations', () => {
  expect(duration(45)).toBe('45 s')
  expect(duration(3 * 3600 + 12 * 60)).toBe('3 h 12 min')
  expect(duration(2 * 86400 + 4 * 3600)).toBe('2 d 4 h')
})

test('times from now', () => {
  const now = 1_000_000_000_000
  expect(relative(now / 1000 + 10, now)).toBe('now')
  expect(relative(now / 1000 - 300, now)).toBe('5 min ago')
  expect(countdown(now / 1000 + 90, now)).toBe('in 1:30')
  expect(countdown(now / 1000 - 1, now)).toBe('airing now')
})

test('episode codes', () => {
  expect(episodeCode(1, 2)).toBe('S01E02')
  expect(episodeCode(0, 3)).toBe('Special 3')
})

test('episode ranges count unique episodes across grouped downloads', () => {
  const download = (...numbers: number[]) => ({ episodes: numbers.map((episode) => ({ episode })) })
  expect(episodeRange(1, [download(3), download(3)])).toBe('S01E03')
  expect(episodeRange(1, [download(4), download(3, 4)])).toBe('S01E03–E04')
  expect(episodeRange(1, [download(3), download(5)])).toBe('S01 · 2 episodes')
  expect(episodeRange(0, [download(1), download(2)])).toBe('2 specials')
})
