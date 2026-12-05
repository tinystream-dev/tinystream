// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { createFileRoute } from '@tanstack/react-router'
import { keys } from '@tinystream/shared/queryKeys'
import { useMemo, useState } from 'react'
import { Empty, Page, PageTitle } from '../components/Page'
import { Poster } from '../components/Poster'
import { PosterGrid } from '../components/PosterGrid'
import { PosterGridSkeleton } from '../components/Skeleton'
import { Segmented } from '../components/ui'
import { graphql } from '../gql'
import { type Card, librariesQuery, request } from '../lib/api'
import { BookLibrary } from '../books/Library'
import { MusicLibrary } from '../music/Library'
import { useTitle } from '../lib/title'

export const Route = createFileRoute('/library/$name')({ component: LibraryPage })

const LibraryQuery = graphql(`
  query Library($name: String!) {
    library(name: $name) {
      titles {
        ...Card
      }
    }
  }
`)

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

function LibraryPage() {
  const { name } = Route.useParams()
  const { data: libraries } = useQuery(librariesQuery)
  const lib = libraries?.find((l) => l.name === name)
  useTitle(name)
  if (lib?.kind === 'MUSIC') return <MusicLibrary key={name} name={name} albums={lib.albumCount} tracks={lib.trackCount} />
  if (lib?.kind === 'BOOKS') return <BookLibrary key={name} name={name} />
  return <VideoLibrary name={name} />
}

function VideoLibrary({ name }: { name: string }) {
  const { data } = useQuery({ queryKey: keys.library(name), queryFn: async () => (await request(LibraryQuery, { name })).library?.titles ?? [] })
  const [filter, setFilter] = useState<Filter>('all')
  const [sort, setSort] = useState<Sort>('title')

  const cards = useMemo(() => {
    const list = (data ?? []).filter((c) => matches(c, filter))
    if (sort === 'year') list.sort((a, b) => (b.year ?? 0) - (a.year ?? 0))
    return list
  }, [data, filter, sort])

  return (
    <Page>
      <PageTitle
        aside={
          data && <span className="pb-1 text-sm text-ink-3 tabular">{data.length} title{data.length === 1 ? "" : "s"}</span>
        }
      >
        {name}
      </PageTitle>
      <div className="mb-7 flex flex-wrap items-center justify-between gap-3">
        <Segmented value={filter} onChange={setFilter} options={filters} />
        <Segmented value={sort} onChange={setSort} options={[{ value: 'title', label: 'A–Z' }, { value: 'year', label: 'Newest' }]} />
      </div>
      {data && cards.length === 0 && (
        <Empty title={data.length ? 'Nothing matches this filter' : 'This library is empty'} />
      )}
      {data ? (
        <PosterGrid>
          {cards.map((c) => (
            <Poster key={c.id} card={c} />
          ))}
        </PosterGrid>
      ) : (
        <PosterGridSkeleton />
      )}
    </Page>
  )
}
