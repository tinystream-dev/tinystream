// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { QueryClient, QueryObserver } from '@tanstack/react-query'
import { onArrival as onMobileArrival, receive as receiveMobile } from '../../mobile/src/notifications'
import { type Inbox, onArrival as onWebArrival, receive as receiveWeb } from '../src/lib/notifications'

const key = ['notifications']
const retention = 200

function notice(id: number, readAt: number | null = null): Inbox['items'][number] {
  return { id, readAt, kind: 'READY', priority: false, title: 'Ready', body: null, image: null, link: null, createdAt: 1, expiresAt: null, actor: null }
}

for (const [platform, receive, onArrival] of [['web', receiveWeb, onWebArrival], ['Android', receiveMobile, onMobileArrival]] as const) {
  test.each(['read', 'unread', 'unseen unread'] as const)(`${platform} live inbox matches refresh when the evicted row was %s`, async (evicted) => {
    const oldestWasRead = evicted === 'read'
    const visible = evicted === 'unseen unread' ? 60 : retention
    const client = new QueryClient()
    const previous = {
      items: Array.from({ length: visible }, (_, i) => notice(retention - i, i === retention - 1 && oldestWasRead ? 1 : null)),
      unread: oldestWasRead ? retention - 1 : retention,
    }
    const incoming = notice(retention + 1)
    const retained = { items: [incoming, ...previous.items.slice(0, visible - 1)], unread: retention }
    client.setQueryData(key, previous)
    const observer = new QueryObserver(client, { queryKey: key, queryFn: async () => retained, staleTime: Infinity })
    const stop = observer.subscribe(() => {})
    try {
      await receive(client, incoming)
      expect(observer.getCurrentResult().data).toEqual(retained)
      expect((await observer.refetch()).data).toEqual(retained)
    } finally {
      stop()
      client.clear()
    }
  })

  test(`${platform} reconciles an arrival during the first inbox fetch`, async () => {
    const client = new QueryClient()
    const incoming = notice(1)
    const retained = { items: [incoming], unread: 1 }
    const first = Promise.withResolvers<Inbox>()
    const arrivals: number[] = []
    const unsubscribe = onArrival((n) => arrivals.push(n.id))
    let requests = 0
    const observer = new QueryObserver(client, {
      queryKey: key,
      queryFn: async () => (requests++ === 0 ? first.promise : retained),
    })
    const stop = observer.subscribe(() => {})
    try {
      const updated = receive(client, incoming)
      expect(arrivals).toEqual([incoming.id])
      first.resolve({ items: [], unread: 0 })
      await updated
      expect(observer.getCurrentResult().data).toEqual(retained)
    } finally {
      unsubscribe()
      stop()
      client.clear()
    }
  })
}
