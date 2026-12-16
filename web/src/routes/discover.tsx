// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { createFileRoute, useLocation, useRouter } from '@tanstack/react-router'
import { Search } from 'lucide-react'
import { useEffect, useState } from 'react'
import {
  AddMediaCard,
  AddMediaDialog,
  AddMediaLane,
  MEDIA_KIND_META,
  type MediaDiscoveryItem,
} from '../components/AddMedia'
import { Empty, Page, PageTitle } from '../components/Page'
import { PosterGrid } from '../components/PosterGrid'
import { PosterGridSkeleton, RowSkeleton } from '../components/Skeleton'
import { Squircle } from '../components/Squircle'
import { ButtonLink, Select, Spinner } from '../components/ui'
import { graphql } from '../gql'
import type { AddMediaKind } from '../gql/graphql'
import { request } from '../lib/api'
import { useMe } from '../lib/hooks'
import { useTitle } from '../lib/title'

function validateSearch(s: Record<string, unknown>): { q?: string } {
  const { q } = s
  return { q: typeof q === 'string' || typeof q === 'number' || typeof q === 'boolean' ? String(q) : undefined }
}

export const Route = createFileRoute('/discover')({
  validateSearch,
  component: AddMediaPage,
})

const AddMediaQuery = graphql(`
  query AddMedia($query: String, $kind: AddMediaKind, $source: String) {
    addMedia(query: $query, kind: $kind, source: $source) {
      hasSources
      sources
      errors
      libraries {
        name
        kind
        managed
      }
      recommendations {
        id
        kind
        title
        rawTitle
        subtitle
        year
        poster
        overview
        genres
        format
        source
        size
        seeders
        leechers
        published
        page
        link
        infoHash
        because
        inLibrary
        downloading
      }
      shows {
        id
        kind
        title
        rawTitle
        subtitle
        year
        poster
        overview
        genres
        format
        source
        size
        seeders
        leechers
        published
        page
        link
        infoHash
        because
        inLibrary
        downloading
      }
      movies {
        id
        kind
        title
        rawTitle
        subtitle
        year
        poster
        overview
        genres
        format
        source
        size
        seeders
        leechers
        published
        page
        link
        infoHash
        because
        inLibrary
        downloading
      }
      books {
        id
        kind
        title
        rawTitle
        subtitle
        year
        poster
        overview
        genres
        format
        source
        size
        seeders
        leechers
        published
        page
        link
        infoHash
        because
        inLibrary
        downloading
      }
      music {
        id
        kind
        title
        rawTitle
        subtitle
        year
        poster
        overview
        genres
        format
        source
        size
        seeders
        leechers
        published
        page
        link
        infoHash
        because
        inLibrary
        downloading
      }
    }
  }
`)

const CATEGORY_OPTIONS: Array<{ value: string; label: string }> = [
  { value: '', label: 'All media' },
  { value: 'SHOW', label: 'Shows' },
  { value: 'MOVIE', label: 'Movies' },
  { value: 'BOOK', label: 'Books' },
  { value: 'MUSIC', label: 'Music' },
]

