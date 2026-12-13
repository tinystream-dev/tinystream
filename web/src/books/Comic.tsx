// SPDX-License-Identifier: AGPL-3.0-or-later
// Comics and manga: a page at a time, two facing pages as they were printed,
// or one long strip for webtoons. Where it's read to is kept in pages
// (packages/shared/src/comics.ts), so another screen opens on the same one.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowLeft, BookOpen, ChevronLeft, ChevronRight, Columns2, GalleryVertical, LayoutGrid, List, Maximize, Minimize, RectangleVertical, RotateCcw, SlidersHorizontal, X } from 'lucide-react'
import { type CSSProperties, type PointerEvent as ReactPointerEvent, type ReactNode, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { type BookDocument, chapterAt, createProgressSaver, fileUrl, nextInSeries } from '@tinystream/shared/books'
import { type Mode, type Page, aspectOf, pageAt, pageLabel, pagesOf, positionAt, singles, spreads, viewOf } from '@tinystream/shared/comics'
import { Link } from '../components/Link'
import { Squircle } from '../components/Squircle'
import { ButtonLink, Panel, Popover, Segmented, Spinner, Toggle, useTip } from '../components/ui'
import { request } from '../lib/api'
import { type BookDetail, BooksQuery, SaveReading, contentQuery, patchReading } from './api'
import { setFocus } from './focus'

type Fit = 'screen' | 'width'

/** How a series is read, kept for the series (or the book, if it's in none). */
type Prefs = { mode: Mode; rtl: boolean; cover: boolean }

/** How pages look, kept for every comic. */
type Look = { fit: Fit; width: number }

const LOOK_KEY = 'comic.look'
const prefsKey = (book: BookDetail) => `comic.${book.series ? `series.${book.series.toLowerCase()}` : `book.${book.id}`}`

function load<T extends object>(key: string, fallback: T): T {
  try {
    const saved = localStorage.getItem(key)
    return saved ? { ...fallback, ...JSON.parse(saved) } : fallback
  } catch {
    return fallback
  }
}

function save(key: string, value: object) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // Kept for this visit only.
  }
}

/** What suits a comic never opened here: a strip for webtoons, facing pages on a wide screen. */
function guess(doc: BookDocument, pages: Page[]): Prefs {
  const strips = pages.filter((p) => p.w && p.h && p.h > p.w * 2.2).length
  const mode: Mode = strips > pages.length / 3 ? 'scroll' : innerWidth > innerHeight * 1.1 ? 'double' : 'single'
  return { mode, rtl: !!doc.rtl, cover: true }
}

/** A page `size` CSS pixels wide. */
const thumb = (url: string, size: number) => `${url}?size=${Math.round(size * Math.min(devicePixelRatio || 1, 2))}`

/** Pages still to come (and one gone) that are fetched before they're turned to. */
const AHEAD = 3

const MAX_ZOOM = 4

function useSize(ref: React.RefObject<HTMLElement | null>) {
  const [size, setSize] = useState({ w: 0, h: 0 })
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }))
    ro.observe(el)
    return () => ro.disconnect()
  }, [ref])
  return size
}

function StageButton({
  label,
  onClick,
  active,
  disabled,
  className = '',
  children,
}: {
  label: string
  onClick?: () => void
  active?: boolean
  disabled?: boolean
  className?: string
  children: ReactNode
}) {
  const { props, tip } = useTip(label)
  return (
    <Squircle
      as="button"
      radius={10}
      aria-label={label}
      onClick={onClick}
      disabled={disabled}
      className={`grid size-10 shrink-0 place-items-center text-media-ink/85 transition-colors hover:bg-media-ink/10 hover:text-media-ink disabled:pointer-events-none disabled:opacity-35 ${active ? 'bg-media-ink/10 text-media-ink' : ''} ${className}`}
      {...props}
    >
      {children}
      {tip}
    </Squircle>
  )
}

export function ComicReader({ book }: { book: BookDetail }) {
  const { data: doc, error } = useQuery(contentQuery(book.content))

  // The shell steps aside, as for the text reader's focus mode.
  useEffect(() => {
    setFocus(true)
    return () => setFocus(false)
  }, [])

  return createPortal(
    <div className="fixed inset-0 z-40 bg-media-canvas text-media-ink select-none">
      {doc ? (
        <Comic book={book} doc={doc} />
      ) : (
        <div className="grid h-full place-items-center p-6 text-center">
          {error ? (
            <div>
              <p className="text-[15px] font-medium">This comic can't be opened</p>
              <p className="mt-2 text-sm text-media-ink/60">{(error as Error).message}</p>
              <ButtonLink to="/book/$id" params={{ id: String(book.id) }} className="mt-6">
                Back to the book
              </ButtonLink>
            </div>
          ) : (
            <Spinner className="size-6 text-media-ink/60" />
          )}
        </div>
      )}
    </div>,
    document.body,
  )
}

