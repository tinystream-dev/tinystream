// SPDX-License-Identifier: AGPL-3.0-or-later
// The video and book libraries (web/src/routes/library.$name.tsx), one at a
// time: a switcher across them, filters, and every title or book as a
// cover. Each library looked at stays mounted under the one shown, so going
// back to it is a change of opacity: its covers are already on screen, and
// it's where it was scrolled to. Music libraries are in the Music tab.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useLocalSearchParams } from 'expo-router'
import { type ReactNode, memo, useCallback, useDeferredValue, useEffect, useMemo, useState } from 'react'
import { StyleSheet, View } from 'react-native'
import { booksQuery } from '../../../src/books'
import { useBookLibrary } from '../../../src/components/BookLibrary'
import { ControlRow, Count, GAP, LibraryPlaceholder, type LibraryView, coverGrid } from '../../../src/components/LibraryGrid'
import { Page } from '../../../src/components/Page'
import { Poster } from '../../../src/components/Poster'
import { useArrived, useColumnWidth } from '../../../src/components/Skeleton'
import { Empty, Segmented } from '../../../src/components/ui'
import { type Card, type Library as LibraryInfo, libraryQuery, useLibraries } from '../../../src/queries'
import { useApi } from '../../../src/session'
import { stored } from '../../../src/storage'
import { GUTTER } from '../../../src/theme/layout'

type Filter = 'all' | 'unwatched' | 'watching' | 'watched'
type Sort = 'title' | 'year'

const filters: { value: Filter; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'watching', label: 'Watching' },
  { value: 'unwatched', label: 'Not started' },
  { value: 'watched', label: 'Watched' },
]

const sorts: { value: Sort; label: string }[] = [
  { value: 'title', label: 'A–Z' },
  { value: 'year', label: 'Newest' },
]

function matches(c: Card, f: Filter) {
  const done = c.videoCount > 0 && c.watchedCount >= c.videoCount
  const started = c.watchedCount > 0 || c.progress !== null
  if (f === 'watched') return done
  if (f === 'watching') return started && !done
  if (f === 'unwatched') return !started
  return true
}

/** The library last looked at, to open on next time. */
const lastLibrary = stored<string | null>('library.last', null)

const keyExtractor = (c: Card) => String(c.id)

export default function Library() {
  const params = useLocalSearchParams<{ name?: string }>()
  const { data: libraries, error, refetch } = useLibraries()
  const shown = useMemo(() => (libraries ?? []).filter((l) => l.kind !== 'MUSIC'), [libraries])
  const [picked, setPicked] = useState<string | null>(params.name ?? null)
  useEffect(() => {
    if (params.name) setPicked(params.name)
  }, [params.name])
  const lib = shown.find((l) => l.name === picked) ?? shown.find((l) => l.name === lastLibrary.get()) ?? shown[0] ?? null

  const [visited, setVisited] = useState<string[]>([])
  if (lib && !visited.includes(lib.name)) setVisited([...visited, lib.name])

  const options = useMemo(() => shown.map((l) => ({ value: l.name, label: l.name })), [shown])
  const choose = useCallback((n: string) => {
    setPicked(n)
    setTimeout(() => lastLibrary.set(n), 300)
  }, [])

  const switcher = shown.length > 1 && <Segmented value={lib?.name ?? ''} options={options} onChange={choose} optimistic={false} />

  if (!lib) {
    return (
      <Page title="Library">
        {libraries ? <Empty title="No libraries yet">Ask an admin for access.</Empty> : <LibraryPlaceholder error={error} refetch={refetch} />}
      </Page>
    )
  }

  return (
    <View style={{ flex: 1 }}>
      {visited.map((name) => {
        const l = shown.find((s) => s.name === name)
        if (!l) return null
        const Kind = l.kind === 'BOOKS' ? BookLayer : VideoLayer
        return <Kind key={name} name={name} active={name === lib.name} switcher={switcher} shown={shown} />
      })}
    </View>
  )
}

