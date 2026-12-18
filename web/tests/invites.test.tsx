// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, jest, mock, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import { Feedback } from '../src/components/feedback'
import { Invites } from '../src/components/Invites'

const origin = 'https://cobia.example.org'
const path = `/invite?token=${'a'.repeat(120)}`
const now = Date.UTC(2026, 0, 1)
const invite = (id: number, label: string, seconds: number) => ({
  id, label, expiresAt: now / 1000 + seconds, createdBy: 1, maxUses: 5, uses: 0, revoked: false, scope: {},
})

let browser: Window
let root: Root
let queryClient: QueryClient
let restoreGlobals: () => void
let createRequests: { variables: unknown; respond: () => void }[]

beforeEach(async () => {
  notifyManager.setScheduler(queueMicrotask)
  browser = new Window()
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    document: browser.document,
    navigator: browser.navigator,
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

  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  queryClient.setQueryData(['auth'], { server: { email: true, publicUrl: origin }, viewer: { id: 1, isAdmin: true } })
  queryClient.setQueryData(['permission-defaults'], null)
  queryClient.setQueryData(['libraries'], [])
  createRequests = []
  spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
    const { query, variables } = JSON.parse(String(init?.body))
    if (/^\s*query Invites\b/.test(query)) return Response.json({ data: { invites: [] } })
    if (!/^\s*mutation CreateInvite\b/.test(query)) throw new Error('Unexpected GraphQL operation')
    return new Promise((resolve) => {
      createRequests.push({ variables, respond: () => resolve(Response.json({ data: { createInvite: { link: path } } })) })
    })
  })

  const { createRoot } = await import('react-dom/client')
  root = createRoot(browser.document.body as unknown as HTMLElement)
})

afterEach(async () => {
  await act(() => root.unmount())
  queryClient.clear()
  jest.useRealTimers()
  notifyManager.setScheduler((callback) => setTimeout(callback, 0))
  mock.restore()
  restoreGlobals()
  await browser.close()
})

async function mount(invites: ReturnType<typeof invite>[] = []) {
  queryClient.setQueryData(['invites'], invites)
  await act(() => root.render(<QueryClientProvider client={queryClient}><Invites /><Feedback /></QueryClientProvider>))
}

const dialog = () => browser.document.querySelector('[role="dialog"]')!
const nameInput = () => dialog().querySelector('input:not([type])') as InstanceType<Window['HTMLInputElement']>
const emailInput = () => dialog().querySelector('input[type="email"]') as InstanceType<Window['HTMLInputElement']>
const click = (button: { click: () => void }) => act(async () => button.click())
const newLink = () => click(Array.from(browser.document.querySelectorAll('button')).find((button) => button.textContent?.trim() === 'New link')!)
const copyLink = () => click(dialog().querySelector('button[aria-label="Copy link"]')!)
const revokeCount = () => browser.document.querySelectorAll('button[aria-label="Revoke"]').length
const advance = (ms: number) => act(async () => { jest.advanceTimersByTime(ms) })

async function type(input: InstanceType<Window['HTMLInputElement']>, value: string) {
  await act(() => {
    Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
    input.dispatchEvent(new browser.Event('input', { bubbles: true }))
  })
}

async function submit(email: string) {
  await newLink()
  await type(nameInput(), '  Alpha  ')
  await type(emailInput(), email)
  await click(dialog().querySelector('button[type="submit"]')!)
  expect(createRequests).toHaveLength(1)
  expect(createRequests[0].variables).toMatchObject({ label: 'Alpha', email: email || null })
}

