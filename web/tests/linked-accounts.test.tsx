// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Window } from 'happy-dom'
import { act } from 'react'
import { LinkedAccounts } from '../src/components/LinkedAccounts'

for (const failure of ['offline', 'server']) {
  test(`Unlink reports ${failure} errors and refreshes the list on retry`, async () => {
    const browser = new Window()
    const globals = {
      IS_REACT_ACT_ENVIRONMENT: true,
      window: browser,
      document: browser.document,
      ResizeObserver: browser.ResizeObserver,
    }
    const original = Object.getOwnPropertyDescriptors(globalThis)
    Object.assign(globalThis, globals)
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    notifyManager.setScheduler(queueMicrotask)
    const { createRoot } = await import('react-dom/client')
    const root = createRoot(browser.document.body as unknown as HTMLElement)
    const accounts = ['Alice', 'Bob'].map((identity) => ({ identity, extension: identity.toLowerCase(), extensionName: identity, linkedAt: 1 }))
    let reads = 0
    const attempts: string[] = []
    const fetch = spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
      const { query, variables } = JSON.parse(String(init?.body))
      if (query.includes('query LinkedAccounts')) {
        reads++
        return Response.json({ data: { linkedAccounts: accounts } })
      }
      attempts.push(variables.extension)
      if (attempts.length === 1) {
        if (failure === 'offline') throw new TypeError('Failed to fetch')
        return Response.json({ errors: [{ message: 'Account is busy' }] })
      }
      accounts.shift()
      return Response.json({ data: { unlinkAccount: true } })
    })
    const body = browser.document.body
    const button = () => body.querySelector('button')!
    try {
      await act(async () => root.render(<QueryClientProvider client={client}><LinkedAccounts /></QueryClientProvider>))
      await act(async () => button().click())
      expect(body.textContent).toContain('Alice')
      expect(button().disabled).toBe(false)
      const error = body.querySelector('[role="alert"]')
      expect(button().parentElement?.querySelector('[role="alert"]')).toBe(error)
      expect(body.querySelectorAll('[role="alert"]')).toHaveLength(1)
      expect(error?.textContent).toContain(failure === 'offline' ? 'connection' : 'Account is busy')
      expect(reads).toBe(1)
      await act(async () => button().click())
      expect(attempts).toEqual(['alice', 'alice'])
      expect(reads).toBe(2)
      expect(body.textContent).not.toContain('Alice')
      expect(body.textContent).toContain('Bob')
      expect(body.querySelector('[role="alert"]')).toBeNull()
    } finally {
      await act(() => root.unmount())
      fetch.mockRestore()
      client.clear()
      notifyManager.setScheduler((callback) => setTimeout(callback, 0))
      for (const key of Object.keys(globals)) {
        if (original[key]) Object.defineProperty(globalThis, key, original[key])
        else Reflect.deleteProperty(globalThis, key)
      }
      await browser.close()
    }
  })
}