/** How far in, and where to; `smooth` eases into it rather than following a finger. */
type Zoom = { z: number; x: number; y: number; smooth?: boolean }
const UNZOOMED: Zoom = { z: 1, x: 0, y: 0 }

function Comic({ book, doc }: { book: BookDetail; doc: BookDocument }) {
  const qc = useQueryClient()
  const pages = useMemo(() => pagesOf(doc), [doc])
  const [prefs, setPrefs] = useState<Prefs>(() => load(prefsKey(book), guess(doc, pages)))
  const [look, setLook] = useState<Look>(() => load(LOOK_KEY, { fit: 'screen', width: 60 }))
  const change = (p: Partial<Prefs>) =>
    setPrefs((was) => {
      const next = { ...was, ...p }
      save(prefsKey(book), next)
      return next
    })
  const restyle = (l: Partial<Look>) =>
    setLook((was) => {
      const next = { ...was, ...l }
      save(LOOK_KEY, next)
      return next
    })

  const views = useMemo(() => (prefs.mode === 'double' ? spreads(pages, prefs.cover) : singles(pages)), [pages, prefs.mode, prefs.cover])
  const start = useRef(book.reading && !book.reading.finished ? pageAt(book.reading.position, pages.length) : 0)
  const [page, setPage] = useState(start.current)
  const view = viewOf(views, page)
  // A strip says where it's scrolled to itself; this is where it's been asked to go.
  const [jump, setJump] = useState({ page: start.current, n: 0 })
  const [atEnd, setAtEnd] = useState(false)
  const [ended, setEnded] = useState(false)
  const [chrome, setChrome] = useState(true)
  const [grid, setGrid] = useState(false)
  const [menu, setMenu] = useState(false)
  const [fullscreen, setFullscreen] = useState(!!document.fullscreenElement)
  const [zoom, setZoom] = useState<Zoom>(UNZOOMED)
  const root = useRef<HTMLDivElement>(null)
  const files = book.files
  const url = useCallback((p: Page) => fileUrl(files, p.src), [files])

  const { data: library } = useQuery({
    queryKey: ['books', 'library', book.library],
    queryFn: async () => (await request(BooksQuery, { library: book.library })).books,
    enabled: ended || atEnd,
  })
  const next = library ? nextInSeries(book, library) : null

  const saver = useMemo(
    () =>
      createProgressSaver(async (p) => {
        const r = await request(SaveReading, { id: book.id, position: p })
        patchReading(qc, book.id, r.saveReading.reading ?? null)
        void qc.invalidateQueries({ queryKey: ['books', 'home'] })
      }),
    [book.id, qc],
  )
  useEffect(() => saver.known(start.current), [saver])

  const position = prefs.mode === 'scroll' ? (atEnd ? doc.length : page) : positionAt(views, view, doc.length)
  useEffect(() => saver.update(position), [saver, position])

  useEffect(() => {
    const leave = () => saver.flush()
    const hidden = () => document.visibilityState === 'hidden' && saver.flush()
    window.addEventListener('pagehide', leave)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', leave)
      document.removeEventListener('visibilitychange', hidden)
      saver.flush()
    }
  }, [saver])

  const go = useCallback(
    (v: number) => {
      setZoom(UNZOOMED)
      if (v >= views.length) return setEnded(true)
      setEnded(false)
      setPage(views[Math.max(0, v)][0])
    },
    [views],
  )
  const goToPage = useCallback(
    (p: number) => {
      setZoom(UNZOOMED)
      setEnded(false)
      setPage(p)
      setJump((j) => ({ page: p, n: j.n + 1 }))
    },
    [],
  )
  const forward = useCallback(() => go(view + 1), [go, view])
  const back = useCallback(() => (ended ? setEnded(false) : go(view - 1)), [ended, go, view])
  const leftward = prefs.rtl ? forward : back
  const rightward = prefs.rtl ? back : forward

  // Fetches the pages about to be turned to.
  useEffect(() => {
    if (prefs.mode === 'scroll') return
    const soon = [...views.slice(view + 1, view + 1 + AHEAD), views[view - 1] ?? []].flat()
    const pictures = soon.map((i) => {
      const img = new Image()
      img.decoding = 'async'
      img.src = url(pages[i])
      return img
    })
    return () => pictures.forEach((img) => (img.src = ''))
  }, [view, views, pages, url, prefs.mode])

  // The bars go once the pointer rests, unless something in them is open.
  const idle = useRef<ReturnType<typeof setTimeout>>(undefined)
  const wake = useCallback(() => {
    setChrome(true)
    clearTimeout(idle.current)
    idle.current = setTimeout(() => setChrome(false), 2600)
  }, [])
  useEffect(() => {
    wake()
    return () => clearTimeout(idle.current)
  }, [wake])
  const shown = chrome || menu || grid || ended

  useEffect(() => {
    const onChange = () => setFullscreen(!!document.fullscreenElement)
    document.addEventListener('fullscreenchange', onChange)
    return () => document.removeEventListener('fullscreenchange', onChange)
  }, [])
  const toggleFullscreen = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen()
    else void root.current?.requestFullscreen()
  }, [])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || e.target instanceof HTMLInputElement) return
      if (grid) return e.key === 'Escape' && setGrid(false)
      const strip = prefs.mode === 'scroll'
      const keys: Record<string, (() => void) | undefined> = {
        f: toggleFullscreen,
        g: () => setGrid(true),
        ArrowLeft: strip ? undefined : leftward,
        ArrowRight: strip ? undefined : rightward,
        ' ': strip ? undefined : e.shiftKey ? back : forward,
        PageDown: strip ? undefined : forward,
        PageUp: strip ? undefined : back,
        Home: strip ? undefined : () => go(0),
        End: strip ? undefined : () => go(views.length - 1),
        ArrowDown: strip || look.fit === 'width' || zoom.z > 1 ? undefined : forward,
        ArrowUp: strip || look.fit === 'width' || zoom.z > 1 ? undefined : back,
        Escape: zoom.z > 1 ? () => setZoom(UNZOOMED) : ended ? () => setEnded(false) : undefined,
      }
      const act = keys[e.key]
      if (!act) return
      e.preventDefault()
      act()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [grid, prefs.mode, look.fit, zoom.z, ended, views.length, leftward, rightward, forward, back, go, toggleFullscreen])

  const chapter = chapterAt(doc.chapters, page)
  const label = pageLabel(prefs.mode === 'scroll' ? [page] : views[view])

  return (
    <div
      ref={root}
      className={`absolute inset-0 overflow-hidden bg-media-canvas ${shown ? '' : 'cursor-none'}`}
      onPointerMove={(e) => e.pointerType === 'mouse' && wake()}
    >
      {prefs.mode === 'scroll' ? (
        <Strip
          pages={pages}
          url={url}
          width={look.width}
          jump={jump}
          onPage={(p, end) => {
            setPage(p)
            setAtEnd(end)
          }}
          onTap={() => (shown ? setChrome(false) : wake())}
          end={<EndCard book={book} next={next} onAgain={() => goToPage(0)} />}
        />
      ) : (
        <Stage
          pages={pages}
          shown={views[view] ?? []}
          url={url}
          rtl={prefs.rtl}
          fit={look.fit}
          zoom={zoom}
          onZoom={setZoom}
          onLeft={leftward}
          onRight={rightward}
          onTap={() => (shown ? setChrome(false) : wake())}
        />
      )}

      {ended && prefs.mode !== 'scroll' && (
        <div className="absolute inset-0 z-10 grid place-items-center bg-media-shade/70 p-6 backdrop-blur-sm animate-[fade_200ms_ease-out]" onClick={() => setEnded(false)}>
          <div onClick={(e) => e.stopPropagation()}>
            <EndCard book={book} next={next} onAgain={() => go(0)} />
          </div>
        </div>
      )}

      <div
        className={`absolute inset-x-0 top-0 z-20 flex items-center gap-2 bg-linear-to-b from-media-shade/75 to-transparent px-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-12 transition-opacity duration-300 sm:px-5 ${shown ? 'opacity-100' : 'pointer-events-none opacity-0'}`}
      >
        <Link
          to="/book/$id"
          params={{ id: String(book.id) }}
          aria-label="Back to the book"
          className="grid size-10 shrink-0 place-items-center rounded-[10px] text-media-ink/85 transition-colors hover:bg-media-ink/10 hover:text-media-ink"
        >
          <ArrowLeft className="size-5" />
        </Link>
        <div className="min-w-0 flex-1 px-1">
          <p className="truncate text-[15px] font-medium">{book.title}</p>
          <p className="truncate text-[13px] text-media-ink/60 tabular">
            {chapter?.title && <span>{chapter.title} · </span>}
            Page {label} of {pages.length}
          </p>
        </div>
        {doc.chapters.length > 0 && <Contents doc={doc} page={page} onJump={goToPage} onOpen={setMenu} />}
        <StageButton label="Pages (G)" onClick={() => setGrid(true)}>
          <LayoutGrid className="size-4.5" />
        </StageButton>
        <Settings prefs={prefs} look={look} onPrefs={change} onLook={restyle} onOpen={setMenu} />
        <StageButton label={fullscreen ? 'Leave full screen (F)' : 'Full screen (F)'} onClick={toggleFullscreen} className="max-sm:hidden">
          {fullscreen ? <Minimize className="size-4.5" /> : <Maximize className="size-4.5" />}
        </StageButton>
      </div>

      {prefs.mode !== 'scroll' && (
        <div
          className={`absolute inset-x-0 bottom-0 z-20 flex items-center gap-2 bg-linear-to-t from-media-shade/80 via-media-shade/40 to-transparent px-3 pt-16 pb-[max(0.75rem,env(safe-area-inset-bottom))] transition-opacity duration-300 sm:px-5 ${shown ? 'opacity-100' : 'pointer-events-none opacity-0'}`}
        >
          <StageButton label={prefs.rtl ? 'Next page' : 'Previous page'} onClick={leftward} disabled={prefs.rtl ? ended : view === 0}>
            <ChevronLeft className="size-5" />
          </StageButton>
          <Scrubber views={views} view={view} pages={pages} url={url} rtl={prefs.rtl} onPick={go} />
          <StageButton label={prefs.rtl ? 'Previous page' : 'Next page'} onClick={rightward} disabled={prefs.rtl ? view === 0 : ended}>
            <ChevronRight className="size-5" />
          </StageButton>
          <span className="hidden w-24 shrink-0 text-right text-[13px] text-media-ink/70 tabular sm:block">
            {label} <span className="text-media-ink/40">/ {pages.length}</span>
          </span>
        </div>
      )}

      {grid && (
        <Grid
          doc={doc}
          pages={pages}
          url={url}
          current={prefs.mode === 'scroll' ? [page] : (views[view] ?? [])}
          rtl={prefs.rtl && prefs.mode !== 'scroll'}
          onPick={(p) => {
            setGrid(false)
            goToPage(p)
          }}
          onClose={() => setGrid(false)}
        />
      )}
    </div>
  )
}

