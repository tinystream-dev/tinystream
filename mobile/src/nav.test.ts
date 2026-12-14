// SPDX-License-Identifier: AGPL-3.0-or-later

import * as query from '@tanstack/react-query'
import { expect, mock, spyOn, test } from 'bun:test'
import * as React from 'react'
import type { Toast } from './components/Feedback'
import type { Inbox } from './notifications'
import type { Notice } from './queries'
import './mockReactNative'

const toast = mock((_toast: Omit<Toast, 'id'>) => 1)
mock.module('./components/Feedback', () => ({ ask: mock(), toast, toastError: mock() }))
mock.module('expo-router', () => ({ useRouter: () => null }))
mock.module('expo-router/react-navigation', () => ({ NavigationContext: null }))
const nav = await import('./nav')
const { place, tabOf } = nav

test('web links land on the app’s screens', () => {
  expect(place('/title/12')).toEqual({ path: 'title/12' })
  expect(place('/watch/7')).toEqual({ path: 'watch/7', root: true })
  expect(place('/library/My%20Anime')).toEqual({ tab: '(library)', path: 'library?name=My%20Anime' })
  expect(place('/library/Novels/series/86%E2%80%94EIGHTY-SIX')).toEqual({ path: 'series?library=Novels&name=86%E2%80%94EIGHTY-SIX' })
  expect(place('/settings?tab=users')).toEqual({ tab: '(profile)', path: 'settings/users' })
  expect(place('/requests')).toEqual({ path: 'requests' })
})

test('invitations keep the room path for the browser', () => {
  expect(place('/listen/Ab9-_')).toEqual({ path: 'listen/Ab9-_', room: 'Listen together' })
  expect(place('/together/abc')).toEqual({ path: 'together/abc', room: 'Watch together' })
  expect(place('/listen/')).toBeNull()
  expect(place('/together/a/b')).toBeNull()
  expect(place('/listen/a%2Fb')).toBeNull()
})

test('screens know their tab', () => {
  expect(tabOf(['(tabs)', '(search)', 'title', '[id]'])).toBe('(search)')
  expect(tabOf(['watch'])).toBe('(home)')
})

test('notification links keep only the destination’s anchor', () => {
  expect(place('/clips?clip=42&tab=mine')).toEqual({ path: 'clips?clip=42' })
  expect(place('/read/3?quote=8&t=13')).toEqual({ path: 'read/3?quote=8', root: true })
  expect(place('/watch/7?t=12.5')).toEqual({ path: 'watch/7?t=12.5', root: true })
  expect(place('/watch/7?t=0')).toEqual({ path: 'watch/7?t=0', root: true })
  expect(place('/clips')).toEqual({ path: 'clips' })
  expect(place('/read/3?quote=')).toEqual({ path: 'read/3', root: true })
})


test('opening a foreground toast marks only that notice as read', async () => {
  mock.module('./music/context', () => ({ useMusic: () => ({}) }))
  const { LiveUpdates } = await import('./components/LiveUpdates')
  const { MarkRead } = await import('./notifications')
  const queries = await import('./queries')
  const session = await import('./session')
  const client = new query.QueryClient()
  client.setQueryData(['notifications'], { items: [], unread: 0 })
  const request = mock(async (_document: unknown, _variables: unknown) => ({}))
  const subscribe = mock((_document: unknown, _variables: unknown, _onData: (data: { events: { __typename: string; notification: Notice } }) => void) => () => {})
  const follow = mock((_link: string | null | undefined) => true)
  const mutations: Promise<unknown>[] = []
  const stubs = [
    spyOn(React, 'useEffect').mockImplementation((effect) => { effect() }),
    spyOn(React, 'useRef').mockImplementation((current) => ({ current })),
    spyOn(query, 'useQueryClient').mockReturnValue(client),
    spyOn(query, 'useMutation').mockImplementation(((options: query.UseMutationOptions<unknown, Error, number[] | undefined>) => {
      const observer = new query.MutationObserver(client, options)
      return { ...observer.getCurrentResult(), mutate: (ids?: number[]) => { mutations.push(observer.mutate(ids)) }, mutateAsync: observer.mutate }
    }) as typeof query.useMutation),
    spyOn(session, 'useApi').mockReturnValue({ request, subscribe } as unknown as ReturnType<typeof session.useApi>),
    spyOn(queries, 'useMe').mockReturnValue({} as ReturnType<typeof queries.useMe>),
    spyOn(nav, 'useFollow').mockReturnValue(follow),
  ]
  const arrive = (id: number) => subscribe.mock.calls[0][2]({ events: { __typename: 'NotificationReceived', notification: {
    id, kind: 'AIRED', priority: true, title: 'New episode', link: `/title/${id}`, body: null, image: null, actor: null, expiresAt: null, readAt: null, createdAt: 1,
  } } })
  try {
    LiveUpdates()
    arrive(1)
    arrive(2)
    expect(request).not.toHaveBeenCalled()
    toast.mock.calls[1][0].onPress?.()
    await Promise.all(mutations)
    expect(follow.mock.calls).toEqual([['/title/2']])
    expect(request).toHaveBeenCalledTimes(1)
    expect(request).toHaveBeenCalledWith(MarkRead, { ids: [2] })
    const inbox = client.getQueryData<Inbox>(['notifications'])!
    expect(inbox.unread).toBe(1)
    expect(inbox.items.filter((n) => n.readAt == null).map((n) => n.id)).toEqual([1])

    toast.mock.calls[1][0].onPress?.()
    await Promise.all(mutations)
    expect(request).toHaveBeenCalledTimes(1)
  } finally {
    for (const stub of stubs) stub.mockRestore()
    client.clear()
    toast.mockClear()
  }
})
