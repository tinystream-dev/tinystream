// SPDX-License-Identifier: AGPL-3.0-or-later
// Titles opened recently, for the command palette's empty state.

export type Recent = { id: number; title: string; poster: string | null; kind: 'show' | 'movie' }

const KEY = 'cobia.recents'
const LIMIT = 6

function valid(value: unknown): value is Recent {
  if (!value || typeof value !== 'object') return false
  const r = value as Partial<Recent>
  return Number.isSafeInteger(r.id) && typeof r.title === 'string'
    && (r.poster === null || typeof r.poster === 'string')
    && (r.kind === 'show' || r.kind === 'movie')
}

export function recents(): Recent[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]')
    return Array.isArray(stored) ? stored.filter(valid).slice(0, LIMIT) : []
  } catch {
    return []
  }
}

function save(list: Recent[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list))
  } catch {
    // Browsing still works when storage is blocked or full.
  }
}

/** Only the titles submitted for validation can be confirmed missing. */
export function prune(found: Set<number>, submitted: number[]) {
  const list = recents()
  const kept = list.filter((r) => !submitted.includes(r.id) || found.has(r.id))
  if (kept.length !== list.length) save(kept)
  return kept
}

export function remember(r: Recent) {
  const list = [r, ...recents().filter((x) => x.id !== r.id)].slice(0, LIMIT)
  save(list)
}
