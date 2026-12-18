// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, jest, mock, spyOn, test } from 'bun:test'
import type { ToWorker } from '../src/player/subtitles.worker'

mock.module('../../assets/fonts/NotoSans-Regular.ttf?url', () => ({ default: '/font.ttf' }))
const { SubtitleRenderer } = await import('../src/player/subtitles')
const immediate = setImmediate
const nextTurn = () => new Promise<void>((resolve) => immediate(resolve))

function setup() {
  const workers: WorkerStub[] = []
  const canvases: { style: { visibility?: string }; remove: ReturnType<typeof mock> }[] = []
  class WorkerStub {
    onmessage: ((event: { data: { type: 'done' } }) => void) | null = null
    onerror: ((event: { message: string }) => void) | null = null
    messages: ToWorker[] = []
    terminate = mock(() => {})
    constructor() { workers.push(this) }
    postMessage(message: ToWorker) {
      this.messages.push(message)
      queueMicrotask(() => this.onmessage?.({ data: { type: 'done' } }))
    }
  }
  const original = Object.getOwnPropertyDescriptors(globalThis)
  const globals = {
    Worker: WorkerStub,
    ResizeObserver: class { observe() {} disconnect() {} },
    location: { href: 'https://example.test/' },
    window: { matchMedia: () => ({ matches: true }) },
    document: {
      createElement() {
        const canvas = { style: {}, remove: mock(() => {}), transferControlToOffscreen: () => ({}) }
        canvases.push(canvas)
        return canvas
      },
    },
  }
  Object.assign(globalThis, globals)
  const fetchTrack = spyOn(globalThis, 'fetch').mockImplementation(async () => new Response('[Script Info]'))
  const warn = spyOn(console, 'warn').mockImplementation(() => {})
  jest.useFakeTimers()
  const video = {
    insertAdjacentElement() {}, addEventListener() {}, removeEventListener() {},
    requestVideoFrameCallback: () => 1, cancelVideoFrameCallback() {}, currentTime: 0,
  }
  const renderer = new SubtitleRenderer(video as never, '/api/media/12', [])
  const cleanup = () => {
    renderer.destroy()
    jest.useRealTimers()
    fetchTrack.mockRestore()
    warn.mockRestore()
    for (const key of Object.keys(globals)) {
      if (original[key]) Object.defineProperty(globalThis, key, original[key])
      else Reflect.deleteProperty(globalThis, key)
    }
  }
  return { renderer, workers, canvases, fetchTrack, cleanup }
}

test('destroy settles a subtitle switch waiting for the worker restart', async () => {
  const { renderer, workers, canvases, fetchTrack, cleanup } = setup()
  try {
    await renderer.show('a')
    workers[0].onerror!({ message: 'worker failed' })
    expect(canvases[0].remove).toHaveBeenCalledTimes(1)

    let settled = false
    void renderer.show('b').then(() => { settled = true })
    await nextTurn()
    expect(fetchTrack).toHaveBeenLastCalledWith('/api/media/12/subtitles/b', expect.anything())
    expect(settled).toBe(false)

    renderer.destroy()
    jest.advanceTimersByTime(250)
    await nextTurn()
    expect(settled).toBe(true)
    expect(workers).toHaveLength(1)
    expect(canvases).toHaveLength(1)
    expect(canvases[0].style.visibility).toBe('visible')
    expect(workers[0].messages.map((message) => message.type)).toEqual(['init', 'track'])
  } finally {
    cleanup()
  }
})

test('a live subtitle renderer switches tracks after its worker restarts', async () => {
  const { renderer, workers, canvases, cleanup } = setup()
  try {
    await renderer.show('a')
    workers[0].onerror!({ message: 'worker failed' })
    const switched = renderer.show('b')
    await nextTurn()

    jest.advanceTimersByTime(250)
    await switched
    expect(workers).toHaveLength(2)
    expect(workers[1].messages.map((message) => message.type)).toEqual(['init', 'track', 'track'])
    expect(canvases[1].style.visibility).toBe('visible')
  } finally {
    cleanup()
  }
})
