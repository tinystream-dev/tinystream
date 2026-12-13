// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { BookOpen, Check, Clock, Disc3, Download, ExternalLink, Film, Sparkles, Tv } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { graphql } from '../gql'
import type { AddMediaKind, LibraryKind } from '../gql/graphql'
import { request } from '../lib/api'
import { useTilt } from '../lib/tilt'
import { toast } from './feedback'
import { Img } from './Img'
import { Section } from './Page'
import { Row } from './Row'
import { Squircle } from './Squircle'
import { Button, Dialog, Field, HoverCard, Select } from './ui'

export interface MediaLibraryOption {
  name: string
  kind: LibraryKind
  managed: boolean
}

export interface MediaDiscoveryItem {
  id: string
  kind: AddMediaKind
  title: string
  rawTitle: string
  subtitle?: string | null
  year?: number | null
  poster?: string | null
  overview?: string | null
  genres: string[]
  format?: string | null
  source: string
  size?: number | null
  seeders?: number | null
  leechers?: number | null
  published?: number | null
  page?: string | null
  link: string
  infoHash?: string | null
  because?: string | null
  inLibrary: boolean
  downloading: boolean
}

const AddMediaDownloadMutation = graphql(`
  mutation AddMediaDownload($input: AddMediaDownloadInput!) {
    addMediaDownload(input: $input) {
      id
      name
    }
  }
`)

export const MEDIA_KIND_META: Record<
  AddMediaKind,
  {
    label: string
    plural: string
    libraryKind: LibraryKind
    aspect: string
    cardWidth: string
    icon: typeof Tv
  }
> = {
  SHOW: {
    label: 'Show',
    plural: 'Shows',
    libraryKind: 'VIDEO',
    aspect: 'aspect-[2/3]',
    cardWidth: 'w-38',
    icon: Tv,
  },
  MOVIE: {
    label: 'Movie',
    plural: 'Movies',
    libraryKind: 'VIDEO',
    aspect: 'aspect-[2/3]',
    cardWidth: 'w-38',
    icon: Film,
  },
  BOOK: {
    label: 'Book',
    plural: 'Books',
    libraryKind: 'BOOKS',
    aspect: 'aspect-[2/3]',
    cardWidth: 'w-38',
    icon: BookOpen,
  },
  MUSIC: {
    label: 'Music',
    plural: 'Music',
    libraryKind: 'MUSIC',
    aspect: 'aspect-square',
    cardWidth: 'w-40',
    icon: Disc3,
  },
}

export function formatBytes(bytes?: number | null): string | null {
  if (!bytes || bytes <= 0) return null
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  let value = bytes
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i += 1
  }
  return `${value >= 10 || i === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`
}

function MediaCover({ item, className = '' }: { item: MediaDiscoveryItem; className?: string }) {
  const [broken, setBroken] = useState(false)
  const meta = MEDIA_KIND_META[item.kind]
  const Icon = meta.icon

  if (item.poster && !broken) {
    return (
      <Img
        src={item.poster}
        loading="lazy"
        onError={() => setBroken(true)}
        className={`size-full object-cover ${className}`}
      />
    )
  }

  return (
    <div className="relative flex size-full flex-col justify-between bg-panel p-3.5 text-left">
      {item.kind === 'BOOK' && (
        <span aria-hidden className="pointer-events-none absolute inset-y-0 left-0 w-2 border-r border-line bg-raised/70" />
      )}
      {item.kind === 'MUSIC' && (
        <span
          aria-hidden
          className="pointer-events-none absolute top-1/2 left-1/2 size-16 -translate-x-1/2 -translate-y-1/2 rounded-full border border-line/80"
        />
      )}
      <div className="flex items-center justify-between gap-2 text-ink-3">
        <Icon className="size-4 shrink-0" />
        {item.format && (
          <span className="truncate rounded bg-raised px-1.5 py-0.5 text-2xs font-medium text-ink-2 tabular">
            {item.format}
          </span>
        )}
      </div>
      <div className={item.kind === 'BOOK' ? 'pl-1.5' : ''}>
        <p className="line-clamp-3 text-[13px] leading-snug font-medium text-ink">{item.title}</p>
        {item.subtitle && <p className="mt-1 truncate text-2xs text-ink-3">{item.subtitle}</p>}
      </div>
    </div>
  )
}

