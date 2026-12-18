// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRouter, RouterContextProvider } from '@tanstack/react-router'
import { Window } from 'happy-dom'
import { act, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import type { Notice } from '../src/lib/api'

export const notice = (id: number, fields: Partial<Notice> = {}): Notice => ({
  id, kind: 'AIRED', priority: true, title: `Notice ${id}`, body: null, image: null, link: null,
  createdAt: Math.floor(Date.now() / 1000), expiresAt: null, readAt: null, actor: null, ...fields,
})

export function notificationView(element: ReactNode) {
  const win = new Window()
  const globals = { window: win, document: win.document, ResizeObserver: win.ResizeObserver, matchMedia: win.matchMedia.bind(win), IS_REACT_ACT_ENVIRONMENT: true }
  const original = Object.fromEntries(Object.keys(globals).map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)]))
  for (const [key, value] of Object.entries(globals)) Object.defineProperty(globalThis, key, { configurable: true, writable: true, value })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity, gcTime: Infinity } } })
  client.setQueryData(['auth'], { server: { clips: false } })
  const router = createRouter({ routeTree: createRootRoute(), history: createMemoryHistory({ initialEntries: ['/'] }), isServer: true })
  const container = win.document.body.appendChild(win.document.createElement('div'))
  const root = createRoot(container as unknown as HTMLElement)
  return {
    client,
    document: win.document,
    mount: () => act(() => root.render(<QueryClientProvider client={client}><RouterContextProvider router={router}>{element}</RouterContextProvider></QueryClientProvider>)),
    async close() {
      await act(() => root.unmount())
      client.clear()
      for (const [key, descriptor] of Object.entries(original)) {
        if (descriptor) Object.defineProperty(globalThis, key, descriptor)
        else Reflect.deleteProperty(globalThis, key)
      }
      await win.close()
    },
  }
}
