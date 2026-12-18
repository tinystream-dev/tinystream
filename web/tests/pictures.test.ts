// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, spyOn, test } from 'bun:test'
import { type PictureTrack, PictureRenderer, place, showing } from '../src/player/pictures'

const picture = (id: number) => ({ id, x: 100, y: 900, width: 400, height: 100 })
const track: PictureTrack = {
  width: 1920,
  height: 1080,
  cues: [
    { start: 1, end: 2, pictures: [picture(0)] },
    { start: 2, end: 3, pictures: [picture(1), picture(2)] },
    { start: 5, end: 6, pictures: [picture(3)] },
    { start: 7, end: 8, pictures: [picture(4)] },
    { start: 9, end: 10, pictures: [picture(5)] },
    { start: 11, end: 12, pictures: [picture(6)] },
    { start: 13, end: 14, pictures: [picture(7)] },
    { start: 15, end: null, pictures: [picture(8)] },
  ],
}

class Bitmap {
  closed = false
  constructor(readonly id: number) {}
  close() { this.closed = true }
}

function setup() {
  const drawn: { id: number; at: number[] }[] = []
  const loads = new Map<number, { resolve: (b: Bitmap) => void; reject: (error: Error) => void }>()
  const requests: { id: number; signal: AbortSignal }[] = []
  const bitmaps: Bitmap[] = []
  const context = {
    canvas: { width: 960, height: 540 },
    imageSmoothingQuality: 'low' as ImageSmoothingQuality,
    clearRect() { drawn.length = 0 },
    drawImage(b: Bitmap, ...at: number[]) { drawn.push({ id: b.id, at }) },
  }
  const renderer = new PictureRenderer(track, context as never, (id, signal) => {
    requests.push({ id, signal })
    return new Promise<Bitmap>((resolve, reject) => loads.set(id, { resolve, reject }))
  })
  const arrive = async (id: number) => {
    const b = new Bitmap(id)
    bitmaps.push(b)
    loads.get(id)!.resolve(b)
    await Promise.resolve()
    return b
  }
  const fail = async (id: number) => {
    loads.get(id)!.reject(new Error('subtitle picture request failed: 503'))
    await Promise.resolve()
  }
  return { renderer, drawn, loads, requests, bitmaps, arrive, fail }
}

test('the cue showing is the last one started, until it ends', () => {
  expect(showing(track, 0.5)).toBeNull()
  expect(showing(track, 1)).toBe(track.cues[0])
  expect(showing(track, 2)).toBe(track.cues[1])
  expect(showing(track, 4)).toBeNull()
  expect(showing(track, 99)).toBe(track.cues[7])
})

test('the canvas fits the frame’s height, keeping its shape, centred', () => {
  expect(place(track, 1280, 720)).toEqual({ scale: 2 / 3, left: 0 })
  const cropped = place(track, 1920, 800)
  expect(cropped.scale).toBeCloseTo(800 / 1080)
  expect(cropped.left).toBeCloseTo((1920 - 1920 * (800 / 1080)) / 2)
})

test('pictures draw scaled once they arrive, and the ones ahead are fetched meanwhile', async () => {
  const { renderer, drawn, loads, arrive } = setup()
  renderer.draw(2.5, false)
  expect(drawn).toEqual([])
  expect([...loads.keys()].sort()).toEqual([0, 1, 2, 3, 4, 5, 6])
  await arrive(1)
  expect(drawn).toEqual([{ id: 1, at: [50, 450, 200, 50] }])
  await arrive(2)
  expect(drawn.map((d) => d.id)).toEqual([1, 2])
  renderer.draw(2.6, false)
  expect(drawn.map((d) => d.id)).toEqual([1, 2])
  renderer.draw(4, false)
  expect(drawn).toEqual([])
})

test('pictures far behind are let go of, and late ones are closed', async () => {
  const { renderer, drawn, requests, arrive, bitmaps } = setup()
  renderer.draw(1.5, false)
  const first = await arrive(0)
  renderer.draw(15, false)
  expect(first.closed).toBe(true)
  const late = await arrive(1)
  expect(late.closed).toBe(true)
  const last = await arrive(8)
  renderer.destroy()
  expect(requests.every(({ signal }) => signal.aborted)).toBe(true)
  const decodedAfterDestroy = await arrive(7)
  expect(decodedAfterDestroy.closed).toBe(true)
  expect(last.closed).toBe(true)
  expect(drawn.map((d) => d.id)).toEqual([8])
  expect(bitmaps.every((b) => b.closed)).toBe(true)
})

test('seeking in and out of the picture window reuses pending requests', async () => {
  const { renderer, drawn, requests, arrive } = setup()
  for (let i = 0; i < 5; i++) {
    renderer.draw(1.5, false)
    renderer.draw(15, false)
  }
  expect(requests.map(({ id }) => id)).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8])
  renderer.draw(1.5, false)
  const first = await arrive(0)
  expect(first.closed).toBe(false)
  expect(drawn.map((d) => d.id)).toEqual([0])
})

test('a failed prefetch retries when its cue becomes visible and caches the result', async () => {
  const warn = spyOn(console, 'warn').mockImplementation(() => {})
  try {
    const { renderer, drawn, requests, arrive, fail } = setup()
    const attempts = () => requests.filter(({ id }) => id === 4).length
    renderer.draw(1.5, false)
    await fail(4)
    renderer.draw(2.5, true)
    expect(attempts()).toBe(1)

    renderer.draw(7, false)
    expect(attempts()).toBe(2)
    renderer.draw(7.5, true)
    await arrive(4)
    renderer.draw(7.75, true)
    expect(attempts()).toBe(2)
    expect(drawn.map((d) => d.id)).toEqual([4])
  } finally {
    warn.mockRestore()
  }
})

test('a prefetch that fails while visible retries once even without another frame', async () => {
  const warn = spyOn(console, 'warn').mockImplementation(() => {})
  try {
    const { renderer, drawn, requests, fail } = setup()
    const attempts = () => requests.filter(({ id }) => id === 4).length
    renderer.draw(1.5, false)
    renderer.draw(7, false)
    await fail(4)
    expect(attempts()).toBe(2)

    await fail(4)
    renderer.draw(7.5, false)
    renderer.draw(7.75, true)
    expect(attempts()).toBe(2)
    expect(drawn).toEqual([])
  } finally {
    warn.mockRestore()
  }
})
