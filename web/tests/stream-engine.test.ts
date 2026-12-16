// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterAll, afterEach, expect, spyOn, test } from 'bun:test'
import { StreamEngine } from '../src/player/engine'

const original = { MediaSource: globalThis.MediaSource, fetch: globalThis.fetch, document: globalThis.document }
const page = { visibilityState: 'visible' }
const originalCreate = URL.createObjectURL
const originalRevoke = URL.revokeObjectURL
let source: MediaSourceStub
let failSetup = false
let bufferEnd = 0
let ended = false
let ranges: [number, number][] | null = null
class MediaSourceStub extends EventTarget {
  readyState = 'open'
  duration = 0
  constructor() { super(); source = this }
  addSourceBuffer() {
    if (failSetup) throw new Error('unsupported codec')
    return { updating: false, abort() {}, appendBuffer() { bufferEnd = 1 } }
  }
  endOfStream() { ended = true }
}
globalThis.MediaSource = MediaSourceStub as never
globalThis.document = page as Document
URL.createObjectURL = () => 'blob:test'
URL.revokeObjectURL = () => {}
const video = () => Object.assign(new EventTarget(), {
  src: '', currentTime: 0, paused: false, seeking: false, readyState: 0, error: null,
  getVideoPlaybackQuality: () => ({ totalVideoFrames: 0, droppedVideoFrames: 0 }),
  buffered: {
    get length() { return ranges?.length ?? (bufferEnd ? 1 : 0) },
    start: (i: number) => ranges?.[i][0] ?? 0,
    end: (i: number) => ranges?.[i][1] ?? bufferEnd,
  },
  removeAttribute() {}, load() {},
}) as unknown as HTMLVideoElement
const plan = { mime: 'invalid', video: 'copy', height: 720, audio: null, audioMode: 'copy', describe: '' } as const
afterEach(() => { failSetup = false; ranges = null })
const settle = () => new Promise(resolve => setTimeout(resolve, 10))

test('setup failures notify the player', async () => {
  failSetup = true
  const errors: string[] = []
  const engine = new StreamEngine(video(), '/media/1', 1800, plan, event => { if (event.failure) errors.push(event.failure.message) })
  const started = engine.start(0)
  source.dispatchEvent(new Event('sourceopen'))
  await started.catch(() => {})
  expect(errors).toEqual(['unsupported codec'])
  engine.destroy()
  failSetup = false
})

test('early clean EOF reports an error instead of finishing the episode', async () => {
  bufferEnd = 0
  ended = false
  globalThis.fetch = (async () => new Response(new Uint8Array([1]))) as never
  const errors: string[] = []
  const engine = new StreamEngine(video(), '/media/1', 1800, plan, event => { if (event.failure) errors.push(event.failure.message) })
  const started = engine.start(0)
  source.dispatchEvent(new Event('sourceopen'))
  await started
  await settle()
  expect(ended).toBe(false)
  expect(engine.exhausted()).toBe(false)
  expect(errors[0]).toContain('before')
  engine.destroy()
})

const pendingHeaders = () => new Promise<Response>(() => {})
const pendingBody = (status: number) => Promise.resolve(new Response(new ReadableStream(), { status }))

