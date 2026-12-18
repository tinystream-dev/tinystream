// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import { Feedback } from '../src/components/feedback'
import { SeriesPanel, useItemSeries } from '../src/components/SeriesPanel'
import type { Item, Monitor, Series } from '../src/lib/api'

const item = { id: 1, kind: 'SHOW', providerId: '5' } as Item
const series: Series = {
  id: 2,
  name: 'Example show',
  monitor: 'NONE',
  profile: 'HD',
  effectiveProfile: 'HD',
  sources: ['Primary'],
  groups: ['Example group'],
  aliases: [],
  knownAs: [],
  numbering: 'AUTO',
  style: { file: '{show}', folder: '{show}', agreement: null, samples: 0 },
  counts: { have: 4, grabbed: 1, missing: 2, wanted: 3, total: 10, upcoming: 0, skipped: 0 },
  managed: true,
  library: 'Shows',
  path: '/shows/example',
  addedAt: 0,
  episodes: [],
  naming: null,
  seeding: null,
  status: null,
  year: null,
  poster: null,
  overview: null,
  provider: null,
  providerId: null,
  scheduleAt: null,
  next: null,
  title: null,
}

function Page() {
  const { data } = useItemSeries(item.id, true, true)
  return (
    <>
      <SeriesPanel item={item} series={data && 'counts' in data ? data : null} season={1} />
      <Feedback />
    </>
  )
}

const rootRoute = createRootRoute()
const routeTree = rootRoute.addChildren([
  createRoute({ getParentRoute: () => rootRoute, path: '/', component: Page }),
  createRoute({ getParentRoute: () => rootRoute, path: '/settings' }),
])

type PendingRequest = { variables: { patch?: { monitor?: Monitor; profile?: string; sources?: string[] } }; respond: (response: unknown) => void }
const failure = (message: string) => ({ errors: [{ message }] })
let browser: Window
let root: Root
let client: QueryClient
let current: Series | null
let optionsResponse: unknown
let operations: string[]
let requests: Map<string, PendingRequest[]>
let restoreGlobals: () => void

beforeEach(async () => {
  notifyManager.setScheduler(queueMicrotask)
  browser = new Window()
  client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  current = series
  optionsResponse = { data: { seriesOptions: { profiles: ['HD', 'SD'], sources: ['Primary', 'Secondary'] } } }
  operations = []
  requests = new Map()
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    document: browser.document,
    window: browser,
    scrollTo: browser.scrollTo.bind(browser),
    HTMLElement: browser.HTMLElement,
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
    const operation = /^\s*(?:query|mutation) (\w+)/.exec(query)?.[1] ?? ''
    operations.push(operation)
    if (operation === 'TitleSeries') return Response.json({ data: { title: { series: current } } })
    if (operation === 'Settings') return Response.json(failure('Admin access required'))
    if (operation === 'SeriesOptions') return Response.json(optionsResponse)
    if (operation === 'NamingPreview') return Response.json({ data: { series: { namingPreview: null } } })
    if (operation !== 'RemoveSeries' && operation !== 'UpdateSeries') throw new Error(`Unexpected GraphQL operation: ${operation}`)
    const pending = requests.get(operation) ?? []
    requests.set(operation, pending)
    return new Promise((resolve) => {
      pending.push({ variables, respond: (response) => resolve(Response.json(response)) })
    })
  })

  const { createRoot } = await import('react-dom/client')
  const container = browser.document.createElement('div')
  browser.document.body.append(container)
  root = createRoot(container as unknown as HTMLElement)
})

afterEach(async () => {
  await act(() => root.unmount())
  client.clear()
  notifyManager.setScheduler((callback) => setTimeout(callback, 0))
  mock.restore()
  restoreGlobals()
  await browser.close()
})

async function mount(admin = false) {
  client.setQueryData(['auth'], { viewer: { isAdmin: admin, permissions: { manageShows: true } } })
  const router = createRouter({ routeTree, history: createMemoryHistory({ initialEntries: ['/'] }), isServer: false })
  await router.load()
  await act(() => root.render(<QueryClientProvider client={client}><RouterProvider router={router} /></QueryClientProvider>))
}

const text = () => browser.document.body.textContent
const button = (label: string) =>
  Array.from(browser.document.querySelectorAll('button')).find((b) => b.getAttribute('aria-label') === label || b.textContent.trim() === label)!
const dialog = () => browser.document.querySelector('[role="dialog"]')!
const monitor = () => browser.document.querySelector<HTMLButtonElement>('[role="combobox"]')!

async function click(label: string) {
  await act(async () => button(label).click())
}

async function confirmRemoval() {
  await click('Stop managing')
  const confirm = Array.from(browser.document.querySelectorAll('button')).filter((b) => b.textContent.trim() === 'Stop managing').at(-1)!
  await act(async () => confirm.click())
}