export function MediaSpotlight({
  item,
  canDownload,
  onPick,
}: {
  item: MediaDiscoveryItem
  canDownload: boolean
  onPick: () => void
}) {
  const meta = MEDIA_KIND_META[item.kind]
  const size = formatBytes(item.size)
  const isSquare = item.kind === 'MUSIC'

  return (
    <section className="mb-10">
      <Squircle radius={20} edge className="relative overflow-hidden bg-panel">
        {item.poster && (
          <div
            aria-hidden
            className="pointer-events-none absolute inset-0 scale-110 bg-cover bg-center opacity-20 blur-3xl saturate-125"
            style={{ backgroundImage: `url(${item.poster})` }}
          />
        )}
        <div className="relative flex flex-col gap-6 p-6 sm:flex-row sm:items-center sm:p-8">
          <Squircle
            radius={14}
            edge
            className={`${isSquare ? 'aspect-square w-36 sm:w-44' : 'aspect-[2/3] w-32 sm:w-40'} shrink-0 bg-raised shadow-lg`}
          >
            <MediaCover item={item} />
          </Squircle>

          <div className="min-w-0 flex-1 max-w-[66ch]">
            <div className="flex flex-wrap items-center gap-2 text-xs text-ink-2">
              <span className="inline-flex items-center gap-1.5 rounded-full bg-raised/90 px-2.5 py-1 font-medium text-ink">
                <Sparkles className="size-3.5 text-warn" />
                {item.because ? `Matched to ${item.because}` : 'Top recommendation'}
              </span>
              <span className="text-ink-3">{meta.label}</span>
              {item.year && <span className="text-ink-3 tabular">{item.year}</span>}
              {item.format && <span className="text-ink-3">{item.format}</span>}
            </div>

            <h2 className="mt-3 text-2xl leading-tight font-semibold tracking-[-0.02em] text-ink sm:text-[28px]">
              {item.title}
            </h2>

            {item.subtitle && <p className="mt-1 text-sm text-ink-2">{item.subtitle}</p>}

            {item.overview ? (
              <p className="mt-3 line-clamp-3 text-sm leading-relaxed text-ink-2">{item.overview}</p>
            ) : (
              <p className="mt-3 truncate text-xs text-ink-3">{item.rawTitle}</p>
            )}

            <div className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-ink-3 tabular">
              <span>Source: {item.source}</span>
              {size && <span>{size}</span>}
              {typeof item.seeders === 'number' && <span>{item.seeders} seeders</span>}
            </div>

            <div className="mt-5 flex flex-wrap items-center gap-2.5">
              {item.inLibrary ? (
                <span className="inline-flex h-10 items-center gap-2 rounded-full bg-raised px-4 text-sm font-medium text-ok">
                  <Check className="size-4" />
                  In your library
                </span>
              ) : item.downloading ? (
                <span className="inline-flex h-10 items-center gap-2 rounded-full bg-raised px-4 text-sm font-medium text-info">
                  <Clock className="size-4" />
                  Downloading
                </span>
              ) : (
                <Button variant="primary" disabled={!canDownload} onClick={onPick}>
                  <Download className="size-4" />
                  Download
                </Button>
              )}
              <Button variant="quiet" onClick={onPick}>
                Release details
              </Button>
            </div>
          </div>
        </div>
      </Squircle>
    </section>
  )
}

