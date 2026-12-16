// SPDX-License-Identifier: AGPL-3.0-or-later
// A music library: its albums, artists, songs and everyone's playlists.

import { useQuery } from '@tanstack/react-query'
import { Plus, Search } from 'lucide-react'
import { type ReactNode, useDeferredValue, useRef, useState } from 'react'
import { Empty, Page, PageTitle } from '../components/Page'
import { PosterGridSkeleton } from '../components/Skeleton'
import { Squircle } from '../components/Squircle'
import { Button, Segmented, Swap } from '../components/ui'
import { graphql } from '../gql'
import type { AlbumSort } from '../gql/graphql'
import { request } from '../lib/api'
import { length } from './api'
import { AlbumGrid, AlbumTile, ArtistTile, Mosaic, NewPlaylist, TrackList } from './components'
import { Link } from '../components/Link'

const AlbumsQuery = graphql(`
  query LibraryAlbums($library: String!, $sort: AlbumSort!, $offset: Int!, $limit: Int!) {
    albums(library: $library, sort: $sort, offset: $offset, limit: $limit) {
      ...AlbumCard
    }
  }
`)

const ArtistsQuery = graphql(`
  query LibraryArtists($library: String!) {
    artists(library: $library) {
      ...ArtistCard
    }
  }
`)

const SongsQuery = graphql(`
  query LibrarySongs($library: String!, $query: String!, $offset: Int!, $limit: Int!) {
    songs(library: $library, query: $query, offset: $offset, limit: $limit) {
      ...MusicTrack
    }
  }
`)

export const PlaylistsQuery = graphql(`
  query Playlists {
    playlists {
      ...PlaylistCard
    }
  }
`)

type Tab = 'albums' | 'artists' | 'songs' | 'playlists'
const TABS: Tab[] = ['albums', 'artists', 'songs', 'playlists']
const ALBUM_PAGE_SIZE = 100
const SONG_PAGE_SIZE = 300

const SORTS: { value: AlbumSort; label: string }[] = [
  { value: 'NAME', label: 'A–Z' },
  { value: 'ARTIST', label: 'Artist' },
  { value: 'NEWEST', label: 'Added' },
  { value: 'YEAR', label: 'Year' },
  { value: 'RECENT', label: 'Played' },
]

function MusicPages({ label, page, hasNext, hasItems, onChange, children }: {
  label: string; page: number; hasNext: boolean; hasItems: boolean; onChange: (page: number) => void; children: ReactNode
}) {
  const top = useRef<HTMLElement>(null)
  if (page === 0 && !hasNext) return children
  const controls = (go: (next: number) => void) => (
    <>
      <Button size="sm" disabled={page === 0} onClick={() => go(page - 1)}>Previous</Button>
      <span className="text-sm text-ink-3 tabular">Page {page + 1}</span>
      <Button size="sm" disabled={!hasNext} onClick={() => go(page + 1)}>Next</Button>
    </>
  )
  return (
    <>
      <nav ref={top} tabIndex={-1} aria-label={label} className="mb-5 flex items-center gap-3">
        {controls(onChange)}
      </nav>
      {children}
      {hasItems && (
        <nav aria-label={`${label} at end of results`} className="mt-5 flex items-center gap-3">
          {controls((next) => {
            onChange(next)
            top.current?.focus({ preventScroll: true })
            top.current?.scrollIntoView({ block: 'center' })
          })}
        </nav>
      )}
    </>
  )
}

function Albums({ library }: { library: string }) {
  const [sort, setSort] = useState<AlbumSort>('NAME')
  return (
    <>
      <div className="mb-7">
        <Segmented size="sm" value={sort} onChange={setSort} options={SORTS} />
      </div>
      <AlbumResults key={JSON.stringify([library, sort])} library={library} sort={sort} />
    </>
  )
}

function AlbumResults({ library, sort }: { library: string; sort: AlbumSort }) {
  const [page, setPage] = useState(0)
  const { data, isPending, refetch } = useQuery({
    queryKey: ['music', 'albums', library, sort, page],
    queryFn: async () => (await request(AlbumsQuery, { library, sort, offset: page * ALBUM_PAGE_SIZE, limit: ALBUM_PAGE_SIZE + 1 })).albums,
  })
  return (
    <MusicPages label="Album pages" page={page} hasNext={(data?.length ?? 0) > ALBUM_PAGE_SIZE} hasItems={!!data?.length} onChange={setPage}>
      {isPending ? (
        <PosterGridSkeleton />
      ) : !data ? (
        <Empty title="Couldn't load albums">
          <Button onClick={() => void refetch()}>Try again</Button>
        </Empty>
      ) : data.length === 0 ? (
        <Empty title={page > 0 ? 'No albums on this page' : sort === 'RECENT' ? "You haven't played anything here yet" : 'No albums here yet'} />
      ) : (
        <AlbumGrid>
          {data.slice(0, ALBUM_PAGE_SIZE).map((a) => (
            <AlbumTile key={a.id} album={a} caption={sort === 'YEAR' ? `${a.artist}${a.year ? ` · ${a.year}` : ''}` : undefined} />
          ))}
        </AlbumGrid>
      )}
    </MusicPages>
  )
}

