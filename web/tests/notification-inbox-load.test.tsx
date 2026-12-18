// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, spyOn, test } from 'bun:test'
import { act } from 'react'
import { NotificationsMenu, setInboxOpen } from '../src/components/Notifications'
import { notice, notificationView } from './notifications-fixture'

test('an initial inbox failure can be retried, and refresh failures preserve cached notices', async () => {
  const view = notificationView(<NotificationsMenu />)
  let fail = true
  let items = [] as ReturnType<typeof notice>[]
  const fetch = spyOn(globalThis, 'fetch').mockImplementation(async () => fail
    ? Response.json({ errors: [{ message: 'Inbox unavailable' }] })
    : Response.json({ data: { notifications: { items, unread: items.length } } }))
  const content = () => view.document.body.textContent
  const settle = () => act(async () => { await Bun.sleep(5) })
  try {
    setInboxOpen(true)
    await view.mount()
    await settle()
    expect(view.document.querySelector('[role="alert"]')?.textContent).toContain('load notifications')
    expect(content()).not.toContain('Nothing yet')

    fail = false
    const retry = [...view.document.querySelectorAll<HTMLButtonElement>('button')].find((button) => button.textContent === 'Retry')!
    await act(() => retry.click())
    await settle()
    expect(fetch).toHaveBeenCalledTimes(2)
    expect(content()).toContain('Nothing yet')

    items = [notice(1)]
    await act(async () => { await view.client.invalidateQueries({ queryKey: ['notifications'] }) })
    await settle()
    expect(content()).toContain('Notice 1')

    fail = true
    await act(async () => { await view.client.invalidateQueries({ queryKey: ['notifications'] }) })
    await settle()
    expect(content()).toContain('Notice 1')
    expect(view.document.querySelector('[role="alert"]')).toBeNull()
  } finally {
    await act(() => setInboxOpen(false))
    await view.close()
    fetch.mockRestore()
  }
})
