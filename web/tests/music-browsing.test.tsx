// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { TrackList } = await import('../src/music/components')
const { Route: albumRoute } = await import('../src/routes/album.$id')
const { Route: artistRoute } = await import('../src/routes/artist.$id')
const { Route: libraryRoute } = await import('../src/routes/library.$name')

const track = (id: number, albumId: number | null = 1, album = 'Record') => ({
  id, albumId, album, title: `Song ${id}`, artist: 'Performer', artists: [], cover: null, starred: false,
  duration: 180, codec: 'flac', lossless: true, bitDepth: 16, sampleRate: 44100, bitrate: null,
  disc: null, number: null,
})
const album = (id: number) => ({
  id, name: `Record ${id}`, artist: 'Performer', artists: [], cover: null, starred: false,
  compilation: false, releaseTypes: [], genres: [], labels: [], discTitles: [],
  trackCount: 1, duration: 180, tracks: [track(id)],
})
const artist = { id: 1, name: 'Performer', albums: [], appearsOn: [], topTracks: [], albumCount: 0, trackCount: 0 }

type Variables = { library: string; query?: string; sort?: string; offset?: number; limit?: number }
type PendingRequest = { variables: Variables; resolve: (data: unknown) => void; reject: (error: Error) => void }
let browser: Window
let root: Root
let queryClient: QueryClient
let requests: Map<string, PendingRequest[]>
let restoreGlobals: () => void

beforeEach(async () => {
  notifyManager.setScheduler(queueMicrotask)
  browser = new Window()
  requests = new Map()
  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    document: browser.document,
    ResizeObserver: browser.ResizeObserver,
    scrollTo: browser.scrollTo.bind(browser),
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
    const operation = /^\s*query (\w+)/.exec(query)?.[1]
    if (!operation) throw new Error('Expected a GraphQL query')
    const pending = requests.get(operation) ?? []
    requests.set(operation, pending)
    return new Promise((resolve, reject) => {
      pending.push({ variables, resolve: (data) => resolve(Response.json({ data })), reject })
    })
  })

  const { createRoot } = await import('react-dom/client')
  root = createRoot(browser.document.body as unknown as HTMLElement)
})

afterEach(async () => {
  await act(() => root.unmount())
  queryClient.clear()
  notifyManager.setScheduler((callback) => setTimeout(callback, 0))
  mock.restore()
  restoreGlobals()
  await browser.close()
})

async function mount(path: string) {
  const rootRoute = createRootRoute()
  queryClient.setQueryData(['libraries'], ['Music', 'Other'].map((name) => ({ name, kind: 'MUSIC', albumCount: 5001, trackCount: 301 })))
  const routeTree = rootRoute.addChildren([
    albumRoute.update({ getParentRoute: () => rootRoute, path: '/album/$id' } as never),
    artistRoute.update({ getParentRoute: () => rootRoute, path: '/artist/$id' } as never),
    libraryRoute.update({ getParentRoute: () => rootRoute, path: '/library/$name' } as never),
    createRoute({
      getParentRoute: () => rootRoute,
      path: '/rows',
      component: () => <TrackList tracks={[track(1, null), track(2, 1, ''), track(3)]} showAlbum />,
    }),
  ])
  const history = createMemoryHistory({ initialEntries: [path] })
  const router = createRouter({ routeTree, history, isServer: false })
  await router.load()
  await act(() => root.render(<QueryClientProvider client={queryClient}><RouterProvider router={router} /></QueryClientProvider>))
  return history
}

const pageText = () => browser.document.body.textContent
const button = (label: string) => Array.from(browser.document.querySelectorAll('button')).find((el) => el.textContent?.trim() === label)
const rows = () => Array.from(browser.document.querySelectorAll('[role="listitem"]'))
const click = (label: string) => act(async () => {
  const el = button(label)
  expect(el).toBeDefined()
  el!.click()
})
const typeSong = (value: string) => act(async () => {
  const input = browser.document.querySelector('input[placeholder="Find a song"]')!
  Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
  input.dispatchEvent(new browser.Event('input', { bubbles: true }))
})
const pending = (operation: string) => {
  const request = requests.get(operation)?.at(-1)
  expect(request).toBeDefined()
  return request!
}
const respond = (operation: string, data: unknown) => act(async () => pending(operation).resolve(data))
const fail = (operation: string) => act(async () => pending(operation).reject(new Error('Offline')))

for (const { kind, operation, details } of [
  { kind: 'album', operation: 'Album', details: album(1) },
  { kind: 'artist', operation: 'Artist', details: artist },
]) {
  test(`${kind} detail retries an initial load failure and recognizes a successful null`, async () => {
    await mount(`/${kind}/1`)
    await fail(operation)
    expect(pageText()).toContain(`Couldn't load this ${kind}`)
    expect(pageText()).not.toContain("isn't here anymore")
    await click('Try again')
    await respond(operation, { [kind]: null })
    expect(pageText()).toContain(`This ${kind} isn't here anymore`)
    expect(button('Try again')).toBeUndefined()
  })

  test(`${kind} detail remains visible after a failed background refresh`, async () => {
    await mount(`/${kind}/1`)
    await respond(operation, { [kind]: details })
    expect(browser.document.querySelector('h1')?.textContent).toBe(details.name)
    await act(async () => { void queryClient.invalidateQueries({ queryKey: ['music', kind, 1] }) })
    await fail(operation)
    expect(browser.document.querySelector('h1')?.textContent).toBe(details.name)
    expect(button('Try again')).toBeUndefined()
  })
}

