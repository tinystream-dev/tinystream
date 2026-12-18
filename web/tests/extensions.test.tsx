// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import { ExtensionSection, ExtensionSettings } from '../src/components/Extensions'
import type { ExtensionFieldFragment, ExtensionSettingsPageFragment, ExtensionViewFieldsFragment } from '../src/gql/graphql'

const extension = 'test.settings'
const settingsKey = ['extension-settings', extension]
const viewKey = ['extension-view', extension]
const field = (name: string, props: Partial<ExtensionFieldFragment> = {}): ExtensionFieldFragment => ({
  name,
  label: name,
  kind: 'TEXT',
  required: false,
  choices: [],
  libraries: [],
  ...props,
})
const page = (values: Record<string, unknown>, fields = [field('a'), field('b')]): ExtensionSettingsPageFragment => ({
  extension,
  extensionName: 'Test extension',
  fields,
  values,
  secrets: [],
})

type Pending = { operation: string; values?: Record<string, unknown>; respond: (data: unknown) => void; fail: (message: string) => void }
let browser: Window
let client: QueryClient
let root: Root
let requests: Pending[]
let restoreGlobals: () => void
let restoreFetch: () => void

beforeEach(async () => {
  browser = new Window()
  client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  requests = []
  notifyManager.setScheduler(queueMicrotask)
  const globals = {
    window: browser,
    document: browser.document,
    ResizeObserver: browser.ResizeObserver,
    scrollTo: browser.scrollTo.bind(browser),
    IS_REACT_ACT_ENVIRONMENT: true,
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
  const fetchMock = spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
    const { query, variables } = JSON.parse(String(init?.body))
    const operation = /^\s*(?:query|mutation) (\w+)/.exec(query)![1]
    return new Promise((resolve) => {
      requests.push({
        operation,
        values: variables.values,
        respond: (data) => resolve(Response.json({ data })),
        fail: (message) => resolve(Response.json({ errors: [{ message }] })),
      })
    })
  })
  restoreFetch = () => fetchMock.mockRestore()

  const { createRoot } = await import('react-dom/client')
  root = createRoot(browser.document.body as unknown as HTMLElement)
})

afterEach(async () => {
  await act(async () => root.unmount())
  client.clear()
  restoreFetch()
  restoreGlobals()
  notifyManager.setScheduler((callback) => setTimeout(callback, 0))
  await browser.close()
})

async function mountSettings(settings: ExtensionSettingsPageFragment) {
  client.setQueryData(settingsKey, settings)
  await act(async () => root.render(<QueryClientProvider client={client}><ExtensionSettings extension={extension} /></QueryClientProvider>))
}

function input(label: string) {
  const field = [...browser.document.querySelectorAll('label')].find((item) => item.textContent === label)
  return field!.querySelector('input')!
}

async function type(label: string, value: string) {
  await act(async () => {
    const el = input(label)
    Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(el, value)
    el.dispatchEvent(new browser.Event('input', { bubbles: true }))
  })
}

const button = (label: string) => [...browser.document.querySelectorAll('button')].find((el) => el.textContent?.trim() === label)

async function click(label: string) {
  expect(button(label)?.disabled).toBe(false)
  await act(async () => button(label)!.click())
}

test('saving after a settings refresh sends only the edited field', async () => {
  await mountSettings(page({ a: 'one', b: 'old' }))
  await type('a', 'two')

  await act(async () => client.setQueryData(settingsKey, page({ a: 'another admin’s edit', b: 'new' })))
  await click('Save')

  expect(requests.map(({ operation, values }) => ({ operation, values }))).toEqual([
    { operation: 'SaveExtensionSettings', values: { a: 'two' } },
  ])
  expect(input('a').value).toBe('two')
  expect(input('b').value).toBe('new')
  await act(async () => requests[0].respond({ saveExtensionSettings: page({ a: 'two', b: 'new' }) }))
})

test('a save acknowledges only the edits made before submitting', async () => {
  const fields = [field('a'), field('b'), field('c'), field('token', { kind: 'SECRET' })]
  const settings = (values: Record<string, unknown>): ExtensionSettingsPageFragment => ({
    ...page(values, fields),
    secrets: [{ name: 'token', state: 'SET' }],
  })
  await mountSettings(settings({ a: 'one', b: 'old', c: 'old' }))
  await type('a', 'two')
  await type('c', 'saved')
  await type('token', 'first')
  await click('Save')
  expect(requests[0]?.values).toEqual({ a: 'two', c: 'saved', token: 'first' })

  await type('a', 'three')
  await type('b', 'new')
  await click('Clear token')
  expect(input('a').value).toBe('three')
  await act(async () => requests[0].respond({ saveExtensionSettings: settings({ a: 'two', b: 'old', c: 'saved' }) }))

  expect(input('a').value).toBe('three')
  expect(input('b').value).toBe('new')
  expect(input('token').placeholder).toBe('Not set')
  await click('Save')
  expect(requests[1]?.values).toEqual({ a: 'three', b: 'new', token: null })
  await act(async () => requests[1].respond({ saveExtensionSettings: page({ a: 'three', b: 'new', c: 'saved' }, fields) }))
  expect(button('Save')?.disabled).toBe(true)
})

