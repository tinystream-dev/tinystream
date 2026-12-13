// SPDX-License-Identifier: AGPL-3.0-or-later

import { type BookDocument, chars } from '@cobia/shared/books'

type Match = { position: number; before: string; hit: string; after: string }

export function findMatches(doc: BookDocument, query: string, limit: number) {
  const matches: Match[] = []
  const term = query.trim()
  if (!term) return matches
  const pattern = new RegExp(term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'giu')
  for (const block of doc.blocks) {
    if (!block.s) continue
    const text = block.s.map((s) => s.t).join('')
    let points: string[] | undefined
    let offset = 0
    let previous = 0
    for (const match of text.matchAll(pattern)) {
      points ??= [...text]
      offset += chars(text.slice(previous, match.index))
      previous = match.index
      const end = offset + chars(match[0])
      matches.push({
        position: block.at + offset,
        before: (offset > 36 ? '…' : '') + points.slice(Math.max(0, offset - 36), offset).join(''),
        hit: match[0],
        after: points.slice(end, end + 48).join('') + (end + 48 < points.length ? '…' : ''),
      })
      if (matches.length === limit) return matches
    }
  }
  return matches
}
