// SPDX-License-Identifier: AGPL-3.0-or-later

import { type BookDocument, positionOf } from '@tinystream/shared/books'

/** How many blocks are added at an end at a time, and the most kept at once. */
export const STEP = 30
const KEEP = 150

/** Each block's place in the scroll, in content coordinates, as it's laid out. */
export type Layouts = Map<number, { y: number; h: number }>

/** The blocks there are (from `lo` up to `hi`). */
export type Stretch = { lo: number; hi: number }

type Viewport = { height: number; content: number }

export function readingPosition(doc: BookDocument, layouts: Layouts, stretch: Stretch, { height, content }: Viewport, offset: number, line: number) {
  if (stretch.hi === doc.blocks.length && height > 0 && offset + height >= content - 4 && offset > 0) return doc.length
  const y = offset + line
  let best = -1
  for (const [i, l] of layouts) if (l.y <= y && y < l.y + l.h && (best < 0 || i < best)) best = i
  if (best < 0) return null
  const l = layouts.get(best)!
  return positionOf(doc, best, (y - l.y) / l.h)
}

export function grow({ lo, hi }: Stretch, { height, content }: Viewport, offset: number, count: number): Stretch | null {
  if (offset < height * 1.5 && lo > 0) {
    const at = Math.max(0, lo - STEP)
    return { lo: at, hi: Math.min(hi, at + KEEP) }
  }
  if (offset + height * 2.5 > content && hi < count) {
    const to = Math.min(count, hi + STEP)
    return { lo: Math.max(lo, to - KEEP), hi: to }
  }
  return null
}
