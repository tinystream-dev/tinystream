// SPDX-License-Identifier: AGPL-3.0-or-later
// The book as one long page. Where the top of the screen is in it is kept in
// characters (packages/shared/src/books.ts), so another screen, or the app,
// opens on the same sentence.

import { useQuery } from '@tanstack/react-query'
import { ChevronLeft, Focus, List, Minus, Plus, Type } from 'lucide-react'
import { type CSSProperties, type ReactNode, memo, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  type Block,
  type BookDocument,
  type Span,
  chapterAt,
  fileUrl,
  percent,
  pieces,
  styleOf,
} from '@tinystream/shared/books'
import { Empty, Page } from '../components/Page'
import { IconButton, Panel, Popover, Spinner } from '../components/ui'
import { useClipsOn } from '../lib/hooks'
import { type BookDetail, contentQuery } from './api'
import { setFocus, useFocus } from './focus'
import { type Mark, QuoteCard, QuoteList, SelectionBar, marksByBlock, useQuotes, useSelectionIn } from './quotes'
import { Link } from '../components/Link'
import type { Window } from './heights'
import { useBlockWindow } from './useBlockWindow'

const SIZES = [15, 16, 17, 18, 20, 22, 24, 27]
const SIZE_KEY = 'reader.size'

function useTextSize() {
  const [size, setSize] = useState(() => {
    const saved = Number(typeof localStorage === 'undefined' ? NaN : localStorage.getItem(SIZE_KEY))
    return SIZES.includes(saved) ? saved : 18
  })
  const step = (by: number) => {
    const next = SIZES[Math.max(0, Math.min(SIZES.length - 1, SIZES.indexOf(size) + by))]
    setSize(next)
    localStorage.setItem(SIZE_KEY, String(next))
  }
  return { size, smaller: () => step(-1), larger: () => step(1), smallest: size === SIZES[0], largest: size === SIZES[SIZES.length - 1] }
}

function SpanView({ span, onJump }: { span: Span; onJump: (block: number) => void }) {
  const s = styleOf(span.f)
  const className = [s.bold && 'font-semibold', s.italic && 'italic', s.underline && 'underline', s.strike && 'line-through', s.code && 'font-mono text-[0.92em]']
    .filter(Boolean)
    .join(' ')
  let node: ReactNode = className ? <span className={className}>{span.t}</span> : span.t
  if (s.sup) node = <sup>{node}</sup>
  if (s.sub) node = <sub>{node}</sub>
  const link = 'underline decoration-line-strong underline-offset-[0.2em] transition-colors hover:decoration-ink'
  if (span.href)
    return (
      <a href={span.href} target="_blank" rel="noreferrer noopener" className={link}>
        {node}
      </a>
    )
  if (span.to != null)
    return (
      <a
        href="#"
        className={link}
        onClick={(e) => {
          e.preventDefault()
          onJump(span.to!)
        }}
      >
        {node}
      </a>
    )
  return node
}

/** How a highlight looks: yours filled in, ones sent to you underlined, the one just opened flashing. */
function markClass(marks: Mark[], flash: number | null) {
  const flashing = flash !== null && marks.some((m) => m.quote.id === flash) ? 'animate-[quote-flash_2s_ease-out]' : ''
  return marks.some((m) => m.quote.mine)
    ? `cursor-pointer rounded-[0.15em] bg-highlight/25 text-inherit box-decoration-clone ${flashing}`
    : `cursor-pointer bg-transparent text-inherit underline decoration-highlight/70 decoration-2 underline-offset-[0.22em] ${flashing}`
}

// Space above a block is padding, never margin: margins between blocks would collapse into whichever
// was laid out, so the heights measured of them wouldn't add up to the page.
const headings = ['', 'text-[1.6em] pt-[1.45em] mb-[0.9em]', 'text-[1.35em] pt-[1.15em] mb-[0.8em]', 'text-[1.15em] pt-[0.8em] mb-[0.7em]']

