// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, spyOn, test } from 'bun:test'
import { act } from 'react'
import { Feedback } from '../src/components/feedback'
import { NotificationsMenu, setInboxOpen } from '../src/components/Notifications'
import { notice, notificationView } from './notifications-fixture'

test('a failed dismissal restores only its row and can be retried from the open inbox', async () => {
  const view = notificationView(<><NotificationsMenu /><Feedback /></>)
  let items = [notice(1), notice(2)]
  const deletes: number[] = []
  const payload = () => ({ items, unread: items.length })
  const fetch = spyOn(globalThis, 'fetch').mockImplementation(async (_resource, init) => {
    const { query, variables } = JSON.parse(String(init?.body))
    if (query.includes('mutation DeleteNotifications')) {
      const id: number = variables.id
      deletes.push(id)
      if (id === 1 && deletes.filter((x) => x === 1).length === 1) return Response.json({ errors: [{ message: 'Delete failed' }] })
      items = items.filter((n) => n.id !== id)
      return Response.json({ data: { deleteNotifications: payload() } })
    }
    return Response.json({ data: { notifications: payload() } })
  })
  const row = (title: string) => [...view.document.querySelectorAll('.fold')].find((r) => r.textContent?.includes(title))
  const remove = (title: string) => row(title)?.querySelector<HTMLButtonElement>('button[aria-label="Remove"]')?.click()
  const wait = () => act(async () => { await Bun.sleep(560) })
  try {
    view.client.setQueryData(['notifications'], payload())
    setInboxOpen(true)
    await view.mount()
    await act(() => { remove('Notice 1'); remove('Notice 2') })
    await wait()
    expect(deletes).toEqual([1, 2])
    expect(row('Notice 1')?.getAttribute('data-gone')).toBeNull()
    expect(row('Notice 2')).toBeUndefined()
    expect(view.document.body.textContent).toContain('Delete failed')
    await act(() => { remove('Notice 1') })
    await wait()
    expect(deletes).toEqual([1, 2, 1])
    expect(view.document.body.textContent).toContain('Nothing yet')
  } finally {
    await act(() => setInboxOpen(false))
    await view.close()
    fetch.mockRestore()
  }
})
