// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import { NotificationChannels } from '../src/components/Extensions'
import type { ChannelFieldsFragment, NotificationKind } from '../src/gql/graphql'

const field = (name: string): ChannelFieldsFragment['form'][number] => ({
  name,
  label: name,
  kind: 'TEXT',
  help: null,
  required: false,
  default: null,
  range: null,
  choices: [],
  libraries: [],
  each: null,
})
const channel = (recipient: Record<string, string>, kinds: NotificationKind[] | null, on = true): ChannelFieldsFragment => ({
  extension: 'example.notifier',
  extensionName: 'Notifier',
  form: [field('topic'), field('server')],
  on,
  recipient,
  kinds,
})

let browser: Window
let root: Root
let queryClient: QueryClient
let requests: { operation: string; variables: unknown; respond: (response: unknown) => void }[]
let restoreGlobals: () => void

beforeEach(async () => {
  notifyManager.setScheduler(queueMicrotask)
  browser = new Window()
  requests = []
  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    document: browser.document,
    ResizeObserver: browser.ResizeObserver,
    HTMLInputElement: browser.HTMLInputElement,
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
      requests.push({ operation, variables, respond: (response) => resolve(Response.json(response)) })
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

async function refresh(value: ChannelFieldsFragment) {
  await act(async () => {
    queryClient.setQueryData(['notification-channels'], [value])
  })
}

async function mount(value: ChannelFieldsFragment) {
  await refresh(value)
  await act(() => root.render(<QueryClientProvider client={queryClient}><NotificationChannels /></QueryClientProvider>))
}

function button(label: string) {
  const match = Array.from(browser.document.querySelectorAll('button')).find((b) => b.textContent === label || b.getAttribute('aria-label') === label)
  expect(match).toBeDefined()
  return match!
}

function input(label: string) {
  const match = Array.from(browser.document.querySelectorAll('label')).find((l) => l.textContent === label)?.querySelector('input')
  expect(match).toBeDefined()
  return match!
}

async function type(label: string, value: string) {
  await act(async () => {
    const field = input(label)
    Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(field, value)
    field.dispatchEvent(new browser.Event('input', { bubbles: true }))
  })
}

const click = (label: string) => act(async () => button(label).click())
const calls = (operation: string) => requests.filter((r) => r.operation === operation)

test('saving a clean channel uses the refreshed topic and events', async () => {
  await mount(channel({ topic: 'first' }, ['READY']))
  await refresh(channel({ topic: 'second' }, ['AIRED']))
  await click('Save')

  expect(calls('SaveNotificationChannel').map((r) => r.variables)).toEqual([
    { extension: 'example.notifier', recipient: { topic: 'second' }, kinds: ['AIRED'] },
  ])
})

test('refresh merges untouched fields and events with an unsaved recipient edit', async () => {
  await mount(channel({ topic: 'first', server: 'old' }, ['READY']))
  await type('topic', 'mine')
  await refresh(channel({ topic: 'first', server: 'new' }, ['AIRED']))
  expect(input('topic').value).toBe('mine')
  expect(input('server').value).toBe('new')
  await click('Save')

  expect(calls('SaveNotificationChannel').map((r) => r.variables)).toEqual([
    { extension: 'example.notifier', recipient: { topic: 'mine', server: 'new' }, kinds: ['AIRED'] },
  ])
})

test.each([false, true])('conflicting recipient and event changes require a decision (keep edits: %s)', async (keep) => {
  await mount(channel({ topic: 'first', server: 'old' }, ['READY']))
  await type('topic', 'mine')
  await type('server', 'my-server')
  await click('Invites')
  await refresh(channel({ topic: 'theirs', server: 'old' }, ['AIRED']))

  expect(input('topic').value).toBe('mine')
  expect(button('Invites').getAttribute('aria-pressed')).toBe('true')
  await click('Save')
  expect(calls('SaveNotificationChannel')).toHaveLength(0)
  await click(keep ? 'Keep my edits' : 'Use latest settings')
  expect(input('topic').value).toBe(keep ? 'mine' : 'theirs')
  expect(input('server').value).toBe('my-server')
  await click('Save')
  expect(calls('SaveNotificationChannel').map((r) => r.variables)).toEqual([
    {
      extension: 'example.notifier',
      recipient: { topic: keep ? 'mine' : 'theirs', server: 'my-server' },
      kinds: keep ? ['READY', 'INVITE'] : ['AIRED'],
    },
  ])
})

test('a later refresh can replace values already saved elsewhere', async () => {
  await mount(channel({ topic: 'first' }, ['READY']))
  await type('topic', 'mine')
  await click('Invites')
  await refresh(channel({ topic: 'mine' }, ['INVITE', 'READY']))
  await refresh(channel({ topic: 'later' }, ['AIRED']))
  await click('Save')

  expect(calls('SaveNotificationChannel').map((r) => r.variables)).toEqual([
    { extension: 'example.notifier', recipient: { topic: 'later' }, kinds: ['AIRED'] },
  ])
})

test.each([true, false])('the channel switch stays in sync when activation succeeds: %s', async (succeeds) => {
  const off = channel({}, null, false)
  const on = channel({ topic: 'mine' }, null)
  await mount(off)
  await click('Notifier')
  await type('topic', 'mine')
  await click('Turn on')
  await click('Notifier')
  expect(button('Notifier').getAttribute('aria-checked')).toBe('true')

  await act(async () => calls('SaveNotificationChannel')[0].respond(succeeds
    ? { data: { saveNotificationChannel: on } }
    : { errors: [{ message: 'Activation failed' }] }))
  expect(button('Notifier').disabled).toBe(true)
  await act(async () => calls('NotificationChannels')[0].respond({ data: { notificationChannels: [succeeds ? on : off] } }))
  expect(button('Notifier').getAttribute('aria-checked')).toBe(String(succeeds))
  expect(button('Notifier').disabled).toBe(false)
  expect(calls('RemoveNotificationChannel')).toHaveLength(0)

  if (!succeeds) {
    expect(browser.document.body.textContent).toContain('Activation failed')
    await click('Notifier')
    expect(input('topic').value).toBe('mine')
  }
})