async function selectMonitor(key: string) {
  await act(async () => {
    monitor().dispatchEvent(new browser.KeyboardEvent('keydown', { key, bubbles: true }))
  })
}

test('a failed removal leaves settings open and can be retried once the request settles', async () => {
  await mount()
  await click('Settings')
  const profile = dialog().querySelector<HTMLButtonElement>('[role="combobox"]')!
  await act(async () => {
    profile.dispatchEvent(new browser.KeyboardEvent('keydown', { key: 'End', bubbles: true }))
  })
  await confirmRemoval()
  const removals = requests.get('RemoveSeries')!
  expect(removals).toHaveLength(1)

  await act(async () => removals[0].respond(failure('Could not remove the series')))
  expect(dialog().textContent).toContain('Could not remove the series')
  expect(profile.textContent).toBe('SD')

  await confirmRemoval()
  expect(removals).toHaveLength(2)
  const stop = button('Stop managing')
  expect(stop.disabled).toBe(true)
  await act(() => stop.click())
  expect(removals).toHaveLength(2)
  current = null
  await act(async () => removals[1].respond({ data: { removeSeries: series.id } }))
  expect(browser.document.querySelector('[role="dialog"]')).toBeNull()
})

test('show managers get configured profiles and source names without the admin settings query', async () => {
  await mount()
  await click('Settings')
  expect(operations).toContain('SeriesOptions')
  expect(operations).not.toContain('Settings')
  const profile = dialog().querySelector<HTMLButtonElement>('[role="combobox"]')!
  expect(profile.textContent).toBe('HD')
  await act(() => profile.click())
  expect(browser.document.querySelector('[role="listbox"]')?.textContent).toContain('SD')
  expect(button('1Primary').getAttribute('aria-pressed')).toBe('true')
  expect(button('Secondary').getAttribute('aria-pressed')).toBe('false')
})

test('unavailable choices preserve the current profile and sources when saving other settings', async () => {
  optionsResponse = failure('Could not load choices')
  await mount()
  await click('Settings')
  expect(dialog().textContent).toContain('Could not load profiles and sources')
  expect(dialog().textContent).not.toContain('Add a source first')
  expect(dialog().querySelector('[role="combobox"]')?.textContent).toBe('HD')
  expect(dialog().textContent).toContain('Primary')
  await click('Save')
  const update = requests.get('UpdateSeries')![0]
  expect(update.variables.patch).toMatchObject({ profile: 'HD', sources: ['Primary'] })
  await act(async () => update.respond({ data: { updateSeries: series } }))
})

test('an empty list explains the missing sources without a link to admin settings for show managers', async () => {
  optionsResponse = { data: { seriesOptions: { profiles: [], sources: [] } } }
  await mount()
  await click('Settings')
  expect(dialog().textContent).toContain('No sources configured')
  expect(dialog().textContent).not.toContain('Add a source first')
  expect(dialog().querySelector('[role="combobox"]')?.textContent).toBe('HD')
  expect(dialog().textContent).toContain('Primary')
})

test('an administrator can open source settings when the configured list is empty', async () => {
  optionsResponse = { data: { seriesOptions: { profiles: [], sources: [] } } }
  await mount(true)
  await click('Settings')
  expect(dialog().querySelector('a')?.getAttribute('href')).toBe('/settings?tab=sources')
})

test.each([
  [1, 2, 3, ['1 downloading', '2 missing', '3 to find']],
  [0, 2, 3, ['2 missing', '3 to find']],
  [0, 0, 3, ['3 to find']],
] as const)('shows each actionable count once (%i downloading, %i missing, %i wanted)', async (grabbed, missing, wanted, labels) => {
  current = { ...series, counts: { ...series.counts, grabbed, missing, wanted } }
  await mount()
  for (const label of labels) expect(text().split(label)).toHaveLength(2)
  expect(text()).toContain('4 of 10 in the library')
})

test('monitoring shows the pending choice, blocks overlapping writes, and keeps the last saved choice after a failure', async () => {
  await mount()
  await selectMonitor('ArrowDown')
  const updates = requests.get('UpdateSeries')!
  expect(updates[0].variables.patch?.monitor).toBe('FUTURE')
  expect(monitor().textContent).toBe('New episodes')
  expect(monitor().disabled).toBe(true)
  await selectMonitor('End')
  expect(updates).toHaveLength(1)

  current = { ...series, monitor: 'FUTURE' }
  await act(async () => updates[0].respond({ data: { updateSeries: current } }))
  expect(monitor().disabled).toBe(false)
  await selectMonitor('End')
  expect(updates[1].variables.patch?.monitor).toBe('MISSING')
  expect(monitor().textContent).toBe('Everything')

  await act(async () => updates[1].respond(failure('Could not update monitoring')))
  expect(monitor().textContent).toBe('New episodes')
  expect(monitor().disabled).toBe(false)
  expect(text()).toContain('Could not update monitoring')
})