test('songs hide old rows during a slow search and restore browse results on clear', async () => {
  await mount('/library/Music')
  await click('Songs')
  await respond('LibrarySongs', { songs: [track(42)] })
  expect(rows()[0]?.textContent).toContain('Song 42')

  await typeSong('slow search')
  expect(pending('LibrarySongs').variables.query).toBe('slow search')
  expect(rows()).toHaveLength(0)
  expect(browser.document.querySelector('[role="status"]')?.textContent).toBe('Searching songs…')

  await respond('LibrarySongs', { songs: [track(99)] })
  expect(rows()[0]?.textContent).toContain('Song 99')
  await typeSong('')
  expect(rows()[0]?.textContent).toContain('Song 42')
  expect(pageText()).not.toContain('Song 99')
})

test('clearing a search shows loading while the browse request is still pending', async () => {
  await mount('/library/Music')
  await click('Songs')
  const browse = pending('LibrarySongs')
  await typeSong('search')
  await respond('LibrarySongs', { songs: [track(99)] })
  expect(rows()[0]?.textContent).toContain('Song 99')

  await typeSong('')
  expect(rows()).toHaveLength(0)
  expect(browser.document.querySelector('[role="status"]')?.textContent).toBe('Loading songs…')
  await act(async () => browse.resolve({ songs: [track(42)] }))
  expect(rows()[0]?.textContent).toContain('Song 42')
})

test('track rows link only labeled albums with an ID', async () => {
  await mount('/rows')
  const [unlinked, unlabeled, linked] = rows()
  expect(unlinked?.textContent).toContain('Performer · Record')
  expect(unlinked?.querySelector('a')?.getAttribute('href')).toBeUndefined()
  expect(unlabeled?.textContent).not.toContain(' · ')
  expect(linked?.querySelector('a')?.getAttribute('href')).toBe('/album/1')
})

async function servePage(operation: 'LibraryAlbums' | 'LibrarySongs', total: number) {
  const field = operation === 'LibraryAlbums' ? 'albums' : 'songs'
  const { offset = 0, limit = field === 'albums' ? 5000 : 300 } = pending(operation).variables
  const count = Math.min(total - offset, limit)
  await respond(operation, { [field]: Array.from({ length: count }, (_, i) => field === 'albums' ? album(offset + i + 1) : track(offset + i + 1)) })
  return { offset, limit }
}

test('albums can browse past 5000 and reset after sort or library changes', async () => {
  const history = await mount('/library/Music')
  for (let expectedOffset = 0; expectedOffset < 5001;) {
    const { offset, limit } = await servePage('LibraryAlbums', 5001)
    expect(offset).toBe(expectedOffset)
    expect(limit).toBeGreaterThan(1)
    expectedOffset += limit - 1
    if (expectedOffset < 5001) await click('Next')
  }
  expect(browser.document.querySelector('a[aria-label="Record 5001"]')?.getAttribute('href')).toBe('/album/5001')
  expect(button('Next')?.disabled).toBe(true)
  await click('Year')
  expect(pending('LibraryAlbums').variables).toMatchObject({ library: 'Music', sort: 'YEAR', offset: 0 })
  const { limit } = await servePage('LibraryAlbums', 5001)
  await click('Next')
  expect(pending('LibraryAlbums').variables.offset).toBe(limit - 1)
  await act(async () => history.push('/library/Other'))
  expect(pending('LibraryAlbums').variables).toMatchObject({ library: 'Other', sort: 'NAME', offset: 0 })
}, 30_000)

test('broad song searches can reach song 301 and clearing restarts browsing', async () => {
  await mount('/library/Music')
  await click('Songs')
  await respond('LibrarySongs', { songs: [track(42)] })
  await typeSong('Song')
  await servePage('LibrarySongs', 301)
  expect(pageText()).not.toContain('Song 301')
  const end = browser.document.querySelector('nav[aria-label="Song pages at end of results"]')
  const next = Array.from(end?.querySelectorAll('button') ?? []).find((el) => el.textContent === 'Next')
  expect(next?.disabled).toBe(false)
  await act(async () => next!.click())
  expect(browser.document.activeElement?.getAttribute('aria-label')).toBe('Song pages')
  expect(pending('LibrarySongs').variables).toMatchObject({ query: 'Song', offset: 300 })
  await servePage('LibrarySongs', 301)
  expect(rows()[0]?.textContent).toContain('Song 301')
  expect(button('Next')?.disabled).toBe(true)
  await click('Previous')
  expect(rows()[0]?.textContent).toContain('Song 1')
  await click('Next')
  await typeSong('New term')
  expect(pending('LibrarySongs').variables).toMatchObject({ query: 'New term', offset: 0 })
  expect(rows()).toHaveLength(0)
  await typeSong('')
  expect(rows()[0]?.textContent).toContain('Song 42')
  expect(button('Previous')?.disabled ?? true).toBe(true)
})
