// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient } from '@tanstack/react-query'
import { expect, test } from 'bun:test'
import { type Notice, receive } from '../src/lib/notifications'

test.each([
  ['/clips?clip=2#preview', '/clips?clip=2#preview'],
  ['https://cobia.example/clips', null],
  ['//other.example/clips', null],
  ['/\\other.example/clips', null],
  ['/clips/..//other.example', null],
  ['javascript:void(0)', null],
])('marks a desktop notice read and checks its destination (%s)', async (link, destination) => {
  let click: (() => Promise<void>) | undefined
  const globals = {
    document: { hidden: true },
    window: { focus() {}, location: { origin: 'https://cobia.example' } },
    localStorage: { getItem: () => null },
    Notification: class {
      static permission = 'granted'
      set onclick(handler: () => Promise<void>) { click = handler }
    },
    fetch: globalThis.fetch,
  }
  const previous = Object.entries(globals).map(([name]) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const qc = new QueryClient()
  const key = ['notifications']
  const notice: Notice = {
    id: 2, kind: 'INVITE', priority: true, title: 'Invitation', body: null, image: null, link,
    createdAt: 1, expiresAt: null, readAt: null, actor: null,
  }
  qc.setQueryData(key, { items: [], unread: 0 })
  const read = { items: [{ ...notice, readAt: 2 }], unread: 0 }
  const pending = Promise.withResolvers<Response>()
  globalThis.fetch = (() => pending.promise) as typeof fetch
  const visited: string[] = []
  try {
    receive(qc, notice, async (href) => {
      expect(qc.getQueryData(key)).toEqual(read)
      visited.push(href)
    })
    const clicked = click!()
    expect(visited).toEqual([])
    pending.resolve(Response.json({ data: { markNotificationsRead: read } }))
    await clicked
    expect(qc.getQueryData(key)).toEqual(read)
    expect(visited).toEqual(destination ? [destination] : [])
  } finally {
    qc.clear()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