for (const [phase, response, message] of [
  ['headers', pendingHeaders, 'respond'],
  ['error body', () => pendingBody(503), 'error response'],
  ['stream data', () => pendingBody(200), 'stopped sending data'],
] as const) {
  test(`a timeout waiting for ${phase} retries and reports a network failure`, async () => {
    const timeout = globalThis.setTimeout
    globalThis.setTimeout = ((callback: () => void, delay: number) => timeout(callback, delay >= 1000 ? 1 : delay)) as never
    const signals: AbortSignal[] = []
    bufferEnd = 0
    globalThis.fetch = ((_url: unknown, init: RequestInit) => {
      signals.push(init.signal!)
      return response()
    }) as never
    const failures: { kind: string; message: string }[] = []
    const v = Object.assign(video(), { paused: phase !== 'stream data' })
    const engine = new StreamEngine(v, '/media/1', 1800, plan, event => { if (event.failure) failures.push(event.failure) })
    try {
      const started = engine.start(0)
      source.dispatchEvent(new Event('sourceopen'))
      await started
      for (let i = 0; i < 40 && !failures.length; i++) await new Promise(resolve => timeout(resolve, 2))
      expect(signals.map(signal => signal.aborted)).toEqual([true, true, true, true])
      expect(failures[0]?.kind).toBe('network')
      expect(failures[0]?.message).toContain(message)
      expect(engine.exhausted()).toBe(false)
    } finally {
      engine.destroy()
      globalThis.setTimeout = timeout
    }
  })
}

test('seeking and teardown cancel pending requests and their deadlines', async () => {
  bufferEnd = 0
  const signals: AbortSignal[] = []
  globalThis.fetch = ((_url: unknown, init: RequestInit) => {
    signals.push(init.signal!)
    return signals.length === 1 ? pendingHeaders() : pendingBody(503)
  }) as never
  const timeout = globalThis.setTimeout
  const clear = globalThis.clearTimeout
  const deadlines = new Set<ReturnType<typeof setTimeout>>()
  globalThis.setTimeout = ((callback: () => void, delay: number) => {
    const timer = timeout(callback, delay)
    if (delay === 15_000) deadlines.add(timer)
    return timer
  }) as never
  globalThis.clearTimeout = ((timer: ReturnType<typeof setTimeout>) => {
    deadlines.delete(timer)
    clear(timer)
  }) as never
  const v = video()
  const errors: string[] = []
  const engine = new StreamEngine(v, '/media/1', 1800, plan, event => { if (event.failure) errors.push(event.failure.message) })
  try {
    const started = engine.start(0)
    source.dispatchEvent(new Event('sourceopen'))
    await started
    await settle()
    expect(deadlines.size).toBe(1)

    v.currentTime = 100
    v.dispatchEvent(new Event('seeking'))
    await settle()
    expect(signals.map(signal => signal.aborted)).toEqual([true, false])
    expect(deadlines.size).toBe(1)

    engine.destroy()
    await settle()
    expect(signals.map(signal => signal.aborted)).toEqual([true, true])
    expect(deadlines.size).toBe(0)
    expect(errors).toEqual([])
  } finally {
    engine.destroy()
    globalThis.setTimeout = timeout
    globalThis.clearTimeout = clear
  }
})

test('a complete response finishes normally', async () => {
  bufferEnd = 0
  ended = false
  globalThis.fetch = (async () => new Response(new Uint8Array([1]))) as never
  const errors: string[] = []
  const engine = new StreamEngine(video(), '/media/1', 1, plan, event => { if (event.failure) errors.push(event.failure.message) })
  try {
    const started = engine.start(0)
    source.dispatchEvent(new Event('sourceopen'))
    await started
    await settle()
    expect(ended).toBe(true)
    expect(errors).toEqual([])
  } finally { engine.destroy() }
})

test('paused playback does not restart a quiet response', async () => {
  const timeout = globalThis.setTimeout
  globalThis.setTimeout = ((callback: () => void, delay: number) => timeout(callback, delay >= 1000 ? 1 : delay)) as never
  bufferEnd = 0
  let requests = 0
  globalThis.fetch = (async () => { requests++; return new Response(new ReadableStream()) }) as never
  const paused = video()
  Object.assign(paused, { paused: true })
  const errors: string[] = []
  const engine = new StreamEngine(paused, '/media/1', 1800, plan, event => { if (event.failure) errors.push(event.failure.message) })
  try {
    const started = engine.start(0)
    source.dispatchEvent(new Event('sourceopen'))
    await started
    await new Promise(resolve => timeout(resolve, 15))
    expect(requests).toBe(1)
    expect(errors).toEqual([])
  } finally { engine.destroy(); globalThis.setTimeout = timeout }
})

