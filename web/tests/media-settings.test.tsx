// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, spyOn, test } from 'bun:test'
import { notifyManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Window } from 'happy-dom'
import { act } from 'react'
import type { Root } from 'react-dom/client'
import { ClipSettings } from '../src/components/ClipSettings'
import { MusicSettings } from '../src/components/MusicSettings'
import type { ClipsConfig, MusicConfig } from '../src/lib/api'

let browser: Window
let client: QueryClient
let root: Root
let restore: () => void
let clips: ClipsConfig
let music: MusicConfig
let storageFails: boolean
let reads: number
const auth = { server: { publicUrl: 'https://example.test' } }

beforeEach(async () => {
  browser = new Window()
  const globals = {
    IS_REACT_ACT_ENVIRONMENT: true, window: browser, document: browser.document,
    ResizeObserver: browser.ResizeObserver, HTMLInputElement: browser.HTMLInputElement,
  }
  const original = Object.getOwnPropertyDescriptors(globalThis)
  Object.assign(globalThis, globals)
  notifyManager.setScheduler(queueMicrotask)
  client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } })
  clips = { enabled: true, publicLinks: false, path: null, maxStorage: 0, fontsDir: null, defaultFont: null, concurrency: 1 }
  music = { onlineLyrics: true, lyricsUrl: 'https://old.example', analyzeLoudness: false }
  storageFails = false
  reads = 0
  client.setQueryData(['auth'], auth)
  const fetch = spyOn(globalThis, 'fetch').mockImplementation(async (_, init) => {
    const { query, variables } = JSON.parse(String(init?.body))
    const result = (data: unknown) => Response.json({ data })
    if (query.includes('query ClipStorage')) {
      reads++
      if (storageFails) throw new TypeError('offline')
      return result({ clipStorage: { bytes: 0, dir: clips.path ?? '/default', usage: [], publicClips: [] } })
    }
    if (query.includes('mutation SaveClipsConfig')) {
      clips = variables.clips
      return result({ updateSettings: { clips } })
    }
    if (query.includes('mutation SaveMusicConfig')) {
      music = variables.music
      return result({ updateSettings: { music } })
    }
    return result({ ...auth, settings: { clips, music } })
  })
  restore = () => {
    fetch.mockRestore()
    notifyManager.setScheduler((callback) => setTimeout(callback, 0))
    for (const key of Object.keys(globals)) {
      if (original[key]) Object.defineProperty(globalThis, key, original[key])
      else Reflect.deleteProperty(globalThis, key)
    }
  }
  const { createRoot } = await import('react-dom/client')
  root = createRoot(browser.document.body as unknown as HTMLElement)
})

afterEach(async () => {
  await act(() => root.unmount())
  client.clear()
  restore()
  await browser.close()
})

async function mount(Component = ClipSettings) {
  client.setQueryData(['settings'], { clips, music })
  await act(async () => root.render(<QueryClientProvider client={client}><Component /></QueryClientProvider>))
}

const body = () => browser.document.body
const field = (name: string) => Array.from(body().querySelectorAll('label')).find((l) => l.textContent.startsWith(name))!.querySelector('input')!
const button = (text: string) => Array.from(body().querySelectorAll('button')).find((b) => b.textContent === text)!
const save = () => act(async () => button('Save').click())
const edit = (name: string, value: string) => act(async () => {
  const input = field(name)
  Object.getOwnPropertyDescriptor(browser.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
  input.dispatchEvent(new browser.Event('input', { bubbles: true }))
})

test('fractional and whole GB limits save in MiB and clearing removes the limit', async () => {
  await mount()
  for (const [value, expected] of [['1.5', 1536], ['2', 2048], ['', 0]] as const) {
    await edit('Total storage', value)
    await save()
    expect(clips.maxStorage).toBe(expected)
  }
})

test('an existing fractional limit survives unrelated edits and invalid limits block Save', async () => {
  clips.maxStorage = 1537
  await mount()
  expect(field('Total storage').value).toBe(String(1537 / 1024))
  await edit('Clip folder', '/new')
  await save()
  expect(clips.maxStorage).toBe(1537)
  for (const value of ['1.2.3', '-1', '0.00001', '1GB']) {
    await edit('Total storage', value)
    expect(button('Save').disabled).toBe(true)
    expect(field('Total storage').getAttribute('aria-invalid')).toBe('true')
  }
})