export function AddMediaCard({
  item,
  canDownload,
  showKind = false,
  onPick,
}: {
  item: MediaDiscoveryItem
  canDownload: boolean
  showKind?: boolean
  onPick: () => void
}) {
  const tilt = useTilt<HTMLDivElement>()
  const meta = MEDIA_KIND_META[item.kind]
  const size = formatBytes(item.size)
  const status = item.inLibrary
    ? { label: 'In library', icon: <Check className="size-3.5 text-ok" /> }
    : item.downloading
      ? { label: 'Downloading', icon: <Clock className="size-3.5 text-info" /> }
      : null

  const secondary = item.because
    ? `Like ${item.because}`
    : item.subtitle || (showKind ? meta.label : item.source)

  return (
    <HoverCard content={<MediaHoverDetails item={item} />} className="min-w-0 self-start">
      <button
        type="button"
        onClick={onPick}
        className="group block w-full min-w-0 text-left outline-none focus-visible:ring-2 focus-visible:ring-focus rounded-[14px]"
        {...tilt.handlers}
      >
        <div ref={tilt.ref} className="tilt transition-[translate] duration-200 ease-out group-hover:-translate-y-0.5">
          <Squircle radius={14} edge className={`${meta.aspect} bg-raised`}>
            <MediaCover item={item} />
            <div className="glare" />

            {!status && canDownload && (
              <div className="absolute inset-x-2 bottom-2 flex justify-center opacity-0 transition-opacity group-hover:opacity-100">
                <span className="flex h-8 items-center gap-1.5 rounded-full bg-accent px-3.5 text-[13px] font-medium text-on-accent shadow-sm">
                  <Download className="size-3.5" />
                  Download
                </span>
              </div>
            )}

            {status && (
              <span className="absolute top-2 right-2 flex items-center gap-1 rounded-md bg-media-shade/70 px-1.5 py-0.5 text-2xs font-medium text-media-ink backdrop-blur-md">
                {status.icon}
                {status.label}
              </span>
            )}

            {showKind && !status && (
              <span className="absolute top-2 left-2 rounded-md bg-media-shade/65 px-1.5 py-0.5 text-2xs font-medium text-media-ink backdrop-blur-md">
                {meta.label}
              </span>
            )}
          </Squircle>
        </div>

        <p className="mt-2 truncate text-[13px] font-medium text-ink">{item.title}</p>
        <p className="truncate text-xs text-ink-2">{secondary}</p>
        <div className="mt-0.5 flex items-center gap-2 text-2xs text-ink-3 tabular">
          {item.format && <span className="truncate">{item.format}</span>}
          {size && <span className="truncate">{size}</span>}
          {typeof item.seeders === 'number' && <span className="ml-auto shrink-0">{item.seeders} S</span>}
        </div>
      </button>
    </HoverCard>
  )
}

function MediaHoverDetails({ item }: { item: MediaDiscoveryItem }) {
  const meta = MEDIA_KIND_META[item.kind]
  const size = formatBytes(item.size)
  return (
    <>
      <p className="text-[15px] leading-snug font-semibold tracking-tight text-balance">{item.title}</p>
      {item.subtitle && <p className="mt-0.5 text-[13px] text-ink-2">{item.subtitle}</p>}
      <div className="mt-1 flex flex-wrap gap-x-3 gap-y-0.5 text-xs text-ink-3 tabular">
        <span>{meta.label}</span>
        {item.year && <span>{item.year}</span>}
        {item.format && <span>{item.format}</span>}
        {size && <span>{size}</span>}
      </div>
      {item.because && <p className="mt-2 text-xs text-ink-2">Matched to {item.because}</p>}
      {item.overview && (
        <p className="mt-2.5 line-clamp-5 text-[13px] leading-relaxed whitespace-pre-line text-ink-2">
          {item.overview}
        </p>
      )}
      <p className="mt-2.5 break-all text-2xs text-ink-3">{item.rawTitle}</p>
      <div className="mt-2.5 flex items-center justify-between border-t border-line pt-2 text-xs text-ink-3 tabular">
        <span className="truncate">{item.source}</span>
        {typeof item.seeders === 'number' && <span>{item.seeders} seeders</span>}
      </div>
    </>
  )
}

export function AddMediaLane({
  title,
  items,
  canDownload,
  showKind = false,
  aside,
  onPick,
}: {
  title: ReactNode
  items: MediaDiscoveryItem[]
  canDownload: boolean
  showKind?: boolean
  aside?: ReactNode
  onPick: (item: MediaDiscoveryItem) => void
}) {
  if (items.length === 0) return null
  return (
    <Section
      title={title}
      aside={aside ?? <span className="text-xs text-ink-3 tabular">{items.length}</span>}
    >
      <Row>
        {items.map((item) => (
          <div key={item.id} className={`${MEDIA_KIND_META[item.kind].cardWidth} shrink-0 snap-start`}>
            <AddMediaCard item={item} canDownload={canDownload} showKind={showKind} onPick={() => onPick(item)} />
          </div>
        ))}
      </Row>
    </Section>
  )
}