/** A page's picture, sized by whoever lays it out, with a spinner until it's in. */
function Picture({ src, style, className = '', onAspect }: { src: string; style?: CSSProperties; className?: string; onAspect?: (aspect: number) => void }) {
  const [state, setState] = useState<'loading' | 'shown' | 'failed'>('loading')
  useEffect(() => setState('loading'), [src])
  return (
    <div className={`relative shrink-0 ${className}`} style={style}>
      {state !== 'shown' && (
        <div className="absolute inset-0 grid place-items-center bg-media-ink/[0.03]">
          {state === 'loading' ? <Spinner className="size-5 text-media-ink/40" /> : <p className="text-sm text-media-ink/50">This page can't be shown</p>}
        </div>
      )}
      <img
        src={src}
        alt=""
        draggable={false}
        decoding="async"
        onLoad={(e) => {
          setState('shown')
          const img = e.currentTarget
          if (img.naturalWidth && img.naturalHeight) onAspect?.(img.naturalWidth / img.naturalHeight)
        }}
        onError={() => setState('failed')}
        className={`block size-full object-contain transition-opacity duration-150 ${state === 'shown' ? 'opacity-100' : 'opacity-0'}`}
      />
    </div>
  )
}

/**
 * The page or facing pages on screen. A click (or tap) on either side turns
 * the page that way, one in the middle shows the bars; swiping turns too, and
 * a double click or pinch zooms in.
 */
function Stage({
  pages,
  shown,
  url,
  rtl,
  fit,
  zoom,
  onZoom,
  onLeft,
  onRight,
  onTap,
}: {
  pages: Page[]
  shown: number[]
  url: (p: Page) => string
  rtl: boolean
  fit: Fit
  zoom: Zoom
  onZoom: (z: Zoom) => void
  onLeft: () => void
  onRight: () => void
  onTap: () => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  const { w, h } = useSize(ref)
  const [aspects, setAspects] = useState<Record<number, number>>({})
  const aspect = (i: number) => aspects[i] ?? aspectOf(pages[i])
  const total = shown.reduce((sum, i) => sum + aspect(i), 0) || 0.7
  const height = fit === 'screen' ? Math.min(h, w / total) : w / total
  const content = { w: height * total, h: height }
  // Facing pages are laid out right to left in a book read that way.
  const order = rtl ? [...shown].reverse() : shown

  const clamp = useCallback(
    (z: Zoom): Zoom => {
      if (z.z <= 1.01) return UNZOOMED
      const mx = Math.max(0, (content.w * z.z - w) / 2)
      const my = Math.max(0, (Math.min(content.h, h) * z.z - h) / 2)
      return { z: z.z, x: Math.max(-mx, Math.min(mx, z.x)), y: Math.max(-my, Math.min(my, z.y)) }
    },
    [content.w, content.h, w, h],
  )

  /** Zooms to `z`, keeping the point `px`, `py` (from the stage's centre) where it is. */
  const zoomAt = (z: number, px: number, py: number, smooth = false) => {
    const scale = z / zoom.z
    onZoom({ ...clamp({ z, x: px - (px - zoom.x) * scale, y: py - (py - zoom.y) * scale }), smooth })
  }

  const pointers = useRef(new Map<number, { x: number; y: number }>())
  const gesture = useRef<{ x: number; y: number; t: number; zoom: Zoom; moved: boolean; pinch?: { d: number; z: number } } | null>(null)

  const fromCentre = (e: { clientX: number; clientY: number }) => {
    const r = ref.current!.getBoundingClientRect()
    return { x: e.clientX - r.left - r.width / 2, y: e.clientY - r.top - r.height / 2 }
  }

  const onPointerDown = (e: ReactPointerEvent) => {
    if (e.button !== 0) return
    e.currentTarget.setPointerCapture(e.pointerId)
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (pointers.current.size === 2) {
      const [a, b] = [...pointers.current.values()]
      gesture.current = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, t: Date.now(), zoom, moved: true, pinch: { d: Math.hypot(a.x - b.x, a.y - b.y), z: zoom.z } }
    } else gesture.current = { x: e.clientX, y: e.clientY, t: Date.now(), zoom, moved: false }
  }

  const onPointerMove = (e: ReactPointerEvent) => {
    const g = gesture.current
    if (!g || !pointers.current.has(e.pointerId)) return
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (g.pinch && pointers.current.size === 2) {
      const [a, b] = [...pointers.current.values()]
      const z = Math.max(1, Math.min(MAX_ZOOM, (g.pinch.z * Math.hypot(a.x - b.x, a.y - b.y)) / g.pinch.d))
      const r = ref.current!.getBoundingClientRect()
      const px = g.x - r.left - r.width / 2
      const py = g.y - r.top - r.height / 2
      const scale = z / g.zoom.z
      return onZoom(clamp({ z, x: px - (px - g.zoom.x) * scale, y: py - (py - g.zoom.y) * scale }))
    }
    const dx = e.clientX - g.x
    const dy = e.clientY - g.y
    if (Math.hypot(dx, dy) > 8) g.moved = true
    if (g.zoom.z > 1 && g.moved) onZoom(clamp({ ...g.zoom, x: g.zoom.x + dx, y: g.zoom.y + dy }))
  }

  const lastTap = useRef({ t: 0, x: 0, y: 0 })
  const onPointerUp = (e: ReactPointerEvent) => {
    pointers.current.delete(e.pointerId)
    const g = gesture.current
    if (!g || pointers.current.size > 0) return
    gesture.current = null
    if (g.pinch) return
    const dx = e.clientX - g.x
    const dy = e.clientY - g.y
    if (g.moved) {
      // A swipe: the pages move with the finger, so the next one comes from the side it moved away from.
      if (zoom.z <= 1 && e.pointerType !== 'mouse' && Math.abs(dx) > 50 && Math.abs(dx) > Math.abs(dy) * 1.5) (dx < 0 ? onRight : onLeft)()
      return
    }
    const r = ref.current!.getBoundingClientRect()
    const third = (e.clientX - r.left) / r.width
    const now = Date.now()
    const double = now - lastTap.current.t < 320 && Math.hypot(e.clientX - lastTap.current.x, e.clientY - lastTap.current.y) < 30
    lastTap.current = { t: now, x: e.clientX, y: e.clientY }
    if (third > 0.3 && third < 0.7) {
      if (!double) return onTap()
      const p = fromCentre(e)
      return zoom.z > 1 ? onZoom({ ...UNZOOMED, smooth: true }) : zoomAt(2.5, p.x, p.y, true)
    }
    if (zoom.z > 1) return
    if (third <= 0.3) onLeft()
    else onRight()
  }

  const onWheel = (e: React.WheelEvent) => {
    if (e.ctrlKey) {
      const p = fromCentre(e)
      zoomAt(Math.max(1, Math.min(MAX_ZOOM, zoom.z * Math.exp(-e.deltaY / 300))), p.x, p.y)
    } else if (zoom.z > 1) onZoom(clamp({ ...zoom, x: zoom.x - e.deltaX, y: zoom.y - e.deltaY }))
  }

  // Ctrl and the wheel zoom the pages, not the browser's view of them.
  useEffect(() => {
    const el = ref.current
    const stop = (e: WheelEvent) => e.ctrlKey && e.preventDefault()
    el?.addEventListener('wheel', stop, { passive: false })
    return () => el?.removeEventListener('wheel', stop)
  }, [])

  // A page fitted to the width starts at its top, and the arrow keys scroll it.
  useLayoutEffect(() => {
    ref.current?.scrollTo({ top: 0 })
    ref.current?.focus({ preventScroll: true })
  }, [shown])

  return (
    <div
      ref={ref}
      tabIndex={-1}
      className={`absolute inset-0 outline-none ${fit === 'width' && zoom.z <= 1 ? 'overflow-y-auto' : 'overflow-hidden'} ${zoom.z > 1 ? 'cursor-grab active:cursor-grabbing' : ''}`}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={(e) => {
        pointers.current.delete(e.pointerId)
        gesture.current = null
      }}
      onWheel={onWheel}
      style={{ touchAction: fit === 'width' && zoom.z <= 1 ? 'pan-y' : 'none' }}
    >
      {w > 0 && (
        <div className="flex min-h-full items-center justify-center">
          <div
            className={`flex will-change-transform ${zoom.smooth ? 'transition-transform duration-200 ease-out' : ''}`}
            style={{ width: content.w, height: content.h, transform: `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.z})` }}
          >
            {order.map((i) => (
              <Picture
                key={i}
                src={url(pages[i])}
                style={{ width: aspect(i) * height, height }}
                onAspect={(a) => !pages[i].w && setAspects((was) => (Math.abs((was[i] ?? 0) - a) < 0.01 ? was : { ...was, [i]: a }))}
              />
            ))}
          </div>
        </div>
      )}
    </div>
  )
}

/** The pages one under another, as webtoons are drawn. */
function Strip({
  pages,
  url,
  width,
  jump,
  onPage,
  onTap,
  end,
}: {
  pages: Page[]
  url: (p: Page) => string
  width: number
  jump: { page: number; n: number }
  onPage: (page: number, end: boolean) => void
  onTap: () => void
  end: ReactNode
}) {
  const ref = useRef<HTMLDivElement>(null)
  const column = useRef<HTMLDivElement>(null)
  const report = useRef(onPage)
  report.current = onPage

  useLayoutEffect(() => {
    const el = ref.current
    const target = column.current?.children[jump.page] as HTMLElement | undefined
    if (el && target) el.scrollTop = target.offsetTop
    el?.focus({ preventScroll: true })
  }, [jump])

  useEffect(() => {
    const el = ref.current
    if (!el) return
    let frame = 0
    const onScroll = () => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        const kids = column.current?.children
        if (!kids?.length) return
        const line = el.scrollTop + el.clientHeight * 0.3
        let lo = 0
        let hi = Math.min(kids.length, pages.length) - 1
        while (lo < hi) {
          const mid = (lo + hi + 1) >> 1
          if ((kids[mid] as HTMLElement).offsetTop <= line) lo = mid
          else hi = mid - 1
        }
        report.current(lo, el.scrollTop + el.clientHeight >= el.scrollHeight - 8)
      })
    }
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      cancelAnimationFrame(frame)
      el.removeEventListener('scroll', onScroll)
    }
  }, [pages.length])

  return (
    <div ref={ref} tabIndex={-1} className="absolute inset-0 overflow-y-auto outline-none [overflow-anchor:auto]" onClick={onTap}>
      <div ref={column} className="mx-auto" style={{ width: `max(min(100%, 22rem), ${width}%)` }}>
        {pages.map((p) => (
          <StripPage key={p.index} src={url(p)} aspect={aspectOf(p)} />
        ))}
        <div className="grid place-items-center px-6 py-24" onClick={(e) => e.stopPropagation()}>
          {end}
        </div>
      </div>
    </div>
  )
}