const BlockView = memo(function BlockView({
  block: b,
  index,
  files,
  marks,
  flash,
  onJump,
}: {
  block: Block
  index: number
  files: string
  marks?: Mark[]
  flash: number | null
  onJump: (block: number) => void
}) {
  const spans = marks
    ? pieces(b, marks).map((p, i) =>
        p.marks.length === 0 ? (
          <SpanView key={i} span={p.span} onJump={onJump} />
        ) : (
          <mark key={i} data-q={p.marks.map((m) => m.quote.id).join(',')} className={markClass(p.marks, flash)}>
            <SpanView span={p.span} onJump={onJump} />
          </mark>
        ),
      )
    : b.s?.map((s, i) => <SpanView key={i} span={s} onJump={onJump} />)
  const align = b.c ? 'text-center' : ''
  switch (b.k) {
    case 'h':
      return (
        <h2 data-b={index} className={`font-semibold leading-snug tracking-[-0.01em] text-balance whitespace-pre-line ${headings[b.l ?? 1] ?? 'pt-[0.5em] mb-[0.6em]'} ${align}`}>
          {spans}
        </h2>
      )
    case 'quote':
      return (
        <blockquote data-b={index} className={`mb-[0.9em] border-l-2 border-line-strong pl-[1em] whitespace-pre-line text-ink-2 ${align}`} style={{ marginLeft: `${((b.l ?? 1) - 1) * 1}em` }}>
          {spans}
        </blockquote>
      )
    case 'pre':
      return (
        <pre data-b={index} className="mb-[0.9em] overflow-x-auto font-mono text-[0.85em] leading-relaxed whitespace-pre-wrap">
          {spans}
        </pre>
      )
    case 'li':
      return (
        <p data-b={index} className="relative mb-[0.4em] whitespace-pre-line" style={{ paddingLeft: `${(b.l ?? 1) * 1.25}em` }}>
          <span aria-hidden className="absolute text-ink-3" style={{ left: `${(b.l ?? 1) * 1.25 - 0.9}em` }}>
            •
          </span>
          {spans}
        </p>
      )
    case 'img':
      return (
        <figure className="mb-[1.6em] flex justify-center pt-[0.7em]">
          <img src={fileUrl(files, b.src ?? '')} alt={b.alt ?? ''} decoding="async" className="max-h-[85vh] max-w-full rounded-md" />
        </figure>
      )
    case 'hr':
      return (
        <div className="mb-[2.2em] pt-[1.3em]">
          <hr className="mx-auto w-16 border-line-strong" />
        </div>
      )
    default:
      return (
        <p data-b={index} className={`mb-[0.9em] whitespace-pre-line ${align}`}>
          {spans}
        </p>
      )
  }
})

/**
 * The blocks near the screen, between space standing in for the rest of the book. Its children are
 * the space above, blocks `from` to `to`, then the space below.
 */
const Text = memo(function Text({
  doc,
  win,
  above,
  below,
  files,
  marks,
  flash,
  onJump,
  onMark,
  articleRef,
}: {
  doc: BookDocument
  win: Window
  above: number
  below: number
  files: string
  marks: Map<number, Mark[]>
  flash: number | null
  onJump: (block: number) => void
  onMark: (ids: number[], rect: DOMRect) => void
  articleRef: React.RefObject<HTMLElement | null>
}) {
  return (
    <article
      ref={articleRef}
      className="reader-text"
      onClick={(e) => {
        const mark = (e.target as Element).closest<HTMLElement>('mark[data-q]')
        if (!mark || !getSelection()?.isCollapsed) return
        onMark(mark.dataset.q!.split(',').map(Number), mark.getBoundingClientRect())
      }}
    >
      <div aria-hidden className="[overflow-anchor:none]" style={{ height: above }} />
      {doc.blocks.slice(win.from, win.to).map((b, i) => {
        const marked = marks.get(win.from + i)
        return <BlockView key={win.from + i} block={b} index={win.from + i} files={files} marks={marked} flash={marked ? flash : null} onJump={onJump} />
      })}
      <div aria-hidden className="[overflow-anchor:none]" style={{ height: below }} />
    </article>
  )
})