function Artists({ library }: { library: string }) {
  const { data } = useQuery({ queryKey: ['music', 'artists', library], queryFn: async () => (await request(ArtistsQuery, { library })).artists })
  if (!data) return <PosterGridSkeleton />
  if (!data.length) return <Empty title="No artists here yet" />
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-x-5 gap-y-7">
      {data.map((a) => (
        <ArtistTile key={a.id} artist={a} />
      ))}
    </div>
  )
}

function Songs({ library }: { library: string }) {
  const [q, setQ] = useState('')
  const query = useDeferredValue(q)
  return (
    <>
      <Squircle radius={10} edge className="mb-5 flex h-9 max-w-md items-center gap-2.5 bg-panel px-3">
        <Search className="size-4 text-ink-3" />
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Find a song" className="flex-1 bg-transparent text-sm outline-none placeholder:text-ink-3" />
      </Squircle>
      {q !== query ? <SongsPending query={q} /> : <SongResults key={JSON.stringify([library, query])} library={library} query={query} />}
    </>
  )
}

function SongsPending({ query }: { query: string }) {
  return <p role="status" className="py-8 text-center text-sm text-ink-3">{query ? 'Searching songs…' : 'Loading songs…'}</p>
}

function SongResults({ library, query }: { library: string; query: string }) {
  const [page, setPage] = useState(0)
  const { data, isPending, refetch } = useQuery({
    queryKey: ['music', 'songs', library, query, page],
    queryFn: async () => (await request(SongsQuery, { library, query, offset: page * SONG_PAGE_SIZE, limit: SONG_PAGE_SIZE + 1 })).songs,
  })
  return (
    <MusicPages label="Song pages" page={page} hasNext={(data?.length ?? 0) > SONG_PAGE_SIZE} hasItems={!!data?.length} onChange={setPage}>
      {isPending ? (
        <SongsPending query={query} />
      ) : !data ? (
        <Empty title="Couldn't load songs">
          <Button onClick={() => void refetch()}>Try again</Button>
        </Empty>
      ) : data.length === 0 ? (
        <Empty title={page > 0 ? 'No songs on this page' : query ? `Nothing called “${query}”` : 'No songs here yet'} />
      ) : (
        <TrackList tracks={data.slice(0, SONG_PAGE_SIZE)} showAlbum />
      )}
    </MusicPages>
  )
}

export function Playlists() {
  const [making, setMaking] = useState(false)
  const { data } = useQuery({ queryKey: ['music', 'playlists'], queryFn: async () => (await request(PlaylistsQuery)).playlists })
  return (
    <AlbumGrid>
      <button onClick={() => setMaking(true)} className="group min-w-0 text-left outline-none">
        <Squircle radius={14} className="grid aspect-square place-items-center border border-dashed border-line-strong text-ink-3 transition-colors group-hover:border-ink-3 group-hover:text-ink">
          <Plus className="size-8" />
        </Squircle>
        <p className="mt-2 text-[13px] font-medium">New playlist</p>
      </button>
      {data?.map((p) => (
        <Link key={p.id} to="/playlist/$id" params={{ id: String(p.id) }} className="group block min-w-0 outline-none">
          <div className="transition-transform duration-200 group-hover:-translate-y-0.5">
            <Mosaic covers={p.covers} size={200} />
          </div>
          <p className="mt-2 truncate text-[13px] font-medium">{p.name}</p>
          <p className="truncate text-xs text-ink-3 tabular">
            {p.mine ? '' : `${p.owner.username} · `}
            {p.trackCount} songs{p.trackCount ? `, ${length(p.duration)}` : ''}
          </p>
        </Link>
      ))}
      {making && <NewPlaylist tracks={[]} onClose={() => setMaking(false)} />}
    </AlbumGrid>
  )
}

export function MusicLibrary({ name, albums, tracks }: { name: string; albums: number; tracks: number }) {
  const [tab, setTab] = useState<Tab>('albums')
  return (
    <Page>
      <PageTitle aside={<span className="pb-1 text-sm text-ink-3 tabular">{albums} albums · {tracks} songs</span>}>{name}</PageTitle>
      <div className="mb-6">
        <Segmented
          value={tab}
          onChange={setTab}
          options={[
            { value: 'albums', label: 'Albums' },
            { value: 'artists', label: 'Artists' },
            { value: 'songs', label: 'Songs' },
            { value: 'playlists', label: 'Playlists' },
          ]}
        />
      </div>
      <Swap value={tab} order={TABS}>
        {tab === 'albums' && <Albums library={name} />}
        {tab === 'artists' && <Artists library={name} />}
        {tab === 'songs' && <Songs library={name} />}
        {tab === 'playlists' && <Playlists />}
      </Swap>
    </Page>
  )
}
