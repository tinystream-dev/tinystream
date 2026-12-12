// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { heightsOf } from '../src/books/heights'

test('block offsets and the reading window follow measurements and viewport changes', () => {
  let height = 50
  const blocks = Array.from({ length: 10 }, (_, at) => ({ k: 'p' as const, at }))
  const sizes = heightsOf({ blocks, chapters: [], length: 10 }, 16, 300, () => height)
  for (let i = 0; i < blocks.length; i++) sizes.learn(i, 50)
  expect(sizes.around(4)).toEqual({ from: 2, to: 7 })
  expect(sizes.at(199)).toBe(3)
  expect(sizes.at(200)).toBe(4)
  sizes.learn(2, 100)
  expect(sizes.at(200)).toBe(3)
  expect(sizes.sum(0, 4)).toBe(250)
  height = 500
  expect(sizes.around(4)).toEqual({ from: 0, to: 10 })
})
