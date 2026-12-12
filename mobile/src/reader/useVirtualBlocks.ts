// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQueryClient } from '@tanstack/react-query'
import { type BookDocument, createProgressSaver, locate } from '@tinystream/shared/books'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AppState, type LayoutChangeEvent } from 'react-native'
import type { ScrollView as GestureScrollView } from 'react-native-gesture-handler'
import { type BookDetail, SaveReading, patchReading } from '../books'
import { useApi } from '../session'
import { type Layouts, STEP, type Stretch, grow, readingPosition } from './blocks'
import { useLatest } from './useLatest'

function useReadingProgress(book: BookDetail, initial: number) {
  const api = useApi()
  const qc = useQueryClient()
  const saver = useMemo(
    () =>
      createProgressSaver(async (p) => {
        const r = await api.request(SaveReading, { id: book.id, position: p })
        patchReading(qc, book.id, r.saveReading.reading ?? null)
        void qc.invalidateQueries({ queryKey: ['books', 'home'] })
      }),
    [api, book.id, qc],
  )
  useEffect(() => saver.known(initial), [saver, initial])

  useEffect(() => {
    const sub = AppState.addEventListener('change', (s) => s !== 'active' && saver.flush())
    return () => {
      sub.remove()
      saver.flush()
    }
  }, [saver])
  return saver
}

export function useVirtualBlocks(book: BookDetail, doc: BookDocument, line: number) {
  const scroll = useRef<GestureScrollView>(null)
  const layouts = useRef<Layouts>(new Map())
  const start = useRef(book.reading && !book.reading.finished ? book.reading.position : 0)
  const from = useCallback((index: number): Stretch => ({ lo: index, hi: Math.min(doc.blocks.length, index + STEP) }), [doc])
  const [stretch, setStretch] = useState(() => from(locate(doc, start.current).index))
  const stretchRef = useLatest(stretch)
  // Blocks were just added or dropped, and haven't been laid out yet.
  const growing = useRef(false)
  const stretchTo = useCallback((next: Stretch) => {
    for (const i of layouts.current.keys()) if (i < next.lo || i >= next.hi) layouts.current.delete(i)
    setStretch(next)
  }, [])
  const [position, setPosition] = useState(start.current)
  // Where to scroll once the block is laid out: on opening, a jump, or new text size.
  const pending = useRef<{ index: number; fraction: number } | null>(locate(doc, start.current))
  const placed = useRef(false)
  const viewport = useRef({ height: 0, content: 0 })
  const saver = useReadingProgress(book, start.current)

  // Scrolls to `index`, `fraction` of the way in, starting the stretch there when it isn't in it.
  // `relayout`: it's about to be laid out again anyway (a new text size), so wait for that.
  const goTo = useCallback(
    (index: number, fraction = 0, relayout = false) => {
      const at = layouts.current.get(index)
      if (at && !relayout) {
        scroll.current?.scrollTo({ y: at.y + fraction * at.h - line, animated: false })
        return
      }
      placed.current = false
      pending.current = { index, fraction }
      if (!at) {
        growing.current = false
        stretchTo(from(index))
      }
    },
    [from, line, stretchTo],
  )

  // The same function all along, so the blocks that link elsewhere needn't render again.
  const goToRef = useLatest(goTo)
  const jump = useCallback((block: number) => goToRef.current(block), [goToRef])
  const goToPosition = useCallback(
    (p: number) => {
      const { index, fraction } = locate(doc, p)
      goToRef.current(index, fraction)
    },
    [doc, goToRef],
  )

  const onScrolled = useCallback(
    (offset: number) => {
      if (!placed.current || growing.current) return
      const p = readingPosition(doc, layouts.current, stretchRef.current, viewport.current, offset, line)
      if (p !== null) {
        setPosition(p)
        saver.update(p)
      }
      // Near an end of what's there: add what comes next, dropping what's furthest away. Added
      // above, it stays where it is on screen.
      const next = grow(stretchRef.current, viewport.current, offset, doc.blocks.length)
      if (!next) return
      growing.current = true
      stretchTo(next)
    },
    [doc, line, saver, stretchRef, stretchTo],
  )

  const onCell = useCallback(
    (index: number, e: LayoutChangeEvent) => {
      const { y, height } = e.nativeEvent.layout
      layouts.current.set(index, { y, h: height })
      const p = pending.current
      if (p && p.index === index) {
        pending.current = null
        const offset = Math.max(0, y + p.fraction * height - line)
        scroll.current?.scrollTo({ y: offset, animated: false })
        // It may not be scrolled again: say where it is now, and add what's above it.
        requestAnimationFrame(() => {
          placed.current = true
          onScrolled(offset)
        })
      }
    },
    [line, onScrolled],
  )

  const onLayout = (e: LayoutChangeEvent) => {
    viewport.current.height = e.nativeEvent.layout.height
  }
  const onContentSizeChange = (_: number, height: number) => {
    viewport.current.content = height
    requestAnimationFrame(() => {
      growing.current = false
    })
  }
  return { scroll, position, stretch, goTo, jump, goToPosition, onScrolled, onCell, onLayout, onContentSizeChange }
}
