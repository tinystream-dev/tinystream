// SPDX-License-Identifier: AGPL-3.0-or-later
// Comics and manga (web/src/books/Comic.tsx): a page, or two facing pages, at
// a time, swiped through the way the book reads, or one long strip for
// webtoons. Where it's read to is kept in pages (packages/shared/src/comics.ts),
// so the web, or another phone, opens on the same one.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { type BookDocument, chapterAt, createProgressSaver, fileUrl, nextInSeries } from '@tinystream/shared/books'
import { type Mode, type Page, aspectOf, pageAt, pageLabel, pagesOf, positionAt, singles, spreads, viewOf } from '@tinystream/shared/comics'
import { Image } from 'expo-image'
import { type Href, useRouter } from 'expo-router'
import { ArrowLeft, BookOpen, ChevronLeft, ChevronRight, LayoutGrid, List, RotateCcw, SlidersHorizontal } from 'lucide-react-native'
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AppState, FlatList, Pressable, ScrollView, StyleSheet, Text, View, type ViewToken, useWindowDimensions } from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import Animated, { useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { scheduleOnRN } from 'react-native-worklets'
import { haptic } from '../../modules/haptics'
import { setImmersive } from '../../modules/player'
import { type BookDetail, SaveReading, booksQuery, patchReading } from '../books'
import { Img } from '../components/Img'
import { Sheet } from '../components/Sheet'
import { Button, IconButton, Segmented, Toggle } from '../components/ui'
import { resolve } from '../lib/address'
import { authHeaders } from '../lib/graphql'
import { useApi, useConnection } from '../session'
import { read, write } from '../storage'
import { useTheme } from '../theme/ThemeProvider'
import { withAlpha } from '../theme/materials'

/** How a series is read, kept for the series (or the book, if it's in none). */
type Prefs = { mode: Mode; rtl: boolean; cover: boolean }

const prefsKey = (book: BookDetail) => `comic.${book.series ? `series.${book.series.toLowerCase()}` : `book.${book.id}`}`

/** What suits a comic never opened here: a strip for webtoons, a page at a time otherwise. */
function guess(doc: BookDocument, pages: Page[], landscape: boolean): Prefs {
  const strips = pages.filter((p) => p.w && p.h && p.h > p.w * 2.2).length
  const mode: Mode = strips > pages.length / 3 ? 'scroll' : landscape ? 'double' : 'single'
  return { mode, rtl: !!doc.rtl, cover: true }
}

/** Pages still to come that are fetched before they're turned to. */
const AHEAD = 3
const MAX_ZOOM = 4

export function ComicReader({ book, doc }: { book: BookDetail; doc: BookDocument }) {
  const api = useApi()
  const qc = useQueryClient()
  const router = useRouter()
  const connection = useConnection()
  const insets = useSafeAreaInsets()
  const { tokens } = useTheme()
  const { width, height } = useWindowDimensions()
  const pages = useMemo(() => pagesOf(doc), [doc])
  const [prefs, setPrefs] = useState<Prefs>(() => ({ ...guess(doc, pages, width > height), ...read<Partial<Prefs>>(prefsKey(book)) }))
  const change = (p: Partial<Prefs>) =>
    setPrefs((was) => {
      const next = { ...was, ...p }
      write(prefsKey(book), next)
      return next
    })
  const views = useMemo(() => (prefs.mode === 'double' ? spreads(pages, prefs.cover) : singles(pages)), [pages, prefs.mode, prefs.cover])
  const start = useRef(book.reading && !book.reading.finished ? pageAt(book.reading.position, pages.length) : 0)
  const [page, setPage] = useState(start.current)
  const view = viewOf(views, page)
  const [atEnd, setAtEnd] = useState(false)
  const [ended, setEnded] = useState(false)
  const [chrome, setChrome] = useState(true)
  const [sheet, setSheet] = useState<'settings' | 'chapters' | 'pages' | null>(null)
  const [zoomed, setZoomed] = useState(false)
  const url = useCallback((p: Page) => fileUrl(book.files, p.src), [book.files])

  const { data: library } = useQuery({ ...booksQuery(api, book.library), enabled: ended || atEnd })
  const next = library ? nextInSeries(book, library) : null

  const saver = useMemo(
    () =>
      createProgressSaver(async (p) => {
        const r = await api.request(SaveReading, { id: book.id, position: p })
        patchReading(qc, book.id, r.saveReading.reading ?? null)
        void qc.invalidateQueries({ queryKey: ['books', 'home'] })
      }),
    [api, book.id, qc],
  )
  useEffect(() => saver.known(start.current), [saver])

  const position = prefs.mode === 'scroll' ? (atEnd ? doc.length : page) : positionAt(views, view, doc.length)
  useEffect(() => saver.update(position), [saver, position])

  useEffect(() => {
    const sub = AppState.addEventListener('change', (s) => s !== 'active' && saver.flush())
    return () => {
      sub.remove()
      saver.flush()
    }
  }, [saver])

  useEffect(() => {
    void setImmersive(!chrome)
  }, [chrome])
  useEffect(() => () => void setImmersive(false), [])

  // Fetches the pages about to be turned to.
  useEffect(() => {
    if (prefs.mode === 'scroll' || !connection) return
    const soon = views.slice(view + 1, view + 1 + AHEAD).flat()
    if (soon.length) void Image.prefetch(soon.map((i) => resolve(connection.origin, url(pages[i]))), { headers: authHeaders(connection.token) })
  }, [view, views, pages, url, prefs.mode, connection])

  const list = useRef<FlatList<number[]>>(null)
  const [jump, setJump] = useState({ page: start.current, n: 0 })
  const go = useCallback(
    (v: number, animated = true) => {
      if (v >= views.length) return setEnded(true)
      setEnded(false)
      const to = Math.max(0, v)
      setPage(views[to][0])
      list.current?.scrollToIndex({ index: to, animated })
    },
    [views],
  )
  const goToPage = useCallback(
    (p: number) => {
      setEnded(false)
      setPage(p)
      setJump((j) => ({ page: p, n: j.n + 1 }))
      if (prefs.mode !== 'scroll') list.current?.scrollToIndex({ index: viewOf(views, p), animated: false })
    },
    [views, prefs.mode],
  )
  const forward = useCallback(() => go(view + 1), [go, view])
  const back = useCallback(() => (ended ? setEnded(false) : go(view - 1)), [ended, go, view])
  const leftward = prefs.rtl ? forward : back
  const rightward = prefs.rtl ? back : forward

  const onTap = useCallback(
    (x: number) => {
      const third = x / width
      if (third > 0.3 && third < 0.7) return setChrome((c) => !c)
      haptic('tick')
      if (third <= 0.3) leftward()
      else rightward()
    },
    [width, leftward, rightward],
  )

  // The list says where it settled; a turn from a tap has already said.
  const onSettled = useCallback(
    (offset: number) => {
      const v = Math.round(offset / width)
      if (views[v] && v !== view) setPage(views[v][0])
    },
    [width, views, view],
  )

  const chapter = chapterAt(doc.chapters, page)
  const label = pageLabel(prefs.mode === 'scroll' ? [page] : views[view])
  const bar = withAlpha(tokens['media-shade'], 0.72)

  return (
    <View style={{ flex: 1, backgroundColor: tokens['media-canvas'] }}>
      {prefs.mode === 'scroll' ? (
        <Strip
          pages={pages}
          url={url}
          width={width}
          jump={jump}
          onPage={(p, end) => {
            setPage(p)
            setAtEnd(end)
          }}
          onTap={() => setChrome((c) => !c)}
          end={<EndCard book={book} next={next} onAgain={() => goToPage(0)} />}
        />
      ) : (
        <FlatList
          ref={list}
          key={`${prefs.mode}-${prefs.cover}-${prefs.rtl}`}
          data={views}
          horizontal
          pagingEnabled
          inverted={prefs.rtl}
          scrollEnabled={!zoomed}
          showsHorizontalScrollIndicator={false}
          initialScrollIndex={view}
          initialNumToRender={1}
          windowSize={5}
          keyExtractor={(v) => v.join('-')}
          getItemLayout={(_, index) => ({ length: width, offset: width * index, index })}
          onMomentumScrollEnd={(e) => onSettled(e.nativeEvent.contentOffset.x)}
          renderItem={({ item, index }) => (
            <Spread
              pages={pages}
              shown={item}
              url={url}
              rtl={prefs.rtl}
              width={width}
              height={height}
              current={index === view}
              onTap={onTap}
              onZoomed={setZoomed}
            />
          )}
        />
      )}

      {ended && prefs.mode !== 'scroll' && (
        <Pressable onPress={() => setEnded(false)} style={[StyleSheet.absoluteFill, { backgroundColor: withAlpha(tokens['media-shade'], 0.82), alignItems: 'center', justifyContent: 'center', padding: 24 }]}>
          <Pressable onPress={() => {}} style={{ width: '100%', maxWidth: 360 }}>
            <EndCard book={book} next={next} onAgain={() => go(0, false)} />
          </Pressable>
        </Pressable>
      )}

      {(chrome || ended) && (
        <View pointerEvents="box-none" style={StyleSheet.absoluteFill}>
          <View style={{ paddingTop: insets.top, backgroundColor: bar }}>
            <View className="h-14 flex-row items-center gap-1 px-2">
              <IconButton label="Back" onPress={() => router.back()}>
                <ArrowLeft size={22} color={tokens['media-ink']} />
              </IconButton>
              <View className="flex-1 px-1">
                <Text className="font-sans text-[15px] font-semibold text-media-ink" numberOfLines={1}>
                  {book.title}
                </Text>
                <Text className="font-sans text-xs text-media-ink/60" numberOfLines={1} style={{ fontVariant: ['tabular-nums'] }}>
                  {chapter?.title ? `${chapter.title} · ` : ''}Page {label} of {pages.length}
                </Text>
              </View>
              {doc.chapters.length > 0 && (
                <IconButton label="Chapters" onPress={() => setSheet('chapters')}>
                  <List size={20} color={tokens['media-ink']} />
                </IconButton>
              )}
              <IconButton label="Pages" onPress={() => setSheet('pages')}>
                <LayoutGrid size={20} color={tokens['media-ink']} />
              </IconButton>
              <IconButton label="Reading settings" onPress={() => setSheet('settings')}>
                <SlidersHorizontal size={20} color={tokens['media-ink']} />
              </IconButton>
            </View>
          </View>
          <View style={{ flex: 1 }} pointerEvents="none" />
          {prefs.mode !== 'scroll' && (
            <View style={{ paddingBottom: insets.bottom, backgroundColor: bar }}>
              <View className="h-14 flex-row items-center gap-1 px-2">
                <IconButton label={prefs.rtl ? 'Next page' : 'Previous page'} onPress={leftward} disabled={prefs.rtl ? ended : view === 0}>
                  <ChevronLeft size={22} color={tokens['media-ink']} />
                </IconButton>
                <Scrubber views={views} view={view} pages={pages} url={url} rtl={prefs.rtl} onPick={(v) => go(v, false)} />
                <IconButton label={prefs.rtl ? 'Previous page' : 'Next page'} onPress={rightward} disabled={prefs.rtl ? view === 0 : ended}>
                  <ChevronRight size={22} color={tokens['media-ink']} />
                </IconButton>
              </View>
            </View>
          )}
        </View>
      )}

      <Sheet open={sheet === 'settings'} onClose={() => setSheet(null)}>
        <Settings prefs={prefs} onPrefs={change} />
      </Sheet>
      <Sheet open={sheet === 'chapters'} onClose={() => setSheet(null)}>
        <ScrollView style={{ maxHeight: 520 }} contentContainerStyle={{ paddingBottom: 12 }}>
          {doc.chapters.map((c, i) => {
            const here = c === chapter
            return (
              <Pressable
                key={i}
                onPress={() => {
                  setSheet(null)
                  goToPage(c.block)
                }}
                className={`flex-row items-baseline gap-3 rounded-xl px-3 py-2.5 ${here ? 'bg-press' : ''}`}
              >
                <Text className={`font-sans flex-1 text-[15px] ${here ? 'font-medium text-ink' : 'text-ink-2'}`} numberOfLines={2}>
                  {c.title}
                </Text>
                <Text className="font-sans text-xs text-ink-3">p. {c.block + 1}</Text>
              </Pressable>
            )
          })}
        </ScrollView>
      </Sheet>
      <Sheet open={sheet === 'pages'} onClose={() => setSheet(null)} inset={12}>
        <PageGrid
          doc={doc}
          pages={pages}
          url={url}
          current={prefs.mode === 'scroll' ? [page] : (views[view] ?? [])}
          onPick={(p) => {
            setSheet(null)
            goToPage(p)
          }}
        />
      </Sheet>
    </View>
  )
}

/**
 * The page or facing pages one swipe shows. A tap on either side turns the
 * page that way and one in the middle shows the bars; pinching or a double
 * tap zooms in, and while it's zoomed a drag moves around the page.
 */
function Spread({
  pages,
  shown,
  url,
  rtl,
  width,
  height,
  current,
  onTap,
  onZoomed,
}: {
  pages: Page[]
  shown: number[]
  url: (p: Page) => string
  rtl: boolean
  width: number
  height: number
  current: boolean
  onTap: (x: number) => void
  onZoomed: (zoomed: boolean) => void
}) {
  const [aspects, setAspects] = useState<Record<number, number>>({})
  const aspect = (i: number) => aspects[i] ?? aspectOf(pages[i])
  const total = shown.reduce((sum, i) => sum + aspect(i), 0) || 0.7
  const h = Math.min(height, width / total)
  const content = { w: h * total, h }
  const order = rtl ? [...shown].reverse() : shown

  const scale = useSharedValue(1)
  const x = useSharedValue(0)
  const y = useSharedValue(0)
  const saved = useSharedValue({ s: 1, x: 0, y: 0 })
  const [zoomed, setZoomed] = useState(false)
  const zoom = useCallback(
    (on: boolean) => {
      setZoomed(on)
      onZoomed(on)
    },
    [onZoomed],
  )

  // A page turned away from is shown whole again.
  useEffect(() => {
    if (current) return
    scale.value = 1
    x.value = 0
    y.value = 0
  }, [current, scale, x, y])

  const limit = (s: number, v: number, size: number, screen: number) => {
    'worklet'
    const m = Math.max(0, (size * s - screen) / 2)
    return Math.max(-m, Math.min(m, v))
  }

  const pinch = Gesture.Pinch()
    .onStart(() => {
      saved.value = { s: scale.value, x: x.value, y: y.value }
    })
    .onUpdate((e) => {
      const s = Math.max(1, Math.min(MAX_ZOOM, saved.value.s * e.scale))
      const fx = e.focalX - width / 2
      const fy = e.focalY - height / 2
      const k = s / saved.value.s
      scale.value = s
      x.value = limit(s, fx - (fx - saved.value.x) * k, content.w, width)
      y.value = limit(s, fy - (fy - saved.value.y) * k, content.h, height)
    })
    .onEnd(() => {
      if (scale.value < 1.05) {
        scale.value = withTiming(1)
        x.value = withTiming(0)
        y.value = withTiming(0)
      }
      scheduleOnRN(zoom, scale.value >= 1.05)
    })

  const pan = Gesture.Pan()
    .enabled(zoomed)
    .averageTouches(true)
    .onStart(() => {
      saved.value = { s: scale.value, x: x.value, y: y.value }
    })
    .onUpdate((e) => {
      x.value = limit(scale.value, saved.value.x + e.translationX, content.w, width)
      y.value = limit(scale.value, saved.value.y + e.translationY, content.h, height)
    })

  const doubleTap = Gesture.Tap()
    .numberOfTaps(2)
    .maxDelay(220)
    .onEnd((e) => {
      if (scale.value > 1) {
        scale.value = withTiming(1)
        x.value = withTiming(0)
        y.value = withTiming(0)
        scheduleOnRN(zoom, false)
        return
      }
      const s = 2.5
      const fx = e.x - width / 2
      const fy = e.y - height / 2
      scale.value = withTiming(s)
      x.value = withTiming(limit(s, -fx * (s - 1), content.w, width))
      y.value = withTiming(limit(s, -fy * (s - 1), content.h, height))
      scheduleOnRN(zoom, true)
    })

  const tap = Gesture.Tap()
    .maxDuration(250)
    .onEnd((e, ok) => {
      if (ok && scale.value <= 1) scheduleOnRN(onTap, e.absoluteX)
    })

  const gesture = Gesture.Simultaneous(pinch, pan, Gesture.Exclusive(doubleTap, tap))
  const moved = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }, { translateY: y.value }, { scale: scale.value }] }))

  return (
    <GestureDetector gesture={gesture}>
      <View style={{ width, height, alignItems: 'center', justifyContent: 'center', overflow: 'hidden' }} collapsable={false}>
        <Animated.View style={[{ width: content.w, height: content.h, flexDirection: 'row' }, moved]}>
          {order.map((i) => (
            <Img
              key={i}
              src={url(pages[i])}
              contentFit="contain"
              transition={0}
              style={{ width: aspect(i) * h, height: h }}
              onLoad={(e) => {
                const { width: w, height: hh } = e.source
                if (!pages[i].w && w && hh) setAspects((was) => ({ ...was, [i]: w / hh }))
              }}
            />
          ))}
        </Animated.View>
      </View>
    </GestureDetector>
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
  const list = useRef<FlatList<Page>>(null)
  const offsets = useMemo(() => {
    const out = [0]
    for (const p of pages) out.push(out[out.length - 1] + width / aspectOf(p))
    return out
  }, [pages, width])
  const last = useRef({ page: jump.page, end: false })
  const report = useRef(onPage)
  report.current = onPage

  useEffect(() => {
    if (jump.n > 0) list.current?.scrollToIndex({ index: jump.page, animated: false })
  }, [jump])

  const onViewable = useRef(({ viewableItems }: { viewableItems: ViewToken<Page>[] }) => {
    const first = viewableItems.find((v) => v.isViewable)?.index
    if (first == null || first === last.current.page) return
    last.current = { ...last.current, page: first }
    report.current(first, last.current.end)
  })

  const tap = Gesture.Tap()
    .runOnJS(true)
    .maxDuration(250)
    .onEnd((_, ok) => ok && onTap())

  return (
    <GestureDetector gesture={tap}>
      <FlatList
        ref={list}
        data={pages}
        keyExtractor={(p) => String(p.index)}
        initialScrollIndex={jump.page}
        initialNumToRender={3}
        windowSize={7}
        getItemLayout={(_, index) => ({ length: offsets[index + 1] - offsets[index], offset: offsets[index], index })}
        onViewableItemsChanged={onViewable.current}
        viewabilityConfig={{ itemVisiblePercentThreshold: 30 }}
        onEndReachedThreshold={0.05}
        onEndReached={() => {
          last.current = { ...last.current, end: true }
          report.current(last.current.page, true)
        }}
        onScroll={(e) => {
          const { contentOffset, layoutMeasurement, contentSize } = e.nativeEvent
          const end = contentOffset.y + layoutMeasurement.height >= contentSize.height - 8
          if (end !== last.current.end) {
            last.current = { ...last.current, end }
            report.current(last.current.page, end)
          }
        }}
        scrollEventThrottle={100}
        showsVerticalScrollIndicator={false}
        renderItem={({ item }) => <Img src={url(item)} contentFit="contain" style={{ width, aspectRatio: aspectOf(item) }} />}
        ListFooterComponent={<View style={{ paddingHorizontal: 24, paddingVertical: 80, alignItems: 'center' }}>{end}</View>}
      />
    </GestureDetector>
  )
}

