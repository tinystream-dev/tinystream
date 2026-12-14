// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { clearThrough, removeFromInbox } from './notifications'

for (const delay of ['exit animation', 'confirmation prompt']) {
  test(`clearing the inbox preserves an unread arrival during the ${delay}`, async () => {
    const earlier: { id: number; readAt: number | null }[] = [{ id: 1, readAt: 1 }, { id: 2, readAt: 1 }]
    let inbox = { items: earlier, unread: 0 }
    const finish = Promise.withResolvers<void>()

    const clear = clearThrough(inbox.items)
    const removeAfterDelay = finish.promise.then(() => removeFromInbox(inbox, clear))
    const next = { id: 3, readAt: null }
    inbox = { items: [next, ...earlier], unread: 1 }
    finish.resolve()

    expect(clear).toEqual({ throughId: 2 })
    expect(await removeAfterDelay).toEqual({ items: [next], unread: 1 })
  })
}
