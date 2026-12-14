// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { buildSchema, graphql } from 'graphql'
import { InboxDocument as mobileInbox } from '../../mobile/src/gql/graphql'
import { InboxDocument as webInbox } from '../src/gql/graphql'

const schema = buildSchema(await Bun.file(new URL('../../packages/shared/schema.graphql', import.meta.url)).text())

for (const [platform, query] of [['web', webInbox], ['Android', mobileInbox]] as const) {
  test.each([61, 200])(`${platform} inbox can show the oldest unread notification at position %i`, async (count) => {
    const retained = Array.from({ length: count }, (_, i) => ({
      id: count - i, readAt: i === count - 1 ? null : 1, title: 'Ready', createdAt: 1, priority: false, kind: 'READY',
    }))
    const result = await graphql({
      schema,
      source: query.toString(),
      rootValue: { notifications: ({ limit }: { limit: number }) => ({ items: retained.slice(0, limit), unread: 1 }) },
    })
    expect(result.errors).toBeUndefined()
    expect(result.data?.notifications).toMatchObject({ unread: 1 })
    const inbox = result.data?.notifications as { items: { id: number; readAt: number | null }[] }
    expect(inbox.items).toHaveLength(count)
    expect(inbox.items.at(-1)).toMatchObject({ id: 1, readAt: null })
  })
}
