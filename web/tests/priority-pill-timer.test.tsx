// SPDX-License-Identifier: AGPL-3.0-or-later

import { notifyManager } from '@tanstack/react-query'
import { expect, jest, test } from 'bun:test'
import { act } from 'react'
import { PriorityPill } from '../src/components/Notifications'
import { receive } from '../src/lib/notifications'
import { notice, notificationView } from './notifications-fixture'

test('each priority arrival gets six seconds expanded, even when the pill is open', async () => {
  const view = notificationView(<PriorityPill />)
  const expanded = () => !!view.document.querySelector('[role="status"] button[aria-label="Dismiss"]')
  const advance = (ms: number) => act(async () => { jest.advanceTimersByTime(ms) })
  const arrive = (id: number, priority = true) => act(async () => receive(view.client, notice(id, { priority })))
  notifyManager.setScheduler(queueMicrotask)
  jest.useFakeTimers()
  try {
    view.client.setQueryData(['notifications'], { items: [], unread: 0 })
    await view.mount()

    await arrive(1)
    expect(expanded()).toBe(true)
    await advance(5900)
    await arrive(2)
    await advance(100)
    expect(expanded()).toBe(true)
    expect(view.document.querySelector('[role="status"]')?.textContent).toContain('Notice 2')

    await advance(5800)
    await arrive(3, false)
    await advance(99)
    expect(expanded()).toBe(true)
    await advance(1)
    expect(expanded()).toBe(false)
  } finally {
    await view.close()
    jest.useRealTimers()
    notifyManager.setScheduler((fn) => setTimeout(fn, 0))
  }
})
