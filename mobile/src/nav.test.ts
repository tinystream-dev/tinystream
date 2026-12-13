// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'

mock.module('react-native', () => ({ Linking: {} }))
mock.module('./components/Feedback', () => ({ ask: mock(), toastError: mock() }))
mock.module('expo-router', () => ({ useRouter: () => null }))
mock.module('expo-router/react-navigation', () => ({ NavigationContext: null }))
const { place, tabOf } = await import('./nav')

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
