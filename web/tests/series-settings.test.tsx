// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import { SeriesPanel } from '../src/components/SeriesPanel'
import type { SeriesPatch } from '../src/gql/graphql'
import type { Item, Seeding, Series } from '../src/lib/api'

const item = { id: 1, kind: 'SHOW', providerId: '1' } as Item
const template = '{show} S{season:00}E{episode:00}'
const invalidTemplate = 'No episode number'
const validationError = 'Include an episode number'
const series: Series = {
  id: 1, name: 'Example show', monitor: 'NONE', status: null, library: 'TV',
  managed: true, path: '/tv/example', year: null, poster: null, overview: null,
  provider: null, providerId: null, profile: null, effectiveProfile: 'Default',
  sources: [], groups: [], aliases: [], knownAs: [], numbering: 'AUTO',
  naming: null, scheduleAt: null, addedAt: 0, next: null, title: null,
  style: { file: template, folder: '{show}', agreement: null, samples: 0 },
  seeding: null, counts: { have: 0, wanted: 0, missing: 0, grabbed: 0, total: 0, upcoming: 0, skipped: 0 },
  episodes: [],
}

type PreviewRequest = { id: number; file: string; respond: (error: string | null, samples?: string[]) => void }
let browser: Window
let root: Root
let client: QueryClient
let saved: { id: number; patch: SeriesPatch }[]
let previews: PreviewRequest[]
let restoreGlobals: () => void
let restoreFetch: () => void

beforeEach(async () => {
  browser = new Window()
  client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  client.setQueryData(['auth'], { viewer: null })
  client.setQueryData(['settings'], { profiles: [], sources: [{ name: 'Test source' }] })
  saved = []
  previews = []

  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    document: browser.document,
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

  const fetch = spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
    const { query, variables } = JSON.parse(String(init?.body))
    const operation = /^\s*(?:query|mutation) (\w+)/.exec(query)?.[1]
    if (operation === 'UpdateSeries') {
      saved.push(variables)
      return Response.json({ data: { updateSeries: { id: variables.id } } })
    }
    if (operation === 'NamingPreview') {
      return new Promise((resolve) => {
        previews.push({
          ...variables,
          respond: (error, samples = []) => resolve(Response.json({ data: { series: { namingPreview: { error, samples } } } })),
        })
      })
    }
    throw new Error(`Unexpected GraphQL operation: ${operation}`)
  })
  restoreFetch = () => fetch.mockRestore()
  const { createRoot } = await import('react-dom/client')
  root = createRoot(browser.document.body as unknown as HTMLElement)
})

afterEach(async () => {
  await act(() => root.unmount())
  client.clear()
  restoreFetch()
  restoreGlobals()
  await browser.close()
})

async function render(overrides: Partial<Series>) {
  await act(() => root.render(
    <QueryClientProvider client={client}>
      <SeriesPanel item={item} series={{ ...series, ...overrides }} season={null} />
    </QueryClientProvider>,
  ))
}

async function open(overrides: Partial<Series> = {}) {
  await render(overrides)
  await act(() => browser.document.querySelector('button[aria-label="Settings"]')!.click())
}

const button = (label: string) => Array.from(browser.document.querySelectorAll('button')).find((el) => el.textContent?.trim() === label)!
const fileInput = () => Array.from(browser.document.querySelectorAll('label'))
  .find((el) => el.firstElementChild?.textContent === 'File names')!.querySelector('input')!
const dialogText = () => browser.document.querySelector('[role="dialog"]')?.textContent
const click = (label: string) => act(() => button(label).click())
const waitForPreview = () => act(() => Bun.sleep(275))

async function type(input: InstanceType<Window['HTMLInputElement']>, value: string) {
  await act(() => {
    Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
    input.dispatchEvent(new browser.Event('input', { bubbles: true }))
  })
}

const rule = (overrides: Partial<Seeding> = {}): Seeding => ({ ratio: null, time: null, idle: null, then: 'REMOVE', ...overrides })

test.each([
  ['different time', rule({ time: '2days' })],
  ['different ratio', rule({ ratio: 2 })],
  ['idle limit', rule({ ratio: 0, idle: '1day' })],
  ['different end action', rule({ ratio: 1, then: 'PAUSE' })],
  ['remove with no limits', rule()],
] as const)('leaves a custom policy with %s untouched when saving another setting', async (_, seeding) => {
  await open({ seeding })
  const custom = button('Custom')?.getAttribute('aria-pressed')
  await click('Per season')
  await click('Save')
  expect(saved[0]?.patch.numbering).toBe('SEASONAL')
  expect(saved[0]?.patch).not.toHaveProperty('seeding')
  expect(custom).toBe('true')
})

test('preserves both comma-containing lists when saving another setting', async () => {
  await open({ groups: ['Group, Jr.'], aliases: ['Hello, World'] })
  await click('Per season')
  await click('Save')
  expect(saved[0]?.patch.numbering).toBe('SEASONAL')
  expect(saved[0]?.patch).not.toHaveProperty('aliases')
  expect(saved[0]?.patch).not.toHaveProperty('groups')
})

