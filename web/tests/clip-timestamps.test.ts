// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { stamp } from '../src/lib/clips'

test('clip timestamps carry rounded tenths into the next minute', () => {
  expect([59.94, 59.96, 119.99, 3599.99, 60.06, -1].map(stamp)).toEqual([
    '0:59.9',
    '1:00.0',
    '2:00.0',
    '60:00.0',
    '1:00.1',
    '0:00.0',
  ])
})
