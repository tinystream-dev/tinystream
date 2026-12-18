// SPDX-License-Identifier: AGPL-3.0-or-later
// A book library (web/src/books/Library.tsx), for the library page: filters
// by how far they've been read, and every book as a cover, a series' books
// stacked as one.

import { useQuery } from '@tanstack/react-query'
import { type Shelf, shelve } from '@cobia/shared/books'
import { useCallback, useDeferredValue, useMemo, useState } from 'react'
import { type BookCard, booksQuery } from '../books'
import { useApi } from '../session'
import { GUTTER } from '../theme/layout'
import { BookTile, SeriesTile } from './BookTile'
import { ControlRow, Count, GAP, LibraryPlaceholder, type LibraryView, coverGrid } from './LibraryGrid'
import { useColumnWidth } from './Skeleton'
import { Empty, Segmented } from './ui'

type Filter = 'all' | 'reading' | 'unread' | 'read'
type Sort = 'title' | 'author' | 'added'

const filters: { value: Filter; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'reading', label: 'Reading' },
  { value: 'unread', label: 'Not started' },
  { value: 'read', label: 'Read' },
]

const sorts: { value: Sort; label: string }[] = [
  { value: 'title', label: 'A–Z' },
  { value: 'author', label: 'Author' },
  { value: 'added', label: 'Newest' },
]

function matches(b: BookCard, f: Filter) {
  const r = b.reading
  if (f === 'read') return !!r?.finished
  if (f === 'reading') return !!r && !r.finished && r.position > 0
  if (f === 'unread') return !r || (!r.finished && r.position === 0)
  return true
}

const surname = (b: BookCard) => (b.authors[0] ?? '').split(' ').pop()?.toLowerCase() ?? ''

const keyExtractor = (s: Shelf<BookCard>) => (s.kind === 'book' ? String(s.book.id) : `series:${s.series}`)

/** The library `name`, with its own filters for as long as it stays mounted. */
export function useBookLibrary(name: string): LibraryView {
  const api = useApi()
  const width = useColumnWidth(3, GUTTER, GAP)
  const [filter, setFilter] = useState<Filter>('all')
  const [sort, setSort] = useState<Sort>('title')
  const { data, error, refetch } = useQuery(booksQuery(api, name))

  const shownFilter = useDeferredValue(filter)
  const shownSort = useDeferredValue(sort)
  const books = useMemo(() => {
    const list = (data ?? []).filter((b) => matches(b, shownFilter))
    if (shownSort === 'author') list.sort((a, b) => surname(a).localeCompare(surname(b)))
    if (shownSort === 'added') list.sort((a, b) => b.addedAt - a.addedAt)
    return list
  }, [data, shownFilter, shownSort])
  const shelves = useMemo(() => shelve(books), [books])
  const renderItem = useCallback(
    ({ item }: { item: Shelf<BookCard> }) =>
      item.kind === 'book' ? <BookTile book={item.book} width={width} /> : <SeriesTile library={name} shelf={item} width={width} />,
    [width, name],
  )

  const controls = (
    <>
      <ControlRow>
        <Segmented value={filter} onChange={setFilter} options={filters} />
        <Segmented value={sort} onChange={setSort} options={sorts} />
      </ControlRow>
      <Count shown={books.length} total={data?.length} noun="book" />
      {!data && <LibraryPlaceholder error={error} refetch={refetch} />}
      {data && books.length === 0 && <Empty title={data.length ? 'Nothing matches this filter' : 'This library is empty'} />}
    </>
  )

  return {
    ready: !!data,
    controls,
    list: coverGrid({ data: shelves, keyExtractor, renderItem }),
    refetch,
  }
}
