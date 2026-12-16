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
