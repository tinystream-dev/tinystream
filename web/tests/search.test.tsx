// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, Outlet, RouterProvider } from '@tanstack/react-router'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import type { User } from '../src/lib/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Shell } = await import('../src/components/Shell')
const { music } = await import('../src/music/player')
const { Route: discoverRoute } = await import('../src/routes/discover')

const user = {
  id: 1,
  username: 'test',
  permissions: { request: true },
} as User

const rootRoute = createRootRoute({ component: () => <Shell user={user}><Outlet /></Shell> })
const routeTree = rootRoute.addChildren([
  createRoute({ getParentRoute: () => rootRoute, path: '/' }),
  createRoute({ getParentRoute: () => rootRoute, path: '/title/$id' }),
  createRoute({ getParentRoute: () => rootRoute, path: '/settings' }),
  discoverRoute.update({ getParentRoute: () => rootRoute, path: '/discover' } as never),
])

const searchResults = (titles: unknown[] = [], tracks: unknown[] = []) => ({
  search: { titles, videos: [] },
  musicSearch: { artists: [], albums: [], tracks },
})
const title = (id: number, name: string) => ({ id, name, kind: 'MOVIE', poster: null })
const track = (id: number, title: string, albumId: number | null) => ({ id, title, albumId, artist: 'Artist', album: 'Album', cover: null })
const mediaResults = {
  addMedia: { hasSources: true, sources: [], errors: [], libraries: [], recommendations: [], shows: [], movies: [], books: [], music: [] },
}