function StripPage({ src, aspect }: { src: string; aspect: number }) {
  const [ratio, setRatio] = useState(aspect)
  return (
    <img
      src={src}
      alt=""
      loading="lazy"
      decoding="async"
      draggable={false}
      onLoad={(e) => e.currentTarget.naturalWidth && setRatio(e.currentTarget.naturalWidth / e.currentTarget.naturalHeight)}
      className="block w-full bg-media-ink/[0.03]"
      style={{ aspectRatio: ratio }}
    />
  )
}

/** Where in the book a view is: drag along it, or hover for a look at the page there. */
function Scrubber({ views, view, pages, url, rtl, onPick }: { views: number[][]; view: number; pages: Page[]; url: (p: Page) => string; rtl: boolean; onPick: (view: number) => void }) {
  const bar = useRef<HTMLDivElement>(null)
  const [hover, setHover] = useState<number | null>(null)
  const [drag, setDrag] = useState<number | null>(null)
  const last = Math.max(1, views.length - 1)
  const at = (clientX: number) => {
    const r = bar.current!.getBoundingClientRect()
    const f = Math.max(0, Math.min(1, (clientX - r.left) / r.width))
    return Math.round((rtl ? 1 - f : f) * last)
  }
  const left = (v: number) => `${((rtl ? last - v : v) / last) * 100}%`
  const shown = drag ?? view
  const peek = hover ?? drag
  return (
    <div
      ref={bar}
      className="group relative mx-1 flex h-10 min-w-0 flex-1 cursor-pointer touch-none items-center"
      onPointerMove={(e) => {
        if (e.pointerType === 'mouse') setHover(at(e.clientX))
        if (drag !== null) setDrag(at(e.clientX))
      }}
      onPointerLeave={() => setHover(null)}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        setDrag(at(e.clientX))
      }}
      onPointerUp={(e) => {
        if (drag !== null) onPick(at(e.clientX))
        setDrag(null)
      }}
      onKeyDown={(e) => {
        const by = { ArrowLeft: rtl ? 1 : -1, ArrowRight: rtl ? -1 : 1 }[e.key]
        if (!by) return
        e.preventDefault()
        e.stopPropagation()
        onPick(Math.max(0, Math.min(views.length - 1, view + by)))
      }}
      role="slider"
      tabIndex={0}
      aria-label="Page"
      aria-valuemin={1}
      aria-valuemax={pages.length}
      aria-valuenow={(views[view]?.[0] ?? 0) + 1}
    >
      <div className="absolute inset-x-0 h-1 overflow-hidden rounded-full bg-media-ink/20 transition-[height] duration-150 group-hover:h-1.5">
        <div className={`absolute inset-y-0 bg-media-ink ${rtl ? 'right-0' : 'left-0'}`} style={{ width: `${(shown / last) * 100}%` }} />
      </div>
      <div
        className="absolute size-3.5 -translate-x-1/2 rounded-full bg-media-ink shadow-[0_0_0_4px_color-mix(in_srgb,var(--color-media-ink)_15%,transparent)]"
        style={{ left: left(shown) }}
      />
      {peek !== null && views[peek] && (
        <div className="pointer-events-none absolute bottom-9 -translate-x-1/2 text-center" style={{ left: `clamp(4.5rem, ${left(peek)}, calc(100% - 4.5rem))` }}>
          <div className={`flex gap-px overflow-hidden rounded-lg bg-media-panel shadow-xl ${rtl ? 'flex-row-reverse' : ''}`}>
            {views[peek].map((i) => (
              <img key={i} src={thumb(url(pages[i]), 96)} alt="" className="h-36 w-auto object-contain" style={{ aspectRatio: aspectOf(pages[i]) }} />
            ))}
          </div>
          <span className="mt-1.5 inline-block rounded-lg bg-media-panel/90 px-2 py-1 text-xs whitespace-nowrap text-media-ink backdrop-blur-md tabular">{pageLabel(views[peek])}</span>
        </div>
      )}
    </div>
  )
}

