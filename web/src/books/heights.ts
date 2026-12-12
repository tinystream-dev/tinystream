// SPDX-License-Identifier: AGPL-3.0-or-later

import { type BookDocument, lengthOf } from '@tinystream/shared/books'

export type Window = { from: number; to: number }

/** Screens of text kept laid out above the reading line, and below it. */
const BEHIND = 1.5
const AHEAD = 3

/**
 * How tall each block is at one text size and column width: as measured once it's been on screen,
 * guessed from its length (and how far off the guesses have run) until then.
 */
export function heightsOf(doc: BookDocument, em: number, width: number, viewport: () => number) {
  const n = doc.blocks.length
  const sizes = new Float64Array(n)
  const known = new Uint8Array(n)
  const perLine = Math.max(12, width / (em * 0.5))
  let measured = 0
  let guessed = 0
  const rough = (i: number) => {
    const b = doc.blocks[i]
    if (b.k === 'img') return viewport() * 0.5
    if (b.k === 'hr') return em * 3.5
    const scale = b.k === 'h' ? 1.4 : 1
    return Math.ceil((lengthOf(doc, i) * scale) / perLine) * em * 1.75 * scale + em * 0.9
  }
  // A guess is kept once made, so the space it stands for doesn't change under the reader.
  const of = (i: number) => sizes[i] || (sizes[i] = rough(i) * (guessed > 0 ? measured / guessed : 1))
  const learn = (i: number, h: number) => {
    if (!known[i] && doc.blocks[i].k !== 'img') {
      measured += h
      guessed += rough(i)
    }
    sizes[i] = h
    known[i] = 1
  }
  const sum = (a: number, b: number) => {
    let s = 0
    for (let i = a; i < b; i++) s += of(i)
    return s
  }
  /** The window to lay out with block `i` on the reading line. */
  const around = (i: number): Window => {
    let from = i
    for (let h = 0; from > 0 && h < viewport() * BEHIND; ) h += of(--from)
    let to = i
    for (let h = 0; to < n && h < viewport() * AHEAD; ) h += of(to++)
    return { from, to }
  }
  /** The block `y` pixels down the book, by the sizes known and guessed. */
  const at = (y: number) => {
    let i = 0
    while (i < n - 1 && y >= of(i)) y -= of(i++)
    return i
  }
  return { em, width, of, learn, sum, around, at }
}

export type Heights = ReturnType<typeof heightsOf>