function Contents({ doc, position, onJump }: { doc: BookDocument; position: number; onJump: (block: number) => void }) {
  const here = chapterAt(doc.chapters, position)
  return (
    <Popover
      align="end"
      trigger={({ toggle }) => (
        <IconButton label="Contents" onClick={toggle} disabled={doc.chapters.length === 0}>
          <List className="size-4.5" />
        </IconButton>
      )}
    >
      {(close) => (
        <Panel className="max-h-[70vh] w-80 overflow-y-auto p-1.5">
          {doc.chapters.map((c, i) => (
            <button
              key={i}
              ref={(el) => {
                // Scrolls the list alone: scrollIntoView would scroll the book behind it too.
                const list = el?.parentElement
                if (!el || !list || c !== here) return
                list.scrollTop += el.getBoundingClientRect().top - list.getBoundingClientRect().top - (list.clientHeight - el.offsetHeight) / 2
              }}
              onClick={() => {
                close()
                onJump(c.block)
              }}
              className={`flex w-full items-baseline gap-3 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-hover ${c === here ? 'bg-press text-ink' : 'text-ink-2'}`}
              style={{ paddingLeft: `${0.625 + c.depth * 0.9}rem` }}
            >
              <span className="min-w-0 flex-1 truncate">{c.title}</span>
              <span className="shrink-0 text-2xs text-ink-3 tabular">{percent(c.at, doc.length)}%</span>
            </button>
          ))}
        </Panel>
      )}
    </Popover>
  )
}

function TextSize({ text }: { text: ReturnType<typeof useTextSize> }) {
  return (
    <Popover
      align="end"
      trigger={({ toggle }) => (
        <IconButton label="Text size" onClick={toggle}>
          <Type className="size-4.5" />
        </IconButton>
      )}
    >
      {() => (
        <Panel className="flex items-center gap-1 p-1.5">
          <IconButton label="Smaller" onClick={text.smaller} disabled={text.smallest}>
            <Minus className="size-4" />
          </IconButton>
          <span className="w-10 text-center text-sm text-ink-2 tabular">{text.size}</span>
          <IconButton label="Larger" onClick={text.larger} disabled={text.largest}>
            <Plus className="size-4" />
          </IconButton>
        </Panel>
      )}
    </Popover>
  )
}