for (const event of ['waiting', 'stalled']) {
  test(`${event} resumes fetching after playing through a detached range`, async () => {
    ranges = [[0, 50], [300, 359]]
    const requests: number[] = []
    const signals: AbortSignal[] = []
    globalThis.fetch = (async (url: string, init: RequestInit) => {
      requests.push(Number(new URL(url, 'https://example.test').searchParams.get('start')))
      signals.push(init.signal!)
      return new Response(new ReadableStream({
        start(controller) { controller.enqueue(new Uint8Array([1])) },
      }))
    }) as never
    const v = video()
    const engine = new StreamEngine(v, '/media/1', 1800, plan, () => {})
    try {
      const started = engine.start(300)
      source.dispatchEvent(new Event('sourceopen'))
      await started
      await settle()

      ranges = [[0, 50], [300, 365]]
      v.currentTime = 365
      v.dispatchEvent(new Event(event))
      await settle()
      expect(requests).toEqual([300])

      v.currentTime = 10
      v.dispatchEvent(new Event('seeking'))
      v.dispatchEvent(new Event(event))
      await settle()
      expect(requests).toEqual([300])

      v.currentTime = 50
      v.dispatchEvent(new Event(event))
      v.dispatchEvent(new Event(event))
      await settle()
      expect(requests).toEqual([300, 50])
      expect(signals[0].aborted).toBe(true)
      expect(signals[1].aborted).toBe(false)
    } finally { engine.destroy() }
  })
}

async function watchFrames(sample: (v: HTMLVideoElement, tick: (seconds?: number) => void, page: { visibilityState: string }, failures: string[]) => void) {
  const interval = globalThis.setInterval
  let poll!: () => void
  let elapsed = 0
  const clock = spyOn(performance, 'now').mockImplementation(() => elapsed)
  globalThis.setInterval = ((callback: () => void) => { poll = callback }) as never
  globalThis.fetch = pendingHeaders as never
  const v = Object.assign(video(), { playbackRate: 3, readyState: 3, HAVE_FUTURE_DATA: 3 })
  const failures: string[] = []
  const engine = new StreamEngine(v, '/media/1', 1800, plan, event => { if (event.failure) failures.push(event.failure.kind) })
  try {
    const started = engine.start(0)
    source.dispatchEvent(new Event('sourceopen'))
    await started
    sample(v, (seconds = 1) => {
      elapsed += seconds * 1000
      poll()
    }, page, failures)
  } finally {
    engine.destroy()
    clock.mockRestore()
    page.visibilityState = 'visible'
    globalThis.setInterval = interval
  }
}

for (const seconds of [1, 1.35]) {
  test(`a frame stall at 3× is detected with ${seconds}s between samples`, async () => {
    await watchFrames((v, tick, _page, failures) => {
      for (let i = 0; i < 3; i++) {
        v.currentTime += 3 * seconds
        tick(seconds)
      }
      expect(failures).toEqual(['decode'])
    })
  })
}

test('frame stall detection skips seeks and hidden playback', async () => {
  await watchFrames((v, tick, page, failures) => {
    for (let i = 0; i < 3; i++) {
      v.currentTime += 2.5
      v.dispatchEvent(new Event('seeking'))
      tick()
    }
    v.currentTime += 30
    tick()
    expect(failures).toEqual([])

    page.visibilityState = 'hidden'
    for (let i = 0; i < 3; i++) {
      v.currentTime += 3
      tick()
    }
    page.visibilityState = 'visible'
    v.currentTime += 9
    tick(3)
    expect(failures).toEqual([])
  })
})

afterAll(() => { Object.assign(globalThis, original); URL.createObjectURL = originalCreate; URL.revokeObjectURL = originalRevoke })
