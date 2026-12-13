// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { type BookDocument, textOf } from '@cobia/shared/books'
import { findMatches } from '../src/books/search'

const doc: BookDocument = {
  length: 19,
  chapters: [],
  blocks: [
    { k: 'img', at: 0, alt: 'a.b' },
    { k: 'p', at: 1, s: [{ t: '📖 A.' }, { t: 'B', f: 1 }, { t: '🌿a.b' }] },
    { k: 'p', at: 10, s: [{ t: 'axb [a.b]' }] },
  ],
}

test('book search returns character positions across spans and after emoji', () => {
  const matches = findMatches(doc, 'a.b', 10)
  expect(matches.map((m) => m.position)).toEqual([3, 7, 15])
  expect(matches[0]).toEqual({ position: 3, before: '📖 ', hit: 'A.B', after: '🌿a.b' })
  for (const m of matches) expect(textOf(doc, m.position, m.position + 3)).toBe(m.hit)
})

test('book search treats punctuation literally and limits results in document order', () => {
  expect(findMatches(doc, '  [a.b] ', 10).map((m) => m.position)).toEqual([14])
  expect(findMatches(doc, 'a.b', 2).map((m) => m.position)).toEqual([3, 7])
  expect(findMatches(doc, '  ', 10)).toEqual([])
  expect(findMatches(doc, 'not found', 10)).toEqual([])
})

test('long snippets truncate without splitting characters', () => {
  const text = '📖'.repeat(60) + 'find' + '🌿'.repeat(60)
  const [match] = findMatches({ length: 124, chapters: [], blocks: [{ k: 'p', at: 0, s: [{ t: text }] }] }, 'find', 1)
  expect(match.before).toBe('…' + '📖'.repeat(36))
  expect(match.after).toBe('🌿'.repeat(48) + '…')
})