export function AddMediaDialog({
  item,
  libraries,
  canDownload,
  onClose,
}: {
  item: MediaDiscoveryItem
  libraries: MediaLibraryOption[]
  canDownload: boolean
  onClose: () => void
}) {
  const qc = useQueryClient()
  const navigate = useNavigate()
  const meta = MEDIA_KIND_META[item.kind]
  const matching = libraries.filter((l) => l.kind === meta.libraryKind)
  const managedFirst = [...matching].sort((a, b) => Number(b.managed) - Number(a.managed))
  const [library, setLibrary] = useState(managedFirst[0]?.name ?? '')
  const selectedLib = matching.find((l) => l.name === library)
  const size = formatBytes(item.size)

  const download = useMutation({
    mutationFn: () =>
      request(AddMediaDownloadMutation, {
        input: {
          library,
          kind: item.kind,
          title: item.title,
          poster: item.poster ?? null,
          release: {
            title: item.rawTitle,
            source: item.source,
            link: item.link,
            infoHash: item.infoHash ?? null,
            size: item.size ?? null,
            seeders: item.seeders ?? null,
            leechers: item.leechers ?? null,
            published: item.published ?? null,
            page: item.page ?? null,
            categories: [],
          },
        },
      }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['addMedia'] })
      void qc.invalidateQueries({ queryKey: ['downloads'] })
      onClose()
      toast({
        title: `Downloading ${item.title}`,
        image: item.poster ?? undefined,
        tone: 'ok',
        action: { label: 'See downloads', run: () => void navigate({ to: '/downloads' }) },
      })
    },
  })

  return (
    <Dialog onClose={onClose}>
      <div className="flex gap-4">
        <Squircle
          radius={10}
          className={`${item.kind === 'MUSIC' ? 'aspect-square w-24' : 'aspect-[2/3] w-20'} shrink-0 bg-panel`}
        >
          <MediaCover item={item} />
        </Squircle>
        <div className="min-w-0 flex-1">
          <p className="text-[17px] leading-snug font-semibold tracking-tight">{item.title}</p>
          {item.subtitle && <p className="mt-0.5 text-sm text-ink-2">{item.subtitle}</p>}
          <div className="mt-1 flex flex-wrap gap-x-3 gap-y-0.5 text-xs text-ink-3 tabular">
            <span>{meta.label}</span>
            {item.year && <span>{item.year}</span>}
            {item.format && <span>{item.format}</span>}
            {size && <span>{size}</span>}
            {typeof item.seeders === 'number' && <span>{item.seeders} seeders</span>}
          </div>
          {item.overview && (
            <p className="mt-2.5 line-clamp-4 text-[13px] leading-relaxed text-ink-2">{item.overview}</p>
          )}
        </div>
      </div>

      <div className="mt-5 rounded-xl border border-line bg-raised/70 p-3 text-xs">
        <p className="text-ink-3">Release</p>
        <p className="mt-1 break-all font-medium text-ink">{item.rawTitle}</p>
        <div className="mt-2 flex items-center justify-between gap-2 text-ink-3">
          <span>From {item.source}</span>
          {item.page && (
            <a
              href={item.page}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 text-ink-2 hover:text-ink"
            >
              Source page
              <ExternalLink className="size-3" />
            </a>
          )}
        </div>
      </div>

      {canDownload && (
        <div className="mt-5 space-y-4">
          {matching.length > 0 ? (
            <>
              <Field label={`Target ${meta.label.toLowerCase()} library`}>
                <Select
                  value={library}
                  options={managedFirst.map((l) => ({
                    value: l.name,
                    label: l.managed ? l.name : `${l.name} (read-only)`,
                  }))}
                  onChange={setLibrary}
                />
              </Field>
              {selectedLib && !selectedLib.managed && (
                <p className="text-xs text-warn">
                  {selectedLib.name} is not marked as Managed yet, so automatic import will wait until you enable
                  Managed in Settings → Libraries.
                </p>
              )}
            </>
          ) : (
            <div className="rounded-xl border border-line bg-raised p-3.5 text-sm text-ink-2">
              <p>No {meta.label.toLowerCase()} library is set up yet.</p>
              <button
                type="button"
                onClick={() => {
                  onClose()
                  void navigate({ to: '/settings' })
                }}
                className="mt-2 text-xs font-medium text-ink underline underline-offset-4"
              >
                Open Settings to add a library
              </button>
            </div>
          )}

          {download.error && <p className="text-sm text-danger">{(download.error as Error).message}</p>}

          <div className="flex justify-end gap-2 pt-1">
            <Button variant="quiet" onClick={onClose}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={!library || download.isPending || item.downloading}
              onClick={() => download.mutate()}
            >
              <Download className="size-4" />
              {item.downloading ? 'Already downloading' : download.isPending ? 'Starting…' : 'Download'}
            </Button>
          </div>
        </div>
      )}
    </Dialog>
  )
}
