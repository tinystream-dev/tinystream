// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { DOUBLE_TAP_MS, tap } from './taps'

test('only two taps on the same side start a skip', () => {
  const right = tap(null, 850, 900, 0)
  const left = tap(null, 50, 900, 0)
  const center = tap(null, 450, 900, 0)
  expect(tap(center, 850, 900, 100).skipping).toBe(false)
  expect(tap(left, 850, 900, 100).skipping).toBe(false)
  expect(tap(center, 450, 900, 100).skipping).toBe(false)
  expect(tap(left, 50, 900, 100)).toMatchObject({ skipping: true, side: -1 })
  expect(tap(right, 850, 900, DOUBLE_TAP_MS).skipping).toBe(false)
  const pair = tap(right, 850, 900, DOUBLE_TAP_MS - 1)
  expect(pair).toMatchObject({ skipping: true, side: 1 })
  expect(tap(pair, 850, 900, pair.t + 500).skipping).toBe(true)
  expect(tap(pair, 50, 900, pair.t + 500).skipping).toBe(false)
})