/** Where in the book a view is: drag along it, with the page there shown above. */
function Scrubber({ views, view, pages, url, rtl, onPick }: { views: number[][]; view: number; pages: Page[]; url: (p: Page) => string; rtl: boolean; onPick: (view: number) => void }) {
  const { tokens } = useTheme()
  const [w, setW] = useState(0)
  const [drag, setDrag] = useState<number | null>(null)
  const last = Math.max(1, views.length - 1)
  const at = (x: number) => {
    const f = Math.max(0, Math.min(1, x / Math.max(1, w)))
    return Math.round((rtl ? 1 - f : f) * last)
  }
  const left = (v: number) => ((rtl ? last - v : v) / last) * w
  const move = (x: number) => {
    const v = at(x)
    setDrag((was) => {
      if (was !== v) haptic('tick')
      return v
    })
  }
  const gesture = Gesture.Pan()
    .runOnJS(true)
    .minDistance(0)
    .onStart((e) => move(e.x))
    .onUpdate((e) => move(e.x))
    .onEnd((e) => onPick(at(e.x)))
    .onFinalize(() => setDrag(null))
  const shown = drag ?? view
  const peek = drag !== null ? views[drag] : null
  return (
    <GestureDetector gesture={gesture}>
      <View className="mx-2 h-12 flex-1 justify-center" onLayout={(e) => setW(e.nativeEvent.layout.width)} collapsable={false}>
        <View style={{ height: 4, borderRadius: 2, backgroundColor: withAlpha(tokens['media-ink'], 0.2), overflow: 'hidden' }}>
          <View style={{ position: 'absolute', top: 0, bottom: 0, [rtl ? 'right' : 'left']: 0, width: (shown / last) * w, backgroundColor: tokens['media-ink'] }} />
        </View>
        <View style={{ position: 'absolute', left: left(shown) - 8, width: 16, height: 16, borderRadius: 8, backgroundColor: tokens['media-ink'] }} />
        {peek && (
          <View pointerEvents="none" style={{ position: 'absolute', bottom: 56, left: Math.max(0, Math.min(w - 128, left(drag!) - 64)), width: 128, alignItems: 'center' }}>
            <View style={{ flexDirection: rtl ? 'row-reverse' : 'row', borderRadius: 10, overflow: 'hidden', backgroundColor: tokens['media-panel'] }}>
              {peek.map((i) => (
                <Img key={i} src={`${url(pages[i])}?size=160`} contentFit="contain" transition={0} style={{ height: 150, aspectRatio: aspectOf(pages[i]) }} />
              ))}
            </View>
            <Text className="font-sans mt-1.5 rounded-lg bg-media-panel px-2 py-1 text-xs text-media-ink" style={{ fontVariant: ['tabular-nums'] }}>
              {pageLabel(peek)}
            </Text>
          </View>
        )}
      </View>
    </GestureDetector>
  )
}