function AddMediaPage() {
  const me = useMe()
  const router = useRouter()
  const { search, state } = useLocation()
  const { q: urlQuery = '' } = validateSearch(search)
  const query = urlQuery.trim()
  const locationKey = state.__TSR_key
  const [draft, setDraft] = useState({ value: query, locationKey })
  const q = draft.locationKey === locationKey || draft.value.trim() === query ? draft.value : query
  if (draft.locationKey !== locationKey) setDraft({ value: q, locationKey })
  const [kind, setKind] = useState<AddMediaKind | ''>('')
  const [source, setSource] = useState('')
  const [picked, setPicked] = useState<MediaDiscoveryItem | null>(null)

  const canDownload = !!(me?.permissions.manageShows || me?.permissions.downloads)
  const canBrowse = canDownload || !!me?.permissions.request
  useTitle('Add media')

  useEffect(() => {
    const next = q.trim()
    if (next === query) return
    const t = setTimeout(() => {
      if (router.history.location.state.__TSR_key !== locationKey) return
      void router.navigate({ to: '/discover', search: { q: next || undefined }, replace: true })
    }, 350)
    return () => clearTimeout(t)
  }, [locationKey, q, query, router])

  const tooShort = Array.from(query).length === 1
  const { data, isFetching, isLoading, error } = useQuery({
    queryKey: ['addMedia', query, kind, source],
    queryFn: async () =>
      (
        await request(AddMediaQuery, {
          query: query || null,
          kind: kind || null,
          source: source || null,
        })
      ).addMedia,
    enabled: !tooShort && canBrowse,
    placeholderData: (prev, previousQuery) => previousQuery?.queryKey[1] === query ? prev : undefined,
    staleTime: 60_000,
  })

  const isBrowseMode = !query && !kind

  const flatResults: MediaDiscoveryItem[] = data
    ? kind === 'SHOW'
      ? data.shows
      : kind === 'MOVIE'
        ? data.movies
        : kind === 'BOOK'
          ? data.books
          : kind === 'MUSIC'
            ? data.music
            : [...data.shows, ...data.movies, ...data.books, ...data.music]
    : []

  const totalItems = data
    ? data.shows.length + data.movies.length + data.books.length + data.music.length
    : 0

  return (
    <Page arrive={!!data}>
      <PageTitle>Add media</PageTitle>

      <div className="mb-8 flex flex-col gap-2 sm:flex-row sm:items-center">
        <Squircle radius={14} edge className="flex h-12 min-w-0 flex-none items-center gap-3 bg-raised px-4 sm:flex-1">
          <Search className="size-4.5 shrink-0 text-ink-3" />
          <input
            autoFocus
            value={q}
            onChange={(e) => setDraft({ value: e.target.value, locationKey })}
            placeholder="Search RSS or Torznab sources"
            className="h-full min-w-0 flex-1 bg-transparent text-[15px] outline-none placeholder:text-ink-3"
          />
          {isFetching && <Spinner className="size-4 shrink-0 text-ink-3" />}
        </Squircle>

        {data && data.sources.length > 1 && (
          <div className="sm:w-48">
            <Select
              value={source}
              options={[
                { value: '', label: 'All sources' },
                ...data.sources.map((s) => ({ value: s, label: s })),
              ]}
              onChange={setSource}
            />
          </div>
        )}

        <div className="sm:w-44">
          <Select
            value={kind}
            options={CATEGORY_OPTIONS}
            onChange={(v) => setKind(v as AddMediaKind | '')}
          />
        </div>
      </div>

      {me && !canBrowse && <Empty title="You can't add or request media" />}
      {canBrowse && tooShort && <Empty title="Enter at least 2 characters to search" />}
      {error && <p className="mb-6 text-sm text-danger">{(error as Error).message}</p>}

      {data && data.errors.length > 0 && (
        <p className="mb-6 text-xs text-warn">
          Some sources couldn't be reached: {data.errors.join(' · ')}
        </p>
      )}

      {isLoading && (
        <>
          <RowSkeleton />
          <PosterGridSkeleton count={12} />
        </>
      )}

      {data && !data.hasSources && (
        <Empty title="No RSS or Torznab sources yet">
          <p>Add an RSS feed or Torznab indexer in Settings to browse and download media here.</p>
          <ButtonLink to="/settings" variant="primary" className="mt-4">
            Open Settings
          </ButtonLink>
        </Empty>
      )}

      {data && data.hasSources && isBrowseMode && (
        totalItems === 0 ? (
          <Empty title="No items returned from your sources">
            <p>Your configured RSS or Torznab feeds didn't return any releases right now.</p>
          </Empty>
        ) : (
          <>
            <AddMediaLane
              title="Recommended for you"
              items={data.recommendations}
              canDownload={canDownload}
              showKind
              onPick={setPicked}
            />
            <AddMediaLane title="Shows" items={data.shows} canDownload={canDownload} onPick={setPicked} />
            <AddMediaLane title="Movies" items={data.movies} canDownload={canDownload} onPick={setPicked} />
            <AddMediaLane title="Books" items={data.books} canDownload={canDownload} onPick={setPicked} />
            <AddMediaLane title="Music" items={data.music} canDownload={canDownload} square onPick={setPicked} />
          </>
        )
      )}

      {data && data.hasSources && !isBrowseMode && (
        flatResults.length === 0 ? (
          <Empty
            title={
              query
                ? `Nothing called “${query}”${kind ? ` in ${MEDIA_KIND_META[kind].plural.toLowerCase()}` : ''}`
                : `No ${kind ? MEDIA_KIND_META[kind].plural.toLowerCase() : 'media'} found`
            }
          />
        ) : (
          <PosterGrid>
            {flatResults.map((item) => (
              <AddMediaCard
                key={item.id}
                item={item}
                canDownload={canDownload}
                square={kind === 'MUSIC'}
                showKind={!kind}
                onPick={() => setPicked(item)}
              />
            ))}
          </PosterGrid>
        )
      )}

      {picked && data && (
        <AddMediaDialog
          item={picked}
          libraries={data.libraries}
          canDownload={canDownload}
          onClose={() => setPicked(null)}
        />
      )}
    </Page>
  )
}
