// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type BookDocument, chapterAt, createProgressSaver, locate, percent, positionOf } from '@tinystream/shared/books'
import { request } from '../lib/api'
import { type BookDetail, SaveReading, patchReading } from './api'
import { type Heights, type Window, heightsOf } from './heights'

/** Whether the browser keeps what's on screen in place when the page above it changes; the rest are helped by hand. */
const anchors = typeof CSS !== 'undefined' && CSS.supports('overflow-anchor', 'auto')

/** The block on the reading line `y`, as a child of the text (see `Text`). */
function childAt(kids: HTMLCollection, y: number) {
  let lo = 1
  let hi = kids.length - 2
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (kids[mid].getBoundingClientRect().bottom <= y) lo = mid + 1
    else hi = mid
  }
  return lo
}

function useReadingProgress(book: BookDetail, initial: number) {
  const qc = useQueryClient()
  const saver = useMemo(
    () =>
      createProgressSaver(async (p) => {
        const r = await request(SaveReading, { id: book.id, position: p })
        patchReading(qc, book.id, r.saveReading.reading ?? null)
        void qc.invalidateQueries({ queryKey: ['books', 'home'] })
      }),
    [book.id, qc],
  )
  useEffect(() => saver.known(initial), [saver, initial])

  useEffect(() => {
    const leave = () => saver.flush()
    window.addEventListener('pagehide', leave)
    const hidden = () => document.visibilityState === 'hidden' && saver.flush()
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', leave)
      document.removeEventListener('visibilitychange', hidden)
      saver.flush()
    }
  }, [saver])
  return saver
}

