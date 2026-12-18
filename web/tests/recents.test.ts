// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, test } from 'bun:test'
import { prune, recents, remember, type Recent } from '../src/lib/recents'

const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')
const title = (id: number): Recent => ({ id, title: String(id), poster: null, kind: 'movie' })
let raw: string | null

beforeEach(() => {
  raw = null
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: () => raw,
      setItem: (_key: string, value: string) => { raw = value },
    },
  })
})

afterEach(() => {
  if (original) Object.defineProperty(globalThis, 'localStorage', original)
  else Reflect.deleteProperty(globalThis, 'localStorage')
})

test('validation only removes missing titles from the submitted snapshot', () => {
  remember(title(1))
  remember(title(2))
  const submitted = recents().map((r) => r.id)
  remember(title(3))
  expect(prune(new Set([1]), submitted)).toEqual([title(3), title(1)])
  expect(recents()).toEqual([title(3), title(1)])
})

test('malformed storage and invalid entries cannot break the palette', () => {
  for (raw of ['{', 'null', '{}', '42']) expect(recents()).toEqual([])
  raw = JSON.stringify([null, {}, title(1), { ...title(2), id: '2' }, { ...title(3), kind: 'song' },
    { ...title(4), poster: 5 }, { ...title(5), title: null }])
  expect(recents()).toEqual([title(1)])
})

test('blocked storage and quota failures leave history optional', () => {
  remember(title(1))
  localStorage.setItem = () => { throw new DOMException('Full', 'QuotaExceededError') }
  expect(() => remember(title(2))).not.toThrow()
  expect(prune(new Set(), [1])).toEqual([])
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    get() { throw new DOMException('Blocked', 'SecurityError') },
  })
  expect(recents()).toEqual([])
  expect(() => remember(title(2))).not.toThrow()
})

test('recent titles stay unique, newest first, with at most six entries', () => {
  for (let id = 1; id <= 7; id++) remember(title(id))
  remember(title(3))
  expect(recents().map((r) => r.id)).toEqual([3, 7, 6, 5, 4, 2])
})
