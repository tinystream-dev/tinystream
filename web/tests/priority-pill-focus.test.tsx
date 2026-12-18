// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { act } from 'react'
import { PriorityPill } from '../src/components/Notifications'
import { receive } from '../src/lib/notifications'
import { notice, notificationView } from './notifications-fixture'

test('the last notice and rendering job exit without exposing a focusable live region', async () => {
  const view = notificationView(<PriorityPill />)
  const pill = () => view.document.querySelector('[role="status"]')!
  const update = (fn: () => void) => act(async () => { fn(); await Bun.sleep(5) })
  try {
    view.client.setQueryData(['notifications'], { items: [notice(1)], unread: 1 })
    await view.mount()
    expect(pill().textContent).toContain('Notice 1')
    expect(pill().hasAttribute('inert')).toBe(false)

    await update(() => view.client.setQueryData(['notifications'], { items: [], unread: 0 }))
    expect(pill().querySelector('button')?.textContent).toContain('Notice 1')
    expect(pill().hasAttribute('inert')).toBe(true)

    await update(() => {
      view.client.setQueryData(['auth'], { server: { clips: true } })
      view.client.setQueryData(['clips', 'rendering'], { clips: [{ id: 2, state: 'RENDERING', progress: 0.5, name: 'Clip', source: { name: 'Title' } }] })
    })
    expect(pill().textContent).toContain('Rendering your clip')
    expect(pill().hasAttribute('inert')).toBe(false)

    await update(() => view.client.setQueryData(['clips', 'rendering'], { clips: [] }))
    expect(pill().hasAttribute('inert')).toBe(true)

    await update(() => receive(view.client, notice(3)))
    expect(pill().textContent).toContain('Notice 3')
    expect(pill().hasAttribute('inert')).toBe(false)
  } finally {
    await view.close()
  }
})