/** Every page small, to go straight to one. */
function Grid({
  doc,
  pages,
  url,
  current,
  rtl,
  onPick,
  onClose,
}: {
  doc: BookDocument
  pages: Page[]
  url: (p: Page) => string
  current: number[]
  rtl: boolean
  onPick: (page: number) => void
  onClose: () => void
}) {
  const list = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const here = list.current?.querySelector<HTMLElement>('[data-current]')
    const box = list.current
    if (here && box) box.scrollTop = here.offsetTop - box.clientHeight / 2 + here.offsetHeight / 2
  }, [])
  const starts = new Map(doc.chapters.map((c) => [c.block, c.title]))
  return (
    <div className="absolute inset-0 z-30 flex flex-col bg-media-canvas/95 backdrop-blur-xl animate-[fade_150ms_ease-out]">
      <div className="flex items-center gap-3 px-4 pt-[max(0.75rem,env(safe-area-inset-top))] pb-3 sm:px-6">
        <p className="flex-1 text-[15px] font-medium">
          Pages <span className="ml-1 text-media-ink/50 tabular">{pages.length}</span>
        </p>
        <StageButton label="Close (Esc)" onClick={onClose}>
          <X className="size-5" />
        </StageButton>
      </div>
      <div ref={list} className="relative min-h-0 flex-1 overflow-y-auto px-4 pb-10 sm:px-6">
        <div dir={rtl ? 'rtl' : 'ltr'} className="grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-x-3 gap-y-5 sm:grid-cols-[repeat(auto-fill,minmax(8rem,1fr))]">
          {pages.map((p, i) => {
            const on = current.includes(i)
            const chapter = starts.get(p.index)
            return (
              <button key={i} data-current={on && i === current[0] ? '' : undefined} onClick={() => onPick(i)} className="group min-w-0 text-left">
                <div className={`relative overflow-hidden rounded-lg bg-media-ink/5 ring-2 transition ${on ? 'ring-media-ink' : 'ring-transparent group-hover:ring-media-ink/40'}`} style={{ aspectRatio: 0.7 }}>
                  <img src={thumb(url(p), 128)} alt="" loading="lazy" decoding="async" className="size-full object-contain" />
                  {chapter && <span dir="ltr" className="absolute inset-x-1 top-1 truncate rounded-md bg-media-shade/75 px-1.5 py-0.5 text-2xs text-media-ink backdrop-blur-md">{chapter}</span>}
                </div>
                <p className={`mt-1.5 text-center text-xs tabular ${on ? 'text-media-ink' : 'text-media-ink/50'}`}>{i + 1}</p>
              </button>
            )
          })}
        </div>
      </div>
    </div>
  )
}

