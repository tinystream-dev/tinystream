// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { grow, readingPosition } from './blocks'

const viewport = { height: 100, content: 1000 }

test('growing either end caps mounted blocks and respects book boundaries', () => {
  expect(grow({ lo: 30, hi: 180 }, viewport, 0, 200)).toEqual({ lo: 0, hi: 150 })
  expect(grow({ lo: 30, hi: 180 }, viewport, 900, 200)).toEqual({ lo: 50, hi: 200 })
  expect(grow({ lo: 30, hi: 180 }, viewport, 400, 200)).toBeNull()
})

test('progress waits for layout and only finishes on the last stretch', () => {
  const doc = { length: 100, blocks: [{ k: 'p' as const, at: 0 }, { k: 'p' as const, at: 50 }], chapters: [] }
  const layouts = new Map([[0, { y: 0, h: 100 }]])
  const first = { lo: 0, hi: 1 }
  expect(readingPosition(doc, layouts, first, viewport, 0, 50)).toBe(25)
  expect(readingPosition(doc, layouts, first, viewport, 900, 50)).toBeNull()
  expect(readingPosition(doc, layouts, { lo: 0, hi: 2 }, viewport, 900, 50)).toBe(100)
})