type PendingRequest = { variables: Record<string, unknown>; respond: (response: unknown) => void }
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
  queryClient.setQueryData(['libraries'], [])
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    scrollTo: browser.scrollTo.bind(browser),
    document: browser.document,
    matchMedia: browser.matchMedia.bind(browser),
    ResizeObserver: browser.ResizeObserver,
    HTMLInputElement: browser.HTMLInputElement,
    HTMLTextAreaElement: browser.HTMLTextAreaElement,
    HTMLSelectElement: browser.HTMLSelectElement,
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
    if (operation === 'Inbox') return Response.json({ data: { notifications: { unread: 0, items: [] } } })
    if (operation !== 'Search' && operation !== 'AddMedia' && operation !== 'AlbumTracks') {
      throw new Error(`Unexpected GraphQL operation: ${operation}`)
    }
    const pending = requests.get(operation) ?? []
    requests.set(operation, pending)
    return new Promise((resolve) => {
      pending.push({ variables, respond: (response) => resolve(Response.json(response)) })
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

async function mount(path = '/', downloads = false) {
  queryClient.setQueryData(['auth'], { server: { downloads, clips: false, sources: 1 }, viewer: user })
  const history = createMemoryHistory({ initialEntries: [path] })
  const router = createRouter({ routeTree, history, isServer: false })
  await router.load()
  await act(() => root.render(<QueryClientProvider client={queryClient}><RouterProvider router={router} /></QueryClientProvider>))
  return { router, history }
}

const palette = () => browser.document.querySelector('input[placeholder="Search, or jump anywhere"]') as InstanceType<Window['HTMLInputElement']> | null
const addMediaInput = () => browser.document.querySelector('input[placeholder="Search RSS or Torznab sources"]') as InstanceType<Window['HTMLInputElement']>
const addMediaTerms = () => requests.get('AddMedia')?.map(({ variables }) => variables.query) ?? []
const pageText = () => browser.document.body.textContent
const rows = () => Array.from(browser.document.querySelectorAll('button[data-index]'))
const searchTerms = () => requests.get('Search')?.map(({ variables }) => variables.query) ?? []
const press = (key: string) => act(async () => {
  (palette() ?? browser.document.body).dispatchEvent(new browser.KeyboardEvent('keydown', { key, bubbles: true }))
})
const wait = (ms: number) => act(() => Bun.sleep(ms))
const search = (value: string) => type(palette()!, value)

const setValue = (input: InstanceType<Window['HTMLInputElement']>, value: string) => {
  Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
  input.dispatchEvent(new browser.Event('input', { bubbles: true }))
}

async function type(input: InstanceType<Window['HTMLInputElement']>, value: string) {
  await act(() => setValue(input, value))
}

async function respond(operation: string, index: number, response: unknown) {
  const request = requests.get(operation)?.[index]
  expect(request).toBeDefined()
  await act(async () => request!.respond(response))
}

test.each([[false], [true]])('a new palette term cannot execute stale results (debounce elapsed: %s)', async (elapsed) => {
  const { history } = await mount()
  await press('/')
  await search('Alpha')
  await wait(130)
  expect(searchTerms()).toEqual(['Alpha'])
  await respond('Search', 0, { data: searchResults([title(1, 'Alpha')]) })
  expect(rows()[0]?.textContent).toContain('Alpha')

  await search('Settings')
  if (elapsed) await wait(130)
  expect(searchTerms()).toEqual(elapsed ? ['Alpha', 'Settings'] : ['Alpha'])
  expect(rows().map((row) => row.textContent)).toEqual(['SettingsG S'])
  await press('Enter')
  expect(history.location.pathname).toBe('/settings')
})

test('Arrow Down on an empty pending palette leaves the first incoming result selected', async () => {
  const { history } = await mount()
  await press('/')
  await search('Alpha')
  await wait(130)
  await press('ArrowDown')
  await respond('Search', 0, { data: searchResults([title(1, 'Alpha')]) })
  await press('Enter')
  expect(history.location.pathname).toBe('/title/1')
})

test('the palette keeps the selection in range when the current results shrink', async () => {
  const { history } = await mount()
  await press('/')
  await search('Alpha')
  await wait(130)
  await respond('Search', 0, { data: searchResults([title(1, 'Alpha One'), title(2, 'Alpha Two')]) })
  await press('ArrowDown')
  await act(async () => {
    queryClient.setQueryData(['search', 'Alpha'], { titles: [title(1, 'Alpha One')], videos: [], music: { albums: [], artists: [], tracks: [] } })
  })
  await press('Enter')
  expect(history.location.pathname).toBe('/title/1')
})


test.each([['Unknown'], ['Home']])('a failed palette search for %s can be retried', async (term) => {
  await mount()
  await press('/')
  await search(term)
  await wait(130)
  if (term === 'Unknown') expect(pageText()).toContain('Searching…')
  expect(pageText()).not.toContain('Nothing called')
  await respond('Search', 0, { errors: [{ message: 'Search unavailable' }] })
  expect(rows().map((row) => row.textContent?.trim())).toEqual(term === 'Home' ? ['HomeG H'] : [])
  expect(pageText()).toContain('Search failed')
  expect(pageText()).not.toContain('Nothing called')
  const retry = Array.from(browser.document.querySelectorAll('button')).find((button) => button.textContent === 'Retry')
  expect(retry).toBeDefined()
  await act(async () => retry!.click())
  expect(searchTerms()).toEqual([term, term])
  await respond('Search', 1, { data: searchResults() })
  if (term === 'Unknown') expect(pageText()).toContain('Nothing called “Unknown”')
  expect(pageText()).not.toContain('Search failed')
})

test.each([['Enter'], ['click']])('a palette request via %s updates Add media and cancels an older draft', async (action) => {
  const { history } = await mount('/discover?q=Alpha', true)
  expect(addMediaInput().value).toBe('Alpha')
  expect(addMediaTerms()).toEqual(['Alpha'])
  await type(addMediaInput(), 'Obsolete')

  await press('/')
  await search('Zzz')
  const request = rows().find((row) => row.textContent?.includes('Request “Zzz”'))
  expect(request).toBeDefined()
  if (action === 'click') await act(async () => request!.click())
  else await press('Enter')
  expect(history.location.href).toBe('/discover?q=Zzz')
  expect(!!palette()).toBe(false)
  expect(addMediaInput().value).toBe('Zzz')
  expect(addMediaTerms()).toEqual(['Alpha', 'Zzz'])
  await respond('AddMedia', 1, { data: mediaResults })
  expect(pageText()).toContain('Nothing called “Zzz”')
  await wait(370)
  expect(history.location.href).toBe('/discover?q=Zzz')
  expect(addMediaTerms()).toEqual(['Alpha', 'Zzz'])

  await type(addMediaInput(), 'Another obsolete draft')
  await act(async () => history.back())
  expect(addMediaInput().value).toBe('Alpha')
  await wait(370)
  expect(history.location.href).toBe('/discover?q=Alpha')
  await act(async () => history.forward())
  expect(addMediaInput().value).toBe('Zzz')
})

test('typing in Add media updates the URL without trimming the draft in the input', async () => {
  const { history } = await mount('/discover?q=Alpha')
  await type(addMediaInput(), 'New title ')
  await wait(370)
  expect(addMediaInput().value).toBe('New title ')
  expect(new URLSearchParams(history.location.search).get('q')).toBe('New title')
  expect(addMediaTerms()).toEqual(['Alpha', 'New title'])
})

test.each([['X'], ['1']])('a direct one-character Add media search for %s explains the minimum', async (term) => {
  await mount(`/discover?q=${term}`)
  await wait(370)
  expect(addMediaInput().value).toBe(term)
  expect(addMediaTerms()).toEqual([])
  expect(browser.document.querySelectorAll('.bone')).toHaveLength(0)
  expect(pageText()).toContain('Enter at least 2 characters to search')
})

test('shortening an Add media search hides its old results and clearing the input browses again', async () => {
  const { history } = await mount('/discover?q=XY')
  await respond('AddMedia', 0, { data: mediaResults })
  expect(pageText()).toContain('Nothing called “XY”')

  await type(addMediaInput(), 'X')
  await wait(370)
  expect(history.location.href).toBe('/discover?q=X')
  expect(addMediaTerms()).toEqual(['XY'])
  expect(browser.document.querySelectorAll('.bone')).toHaveLength(0)
  expect(pageText()).toContain('Enter at least 2 characters to search')
  expect(pageText()).not.toContain('Nothing called')

  await type(addMediaInput(), '')
  await wait(370)
  expect(history.location.href).toBe('/discover')
  expect(addMediaTerms()).toEqual(['XY', null])
  await respond('AddMedia', 1, { data: mediaResults })
  expect(pageText()).toContain('No items returned from your sources')
})

async function selectTrack(song: ReturnType<typeof track>) {
  const requestIndex = searchTerms().length
  await press('/')
  await search(song.title)
  await wait(130)
  await respond('Search', requestIndex, { data: searchResults([], [song]) })
  await press('Enter')
}

test.each([[null], [2]])('a newer song selection wins over a late album lookup (new album: %s)', async (albumId) => {
  const play = spyOn(music, 'play').mockResolvedValue(undefined)
  await mount()
  const older = track(1, 'Earlier song', 1)
  const newer = track(2, 'Later song', albumId)
  await selectTrack(older)
  await selectTrack(newer)
  if (albumId) await respond('AlbumTracks', 1, { data: { album: { tracks: [newer] } } })
  expect(play.mock.calls.map(([tracks]) => tracks.map(({ id }) => id))).toEqual([[2]])

  await respond('AlbumTracks', 0, { data: { album: { tracks: [older] } } })
  expect(play.mock.calls.map(([tracks]) => tracks.map(({ id }) => id))).toEqual([[2]])
})

test('the selected song still plays with the rest of its album', async () => {
  const play = spyOn(music, 'play').mockResolvedValue(undefined)
  await mount()
  const selected = track(2, 'Selected song', 1)
  const tracks = [track(1, 'First song', 1), selected, track(3, 'Next song', 1)]
  await selectTrack(selected)
  await respond('AlbumTracks', 0, { data: { album: { tracks } } })
  expect(play.mock.calls).toEqual([[tracks, 1]])
})

test('a failed album lookup still plays the selected song', async () => {
  const play = spyOn(music, 'play').mockResolvedValue(undefined)
  await mount()
  const selected = track(1, 'Selected song', 1)
  await selectTrack(selected)
  await respond('AlbumTracks', 0, { errors: [{ message: 'Album unavailable' }] })
  expect(play.mock.calls).toEqual([[[selected]]])
})

test('a failed older album lookup cannot replace the newer song with its fallback', async () => {
  const play = spyOn(music, 'play').mockResolvedValue(undefined)
  await mount()
  const older = track(1, 'Earlier song', 1)
  const newer = track(2, 'Later song', null)
  await selectTrack(older)
  await selectTrack(newer)
  await respond('AlbumTracks', 0, { errors: [{ message: 'Album unavailable' }] })
  expect(play.mock.calls).toEqual([[[newer]]])
})

test('a rejected playback request shows the player error', async () => {
  const play = spyOn(music, 'play').mockRejectedValue(new Error('Audio device unavailable'))
  await mount()
  const selected = track(1, 'Selected song', null)
  await selectTrack(selected)
  expect(play.mock.calls).toEqual([[[selected]]])
  expect(pageText()).toContain('Audio device unavailable')
})