const defaultFields = [
  field('text'),
  field('enabled', { kind: 'TOGGLE', default: true }),
  field('colour', { kind: 'SELECT', default: 'blue', choices: [{ value: 'blue', label: 'Blue' }, { value: 'red', label: 'Red' }] }),
]

test('unset toggle and select show their defaults without including them in a save', async () => {
  await mountSettings(page({}, defaultFields))
  expect(browser.document.querySelector('[role="switch"]')?.getAttribute('aria-checked')).toBe('true')
  expect(browser.document.querySelector('[role="combobox"]')?.textContent).toBe('Blue (default)')
  expect(button('Save')?.disabled).toBe(true)

  await type('text', 'local edit')
  await click('Save')
  expect(requests[0]?.values).toEqual({ text: 'local edit' })
  await act(async () => requests[0].respond({ saveExtensionSettings: page({ text: 'local edit' }, defaultFields) }))
})

test('explicit false and select overrides are shown, and clearing a select restores its default', async () => {
  await mountSettings(page({ enabled: false, colour: 'red' }, defaultFields))
  expect(browser.document.querySelector('[role="switch"]')?.getAttribute('aria-checked')).toBe('false')
  const select = browser.document.querySelector('[role="combobox"]')!
  expect(select.textContent).toContain('Red')
  await act(async () => select.dispatchEvent(new browser.KeyboardEvent('keydown', { key: 'Home', bubbles: true })))
  expect(select.textContent).toBe('Blue (default)')

  await click('Save')
  expect(requests[0]?.values).toEqual({ colour: null })
  await act(async () => requests[0].respond({ saveExtensionSettings: page({ enabled: false }, defaultFields) }))
  expect(select.textContent).toBe('Blue (default)')
})

const view = (label: string, action: string): ExtensionViewFieldsFragment => ({
  extension,
  extensionName: 'Test extension',
  nodes: [{ id: 1, component: { __typename: 'ViewButton', label, action, style: 'NORMAL' } }],
})

async function openReplacement() {
  const routeTree = createRootRoute({ component: () => <ExtensionSection extension={extension} name="Test extension" /> })
  const router = createRouter({ routeTree, history: createMemoryHistory({ initialEntries: ['/'] }), isServer: false })
  await router.load()
  await act(async () => root.render(<QueryClientProvider client={client}><RouterProvider router={router} /></QueryClientProvider>))
  expect(requests[0]?.operation).toBe('ExtensionView')
  await act(async () => requests[0].respond({ extensionView: view('Open', 'open') }))

  await click('Open')
  expect(requests[1]?.operation).toBe('ExtensionAction')
  await act(async () => requests[1].respond({ extensionAction: { kind: 'REPLACE', view: view('Back', 'back') } }))
}

test.each(['Open', 'Updated'])('refresh replaces a temporary view with the fetched %s view', async (label) => {
  await openReplacement()
  await click('Back')
  expect(requests[2]?.operation).toBe('ExtensionAction')
  await act(async () => requests[2].respond({ extensionAction: { kind: 'REFRESH' } }))
  expect(requests[3]?.operation).toBe('ExtensionView')
  expect(button('Back')?.disabled).toBe(true)

  const cached = client.getQueryData(viewKey)
  await act(async () => requests[3].respond({ extensionView: view(label, 'open') }))
  if (label === 'Open') expect(client.getQueryData(viewKey)).toBe(cached)
  expect(button(label)?.disabled).toBe(false)
  expect(button('Back')).toBeUndefined()
})

test('a failed refresh leaves the replacement view available for retry', async () => {
  await openReplacement()
  await click('Back')
  await act(async () => requests[2].respond({ extensionAction: { kind: 'REFRESH' } }))
  await act(async () => requests[3].fail('Temporary failure'))
  await click('Back')
  await act(async () => requests[4].respond({ extensionAction: { kind: 'REFRESH' } }))
  expect(button('Back')?.disabled).toBe(true)
  await act(async () => requests[5].respond({ extensionView: view('Open', 'open') }))
  expect(button('Open')?.disabled).toBe(false)
  expect(button('Back')).toBeUndefined()
})