function Contents({ doc, page, onJump, onOpen }: { doc: BookDocument; page: number; onJump: (page: number) => void; onOpen: (open: boolean) => void }) {
  const here = chapterAt(doc.chapters, page)
  return (
    <Popover
      align="end"
      onOpenChange={onOpen}
      trigger={({ toggle }) => (
        <StageButton label="Chapters" onClick={toggle}>
          <List className="size-4.5" />
        </StageButton>
      )}
    >
      {(close) => (
        <Panel className="max-h-[70vh] w-80 overflow-y-auto p-1.5">
          {doc.chapters.map((c, i) => (
            <button
              key={i}
              onClick={() => {
                close()
                onJump(c.block)
              }}
              className={`flex w-full items-baseline gap-3 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-hover ${c === here ? 'bg-press text-ink' : 'text-ink-2'}`}
            >
              <span className="min-w-0 flex-1 truncate">{c.title}</span>
              <span className="shrink-0 text-2xs text-ink-3 tabular">p. {c.block + 1}</span>
            </button>
          ))}
        </Panel>
      )}
    </Popover>
  )
}

function Setting({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="px-1 py-2">
      <p className="mb-2 text-xs font-medium text-ink-2">{label}</p>
      {children}
      {hint && <p className="mt-1.5 text-2xs leading-relaxed text-ink-3">{hint}</p>}
    </div>
  )
}