/** Whether the pointer's been still a while (or the screen untouched), in focus mode. */
function useIdlePointer(on: boolean) {
  const [idle, setIdle] = useState(false)
  useEffect(() => {
    if (!on) return setIdle(false)
    let timer = setTimeout(() => setIdle(true), 2000)
    const move = () => {
      setIdle(false)
      clearTimeout(timer)
      timer = setTimeout(() => setIdle(true), 2000)
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerdown', move)
    return () => {
      clearTimeout(timer)
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerdown', move)
    }
  }, [on])
  return idle
}

export function Reader({ book, quote }: { book: BookDetail; quote?: number }) {
  const { data: doc, error } = useQuery(contentQuery(book.content))
  const focus = useFocus()
  const idle = useIdlePointer(focus)
  const text = useTextSize()
  const { article, bar, position, placed, win, above, below, goTo, jump } = useBlockWindow(book, doc, text.size, focus)
  const [hint, setHint] = useState(false)
  const clipsOn = useClipsOn()
  const marks = useQuotes(book.id)
  const byBlock = useMemo(() => (doc ? marksByBlock(doc, marks) : new Map<number, Mark[]>()), [doc, marks])
  const [picked, unpick] = useSelectionIn(article, doc)
  const [card, setCard] = useState<{ ids: number[]; rect: DOMRect } | null>(null)
  const [flash, setFlash] = useState<number | null>(null)
  const onMark = useCallback((ids: number[], rect: DOMRect) => setCard({ ids, rect }), [])

  // Opened from a quote: go to it, and point it out.
  const shownQuote = useRef(false)
  useEffect(() => {
    const m = marks.find((m) => m.quote.id === quote)
    if (!placed || !m || shownQuote.current) return
    shownQuote.current = true
    goTo(m.start)
    setFlash(m.quote.id)
    const t = setTimeout(() => setFlash(null), 2200)
    return () => clearTimeout(t)
  }, [placed, marks, quote, goTo])

  useEffect(() => () => setFocus(false), [])

  useEffect(() => {
    if (!focus) return setHint(false)
    setHint(true)
    const t = setTimeout(() => setHint(false), 2200)
    return () => clearTimeout(t)
  }, [focus])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement
      if (typing || e.metaKey || e.ctrlKey || e.altKey) return
      if (e.key === 'f') {
        e.preventDefault()
        setFocus(!focus)
      } else if (e.key === 'Escape' && focus) {
        e.preventDefault()
        setFocus(false)
      } else if ((e.key === '=' || e.key === '+') && !focus) text.larger()
      else if (e.key === '-' && !focus) text.smaller()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [focus, text])

  if (error)
    return (
      <Page>
        <Empty title="This book can't be opened">{(error as Error).message}</Empty>
      </Page>
    )

  const chapter = doc ? chapterAt(doc.chapters, position) : null
  const pct = doc ? percent(position, doc.length) : 0

  return (
    <div className={`min-h-dvh ${idle ? 'cursor-none' : ''}`}>
      {!focus && (
        <div ref={bar} className="sticky top-12 z-20 material-bar border-b border-line bg-canvas/85 backdrop-blur-xl md:top-0">
          <div className="mx-auto flex h-12 max-w-[60rem] items-center gap-1 px-3">
            <Link to="/book/$id" params={{ id: String(book.id) }} aria-label="Back to the book" className="grid size-8 shrink-0 place-items-center rounded-lg text-ink-2 transition-colors hover:bg-hover hover:text-ink">
              <ChevronLeft className="size-5" />
            </Link>
            <div className="min-w-0 flex-1 px-1.5">
              <p className="truncate text-[13px] font-medium">{book.title}</p>
              <p className="truncate text-xs text-ink-3">{chapter?.title ?? book.authors.join(', ')}</p>
            </div>
            <span className="px-2 text-xs text-ink-3 tabular">{pct}%</span>
            {doc && clipsOn && <QuoteList doc={doc} marks={marks} onJump={goTo} />}
            {doc && <Contents doc={doc} position={position} onJump={jump} />}
            <TextSize text={text} />
            <IconButton label="Focus (F)" onClick={() => setFocus(true)}>
              <Focus className="size-4.5" />
            </IconButton>
          </div>
          <div className="h-px bg-line">
            <div className="h-full bg-ink-2 transition-[width] duration-300" style={{ width: `${doc ? (position / Math.max(1, doc.length)) * 100 : 0}%` }} />
          </div>
        </div>
      )}
      {!doc ? (
        <div className="grid h-[60vh] place-items-center">
          <Spinner />
        </div>
      ) : (
        <div
          className={`mx-auto max-w-[38em] px-6 leading-[1.75] text-ink transition-opacity duration-150 ${focus ? 'py-[18vh]' : 'pt-10 pb-[40vh]'} ${placed ? 'opacity-100' : 'opacity-0'}`}
          style={{ fontSize: text.size } as CSSProperties}
        >
          <Text doc={doc} win={win} above={above} below={below} files={book.files} marks={byBlock} flash={flash} onJump={jump} onMark={onMark} articleRef={article} />
          <p className="mt-16 text-center text-sm text-ink-3 tabular">{pct >= 100 ? 'The end' : `${pct}% read`}</p>
        </div>
      )}
      {focus && (
        <button
          aria-label="Leave focus mode"
          onClick={() => setFocus(false)}
          className={`fixed top-4 right-4 z-50 grid size-9 place-items-center rounded-full bg-float/80 text-ink-2 backdrop-blur-md transition-opacity duration-500 hover:text-ink ${idle ? 'pointer-events-none opacity-0' : 'opacity-100'}`}
        >
          <Focus className="size-4.5" />
        </button>
      )}
      {picked && doc && !card && <SelectionBar book={book.id} doc={doc} picked={picked} onDone={unpick} />}
      {card && (
        <QuoteCard
          quotes={card.ids.flatMap((id) => marks.find((m) => m.quote.id === id)?.quote ?? [])}
          rect={card.rect}
          onClose={() => setCard(null)}
        />
      )}
      {hint && (
        <div className="pointer-events-none fixed inset-x-0 top-6 z-50 flex justify-center">
          <p className="animate-[fade-out_2.2s_ease-in_both] rounded-full bg-float/90 px-3.5 py-1.5 text-xs text-ink-2 shadow-lg backdrop-blur-md">Press Esc or F to leave focus mode</p>
        </div>
      )}
    </div>
  )
}
