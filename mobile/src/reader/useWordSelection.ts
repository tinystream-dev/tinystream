// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQueryClient } from '@tanstack/react-query'
import { type BookDocument, lengthOf, wordAt } from '@tinystream/shared/books'
import { useCallback, useMemo, useRef, useState } from 'react'
import { Gesture } from 'react-native-gesture-handler'
import { haptic } from '../../modules/haptics'
import { toast } from '../components/Feedback'
import { CreateQuote } from '../quotes'
import { useApi } from '../session'
import { type Line, offsetAt } from './hit'
import { sentTo } from './Quotes'
import { useLatest } from './useLatest'

/** Something that can say where it is on screen (a laid out Text). */
export type Measurable = {
  getBoundingClientRect?: () => { x: number; y: number; width: number; height: number }
  measureInWindow?: (done: (x: number, y: number, width: number, height: number) => void) => void
}

function rectOf(node: Measurable) {
  if (node.getBoundingClientRect) return node.getBoundingClientRect()
  let rect: { x: number; y: number; width: number; height: number } | null = null
  node.measureInWindow?.((x, y, width, height) => (rect = { x, y, width, height }))
  return rect
}

/** What the paragraphs tell the reader about themselves, and what's pressed in them. */
export type Hooks = {
  register: (index: number, node: Measurable | null) => void
  laidOut: (index: number, lines: Line[]) => void
  linesOf: (index: number) => Line[] | undefined
  onQuote: (ids: number[]) => void
  onHandle: (which: 'start' | 'end', phase: 'begin' | 'move' | 'end', x: number, y: number) => void
}

type Range = { start: number; end: number }

export function useWordSelection(bookId: number, doc: BookDocument, size: number, toggle: () => void) {
  const api = useApi()
  const qc = useQueryClient()
  const [sel, setSel] = useState<Range | null>(null)
  const [busy, setBusy] = useState(false)
  const [opened, setOpened] = useState<number[]>([])
  // The paragraphs on screen, where their lines are, and the position under a point on screen.
  const texts = useRef(new Map<number, { node: Measurable | null; lines: Line[] }>())
  const selRef = useLatest(sel)
  const anchor = useRef<Range | null>(null)
  const pressed = useRef(0)

  const positionAt = useCallback(
    (x: number, y: number): number | null => {
      let best: { index: number; rect: { x: number; y: number; width: number; height: number }; lines: Line[]; d: number } | null = null
      for (const [index, t] of texts.current) {
        if (!t.node || t.lines.length === 0) continue
        const rect = rectOf(t.node)
        if (!rect || rect.height === 0) continue
        const d = y < rect.y ? rect.y - y : Math.max(0, y - rect.y - rect.height)
        if (!best || d < best.d) best = { index, rect, lines: t.lines, d }
      }
      if (!best || best.d > 80) return null
      const b = doc.blocks[best.index]
      return b.at + Math.min(lengthOf(doc, best.index), offsetAt(best.lines, x - best.rect.x, y - best.rect.y))
    },
    [doc],
  )

  /** Picks from the anchor's word to the word under (x, y). */
  const extendTo = useCallback(
    (x: number, y: number) => {
      const a = anchor.current
      const p = positionAt(x, y)
      if (!a || p === null) return
      const w = wordAt(doc, p) ?? { start: p, end: p }
      const next = { start: Math.min(a.start, w.start), end: Math.max(a.end, w.end) }
      const was = selRef.current
      if (was && was.start === next.start && was.end === next.end) return
      haptic('tick')
      setSel(next)
    },
    [doc, positionAt],
  )

  const pickWord = useCallback(
    (x: number, y: number) => {
      const p = positionAt(x, y)
      const w = p === null ? null : wordAt(doc, p)
      if (!w) return
      anchor.current = w
      haptic('longPressStart')
      setSel(w)
    },
    [doc, positionAt],
  )

  // Dragging a handle picks from the other end's word.
  const handleRef = useLatest<Hooks['onHandle']>((which, phase, x, y) => {
    const s = selRef.current
    if (!s) return
    if (phase === 'begin') anchor.current = which === 'start' ? wordAt(doc, s.end - 1) : wordAt(doc, s.start)
    else if (phase === 'move') extendTo(x, y - size)
  })

  const hooks = useMemo<Hooks>(
    () => ({
      register: (index, node) => {
        const t = texts.current.get(index)
        if (t) t.node = node
        else if (node) texts.current.set(index, { node, lines: [] })
      },
      laidOut: (index, lines) => {
        const t = texts.current.get(index)
        if (t) t.lines = lines
        else texts.current.set(index, { node: null, lines })
      },
      linesOf: (index) => texts.current.get(index)?.lines,
      onQuote: (ids) => {
        pressed.current = Date.now()
        if (!selRef.current) setOpened(ids)
      },
      onHandle: (which, phase, x, y) => handleRef.current(which, phase, x, y),
    }),
    [handleRef, selRef],
  )

  const quoteIt = async (people: { id: number; username: string }[] = []) => {
    const s = selRef.current
    if (!s) return
    setBusy(true)
    try {
      await api.request(CreateQuote, { input: { bookId, start: s.start, end: s.end, recipients: people.map((p) => p.id) } })
      await qc.invalidateQueries({ queryKey: ['clips'] })
      haptic('success')
      toast({ title: people.length ? sentTo(people.length, people[0].username) : 'Quoted', tone: 'ok' })
      setSel(null)
    } finally {
      setBusy(false)
    }
  }

  // A tap on a highlight opens it (its own press), a tap elsewhere puts a selection away, or else the chrome.
  const onTap = useCallback(() => {
    setTimeout(() => {
      if (Date.now() - pressed.current < 400) return
      if (selRef.current) setSel(null)
      else toggle()
    }, 50)
  }, [toggle])
  const tap = Gesture.Tap().maxDistance(10).runOnJS(true).onEnd(onTap)
  const hold = Gesture.Pan()
    .activateAfterLongPress(350)
    .runOnJS(true)
    .onStart((e) => pickWord(e.absoluteX, e.absoluteY))
    .onUpdate((e) => extendTo(e.absoluteX, e.absoluteY))
  const gesture = Gesture.Exclusive(hold, tap)
  return { sel, setSel, busy, opened, setOpened, hooks, quoteIt, gesture }
}