function Settings({ prefs, look, onPrefs, onLook, onOpen }: { prefs: Prefs; look: Look; onPrefs: (p: Partial<Prefs>) => void; onLook: (l: Partial<Look>) => void; onOpen: (open: boolean) => void }) {
  const paged = prefs.mode !== 'scroll'
  return (
    <Popover
      align="end"
      onOpenChange={onOpen}
      trigger={({ toggle, open }) => (
        <StageButton label="Reading settings" onClick={toggle} active={open}>
          <SlidersHorizontal className="size-4.5" />
        </StageButton>
      )}
    >
      {() => (
        <Panel className="w-76 p-2.5">
          <Setting label="Layout">
            <Segmented
              fill
              value={prefs.mode}
              onChange={(mode) => onPrefs({ mode })}
              options={[
                { value: 'single', label: <RectangleVertical className="size-4" />, title: 'One page' },
                { value: 'double', label: <Columns2 className="size-4" />, title: 'Two pages' },
                { value: 'scroll', label: <GalleryVertical className="size-4" />, title: 'Long strip' },
              ]}
            />
            <p className="mt-1.5 text-center text-2xs text-ink-3">{{ single: 'One page', double: 'Two pages', scroll: 'Long strip' }[prefs.mode]}</p>
          </Setting>
          {paged && (
            <Setting label="Reading direction">
              <Segmented
                fill
                size="sm"
                value={prefs.rtl ? 'rtl' : 'ltr'}
                onChange={(d) => onPrefs({ rtl: d === 'rtl' })}
                options={[
                  { value: 'rtl', label: 'Right to left' },
                  { value: 'ltr', label: 'Left to right' },
                ]}
              />
            </Setting>
          )}
          {paged && (
            <Setting label="Fit">
              <Segmented
                fill
                size="sm"
                value={look.fit}
                onChange={(fit) => onLook({ fit })}
                options={[
                  { value: 'screen', label: 'Screen' },
                  { value: 'width', label: 'Width' },
                ]}
              />
            </Setting>
          )}
          {prefs.mode === 'double' && (
            <label className="flex cursor-pointer items-start gap-3 px-1 py-2">
              <span className="flex-1">
                <span className="block text-xs font-medium text-ink-2">Cover on its own</span>
                <span className="mt-0.5 block text-2xs leading-relaxed text-ink-3">Turn off if facing pages come out a page apart.</span>
              </span>
              <Toggle checked={prefs.cover} onChange={(cover) => onPrefs({ cover })} label="Cover on its own" />
            </label>
          )}
          {!paged && (
            <Setting label="Width">
              <input
                type="range"
                min={30}
                max={100}
                step={5}
                value={look.width}
                onChange={(e) => onLook({ width: Number(e.target.value) })}
                className="w-full accent-[var(--color-accent)]"
                aria-label="Width"
              />
            </Setting>
          )}
        </Panel>
      )}
    </Popover>
  )
}