test.each([
  ['a@example.org', 'b@example.org'],
  ['a@example.org', ''],
  ['', 'b@example.org'],
])('confirmation keeps the submitted name and email (%j edited to %j)', async (submitted, edited) => {
  await mount()
  await submit(submitted)
  await type(nameInput(), 'Beta')
  await type(emailInput(), edited)
  await act(async () => createRequests[0].respond())

  expect(dialog().textContent).toContain('Invite link for Alpha')
  expect(dialog().textContent).not.toContain('Beta')
  if (submitted) expect(dialog().textContent).toContain(`It’s on its way to ${submitted}.`)
  else expect(dialog().textContent).not.toContain('It’s on its way to')
})

test('invite rows expire at their deadlines while the list is idle', async () => {
  jest.useFakeTimers({ now })
  await mount([invite(1, 'Later', 4), invite(2, 'Sooner', 2)])
  expect(revokeCount()).toBe(2)

  await advance(1999)
  expect(revokeCount()).toBe(2)
  await advance(1)
  expect(revokeCount()).toBe(1)
  expect(browser.document.body.textContent).toContain('Later')
  expect(browser.document.body.textContent).not.toContain('Sooner')

  await advance(2000)
  expect(revokeCount()).toBe(0)
  expect(browser.document.body.textContent).toContain('No invite links.')
})

test('showing the tab drops links whose deadlines passed while it was suspended', async () => {
  jest.useFakeTimers({ now })
  await mount([invite(1, 'Suspended tab', 2)])
  expect(revokeCount()).toBe(1)

  const visibility = (value: 'hidden' | 'visible') => act(async () => {
    Object.defineProperty(browser.document, 'visibilityState', { configurable: true, value })
    browser.document.dispatchEvent(new browser.Event('visibilitychange'))
  })
  await visibility('hidden')
  jest.setSystemTime(now + 3000)
  expect(revokeCount()).toBe(1)
  await visibility('visible')
  expect(revokeCount()).toBe(0)
  expect(browser.document.body.textContent).toContain('No invite links.')
})

test('invite deadlines beyond the browser timeout limit remain scheduled', async () => {
  jest.useFakeTimers({ now })
  const days = 30 * 24 * 60 * 60
  const timeoutLimit = 2 ** 31 - 1
  await mount([invite(1, 'Long-lived', days)])
  await advance(timeoutLimit)
  expect(revokeCount()).toBe(1)
  await advance(days * 1000 - timeoutLimit)
  expect(revokeCount()).toBe(0)
})

test.each(['unavailable', 'rejected'])('clipboard failure (%s) selects the full invite link for manual copying', async (failure) => {
  const writeText = mock(async () => { throw new Error('Clipboard access denied') })
  Object.defineProperty(browser.navigator, 'clipboard', {
    value: failure === 'unavailable' ? undefined : { writeText },
  })
  await mount()
  await submit('')
  await act(async () => createRequests[0].respond())
  await copyLink()

  expect(dialog().textContent).toContain('Invite link for Alpha')
  expect(dialog().querySelector('[role="alert"]')?.textContent).toContain('copy it manually')
  expect(browser.document.body.textContent).not.toContain('Copied')
  const link = dialog().querySelector('input[readonly]')!
  expect(link.value).toBe(`${origin}${path}`)
  expect(browser.document.activeElement).toBe(link)
  expect(link.selectionStart).toBe(0)
  expect(link.selectionEnd).toBe(link.value.length)
  if (failure === 'rejected') expect(writeText).toHaveBeenCalledWith(link.value)
})

test('copy success is reported only after the clipboard write resolves', async () => {
  let resolveCopy!: () => void
  const writeText = mock(() => new Promise<void>((resolve) => { resolveCopy = resolve }))
  Object.defineProperty(browser.navigator, 'clipboard', { value: { writeText } })
  await mount()
  await submit('')
  await act(async () => createRequests[0].respond())
  await copyLink()

  expect(writeText).toHaveBeenCalledWith(`${origin}${path}`)
  expect(browser.document.body.textContent).not.toContain('Copied')
  await act(async () => resolveCopy())
  expect(browser.document.querySelector('[role="status"]')?.textContent).toContain('Copied')
})
