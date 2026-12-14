// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { Check, Clock, Download, ExternalLink } from 'lucide-react'
import { useState } from 'react'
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
  }
> = {
  SHOW: { label: 'Show', plural: 'Shows', libraryKind: 'VIDEO' },
  MOVIE: { label: 'Movie', plural: 'Movies', libraryKind: 'VIDEO' },
  BOOK: { label: 'Book', plural: 'Books', libraryKind: 'BOOKS' },
  MUSIC: { label: 'Music', plural: 'Music', libraryKind: 'MUSIC' },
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

function MediaCover({ item }: { item: MediaDiscoveryItem }) {
  const [broken, setBroken] = useState(false)
  if (item.poster && !broken) {
    return (
      <Img
        src={item.poster}
        loading="lazy"
        onError={() => setBroken(true)}
        className="size-full object-cover"
      />
    )
  }
  return (
    <div className="flex size-full items-end bg-panel p-3 text-[15px] leading-snug font-medium text-ink-2">
      <span className="line-clamp-4">{item.title}</span>
    </div>
  )
}

export function AddMediaCard({
  item,
  canDownload,
  square = false,
  showKind = false,
  onPick,
}: {
  item: MediaDiscoveryItem
  canDownload: boolean
  square?: boolean
  showKind?: boolean
  onPick: () => void
}) {
  const tilt = useTilt<HTMLDivElement>()
  const meta = MEDIA_KIND_META[item.kind]
  const size = formatBytes(item.size)
  const status = item.inLibrary
    ? { label: 'In your library', icon: <Check className="size-3.5" /> }
    : item.downloading
      ? { label: 'Downloading', icon: <Clock className="size-3.5" /> }
      : null

  const caption = item.because
    ? `Like ${item.because}`
    : showKind
      ? [meta.label, item.year ?? item.format ?? size].filter(Boolean).join(' · ')
      : [item.subtitle || item.format || item.source, size].filter(Boolean).join(' · ')

  return (
    <HoverCard content={<MediaHoverDetails item={item} canDownload={canDownload} />} className="min-w-0 self-start">
      <button
        type="button"
        onClick={onPick}
        className="group block w-full min-w-0 text-left outline-none"
        {...tilt.handlers}
      >
        <div ref={tilt.ref} className="tilt transition-[translate] duration-200 ease-out group-hover:-translate-y-0.5">
          <Squircle radius={14} edge className={`${square ? 'aspect-square' : 'aspect-[2/3]'} bg-raised`}>
            <MediaCover item={item} />
            <div className="glare" />
            <div className="absolute inset-x-2 bottom-2 flex justify-center opacity-0 transition-opacity group-hover:opacity-100">
              {!status && canDownload && (
                <span className="flex h-8 items-center gap-1.5 rounded-full bg-ink px-3.5 text-[13px] font-medium text-canvas">
                  <Download className="size-3.5" />
                  Download
                </span>
              )}
            </div>
            {status && (
              <span className="absolute top-2 right-2 flex items-center gap-1 rounded-md bg-media-shade/65 px-1.5 py-0.5 text-2xs font-medium text-media-ink backdrop-blur-md">
                {status.icon} {status.label}
              </span>
            )}
          </Squircle>
        </div>
        <p className="mt-2 truncate text-[13px] font-medium text-ink">{item.title}</p>
        {caption && <p className="truncate text-xs text-ink-3 tabular">{caption}</p>}
      </button>
    </HoverCard>
  )
}

function MediaHoverDetails({ item, canDownload }: { item: MediaDiscoveryItem; canDownload: boolean }) {
  const meta = MEDIA_KIND_META[item.kind]
  const size = formatBytes(item.size)
  const hint = item.inLibrary
    ? 'In your library'
    : item.downloading
      ? 'Downloading'
      : canDownload
        ? 'Click to download'
        : null

  return (
    <>
      <p className="text-[15px] leading-snug font-semibold tracking-tight text-balance">{item.title}</p>
      {item.subtitle && <p className="mt-0.5 text-[13px] text-ink-2">{item.subtitle}</p>}
      <p className="mt-0.5 text-xs text-ink-3 tabular">
        {[meta.label, item.year, item.format, size].filter(Boolean).join(' · ')}
      </p>
      {item.because && <p className="mt-2.5 text-xs text-ink-2">Similar to {item.because}</p>}
      {item.overview && (
        <p className="mt-2.5 line-clamp-6 text-[13px] leading-relaxed whitespace-pre-line text-ink-2">
          {item.overview}
        </p>
      )}
      <p className="mt-2.5 break-all text-xs text-ink-3">{item.rawTitle}</p>
      {hint && (
        <p className="mt-3 flex items-center justify-between border-t border-line pt-2.5 text-xs text-ink-3 tabular">
          <span>{hint}</span>
          <span>
            {item.source}
            {typeof item.seeders === 'number' ? ` · ${item.seeders} seeders` : ''}
          </span>
        </p>
      )}
    </>
  )
}

export function AddMediaLane({
  title,
  items,
  canDownload,
  square = false,
  showKind = false,
  onPick,
}: {
  title: string
  items: MediaDiscoveryItem[]
  canDownload: boolean
  square?: boolean
  showKind?: boolean
  onPick: (item: MediaDiscoveryItem) => void
}) {
  if (items.length === 0) return null
  return (
    <Section title={title}>
      <Row>
        {items.map((item) => (
          <div key={item.id} className={`${square ? 'w-40' : 'w-38'} shrink-0 snap-start`}>
            <AddMediaCard
              item={item}
              canDownload={canDownload}
              square={square}
              showKind={showKind}
              onPick={() => onPick(item)}
            />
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
          className={`${item.kind === 'MUSIC' ? 'aspect-square w-20' : 'aspect-[2/3] w-20'} shrink-0 bg-panel`}
        >
          <MediaCover item={item} />
        </Squircle>
        <div className="min-w-0">
          <p className="text-[17px] leading-snug font-semibold tracking-tight">{item.title}</p>
          {item.subtitle && <p className="text-sm text-ink-2">{item.subtitle}</p>}
          <p className="text-sm text-ink-3 tabular">
            {[meta.label, item.year, item.format, size].filter(Boolean).join(' · ')}
          </p>
          {item.overview && (
            <p className="mt-2 line-clamp-4 text-[13px] leading-relaxed text-ink-2">{item.overview}</p>
          )}
        </div>
      </div>

      <div className="mt-6 space-y-4">
        <div className="text-xs text-ink-3">
          <p className="break-all text-ink-2">{item.rawTitle}</p>
          <p className="mt-1 flex items-center gap-2 tabular">
            <span>
              {item.source}
              {typeof item.seeders === 'number' ? ` · ${item.seeders} seeders` : ''}
            </span>
            {item.page && (
              <a
                href={item.page}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 text-ink-2 hover:text-ink"
              >
                Source <ExternalLink className="size-3" />
              </a>
            )}
          </p>
        </div>

        {canDownload && matching.length > 0 && (
          <>
            <Field label="Library">
              <Select
                value={library}
                options={managedFirst.map((l) => ({ value: l.name, label: l.name }))}
                onChange={setLibrary}
              />
            </Field>
            {selectedLib && !selectedLib.managed && (
              <p className="text-xs leading-relaxed text-warn">
                {selectedLib.name} isn't managed; can't import into it until Managed is turned on in Settings.
              </p>
            )}
          </>
        )}

        {canDownload && matching.length === 0 && (
          <p className="text-sm text-ink-2">
            No {meta.label.toLowerCase()} library exists yet. Add one in Settings → Libraries first.
          </p>
        )}

        {download.error && <p className="text-sm text-danger">{(download.error as Error).message}</p>}
      </div>

      <div className="mt-6 flex justify-end gap-2">
        <Button variant="plain" onClick={onClose}>
          Cancel
        </Button>
        {canDownload && (
          <Button
            variant="primary"
            disabled={!library || download.isPending || item.downloading}
            onClick={() => download.mutate()}
          >
            <Download className="size-4" />
            {item.downloading ? 'Downloading' : download.isPending ? 'Starting…' : 'Download'}
          </Button>
        )}
      </div>
    </Dialog>
  )
}
