// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'

const storage = new Map<string, unknown>()
mock.module('./storage', () => ({
  read: (key: string) => storage.get(key),
  write: (key: string, value: unknown) => storage.set(key, value),
}))
const { prune, recents, remember } = await import('./recents')

test('a late validation removes missing titles but keeps titles opened after the request', async () => {
  const title = (id: number) => ({ id, title: String(id), poster: null, kind: 'movie' as const })
  remember('server', title(3))
  remember('server', title(1))
  const ids = recents('server').map((r) => r.id)
  const response = Promise.resolve(new Set([1])).then((found) => prune('server', ids, found))
  remember('server', title(2))

  expect(await response).toEqual([title(2), title(1)])
  expect(recents('server')).toEqual([title(2), title(1)])
})
