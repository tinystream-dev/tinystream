// SPDX-License-Identifier: AGPL-3.0-or-later
// Image subtitles (PGS, VobSub, DVB): the pictures of the server's extracted
// track, fetched a little ahead of when they show and drawn over the video.

export type Picture = { id: number; x: number; y: number; width: number; height: number }
/** Shows until `end`, or the end of the video when that's null; cues never overlap. */
export type Cue = { start: number; end: number | null; pictures: Picture[] }
/** A track's pictures, placed on a canvas of `width`×`height`. */
export type PictureTrack = { width: number; height: number; cues: Cue[] }

/** How many cues' pictures are fetched ahead of the one showing, and kept behind it. */
const AHEAD = 4
const BEHIND = 2

/** The last cue starting by `time`, or -1. */
export function latest(track: PictureTrack, time: number) {
  let [lo, hi] = [0, track.cues.length]
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (track.cues[mid].start <= time) lo = mid + 1
    else hi = mid
  }
  return lo - 1
}

export function showing(track: PictureTrack, time: number): Cue | null {
  const cue = track.cues[latest(track, time)]
  return cue && time < (cue.end ?? Infinity) ? cue : null
}

/**
 * Where the canvas goes on a frame of `width`×`height`: fitted to its height
 * and centred, keeping the pictures' shape, like mpv (so the desktop app) does
 * when the video was cropped or isn't the canvas's shape.
 */
export function place(track: PictureTrack, width: number, height: number) {
  const scale = height / track.height
  return { scale, left: (width - track.width * scale) / 2 }
}

type Bitmap = CanvasImageSource & { close(): void }
type Context = Pick<OffscreenCanvasRenderingContext2D, 'clearRect' | 'drawImage' | 'imageSmoothingQuality'> & {
  canvas: { width: number; height: number }
}

export class PictureRenderer<B extends Bitmap = ImageBitmap> {
  private bitmaps = new Map<number, B | 'retry' | 'failed'>()
  private pending = new Set<number>()
  private near = new Set<number>()
  private shown: Cue | null = null
  private complete = true
  private time = 0
  private controller = new AbortController()

  constructor(
    private track: PictureTrack,
    private context: Context,
    private load: (id: number, signal: AbortSignal) => Promise<B>,
  ) {}

  /** Draws what shows at `time` (in seconds), if it isn't what's drawn already. */
  draw(time: number, force: boolean) {
    if (this.controller.signal.aborted) return
    this.time = time
    const cue = showing(this.track, time)
    this.fetch(time, cue)
    if (!force && cue === this.shown && this.complete) return
    this.shown = cue
    this.complete = true
    const { width, height } = this.context.canvas
    this.context.clearRect(0, 0, width, height)
    if (!cue) return
    const { scale, left } = place(this.track, width, height)
    this.context.imageSmoothingQuality = 'high'
    for (const p of cue.pictures) {
      const bitmap = this.bitmaps.get(p.id)
      if (!bitmap || typeof bitmap === 'string') {
        this.complete &&= bitmap === 'failed'
        continue
      }
      this.context.drawImage(bitmap, left + p.x * scale, p.y * scale, p.width * scale, p.height * scale)
    }
  }

  /** Fetches the pictures of the cues around `time`, letting go of the rest. */
  private fetch(time: number, cue: Cue | null) {
    const from = latest(this.track, time)
    const near = new Set<number>()
    for (const cue of this.track.cues.slice(Math.max(0, from - BEHIND), Math.max(0, from + 1 + AHEAD))) {
      for (const p of cue.pictures) near.add(p.id)
    }
    this.near = near
    for (const [id, bitmap] of this.bitmaps) {
      if (near.has(id)) continue
      if (typeof bitmap !== 'string') bitmap.close()
      this.bitmaps.delete(id)
    }
    const { signal } = this.controller
    for (const id of near) {
      if (this.pending.has(id)) continue
      const cached = this.bitmaps.get(id)
      const visible = cue?.pictures.some((p) => p.id === id)
      if (cached && (cached !== 'retry' || !visible)) continue
      const canRetry = !cached && !visible
      this.pending.add(id)
      void this.load(id, signal).then(
        (bitmap) => {
          this.pending.delete(id)
          if (signal.aborted || !this.near.has(id)) return bitmap.close()
          this.bitmaps.set(id, bitmap)
          if (this.shown?.pictures.some((p) => p.id === id)) this.draw(this.time, true)
        },
        (error) => {
          this.pending.delete(id)
          if (signal.aborted || !this.near.has(id)) return
          console.warn('subtitles', error)
          this.bitmaps.set(id, canRetry ? 'retry' : 'failed')
          if (canRetry && this.shown?.pictures.some((p) => p.id === id)) this.draw(this.time, false)
        },
      )
    }
  }

  destroy() {
    this.controller.abort()
    for (const bitmap of this.bitmaps.values()) if (typeof bitmap !== 'string') bitmap.close()
    this.bitmaps.clear()
    this.pending.clear()
    this.near.clear()
  }
}