function EndCard({ book, next, onAgain }: { book: BookDetail; next: { id: number; title: string; cover?: string | null } | null; onAgain: () => void }) {
  return (
    <div className="w-full max-w-sm text-center animate-[pop_200ms_ease-out]">
      <p className="text-xs font-medium tracking-wide text-media-ink/50 uppercase">The end</p>
      <p className="mt-2 text-xl font-semibold text-balance">{book.title}</p>
      <div className="mt-6 flex flex-col gap-2">
        {next && (
          <ButtonLink to="/read/$id" params={{ id: String(next.id) }} variant="primary" size="lg">
            <BookOpen className="size-4.5" />
            <span className="truncate">Read {next.title}</span>
          </ButtonLink>
        )}
        <div className="flex gap-2">
          <ButtonLink to="/book/$id" params={{ id: String(book.id) }} size="lg" className="flex-1">
            Book details
          </ButtonLink>
          <button
            onClick={onAgain}
            className="inline-flex h-11 whitespace-nowrap flex-1 items-center justify-center gap-2 rounded-[11px] bg-media-ink/10 px-4 text-[15px] font-medium text-media-ink transition-colors hover:bg-media-ink/15"
          >
            <RotateCcw className="size-4" /> Start over
          </button>
        </div>
      </div>
    </div>
  )
}
