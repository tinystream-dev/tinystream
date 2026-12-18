// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Cover, StarButton } = await import('../src/music/components')

let browser: Window
let root: Root
let queryClient: QueryClient
let restoreGlobals: () => void

beforeEach(async () => {
  browser = new Window({ url: 'https://cobia.test' })
  queryClient = new QueryClient()
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true,
    window: browser,
    document: browser.document,
    IntersectionObserver: browser.IntersectionObserver,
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
  const { createRoot } = await import('react-dom/client')
  root = createRoot(browser.document.body as unknown as HTMLElement)
})

afterEach(async () => {
  await act(() => root.unmount())
  queryClient.clear()
  mock.restore()
  restoreGlobals()
  await browser.close()
})

test.each([
  ['TRACK', 2],
  ['ALBUM', 1],
] as const)('a pending star for track 1 is isolated from %s %d', async (kind, id) => {
  const requests: { variables: unknown; respond: (response: unknown) => void }[] = []
  spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
    const { variables } = JSON.parse(String(init?.body))
    return new Promise((resolve) => {
      requests.push({ variables, respond: (response) => resolve(Response.json(response)) })
    })
  })
  const render = (kind: 'TRACK' | 'ALBUM', id: number) => act(() => root.render(
    <QueryClientProvider client={queryClient}>
      <StarButton kind={kind} id={id} starred={false} />
    </QueryClientProvider>,
  ))
  const button = () => browser.document.querySelector('button')!
  const pressed = () => button().getAttribute('aria-pressed')

  await render('TRACK', 1)
  await act(() => button().click())
  expect(pressed()).toBe('true')
  await render(kind, id)
  const initialPressed = pressed()
  await act(() => button().click())
  expect(requests.map(({ variables }) => variables)).toEqual([
    { kind: 'TRACK', id: 1, starred: true },
    { kind, id, starred: true },
  ])
  expect(initialPressed).toBe('false')

  await act(async () => requests[0].respond({ errors: [{ message: 'Previous star failed' }] }))
  expect(pressed()).toBe('true')
  await act(async () => requests[1].respond({ errors: [{ message: 'Current star failed' }] }))
  expect(pressed()).toBe('false')
})

test('a failed cover stays in fallback until its requested URL changes', async () => {
  const render = (src: string, size = 64) => act(() => root.render(<Cover src={src} size={size} />))
  const image = () => browser.document.querySelector('img')
  const failImage = () => act(() => image()!.dispatchEvent(new browser.Event('error')))
  const first = '/api/cover/first?rev=1'
  const second = '/api/cover/second?rev=1'
  const revised = '/api/cover/second?rev=2'

  await render(first)
  expect(image()?.getAttribute('src')).toBe(`${first}&size=64`)
  await failImage()
  expect(image()).toBeNull()
  await render(first)
  expect(image()).toBeNull()

  await render(second)
  expect(image()?.getAttribute('src')).toBe(`${second}&size=64`)
  await failImage()
  await render(revised)
  expect(image()?.getAttribute('src')).toBe(`${revised}&size=64`)
  await failImage()
  await render(revised, 128)
  expect(image()?.getAttribute('src')).toBe(`${revised}&size=128`)
})