type LayerProps = {
  name: string
  active: boolean
  switcher: ReactNode
  shown: LibraryInfo[]
}

/** A hidden layer keeps what it shows as it is: its switcher catches up when it's brought back. */
const same = (a: LayerProps, b: LayerProps) => a.name === b.name && a.active === b.active && a.shown === b.shown && (!b.active || a.switcher === b.switcher)

const VideoLayer = memo(function VideoLayer({ name, active, switcher, shown }: LayerProps) {
  const view = useVideoLibrary(name)
  return <Layer name={name} active={active} switcher={switcher} shown={shown} view={view} />
}, same)

const BookLayer = memo(function BookLayer({ name, active, switcher, shown }: LayerProps) {
  const view = useBookLibrary(name)
  return <Layer name={name} active={active} switcher={switcher} shown={shown} view={view} />
}, same)

/**
 * A library's page, over the others': they're all as big as the screen, and
 * the one that isn't `active` is see-through and out of reach, not removed,
 * so its list and the pictures in it stay as they were.
 */
function Layer({ name, active, switcher, shown, view }: LayerProps & { view: LibraryView }) {
  const api = useApi()
  const qc = useQueryClient()
  useArrived(view.ready)

  // Once what's shown is in, the other libraries are fetched too, so switching to one is instant.
  const ready = active && view.ready
  useEffect(() => {
    if (!ready) return
    const t = setTimeout(() => {
      for (const l of shown) {
        if (l.kind === 'BOOKS') void qc.prefetchQuery({ ...booksQuery(api, l.name), staleTime: Infinity })
        else void qc.prefetchQuery({ ...libraryQuery(api, l.name), staleTime: Infinity })
      }
    }, 400)
    return () => clearTimeout(t)
  }, [ready, shown, api, qc])

  const header = (
    <View className="gap-3 pb-5">
      {switcher}
      {view.controls}
    </View>
  )

  return (
    <View
      pointerEvents={active ? 'auto' : 'none'}
      accessibilityElementsHidden={!active}
      importantForAccessibility={active ? 'auto' : 'no-hide-descendants'}
      style={[StyleSheet.absoluteFill, { opacity: active ? 1 : 0, zIndex: active ? 1 : 0 }]}
    >
      <Page<never> title={name} header={header} onRefresh={view.refetch} list={view.list} />
    </View>
  )
}

/** The video library `name`, with its own filters for as long as it stays mounted. */
function useVideoLibrary(name: string): LibraryView {
  const api = useApi()
  const [filter, setFilter] = useState<Filter>('all')
  const [sort, setSort] = useState<Sort>('title')
  const width = useColumnWidth(3, GUTTER, GAP)

  const { data, error, refetch } = useQuery(libraryQuery(api, name))

  // The chips change straight away; the grid follows, after.
  const shownFilter = useDeferredValue(filter)
  const shownSort = useDeferredValue(sort)
  const cards = useMemo(() => {
    const list = (data ?? []).filter((c) => matches(c, shownFilter))
    if (shownSort === 'year') list.sort((a, b) => (b.year ?? 0) - (a.year ?? 0))
    return list
  }, [data, shownFilter, shownSort])
  const renderItem = useCallback(({ item }: { item: Card }) => <Poster card={item} width={width} />, [width])

  const controls = (
    <>
      <ControlRow>
        <Segmented value={filter} onChange={setFilter} options={filters} />
        <Segmented value={sort} onChange={setSort} options={sorts} />
      </ControlRow>
      <Count shown={cards.length} total={data?.length} noun="title" />
      {!data && <LibraryPlaceholder error={error} refetch={refetch} />}
      {data && cards.length === 0 && <Empty title={data.length ? 'Nothing matches this filter' : 'This library is empty'} />}
    </>
  )

  return {
    ready: !!data,
    controls,
    list: coverGrid({ data: cards, keyExtractor, renderItem }),
    refetch,
  }
}
