// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryObserver } from '@tanstack/react-query'
import { expect, test } from 'bun:test'
import { clipLoadState } from '../src/lib/clips'

test('a failed gallery query shows a retryable error for the same filters', async () => {
  const client = new QueryClient()
  const filters = ['clips', 'sent', 'clips', 7]
  let calls = 0
  const query = new QueryObserver(client, {
    queryKey: filters,
    queryFn: ({ queryKey }) => {
      expect(queryKey).toEqual(filters)
      if (++calls === 1) throw new Error('Temporary error')
      return { clips: [] }
    },
    retry: false,
  })
  expect(clipLoadState(query.getCurrentResult().data, query.getCurrentResult().isError)).toBe('pending')
  const failed = await query.refetch()
  expect(clipLoadState(failed.data, failed.isError)).toBe('error')
  const recovered = await query.refetch()
  expect(clipLoadState(recovered.data, recovered.isError)).toBe('ready')
  expect(calls).toBe(2)
})

test('failed clip details can reload while a successful null result means the clip is missing', async () => {
  const client = new QueryClient()
  let fail = true
  const query = (id: number) => new QueryObserver(client, {
    queryKey: ['clip', id] as const,
    queryFn: ({ queryKey: [, clipId] }) => {
      if (fail) throw new Error('Temporary error')
      return clipId === 31 ? { id: clipId } : null
    },
    retry: false,
  })
  const known = query(31)
  const failed = await known.refetch()
  expect(clipLoadState(failed.data, failed.isError)).toBe('error')
  fail = false
  const recovered = await known.refetch()
  expect(clipLoadState(recovered.data, recovered.isError)).toBe('ready')
  expect(recovered.data).toEqual({ id: 31 })
  const absent = await query(99).refetch()
  expect(clipLoadState(absent.data, absent.isError)).toBe('missing')
})
