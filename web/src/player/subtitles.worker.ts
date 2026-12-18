// SPDX-License-Identifier: AGPL-3.0-or-later
// Renders the video's subtitles with rustyass (web/subtitles), or draws its
// image subtitles' pictures, into the canvas laid over it, redrawing only the
// frames where something changed.

import init, { Subtitles } from '#wasm/cobia_subtitles.js'
import { PictureRenderer, type PictureTrack } from './pictures'

export type ToWorker =
  | { type: 'init'; canvas: OffscreenCanvas; defaultFont: string; fonts: string[] }
  | { type: 'track'; script: Uint8Array | null; ms: number }
  /** An image track: what shows when, as JSON, and where its pictures are, `${url}/${id}`. */
  | { type: 'pictures'; index: Uint8Array; url: string; ms: number }
  /** The frame is the video's content box in device pixels; the storage size the video's own. */
  | { type: 'resize'; width: number; height: number; storageWidth: number; storageHeight: number; ms: number }
  /** Draws the frame at `ms`, if it isn't what's drawn already. */
  | { type: 'render'; ms: number }

/** One for every message, in order. A fatal error leaves the worker unusable. */
export type FromWorker = { type: 'done' } | { type: 'error'; message: string; fatal: boolean }

declare const self: {
  postMessage(m: FromWorker): void
  onmessage: ((e: MessageEvent<ToWorker>) => void) | null
}

class NotAScript extends Error {}

let subtitles: Subtitles | null = null
let pictures: PictureRenderer | null = null
let canvas: OffscreenCanvas | null = null
let context: OffscreenCanvasRenderingContext2D | null = null

async function bytes(url: string): Promise<Uint8Array | null> {
  const response = await fetch(url)
  if (!response.ok) return null
  return new Uint8Array(await response.arrayBuffer())
}

async function start(m: Extract<ToWorker, { type: 'init' }>) {
  const [, font, ...fonts] = await Promise.all([init(), bytes(m.defaultFont), ...m.fonts.map((url) => bytes(url).catch(() => null))])
  if (!font) throw new Error("can't load the default font")
  subtitles = new Subtitles(font)
  for (const f of fonts) if (f) subtitles.addFont(f)
  canvas = m.canvas
  context = canvas.getContext('2d')
}

async function picture(url: string, signal: AbortSignal) {
  const response = await fetch(url, { signal })
  if (!response.ok) throw new Error(`subtitle picture request failed: ${response.status}`)
  return createImageBitmap(await response.blob())
}

function draw(ms: number, force: boolean) {
  if (pictures) return pictures.draw(ms / 1000, force)
  const frame = subtitles!.render(ms, force)
  if (!frame) return
  context!.clearRect(0, 0, canvas!.width, canvas!.height)
  if (frame.width) context!.putImageData(new ImageData(frame.pixels() as Uint8ClampedArray<ArrayBuffer>, frame.width, frame.height), frame.x, frame.y)
  frame.free()
}

function handle(m: ToWorker) {
  switch (m.type) {
    case 'track':
      pictures?.destroy()
      pictures = null
      if (m.script === null) subtitles!.freeTrack()
      else if (!subtitles!.setTrack(m.script)) throw new NotAScript('not an ASS or SSA script')
      draw(m.ms, true)
      break
    case 'pictures': {
      const track = JSON.parse(new TextDecoder().decode(m.index)) as PictureTrack
      subtitles!.freeTrack()
      pictures?.destroy()
      pictures = new PictureRenderer(track, context!, (id, signal) => picture(`${m.url}/${id}`, signal))
      draw(m.ms, true)
      break
    }
    case 'resize':
      canvas!.width = m.width
      canvas!.height = m.height
      subtitles!.resize(m.width, m.height, m.storageWidth, m.storageHeight, 0, 0, 0, 0)
      draw(m.ms, true)
      break
    case 'render':
      draw(m.ms, false)
      break
  }
}

let queue = Promise.resolve()

self.onmessage = ({ data }) => {
  queue = queue.then(async () => {
    try {
      if (data.type === 'init') await start(data)
      else handle(data)
      self.postMessage({ type: 'done' })
    } catch (error) {
      // Wasm can't carry on past an error thrown through it (a panic, say): its objects stay
      // borrowed, so every later call throws. Only a script that isn't one leaves it as it was.
      const fatal = !(error instanceof NotAScript)
      self.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error), fatal })
    }
  })
}
