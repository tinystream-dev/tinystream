// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider, notifyManager } from '@tanstack/react-query'
import { RouterProvider, createMemoryHistory, createRootRoute, createRoute, createRouter } from '@tanstack/react-router'
import { Window } from 'happy-dom'
import { act, type ReactNode, useState } from 'react'
import type { Root } from 'react-dom/client'
import type { MusicTrack } from '../src/music/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { NewPlaylist, TrackMenu } = await import('../src/music/components')

type PendingRequest = { operation: string; variables: unknown; respond: (body: unknown) => void }
let browser: Window
let root: Root
let client: QueryClient
let requests: PendingRequest[]
let restoreGlobals: () => void

beforeEach(async () => {
  browser = new Window()
  requests = []
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  notifyManager.setScheduler(queueMicrotask)
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    scrollTo: browser.scrollTo.bind(browser),
    document: browser.document,
    HTMLElement: browser.HTMLElement,
    HTMLInputElement: browser.HTMLInputElement,
    HTMLTextAreaElement: browser.HTMLTextAreaElement,
    ResizeObserver: browser.ResizeObserver,
  }
  const descriptors = Object.keys(globals).map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
  for (const [key, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, key, { configurable: true, writable: true, value })
  }
  restoreGlobals = () => {
    for (const [key, descriptor] of descriptors) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor)
      else Reflect.deleteProperty(globalThis, key)
    }
  }
  spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
    const { query, variables } = JSON.parse(String(init?.body))
    const operation = /^\s*(?:query|mutation) (\w+)/.exec(query)?.[1]
    if (!operation) throw new Error('Expected a named GraphQL operation')
    return new Promise((resolve) => {
      requests.push({ operation, variables, respond: (body) => resolve(Response.json(body)) })
    })
  })
  const { createRoot } = await import('react-dom/client')
  const container = browser.document.createElement('main')
  browser.document.body.append(container)
  root = createRoot(container as unknown as HTMLElement)
})

afterEach(async () => {
  await act(async () => root.unmount())
  client.clear()
  notifyManager.setScheduler((callback) => setTimeout(callback, 0))
  mock.restore()
  restoreGlobals()
  await browser.close()
})

async function mount(content: ReactNode) {
  const history = createMemoryHistory({ initialEntries: ['/'] })
  const route = createRootRoute()
  const routeTree = route.addChildren([
    createRoute({ getParentRoute: () => route, path: '/', component: () => content }),
    createRoute({ getParentRoute: () => route, path: '/playlist/$id', component: () => <p>Playlist page</p> }),
    createRoute({ getParentRoute: () => route, path: '/settings', component: () => <p>Settings page</p> }),
  ])
  const router = createRouter({ routeTree, history, isServer: false })
  await router.load()
  await act(async () => root.render(<QueryClientProvider client={client}><RouterProvider router={router} /></QueryClientProvider>))
  return router
}

function DialogHost({ onClose }: { onClose: () => void }) {
  const [open, setOpen] = useState(true)
  return open && <NewPlaylist tracks={[]} onClose={() => {
    onClose()
    setOpen(false)
  }} />
}

const input = () => browser.document.querySelector('input[placeholder="Name"]') as InstanceType<Window['HTMLInputElement']>
const form = () => browser.document.querySelector('form') as InstanceType<Window['HTMLFormElement']>
const button = (label: string) => [...browser.document.querySelectorAll('button')].find((el) => el.textContent?.trim() === label || el.getAttribute('aria-label') === label)
const pageText = () => browser.document.body.textContent

async function enterName() {
  await act(async () => {
    Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(input(), 'Road trip')
    input().dispatchEvent(new browser.Event('input', { bubbles: true }))
  })
}

const created = { data: { createPlaylist: { id: 2, name: 'Road trip' } } }
const failed = { errors: [{ message: 'Please try again' }] }

test('double-click and implicit form submission only send one creation while pending', async () => {
  const onClose = mock(() => {})
  const router = await mount(<DialogHost onClose={onClose} />)
  await enterName()

  await act(async () => {
    button('Create')!.click()
    button('Create')!.click()
    // Happy DOM does not implement Enter's implicit form submission.
    form().requestSubmit()
  })
  expect(requests.map(({ operation, variables }) => ({ operation, variables }))).toEqual([
    { operation: 'CreatePlaylist', variables: { name: 'Road trip', tracks: [] } },
  ])
  expect(button('Create')?.disabled).toBe(true)

  await act(async () => requests[0].respond(failed))
  expect(button('Create')?.disabled).toBe(false)
  expect(input().value).toBe('Road trip')

  await act(async () => form().requestSubmit())
  expect(requests).toHaveLength(2)
  await act(async () => requests[1].respond(created))
  expect(onClose).toHaveBeenCalledTimes(1)
  expect(router.history.location.pathname).toBe('/playlist/2')
})

test.each(['dismissed', 'unmounted'])('a %s dialog still refreshes playlists without closing again or navigating', async (exit) => {
  client.setQueryData(['music', 'playlists'], [])
  const onClose = mock(() => {})
  const router = await mount(<DialogHost onClose={onClose} />)
  await enterName()
  await act(async () => button('Create')!.click())

  if (exit === 'dismissed') {
    await act(async () => {
      browser.window.dispatchEvent(new browser.KeyboardEvent('keydown', { key: 'Escape' }))
    })
    expect(browser.document.querySelector('[role="dialog"]')).toBeNull()
  }
  await act(() => router.navigate({ to: '/settings' }))
  await act(async () => requests[0].respond(created))

  expect(client.getQueryState(['music', 'playlists'])?.isInvalidated).toBe(true)
  expect(onClose).toHaveBeenCalledTimes(exit === 'dismissed' ? 1 : 0)
  expect(router.history.location.pathname).toBe('/settings')
})

test('the track menu shows loading and failure, retries in place, and restores owned playlists', async () => {
  const track = { id: 10, albumId: null, artists: [] } as unknown as MusicTrack
  await mount(<TrackMenu tracks={[track]} />)
  await act(async () => button('More')!.click())
  await act(async () => button('Add to playlist')!.click())
  expect(requests[0].operation).toBe('PlaylistNames')
  expect(pageText()).toContain('Loading playlists…')

  await act(async () => requests[0].respond(failed))
  expect(pageText()).toContain('Couldn’t load playlists')
  expect(button('New playlist…')).toBeDefined()
  await act(async () => button('Retry')!.click())
  expect(requests[1].operation).toBe('PlaylistNames')
  expect(pageText()).toContain('Loading playlists…')

  await act(async () => requests[1].respond({ data: { playlists: [
    { id: 4, name: 'Road trip', mine: true },
    { id: 5, name: 'Shared playlist', mine: false },
  ] } }))
  expect(pageText()).not.toContain('Couldn’t load playlists')
  expect(button('Road trip')).toBeDefined()
  expect(button('Shared playlist')).toBeUndefined()

  await act(async () => button('Road trip')!.click())
  expect(requests[2]).toMatchObject({ operation: 'AddToPlaylist', variables: { id: 4, tracks: [10] } })
  await act(async () => requests[2].respond({ data: { addToPlaylist: { id: 4, name: 'Road trip' } } }))

  await act(async () => button('More')!.click())
  await act(async () => button('Add to playlist')!.click())
  await act(async () => requests[3].respond({ data: { playlists: [] } }))
  expect(pageText()).toContain('No playlists you can add to')
  expect(button('Retry')).toBeUndefined()
  expect(button('New playlist…')).toBeDefined()
})
