// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { QueryClient, QueryObserver } from '@tanstack/react-query'
import { invalidatePlayback, refreshLibrary } from '../src/lib/live'

test('a library change refetches the mounted title even when its cached data is fresh', async () => {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } })
  client.setQueryData(['item', 1], ['episode 1'])
  const observer = new QueryObserver(client, { queryKey: ['item', 1], queryFn: async () => ['episode 1', 'episode 2'] })
  const stop = observer.subscribe(() => {})
  await refreshLibrary(client, 'Shows')
  expect(observer.getCurrentResult().data).toEqual(['episode 1', 'episode 2'])
  stop()
  client.clear()
})

test('reconciliation after a connection gap refetches active data', async () => {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } })
  client.setQueryData(['library', 'Shows'], ['old'])
  const observer = new QueryObserver(client, { queryKey: ['library', 'Shows'], queryFn: async () => ['new'] })
  const stop = observer.subscribe(() => {})
  await client.invalidateQueries()
  expect(observer.getCurrentResult().data).toEqual(['new'])
  stop()
  client.clear()
})

test('invalidatePlayback refetches solo and room playback queries for the video without touching other videos', async () => {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } })
  client.setQueryData(['playback', null, 42], ['old-solo'])
  client.setQueryData(['playback', 'ABCD', 42], ['old-room'])
  client.setQueryData(['playback', null, 99], ['other-video'])

  const solo = new QueryObserver(client, { queryKey: ['playback', null, 42], queryFn: async () => ['new-solo'] })
  const room = new QueryObserver(client, { queryKey: ['playback', 'ABCD', 42], queryFn: async () => ['new-room'] })
  const other = new QueryObserver(client, { queryKey: ['playback', null, 99], queryFn: async () => ['changed-other'] })

  const stopSolo = solo.subscribe(() => {})
  const stopRoom = room.subscribe(() => {})
  const stopOther = other.subscribe(() => {})

  await invalidatePlayback(client, 42)

  expect(solo.getCurrentResult().data).toEqual(['new-solo'])
  expect(room.getCurrentResult().data).toEqual(['new-room'])
  expect(other.getCurrentResult().data).toEqual(['other-video'])

  stopSolo()
  stopRoom()
  stopOther()
  client.clear()
})
