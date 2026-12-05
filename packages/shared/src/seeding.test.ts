// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { describeSeeding, seedingPreset } from './seeding'

test('rules are a preset only when they match one exactly', () => {
  expect(seedingPreset({ ratio: 0, time: null, idle: null })).toBe('none')
  expect(seedingPreset({ ratio: 1 })).toBe('ratio')
  expect(seedingPreset({ time: '7days' })).toBe('week')
  expect(seedingPreset({})).toBe('forever')
  expect(seedingPreset({ time: '3days' })).toBeNull()
  expect(seedingPreset({ ratio: 1, idle: '1day' })).toBeNull()
})

test('rules read as a sentence', () => {
  expect(describeSeeding({ ratio: 0, then: 'REMOVE' })).toBe('Torrents stop as soon as they finish.')
  expect(describeSeeding({ ratio: 2, time: '3days', then: 'PAUSE' })).toBe(
    "Torrents seed until ratio 2, or 3days, whichever comes first; then they're paused.",
  )
})
