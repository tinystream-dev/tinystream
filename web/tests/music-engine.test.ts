// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterAll, afterEach, expect, mock, test } from 'bun:test'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Engine } = await import('../src/music/engine')
const original = { AudioContext: globalThis.AudioContext, AudioWorkletNode: globalThis.AudioWorkletNode, Worker: globalThis.Worker }
let attempts = 0
let closed = 0
let terminated = 0
let failModule = false
let workerFailure = false
let silentWorker = false
let maxRate: number | null = null
let lastWorker: WorkerStub | null = null
let lastNode: WorkletNodeStub | null = null

class Context {
  sampleRate: number
  state = 'running'
  destination = {}
  outputLatency = 0
  baseLatency = 0
  audioWorklet = { addModule: async () => { attempts++; if (failModule) throw new Error('module failed') } }
  constructor(options?: { sampleRate?: number }) {
    const rate = options?.sampleRate ?? 48000
    this.sampleRate = maxRate ? Math.min(rate, maxRate) : rate
  }
  async resume() { this.state = 'running' }
  async close() { closed++ }
}
class WorkletNodeStub {
  port: { onmessage: ((event: unknown) => void) | null; postMessage: (msg: unknown) => void } = {
    onmessage: null,
    postMessage() {},
  }
  constructor() { lastNode = this }
  connect() {}
  disconnect() {}
}
class WorkerStub {
  onmessage: ((event: unknown) => void) | null = null
  onerror: ((event: unknown) => void) | null = null
  onmessageerror: ((event: unknown) => void) | null = null
  generation = 0
  constructor() { lastWorker = this }
  postMessage(message?: { type?: string }) {
    if (message?.type === 'play') {
      this.generation++
      return
    }
    if (silentWorker) return
    queueMicrotask(() => workerFailure
      ? this.onerror?.({ message: 'decoder failed', preventDefault() {} })
      : this.onmessage?.({ data: { type: 'ready' } }))
  }
  terminate() { terminated++ }
}
globalThis.AudioContext = Context as never
globalThis.AudioWorkletNode = WorkletNodeStub as never
globalThis.Worker = WorkerStub as never

afterEach(() => {
  failModule = false
  workerFailure = false
  silentWorker = false
  maxRate = null
  lastWorker = null
  lastNode = null
  attempts = 0
  closed = 0
  terminated = 0
})

test('a failed worklet setup releases resources and can retry', async () => {
  const engine = new Engine()
  failModule = true
  await expect(engine.start()).rejects.toThrow('module failed')
  expect(closed).toBe(1)
  failModule = false
  await engine.start()
  expect(attempts).toBe(2)
})

test('worker startup errors reject and allow a fresh worker', async () => {
  const engine = new Engine()
  workerFailure = true
  await expect(Promise.race([engine.start(), new Promise((_, reject) => setTimeout(() => reject(new Error('startup stayed pending')), 100))])).rejects.toThrow('decoder failed')
  expect(terminated).toBe(1)
  expect(closed).toBe(1)
  workerFailure = false
  await engine.start()
})

test('a worker that never becomes ready reaches its startup deadline and can retry', async () => {
  const timeout = globalThis.setTimeout
  globalThis.setTimeout = ((callback: () => void, delay: number) => timeout(callback, delay === 15_000 ? 1 : delay)) as never
  const engine = new Engine()
  silentWorker = true
  try {
    await expect(engine.start()).rejects.toThrow('did not start')
    expect(terminated).toBe(1)
    expect(closed).toBe(1)
    silentWorker = false
    await engine.start()
  } finally {
    globalThis.setTimeout = timeout
  }
})

test('switching sample rate resets generation and read state so new worker events work', async () => {
  const engine = new Engine()
  const tracks: string[] = []
  const errors: Array<[string, string]> = []
  let ended = 0
  engine.on('track', (key) => tracks.push(key))
  engine.on('error', (key, message) => errors.push([key, message]))
  engine.on('ended', () => ended++)

  const item = (key: string) => ({ key, url: `/${key}`, size: 0, ext: 'flac', gain: 1, crossfade: 0 })

  await engine.load([item('a')], 0, 44100)
  expect(engine.rate).toBe(44100)
  expect(lastWorker!.generation).toBe(1)
  lastWorker!.onmessage?.({ data: { type: 'mark', generation: lastWorker!.generation, key: 'a', frame: 0, offset: 0, duration: 100 } })
  lastNode!.port.onmessage?.({ data: { read: 44100, starved: false } })
  expect(tracks).toEqual(['a'])

  await engine.load([item('b')], 0, 48000)
  expect(closed).toBe(1)
  expect(terminated).toBe(1)
  expect(engine.rate).toBe(48000)
  expect(lastWorker!.generation).toBe(1)

  lastWorker!.onmessage?.({ data: { type: 'mark', generation: lastWorker!.generation, key: 'b', frame: 0, offset: 0, duration: 120 } })
  expect(engine.position()).toEqual({ key: 'b', time: 0 })

  await engine.play()
  lastWorker!.onmessage?.({ data: { type: 'error', generation: lastWorker!.generation, key: 'b', message: 'decode hiccup' } })
  lastWorker!.onmessage?.({ data: { type: 'end', generation: lastWorker!.generation, frame: 1024 } })
  lastNode!.port.onmessage?.({ data: { read: 1024, starved: false } })

  expect(tracks).toEqual(['a', 'b'])
  expect(errors).toEqual([['b', 'decode hiccup']])
  expect(ended).toBe(1)
})

test('clamped sample rate does not repeatedly tear down the audio context', async () => {
  maxRate = 48000
  const engine = new Engine()
  const tracks: string[] = []
  engine.on('track', (key) => tracks.push(key))
  const item = (key: string) => ({ key, url: `/${key}`, size: 0, ext: 'flac', gain: 1, crossfade: 0 })

  await engine.load([item('hi1')], 0, 96000)
  expect(engine.rate).toBe(48000)
  expect(attempts).toBe(1)
  expect(closed).toBe(0)
  expect(terminated).toBe(0)

  await engine.load([item('hi2')], 0, 96000)
  expect(attempts).toBe(1)
  expect(closed).toBe(0)
  expect(terminated).toBe(0)
  expect(lastWorker!.generation).toBe(2)
  lastWorker!.onmessage?.({ data: { type: 'mark', generation: lastWorker!.generation, key: 'hi2', frame: 0, offset: 0, duration: 60 } })
  lastNode!.port.onmessage?.({ data: { read: 0, starved: false } })
  expect(tracks).toEqual(['hi2'])

  await engine.load([item('std')], 0, 48000)
  expect(attempts).toBe(1)
  expect(closed).toBe(0)
  expect(terminated).toBe(0)

  await engine.load([item('cd')], 0, 44100)
  expect(attempts).toBe(2)
  expect(closed).toBe(1)
  expect(terminated).toBe(1)
  expect(engine.rate).toBe(44100)
})

afterAll(() => Object.assign(globalThis, original))
