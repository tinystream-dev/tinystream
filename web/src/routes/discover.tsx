// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { createFileRoute, useNavigate } from '@tanstack/react-router'
import { BookOpen, Disc3, Film, Search, Settings, Sparkles, Tv } from 'lucide-react'
import { useEffect, useState } from 'react'
import {
  AddMediaCard,
  AddMediaDialog,
  AddMediaLane,
  MEDIA_KIND_META,
  type MediaDiscoveryItem,
  MediaSpotlight,
} from '../components/AddMedia'
import { Empty, Page, PageTitle } from '../components/Page'
import { PosterGridSkeleton, RowSkeleton } from '../components/Skeleton'
import { Squircle } from '../components/Squircle'
import { Button, Select, Spinner } from '../components/ui'
import { graphql } from '../gql'
import type { AddMediaKind } from '../gql/graphql'
import { request } from '../lib/api'
import { useMe } from '../lib/hooks'
import { useTitle } from '../lib/title'

export const Route = createFileRoute('/discover')({
  validateSearch: (s: Record<string, unknown>): { q?: string } => ({
    q: typeof s.q === 'string' ? s.q : undefined,
  }),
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

const FILTER_TABS: Array<{ value: AddMediaKind | ''; label: string; icon?: typeof Tv }> = [
  { value: '', label: 'All' },
  { value: 'SHOW', label: 'Shows', icon: Tv },
  { value: 'MOVIE', label: 'Movies', icon: Film },
  { value: 'BOOK', label: 'Books', icon: BookOpen },
  { value: 'MUSIC', label: 'Music', icon: Disc3 },
]

function AddMediaPage() {
  const me = useMe()
  const { q: initial } = Route.useSearch()
  const navigate = useNavigate()
  const [q, setQ] = useState(initial ?? '')
  const [query, setQuery] = useState(initial ?? '')
  const [kind, setKind] = useState<AddMediaKind | ''>('')
  const [source, setSource] = useState('')
  const [picked, setPicked] = useState<MediaDiscoveryItem | null>(null)

  const canDownload = !!(me?.permissions.manageShows || me?.permissions.downloads)
  const canBrowse = canDownload || !!me?.permissions.request
  useTitle('Add media')

  useEffect(() => {
    const t = setTimeout(() => {
      setQuery(q.trim())
      void navigate({ to: '/discover', search: { q: q.trim() || undefined }, replace: true })
    }, 350)
    return () => clearTimeout(t)
  }, [q, navigate])

  const { data, isFetching, isPending, error } = useQuery({
    queryKey: ['addMedia', query, kind, source],
    queryFn: async () =>
      (
        await request(AddMediaQuery, {
          query: query || null,
          kind: kind || null,
          source: source || null,
        })
      ).addMedia,
    enabled: query.length !== 1 && canBrowse,
    placeholderData: (prev) => prev,
    staleTime: 60_000,
  })

  const isBrowseMode = !query && !kind
  const spotlight = isBrowseMode ? (data?.recommendations[0] ?? null) : null
  const recommendationItems = spotlight ? (data?.recommendations.slice(1) ?? []) : (data?.recommendations ?? [])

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
    <Page wide arrive={!!data}>
      <PageTitle
        aside={
          data && data.sources.length > 0 ? (
            <span className="text-xs text-ink-3 tabular">
              {data.sources.length} {data.sources.length === 1 ? 'source' : 'sources'}
            </span>
          ) : undefined
        }
      >
        Add media
      </PageTitle>

      <div className="mb-6 flex flex-col gap-3">
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
          <Squircle radius={14} edge className="flex h-12 min-w-0 flex-none items-center gap-3 bg-raised px-4 sm:flex-1">
            <Search className="size-4.5 shrink-0 text-ink-3" />
            <input
              autoFocus
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Search shows, movies, books, and music across your sources"
              className="h-full min-w-0 flex-1 bg-transparent text-[15px] outline-none placeholder:text-ink-3"
            />
            {isFetching && <Spinner className="size-4 shrink-0 text-ink-3" />}
          </Squircle>

          {data && data.sources.length > 1 && (
            <div className="sm:w-52">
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
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {FILTER_TABS.map((tab) => {
            const Icon = tab.icon
            const active = kind === tab.value
            return (
              <button
                key={tab.value || 'all'}
                type="button"
                onClick={() => setKind(tab.value)}
                className={`inline-flex h-8 items-center gap-1.5 rounded-full px-3.5 text-xs font-medium transition-colors ${
                  active
                    ? 'bg-accent text-on-accent'
                    : 'bg-raised text-ink-2 hover:bg-panel hover:text-ink'
                }`}
              >
                {Icon && <Icon className="size-3.5" />}
                {tab.label}
              </button>
            )
          })}
        </div>
      </div>

      {me && !canBrowse && <Empty title="You don't have permission to add or request media" />}
      {error && <p className="mb-6 text-sm text-danger">{(error as Error).message}</p>}

      {data && data.errors.length > 0 && (
        <div className="mb-6 rounded-xl border border-line bg-raised px-4 py-3 text-xs text-warn">
          Some sources couldn't be reached: {data.errors.join(' · ')}
        </div>
      )}

      {canBrowse && isPending && !data && (
        <div className="space-y-8">
          <RowSkeleton />
          <PosterGridSkeleton count={10} />
        </div>
      )}

      {data && !data.hasSources && (
        <Empty title="No RSS or Torznab sources configured">
          <p>Add an RSS feed or Torznab indexer in Settings to browse and download shows, movies, books, and music here.</p>
          <div className="mt-5 flex justify-center">
            <Button variant="primary" onClick={() => void navigate({ to: '/settings' })}>
              <Settings className="size-4" />
              Open Settings
            </Button>
          </div>
        </Empty>
      )}

      {data && data.hasSources && isBrowseMode && (
        <>
          {spotlight && (
            <MediaSpotlight item={spotlight} canDownload={canDownload} onPick={() => setPicked(spotlight)} />
          )}

          {totalItems === 0 ? (
            <Empty title="No items returned from your sources">
              <p>Your configured RSS or Torznab feeds didn't return any releases right now. Try searching directly or check your source settings.</p>
            </Empty>
          ) : (
            <>
              <AddMediaLane
                title={
                  <span className="inline-flex items-center gap-2">
                    <Sparkles className="size-4 text-warn" />
                    Recommended for you
                  </span>
                }
                items={recommendationItems}
                canDownload={canDownload}
                showKind
                onPick={setPicked}
              />

              <AddMediaLane
                title={
                  <span className="inline-flex items-center gap-2">
                    <Tv className="size-4 text-ink-3" />
                    Shows
                  </span>
                }
                items={data.shows}
                canDownload={canDownload}
                onPick={setPicked}
              />

              <AddMediaLane
                title={
                  <span className="inline-flex items-center gap-2">
                    <Film className="size-4 text-ink-3" />
                    Movies
                  </span>
                }
                items={data.movies}
                canDownload={canDownload}
                onPick={setPicked}
              />

              <AddMediaLane
                title={
                  <span className="inline-flex items-center gap-2">
                    <BookOpen className="size-4 text-ink-3" />
                    Books
                  </span>
                }
                items={data.books}
                canDownload={canDownload}
                onPick={setPicked}
              />

              <AddMediaLane
                title={
                  <span className="inline-flex items-center gap-2">
                    <Disc3 className="size-4 text-ink-3" />
                    Music
                  </span>
                }
                items={data.music}
                canDownload={canDownload}
                onPick={setPicked}
              />
            </>
          )}
        </>
      )}

      {data && data.hasSources && !isBrowseMode && (
        flatResults.length === 0 ? (
          <Empty
            title={
              query
                ? `Nothing matching “${query}”${kind ? ` in ${MEDIA_KIND_META[kind].plural.toLowerCase()}` : ''}`
                : `No ${kind ? MEDIA_KIND_META[kind].plural.toLowerCase() : 'media'} found`
            }
          />
        ) : (
          <div className="grid grid-cols-2 gap-x-5 gap-y-7 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6">
            {flatResults.map((item) => (
              <AddMediaCard
                key={item.id}
                item={item}
                canDownload={canDownload}
                showKind={!kind}
                onPick={() => setPicked(item)}
              />
            ))}
          </div>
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
