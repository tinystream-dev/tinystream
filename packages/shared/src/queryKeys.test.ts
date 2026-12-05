// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { type QueryKey, invalidate, keys, stale, staleList } from './queryKeys'

test('a key starts with its family, so refreshing the family reaches it', () => {
  expect(keys.music()).toEqual(['music'])
  expect(keys.music('album', 7)).toEqual(['music', 'album', 7])
  expect(keys.item(3)).toEqual(['item', 3])
})

test('a watched title refreshes itself, or every title without one', () => {
  expect(stale.watched(3)).toEqual([['item', 3], ['home'], ['library']])
  expect(stale.watched()).toEqual([['item'], ['home'], ['library']])
})

test('each changed list names what goes stale, and notifications refresh their own way', () => {
  expect(staleList('DOWNLOADS')).toEqual(stale.downloads)
  expect(staleList('USERS')).toContainEqual(['permission-defaults'])
  expect(staleList('NOTIFICATIONS')).toEqual([])
})

test('invalidate asks for every key', async () => {
  const asked: QueryKey[] = []
  await invalidate({ invalidateQueries: async ({ queryKey }) => void asked.push(queryKey) }, stale.config)
  expect(asked).toEqual([['auth'], ['settings'], ['libraries']])
})