function PageGrid({ doc, pages, url, current, onPick }: { doc: BookDocument; pages: Page[]; url: (p: Page) => string; current: number[]; onPick: (page: number) => void }) {
  const { tokens } = useTheme()
  const { width } = useWindowDimensions()
  const columns = width > 600 ? 6 : 4
  const tile = (width - 24 - (columns - 1) * 8) / columns
  const starts = useMemo(() => new Map(doc.chapters.map((c) => [c.block, c.title])), [doc])
  const list = useRef<FlatList<Page>>(null)
  const placed = useRef(false)
  const row = tile / 0.7 + 20 + 12
  return (
    <FlatList
      ref={list}
      data={pages}
      numColumns={columns}
      style={{ maxHeight: 560 }}
      columnWrapperStyle={{ gap: 8 }}
      contentContainerStyle={{ gap: 12, paddingBottom: 16 }}
      initialNumToRender={columns * 8}
      onLayout={(e) => {
        if (placed.current) return
        placed.current = true
        const y = Math.floor((current[0] ?? 0) / columns) * row - e.nativeEvent.layout.height / 2 + row / 2
        requestAnimationFrame(() => list.current?.scrollToOffset({ offset: Math.max(0, y), animated: false }))
      }}
      keyExtractor={(p) => String(p.index)}
      renderItem={({ item, index }) => {
        const on = current.includes(index)
        const chapter = starts.get(item.index)
        return (
          <Pressable onPress={() => onPick(index)} style={{ width: tile }}>
            <View style={{ width: tile, height: tile / 0.7, borderRadius: 8, overflow: 'hidden', borderWidth: 2, borderColor: on ? tokens.ink : 'transparent', backgroundColor: tokens.panel }}>
              <Img src={`${url(item)}?size=${Math.round(tile * 2)}`} contentFit="contain" style={{ flex: 1 }} />
              {chapter && (
                <Text className="font-sans absolute left-1 right-1 top-1 rounded-md bg-media-shade/75 px-1.5 py-0.5 text-2xs text-media-ink" numberOfLines={1}>
                  {chapter}
                </Text>
              )}
            </View>
            <Text className={`font-sans mt-1 text-center text-xs ${on ? 'text-ink' : 'text-ink-3'}`} style={{ fontVariant: ['tabular-nums'] }}>
              {index + 1}
            </Text>
          </Pressable>
        )
      }}
    />
  )
}

