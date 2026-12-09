// SPDX-License-Identifier: AGPL-3.0-or-later
// Comics as both apps show them: books whose blocks are their pages, a picture
// each, with positions that count pages. Pages are shown one at a time, or two
// side by side as they face each other in print.

import type { BookDocument } from './books'

export type Page = { index: number; src: string; w?: number; h?: number }

export type Mode = 'single' | 'double' | 'scroll'

export function pagesOf(doc: BookDocument): Page[] {
  return doc.blocks.flatMap((b, index) => (b.k === 'img' && b.src ? [{ index, src: b.src, w: b.w, h: b.h }] : []))
}

/** Wider than it's tall: two pages printed as one, which is shown on its own. */
export function isWide(p: Page): boolean {
  return !!p.w && !!p.h && p.w > p.h * 1.15
}

/** Width over height, or a printed page's when it isn't known. */
export function aspectOf(p: Page): number {
  return p.w && p.h ? p.w / p.h : 0.7
}

/**
 * The pages as they're seen two at a time: in pairs, with the cover alone
 * first (unless `cover` is false, for books whose pairs come out a page off)
 * and wide pages alone.
 */
export function spreads(pages: Page[], cover = true): number[][] {
  const out: number[][] = []
  let i = 0
  if (cover && pages.length) out.push([i++])
  while (i < pages.length) {
    if (isWide(pages[i]) || i + 1 >= pages.length || isWide(pages[i + 1])) out.push([i++])
    else {
      out.push([i, i + 1])
      i += 2
    }
  }
  return out
}

/** The pages as they're seen one at a time. */
export function singles(pages: Page[]): number[][] {
  return pages.map((_, i) => [i])
}

/** Which of `views` has page `page` in it. */
export function viewOf(views: number[][], page: number): number {
  const i = views.findIndex((v) => v.includes(page))
  return i < 0 ? Math.max(0, views.length - 1) : i
}

/** The position reading is at with `view` on screen: its first page, or the end once it's the last. */
export function positionAt(views: number[][], view: number, length: number): number {
  if (!views.length) return 0
  if (view >= views.length - 1) return length
  return views[Math.max(0, view)][0]
}

/** The page a saved position opens on: the end is the last page. */
export function pageAt(position: number, count: number): number {
  return Math.max(0, Math.min(count - 1, Math.floor(position)))
}

/** "12", or "12–13" for two pages side by side, counted from 1. */
export function pageLabel(view: number[] | undefined): string {
  if (!view?.length) return ''
  return view.length > 1 ? `${view[0] + 1}–${view[view.length - 1] + 1}` : String(view[0] + 1)
}
