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

test('typing spaces in clip and subtitle paths matches pasting and blank fields reset', async () => {
  await mount()
  const paths = { 'Clip folder': '/My Clips', 'Subtitle fonts folder': '/My Fonts', 'Fallback subtitle font': 'My Font.ttf' }
  for (const [name, path] of Object.entries(paths)) {
    for (const char of path) await edit(name, field(name).value + char)
  }
  await save()
  expect(clips).toMatchObject({ path: '/My Clips', fontsDir: '/My Fonts', defaultFont: 'My Font.ttf' })
  for (const name of Object.keys(paths)) await edit(name, '   ')
  await save()
  expect(clips).toMatchObject({ path: null, fontsDir: null, defaultFont: null })
})

test('saving the clip directory refreshes the storage card and fallback folder', async () => {
  clips.path = '/old'
  await mount()
  expect(body().textContent).toContain('/old')
  await edit('Clip folder', '/new')
  await save()
  expect(reads).toBe(2)
  expect(body().textContent).toContain('/new')
  expect(field('Clip folder').placeholder).toBe('/new')
  await edit('Clip folder', '')
  await save()
  expect(field('Clip folder').placeholder).toBe('/default')
})

test('clip storage can retry independently of general settings and empty public links', async () => {
  storageFails = true
  await mount()
  expect(body().textContent).toContain('General')
  expect(body().textContent).not.toContain('None right now.')
  expect(body().querySelector('[role="alert"]')?.textContent).toContain('storage')
  storageFails = false
  await act(async () => button('Retry').click())
  expect(body().querySelector('[role="alert"]')).toBeNull()
  expect(body().textContent).toContain('/default')
  expect(body().textContent).toContain('None right now.')
})

test('music refresh updates untouched fields without replacing edits or enabling Save', async () => {
  await mount(MusicSettings)
  music = { ...music, lyricsUrl: 'https://new.example' }
  await act(async () => { client.setQueryData(['settings'], { clips, music }) })
  expect(button('Save').disabled).toBe(true)
  expect(field('Lyrics server').value).toBe(music.lyricsUrl)
  await act(async () => body().querySelector('button[aria-label="Even out volume"]')!.click())
  music = { ...music, lyricsUrl: 'https://latest.example' }
  await act(async () => { client.setQueryData(['settings'], { clips, music }) })
  await save()
  expect(music).toEqual({ onlineLyrics: true, analyzeLoudness: true, lyricsUrl: 'https://latest.example' })
  expect(button('Save').disabled).toBe(true)
})

test('music refresh preserves a local URL edit and follows later changes after saving', async () => {
  await mount(MusicSettings)
  await edit('Lyrics server', 'https://local.example')
  music = { ...music, analyzeLoudness: true }
  await act(async () => { client.setQueryData(['settings'], { clips, music }) })
  expect(field('Lyrics server').value).toBe('https://local.example')
  await save()
  expect(music.analyzeLoudness).toBe(true)
  expect(music.lyricsUrl).toBe('https://local.example')
  music = { ...music, lyricsUrl: 'https://remote.example' }
  await act(async () => { client.setQueryData(['settings'], { clips, music }) })
  expect(field('Lyrics server').value).toBe('https://remote.example')
  expect(button('Save').disabled).toBe(true)
})