function Setting({ label, children }: { label: string; children: ReactNode }) {
  return (
    <View className="py-2.5">
      <Text className="font-sans mb-2 text-xs font-medium text-ink-2">{label}</Text>
      {children}
    </View>
  )
}

function Settings({ prefs, onPrefs }: { prefs: Prefs; onPrefs: (p: Partial<Prefs>) => void }) {
  return (
    <View className="pb-3">
      <Setting label="Layout">
        <Segmented
          optimistic={false}
          value={prefs.mode}
          onChange={(mode) => onPrefs({ mode })}
          options={[
            { value: 'single', label: 'One page' },
            { value: 'double', label: 'Two pages' },
            { value: 'scroll', label: 'Long strip' },
          ]}
        />
      </Setting>
      {prefs.mode !== 'scroll' && (
        <Setting label="Reading direction">
          <Segmented
            optimistic={false}
            value={prefs.rtl ? 'rtl' : 'ltr'}
            onChange={(d) => onPrefs({ rtl: d === 'rtl' })}
            options={[
              { value: 'rtl', label: 'Right to left' },
              { value: 'ltr', label: 'Left to right' },
            ]}
          />
        </Setting>
      )}
      {prefs.mode === 'double' && (
        <View className="flex-row items-center gap-3 py-2.5">
          <View className="flex-1">
            <Text className="font-sans text-xs font-medium text-ink-2">Cover on its own</Text>
            <Text className="font-sans mt-0.5 text-2xs text-ink-3">Turn off if facing pages come out a page apart.</Text>
          </View>
          <Toggle value={prefs.cover} onChange={(cover) => onPrefs({ cover })} label="Cover on its own" />
        </View>
      )}
    </View>
  )
}

function EndCard({ book, next, onAgain }: { book: BookDetail; next: { id: number; title: string } | null; onAgain: () => void }) {
  const router = useRouter()
  const { tokens } = useTheme()
  return (
    <View style={{ width: '100%', alignItems: 'center' }}>
      <Text className="font-sans text-xs font-medium uppercase tracking-wide text-media-ink/50">The end</Text>
      <Text className="font-sans mt-2 text-center text-xl font-semibold text-media-ink">{book.title}</Text>
      <View style={{ marginTop: 24, gap: 8, alignSelf: 'stretch' }}>
        {next && (
          <Button variant="primary" size="lg" onPress={() => router.replace(`/read/${next.id}` as Href)} icon={<BookOpen size={18} color={tokens['on-accent']} />}>
            {`Read ${next.title}`}
          </Button>
        )}
        <View style={{ flexDirection: 'row', gap: 8 }}>
          <View style={{ flex: 1 }}>
            <Button size="lg" onPress={() => router.back()}>
              Book details
            </Button>
          </View>
          <View style={{ flex: 1 }}>
            <Button size="lg" onPress={onAgain} icon={<RotateCcw size={16} color={tokens.ink} />}>
              Start over
            </Button>
          </View>
        </View>
      </View>
    </View>
  )
}
