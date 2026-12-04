// SPDX-License-Identifier: AGPL-3.0-or-later
// The video and book libraries (web/src/routes/library.$name.tsx), one at a
// time: a switcher across them, filters, and every title or book as a
// cover. Music libraries are in the Music tab.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useLocalSearchParams } from 'expo-router'
import { useCallback, useDeferredValue, useEffect, useMemo, useState } from 'react'
import { ScrollView, View } from 'react-native'
import { booksQuery } from '../../../src/books'
import { useBookLibrary } from '../../../src/components/BookLibrary'
import { Count, GAP, type LibraryView, coverGrid, useStaged } from '../../../src/components/LibraryGrid'
import { Page } from '../../../src/components/Page'
import { Poster } from '../../../src/components/Poster'
import { PosterGridSkeleton, useArrived, useColumnWidth } from '../../../src/components/Skeleton'
import { Chip, Empty, Segmented } from '../../../src/components/ui'
import { type Card, libraryQuery, useLibraries } from '../../../src/queries'
import { useApi } from '../../../src/session'
import { stored } from '../../../src/storage'

type Filter = 'all' | 'unwatched' | 'watching' | 'watched'
type Sort = 'title' | 'year'

const filters: { value: Filter; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'watching', label: 'Watching' },
  { value: 'unwatched', label: 'Not started' },
  { value: 'watched', label: 'Watched' },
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
  const api = useApi()
  const qc = useQueryClient()
  const { data: libraries } = useLibraries()
  const shown = useMemo(() => (libraries ?? []).filter((l) => l.kind !== 'MUSIC'), [libraries])
  const [picked, setPicked] = useState<string | null>(params.name ?? null)
  useEffect(() => {
    if (params.name) setPicked(params.name)
  }, [params.name])
  const lib = shown.find((l) => l.name === picked) ?? shown.find((l) => l.name === lastLibrary.get()) ?? shown[0] ?? null

  const books = lib?.kind === 'BOOKS'
  const video = useVideoLibrary(lib && !books ? lib.name : null)
  const book = useBookLibrary(lib && books ? lib.name : null)
  const view = books ? book : video
  useArrived(view.ready)

  // Once what's shown is in, the other libraries are fetched too, so switching to one is instant.
  const { ready } = view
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

  const options = useMemo(() => shown.map((l) => ({ value: l.name, label: l.name })), [shown])
  const choose = (n: string) => {
    setPicked(n)
    setTimeout(() => lastLibrary.set(n), 300)
  }

  const data = useStaged(view.list.data, lib?.name ?? null)

  const header = (
    <View className="gap-3 pb-5">
      {shown.length > 1 && <Segmented value={lib?.name ?? ''} options={options} onChange={choose} optimistic={false} />}
      {view.controls}
      {!!libraries && !lib && <Empty title="No libraries yet">Ask an admin for access.</Empty>}
    </View>
  )

  return <Page<never> title={lib?.name ?? 'Library'} header={header} onRefresh={view.refetch} list={{ ...view.list, data }} />
}

/** The video library `name`, or nothing while it isn't the one shown: its filters are kept for when it is. */
function useVideoLibrary(name: string | null): LibraryView {
  const api = useApi()
  const [filter, setFilter] = useState<Filter>('all')
  const [sort, setSort] = useState<Sort>('title')
  const width = useColumnWidth(3, 20, GAP)

  const { data, refetch } = useQuery({ ...libraryQuery(api, name ?? ''), enabled: !!name })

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
      <ScrollView horizontal showsHorizontalScrollIndicator={false} style={{ marginHorizontal: -20 }} contentContainerStyle={{ paddingHorizontal: 20, gap: 6 }}>
        {filters.map((f) => (
          <Chip key={f.value} on={filter === f.value} onPress={() => setFilter(f.value)}>
            {f.label}
          </Chip>
        ))}
        <View className="w-3" />
        <Chip on={sort === 'title'} onPress={() => setSort('title')}>
          A–Z
        </Chip>
        <Chip on={sort === 'year'} onPress={() => setSort('year')}>
          Newest
        </Chip>
      </ScrollView>
      <Count shown={cards.length} total={data?.length} noun="title" />
      {!data && name && <PosterGridSkeleton />}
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