test.each([
  ['Default', null],
  ["Don't seed", rule({ ratio: 0 })],
  ['Ratio 1.0', rule({ ratio: 1 })],
  ['7 days', rule({ time: '7days' })],
  ['Forever', rule({ then: 'PAUSE' })],
] as const)('recognizes the exact %s preset', async (label, seeding) => {
  await open({ seeding })
  expect(button(label).getAttribute('aria-pressed')).toBe('true')
})

test.each([
  ['Default', null],
  ['7 days', { time: '7days', then: 'REMOVE' }],
  ['Custom', undefined],
] as const)('replaces custom seeding only when a different preset is selected: %s', async (label, expected) => {
  await open({ seeding: rule({ time: '2days', then: 'PAUSE' }) })
  await click('Ratio 1.0')
  await click(label)
  await click('Save')
  expect(saved).toHaveLength(1)
  expect(saved[0]?.patch.seeding).toEqual(expected)
})

test('edits, adds and removes individual aliases and groups without splitting commas', async () => {
  await open({ groups: ['Group, Jr.'], aliases: ['Hello, World', 'Old alias'] })
  const entry = (label: string) => browser.document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!
  expect(entry('Alias 1').value).toBe('Hello, World')
  expect(entry('Group 1').value).toBe('Group, Jr.')
  await type(entry('Alias 1'), 'Hello, Again')
  await type(entry('Alias 2'), ' ')
  await click('Add alias')
  await type(entry('Alias 3'), ' One, Two ')
  await type(entry('Group 1'), 'New Group, Inc.')
  await click('Save')
  expect(saved[0]?.patch.aliases).toEqual(['Hello, Again', 'One, Two'])
  expect(saved[0]?.patch.groups).toEqual(['New Group, Inc.'])
})

test.each([
  ['before the debounce expires', false],
  ['after the debounce expires', true],
] as const)('clearing an override can be saved %s', async (_, elapsed) => {
  await open({ naming: template })
  await type(fileInput(), elapsed ? '   ' : '')
  if (elapsed) {
    await waitForPreview()
    if (previews[0]) await act(() => previews[0]!.respond(validationError))
  }
  expect(button('Save').disabled).toBe(false)
  expect(previews).toHaveLength(0)
  await click('Save')
  expect(saved[0]?.patch.naming).toBeNull()
})

test('clearing an override immediately dismisses the previous validation error', async () => {
  await open({ naming: template })
  await type(fileInput(), invalidTemplate)
  await waitForPreview()
  await act(() => previews[0]!.respond(validationError))
  expect(button('Save').disabled).toBe(true)

  await type(fileInput(), '')
  expect(dialogText()).not.toContain(validationError)
  expect(button('Save').disabled).toBe(false)
  await click('Save')
  expect(saved[0]?.patch.naming).toBeNull()
})

test.each([
  ['an old error after a current success', false],
  ['an old success after a current error', true],
] as const)('ignores %s', async (_, invalid) => {
  await open({ naming: invalid ? template : invalidTemplate })
  await waitForPreview()
  await type(fileInput(), invalid ? invalidTemplate : template)
  await waitForPreview()
  expect(previews.map(({ file }) => file)).toEqual(invalid ? [template, invalidTemplate] : [invalidTemplate, template])

  await act(() => previews[1]!.respond(invalid ? validationError : null, ['Current sample']))
  expect(button('Save').disabled).toBe(invalid)
  await act(() => previews[0]!.respond(invalid ? null : validationError, ['Stale sample']))
  expect(button('Save').disabled).toBe(invalid)
  expect(dialogText()).toContain(invalid ? validationError : 'Current sample')
  expect(dialogText()).not.toContain('Stale sample')
})

test('an older response arriving first stays hidden while the new preview is pending', async () => {
  await open({ naming: invalidTemplate })
  await waitForPreview()
  await type(fileInput(), `  ${template}  `)
  await waitForPreview()
  expect(previews.map(({ file }) => file)).toEqual([invalidTemplate, template])

  await act(() => previews[0]!.respond(validationError))
  expect(button('Save').disabled).toBe(false)
  expect(dialogText()).not.toContain(validationError)
  await act(() => previews[1]!.respond(null, ['Current sample']))
  expect(dialogText()).toContain('Current sample')
  await click('Save')
  expect(saved[0]?.patch.naming).toBe(template)
})

test('an older series cannot supply the preview for a new series with the same template', async () => {
  await open({ id: 1 })
  await waitForPreview()
  await render({ id: 2 })
  await waitForPreview()
  expect(previews.map(({ id, file }) => [id, file])).toEqual([[1, template], [2, template]])

  await act(() => previews[1]!.respond(null, ['Current series sample']))
  await act(() => previews[0]!.respond(validationError))
  expect(button('Save').disabled).toBe(false)
  expect(dialogText()).toContain('Current series sample')
  expect(dialogText()).not.toContain(validationError)
})