export function useBlockWindow(book: BookDetail, doc: BookDocument | undefined, size: number, focus: boolean) {
  const article = useRef<HTMLElement>(null)
  const bar = useRef<HTMLDivElement>(null)
  const start = useRef(book.reading && !book.reading.finished ? book.reading.position : 0)
  // Where the reading line is; the state only follows it as far as the bar shows.
  const here = useRef(start.current)
  const [position, setPosition] = useState(start.current)
  const [placed, setPlaced] = useState(false)
  const [win, setWin] = useState<Window>({ from: 0, to: 0 })
  const shown = useRef(win)
  const heights = useRef<Heights | null>(null)
  // A position to put on the reading line once laid out, or a block to keep where it was in the page.
  const target = useRef<number | null>(null)
  const anchor = useRef<{ index: number; y: number } | null>(null)
  const saver = useReadingProgress(book, start.current)

  // Where the reading line is: just under the bar, or the top of the screen in focus mode.
  const line = useCallback(() => (bar.current && !focus ? bar.current.getBoundingClientRect().bottom : 0) + 12, [focus])

  /** The heights at this text size and column width, kept while those are. */
  const sizes = useCallback((): Heights | null => {
    const width = article.current?.clientWidth ?? 0
    if (!doc || !width) return null
    const h = heights.current
    return h && h.em === size && h.width === width ? h : (heights.current = heightsOf(doc, size, width, () => innerHeight))
  }, [doc, size])

  /** Remembers how tall the blocks laid out are (pictures once they've loaded). */
  const learn = useCallback(() => {
    const h = sizes()
    const kids = article.current?.children
    if (!h || !kids || !doc) return
    const { from } = shown.current
    let next = kids[kids.length - 1].getBoundingClientRect().top
    for (let k = kids.length - 2; k >= 1; k--) {
      const top = kids[k].getBoundingClientRect().top
      const img = doc.blocks[from + k - 1].k === 'img' && kids[k].querySelector('img')
      if (!img || img.complete) h.learn(from + k - 1, next - top)
      next = top
    }
  }, [doc, sizes])

  const measure = useCallback((): number | null => {
    const kids = article.current?.children
    if (!kids || !doc || kids.length < 3) return null
    const root = document.scrollingElement ?? document.documentElement
    if (shown.current.to === doc.blocks.length && root.scrollTop + innerHeight >= root.scrollHeight - 4 && root.scrollTop > 0) return doc.length
    const y = line()
    const k = childAt(kids, y)
    const r = kids[k].getBoundingClientRect()
    return positionOf(doc, shown.current.from + k - 1, r.height > 0 ? (y - r.top) / r.height : 0)
  }, [doc, line])

  /** Lays out the text around a position, then puts it on the reading line. */
  const goTo = useCallback(
    (p: number) => {
      const h = sizes()
      if (!h || !doc) return
      learn()
      target.current = p
      setWin(h.around(locate(doc, p).index))
    },
    [doc, sizes, learn],
  )

  const jump = useCallback((block: number) => doc && goTo(doc.blocks[block]?.at ?? 0), [doc, goTo])

  useLayoutEffect(() => {
    shown.current = win
    const kids = article.current?.children
    if (!kids || !doc) return
    learn()
    if (target.current !== null) {
      const { index, fraction } = locate(doc, target.current)
      const block = kids[index - win.from + 1]
      if (block) {
        const r = block.getBoundingClientRect()
        window.scrollTo({ top: scrollY + r.top + fraction * r.height - line(), behavior: 'instant' })
      }
      target.current = null
      setPlaced(true)
    } else if (anchor.current && !anchors) {
      const block = kids[anchor.current.index - win.from + 1]
      if (block) window.scrollBy({ top: block.getBoundingClientRect().top + scrollY - anchor.current.y, behavior: 'instant' })
    }
    anchor.current = null
  }, [win, doc, learn, line])

  // Opens where it was left.
  useLayoutEffect(() => {
    if (doc && !placed) goTo(start.current)
  }, [doc, placed, goTo])

  // A new text size moves everything (and focus mode moves the reading line): stay on the same sentence.
  const laid = useRef({ size, focus })
  useLayoutEffect(() => {
    if (laid.current.size === size && laid.current.focus === focus) return
    laid.current = { size, focus }
    if (placed) goTo(here.current)
  }, [size, focus, placed, goTo])

  useEffect(() => {
    let frame = 0
    const onResize = () => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        const width = article.current?.clientWidth
        if (width && heights.current && width !== heights.current.width) goTo(here.current)
      })
    }
    window.addEventListener('resize', onResize)
    return () => {
      cancelAnimationFrame(frame)
      window.removeEventListener('resize', onResize)
    }
  }, [goTo])

  useEffect(() => {
    if (!placed || !doc) return
    let frame = 0
    const onFrame = () => {
      const kids = article.current?.children
      const h = sizes()
      if (!kids || !h || target.current !== null) return
      const { from, to } = shown.current
      const y = line()
      const top = kids[0].getBoundingClientRect().bottom
      const bottom = kids[kids.length - 1].getBoundingClientRect().top
      if (y < top || y > bottom) {
        // Dragged somewhere not laid out yet: lay it out where the guesses put it.
        learn()
        return setWin(h.around(h.at(y - kids[0].getBoundingClientRect().top)))
      }
      if ((top > y - innerHeight * 0.5 && from > 0) || (bottom < y + innerHeight * 1.5 && to < doc.blocks.length)) {
        learn()
        const k = childAt(kids, y)
        anchor.current = { index: from + k - 1, y: kids[k].getBoundingClientRect().top + scrollY }
        setWin(h.around(from + k - 1))
      }
      const p = measure()
      if (p === null) return
      here.current = p
      saver.update(p)
      setPosition((was) => (percent(was, doc.length) === percent(p, doc.length) && chapterAt(doc.chapters, was) === chapterAt(doc.chapters, p) ? was : p))
    }
    const onScroll = () => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(onFrame)
    }
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      cancelAnimationFrame(frame)
      window.removeEventListener('scroll', onScroll)
    }
  }, [placed, doc, sizes, learn, line, measure, saver])

  const h = heights.current
  const above = h ? h.sum(0, win.from) : 0
  const below = h && doc ? h.sum(win.to, doc.blocks.length) : 0
  return { article, bar, position, placed, win, above, below, goTo, jump }
}
