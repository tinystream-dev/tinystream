// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { CalendarClock, CircleAlert, Ellipsis, RefreshCw, RotateCcw, Search, SlidersHorizontal, Trash2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { graphql } from '../gql'
import type { SeedingInput } from '../gql/graphql'
import { type Item, type Monitor, type Seeding, type Series, request } from '../lib/api'
import { airs, countdown, episodeCode, monitorLabels, relative, useNow } from '../lib/downloads'
import { useMe } from '../lib/hooks'
import { DeleteItems, ReleaseDialog, useDeleteDownloaded, useLookForAgain } from './downloads'
import { ask, toastError } from './feedback'
import { Squircle } from './Squircle'
import { Button, Dialog, Field, IconButton, Input, MenuItem, Panel, Popover, Segmented, Select, ToggleChip } from './ui'
import { Link } from './Link'

const TitleSeriesQuery = graphql(`
  query TitleSeries($id: Int!) {
    title(id: $id) {
      series {
        ...SeriesFields
      }
    }
  }
`)

/** What people who don't manage shows see of one: what's next. */
const TitleScheduleQuery = graphql(`
  query TitleSchedule($id: Int!) {
    title(id: $id) {
      series {
        id
        monitor
        status
        next {
          ...SeriesEpisodeFields
        }
      }
    }
  }
`)

const ManageTitle = graphql(`
  mutation ManageTitle($titleId: Int!) {
    manageTitle(titleId: $titleId) {
      id
    }
  }
`)

const UpdateSeries = graphql(`
  mutation UpdateSeries($id: Int!, $patch: SeriesPatch!) {
    updateSeries(id: $id, patch: $patch) {
      ...SeriesFields
    }
  }
`)

const RefreshSchedule = graphql(`
  mutation RefreshSeriesSchedule($id: Int!) {
    refreshSeriesSchedule(id: $id) {
      id
    }
  }
`)

const RemoveSeries = graphql(`
  mutation RemoveSeries($id: Int!) {
    removeSeries(id: $id)
  }
`)

const SeriesOptionsQuery = graphql(`
  query SeriesOptions {
    seriesOptions {
      profiles
      sources
    }
  }
`)

const NamingPreviewQuery = graphql(`
  query NamingPreview($id: Int!, $file: String!) {
    series(id: $id) {
      namingPreview(file: $file) {
        samples
        error
      }
    }
  }
`)

export type SeriesGlimpse = Pick<Series, 'id' | 'monitor' | 'status' | 'next'>

const itemSeriesKey = (itemId: number, manage: boolean) => ['series', 'item', itemId, manage] as const

/** A title's managed show: all of it for people who manage shows, what's next for everyone else. */
export function useItemSeries(itemId: number, enabled: boolean, manage: boolean) {
  return useQuery({
    queryKey: itemSeriesKey(itemId, manage),
    queryFn: async (): Promise<Series | SeriesGlimpse | null> =>
      manage
        ? ((await request(TitleSeriesQuery, { id: itemId })).title?.series ?? null)
        : ((await request(TitleScheduleQuery, { id: itemId })).title?.series ?? null),
    enabled,
  })
}

/** The "next episode" line everyone sees under a show's title. */
export function NextEpisode({ series }: { series: Pick<Series, 'next' | 'status' | 'monitor'> }) {
  const now = useNow(1000)
  const n = series.next
  if (!n?.airAt) return null
  const soon = n.airAt * 1000 - now < 86400 * 1000
  return (
    <p className="flex items-start gap-2 text-sm text-ink-2">
      <CalendarClock className="mt-0.5 size-4 shrink-0 text-ink-3" />
      <span>
        <span className="text-ink">{n.name ? `${episodeCode(n.season, n.episode)} “${n.name}”` : `Episode ${n.episode}`}</span> airs{' '}
        {airs(n.airAt, now).replace(/^Today/, 'today').replace(/^Tomorrow/, 'tomorrow')}
      </span>
      <span className={`tabular ${soon ? 'text-warn' : 'text-ink-3'}`}>· {countdown(n.airAt, now)}</span>
    </p>
  )
}

/** A show manager's controls for downloading a show automatically, as a card beside the episodes. */
export function SeriesPanel({ item, series, season }: { item: Item; series: Series | null; season: number | null }) {
  const qc = useQueryClient()
  const [settings, setSettings] = useState(false)
  const [searching, setSearching] = useState(false)
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['series'] })
    void qc.invalidateQueries({ queryKey: ['calendar'] })
    void qc.invalidateQueries({ queryKey: ['wanted'] })
  }
  const manage = useMutation({
    scope: { id: `series-monitor-${item.id}` },
    mutationFn: async (monitor: Monitor) => {
      const id = series?.id ?? (await request(ManageTitle, { titleId: item.id })).manageTitle.id
      return request(UpdateSeries, { id, patch: { monitor } })
    },
    onSuccess: ({ updateSeries }) => {
      qc.setQueryData(itemSeriesKey(item.id, true), updateSeries)
      refresh()
    },
  })
  const schedule = useMutation({ mutationFn: () => request(RefreshSchedule, { id: series!.id }), onSuccess: refresh, onError: toastError })
  const canDelete = !!useMe()?.permissions.downloads
  const deleteDownloaded = useDeleteDownloaded()
  const lookAgain = useLookForAgain()

  if (item.kind !== 'SHOW') return null
  const unmatched = !item.providerId
  const monitor = manage.isPending ? manage.variables : series?.monitor ?? 'NONE'
  const c = series?.counts
  const [action, ...otherActions] = c
    ? [
        { count: c.grabbed, tone: 'bg-info', label: 'downloading' },
        { count: c.missing, tone: 'bg-danger', label: 'missing' },
        { count: c.wanted, tone: 'bg-warn', label: 'to find' },
      ]
        .filter(({ count }) => count > 0)
        .map(({ count, tone, label }) => ({ tone, text: `${count} ${label}` }))
    : []
  const status = action ?? (c && c.total > 0
    ? c.have >= c.total
      ? { tone: 'bg-ok', text: `All ${c.total} episodes are in the library` }
      : { tone: 'bg-ink-3', text: `${c.have} of ${c.total} in the library` }
    : null)
  const more = c
    ? [
        action && c.have < c.total && `${c.have} of ${c.total} in the library`,
        ...otherActions.map(({ text }) => text),
        c.upcoming > 0 && `${c.upcoming} not aired yet`,
        c.skipped > 0 && `${c.skipped} skipped`,
      ].filter(Boolean)
    : []

  return (
    <Squircle radius={16} edge className="bg-raised p-4">
      <div className="flex items-center justify-between gap-3">
        <p className="text-sm font-medium">Downloads</p>
        <div className="w-40">
          <Select
            value={monitor}
            disabled={manage.isPending}
            options={(['NONE', 'FUTURE', 'MISSING'] as const).map((m) => ({ value: m, label: monitorLabels[m].label }))}
            onChange={(m) => manage.mutate(m)}
          />
        </div>
      </div>
      {unmatched && <p className="mt-3 text-xs text-ink-3">Match this show to AniList or TMDB first.</p>}
      {manage.error && <p role="alert" className="mt-3 text-xs text-danger">{manage.error.message}</p>}

      {series && (
        <>
          {!series.managed && monitor !== 'NONE' && (
            <p className="mt-3 flex items-start gap-2 text-xs text-warn">
              <CircleAlert className="mt-px size-3.5 shrink-0" />
              {series.library} isn't managed; can't import.
            </p>
          )}
          {status && (
            <p className="mt-3 flex items-center gap-2.5 text-[13px] text-ink-2 tabular">
              <span className={`size-1.5 shrink-0 rounded-full ${status.tone}`} />
              {status.text}
            </p>
          )}
          {more.length > 0 && <p className="mt-1 pl-4 text-xs text-ink-3 tabular">{more.join(', ')}</p>}
          <div className="mt-3 flex items-center gap-1 border-t border-line pt-2.5 text-[13px] text-ink-3">
            <span className="min-w-0 flex-1 truncate">{series.effectiveProfile}</span>
            <IconButton label="Search for releases" onClick={() => setSearching(true)} disabled={season === null}>
              <Search className="size-4" />
            </IconButton>
            <IconButton label="Settings" onClick={() => setSettings(true)}>
              <SlidersHorizontal className="size-4" />
            </IconButton>
            <Popover
              portal
              trigger={({ toggle }) => (
                <IconButton label="More" onClick={toggle}>
                  {schedule.isPending ? <RefreshCw className="size-4 animate-spin" /> : <Ellipsis className="size-4" />}
                </IconButton>
              )}
            >
              {(close) => (
                <Panel className="w-64 p-1.5">
                  <MenuItem onClick={() => (close(), schedule.mutate())} hint={series.scheduleAt ? relative(series.scheduleAt) : undefined}>
                    <span className="flex items-center gap-2">
                      <RefreshCw className="size-3.5 shrink-0" /> Refresh the schedule
                    </span>
                  </MenuItem>
                  {c && c.skipped > 0 && (
                    <MenuItem onClick={() => (close(), lookAgain.mutate({ seriesId: series.id }))}>
                      <span className="flex items-center gap-2">
                        <RotateCcw className="size-3.5 shrink-0" /> Look for skipped episodes again
                      </span>
                    </MenuItem>
                  )}
                  {canDelete && <div className="my-1 h-px bg-line" />}
                  {canDelete && (
                    <DeleteItems
                      target={{ seriesId: series.id, show: series.name, season }}
                      onDelete={deleteDownloaded}
                      close={close}
                    />
                  )}
                </Panel>
              )}
            </Popover>
          </div>
          {schedule.error && <p className="mt-2 text-xs text-danger">{(schedule.error as Error).message}</p>}
        </>
      )}
      {searching && series && season !== null && (
        <ReleaseDialog seriesId={series.id} season={season} episodes={[]} title={series.name} onClose={() => setSearching(false)} />
      )}
      {settings && series && <SeriesSettings series={series} onClose={() => setSettings(false)} />}
    </Squircle>
  )
}

const seedingPresets: { value: string; label: string; rules: SeedingInput | null }[] = [
  { value: 'default', label: 'Default', rules: null },
  { value: 'none', label: "Don't seed", rules: { ratio: 0, then: 'REMOVE' } },
  { value: 'ratio', label: 'Ratio 1.0', rules: { ratio: 1, then: 'REMOVE' } },
  { value: 'week', label: '7 days', rules: { time: '7days', then: 'REMOVE' } },
  { value: 'forever', label: 'Forever', rules: { then: 'PAUSE' } },
]

function presetOf(s: Seeding | null) {
  if (!s) return 'default'
  if (s.ratio === 0) return 'none'
  if (s.ratio === 1 && !s.time && !s.idle) return 'ratio'
  if (!s.ratio && s.time && !s.idle) return 'week'
  if (!s.ratio && !s.time && !s.idle) return 'forever'
  return 'default'
}

const list = (s: string) =>
  s
    .split(',')
    .map((x) => x.trim())
    .filter(Boolean)

function SeriesSettings({ series, onClose }: { series: Series; onClose: () => void }) {
  const qc = useQueryClient()
  const me = useMe()
  const { data: options, isError: optionsFailed } = useQuery({
    queryKey: ['settings', 'series-options'],
    queryFn: async () => (await request(SeriesOptionsQuery)).seriesOptions,
    enabled: !!me?.permissions.manageShows,
  })
  const [profile, setProfile] = useState(series.profile ?? '')
  const [sources, setSources] = useState<string[]>(series.sources)
  const [groups, setGroups] = useState(series.groups.join(', '))
  const [aliases, setAliases] = useState(series.aliases.join(', '))
  const [numbering, setNumbering] = useState(series.numbering)
  const [naming, setNaming] = useState(series.naming ?? series.style.file)
  const [seeding, setSeeding] = useState(presetOf(series.seeding))
  const [preview, setPreview] = useState<{ samples: string[]; error: string | null } | null>(null)

  useEffect(() => {
    const t = setTimeout(async () => {
      try {
        setPreview((await request(NamingPreviewQuery, { id: series.id, file: naming })).series?.namingPreview ?? null)
      } catch {}
    }, 250)
    return () => clearTimeout(t)
  }, [naming, series.id])

  const save = useMutation({
    mutationFn: () =>
      request(UpdateSeries, {
        id: series.id,
        patch: {
          profile: profile || null,
          sources,
          groups: list(groups),
          aliases: list(aliases),
          numbering,
          naming: naming.trim() === series.style.file && !series.naming ? null : naming.trim() || null,
          seeding: seedingPresets.find((p) => p.value === seeding)?.rules ?? null,
        },
      }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['series'] })
      onClose()
    },
  })
  const remove = useMutation({
    mutationFn: () => request(RemoveSeries, { id: series.id }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['series'] })
      onClose()
    },
  })
  const busy = save.isPending || remove.isPending
  const close = () => {
    if (!remove.isPending) onClose()
  }
  const allProfiles = [...new Set([...(options?.profiles ?? []), profile].filter(Boolean))]
  const allSources = [...new Set([...(options?.sources ?? []), ...sources])]
  const inferred = series.style.agreement !== null

  return (
    <Dialog onClose={close} width="max-w-2xl">
      <p className="text-[15px] font-medium">{series.name}</p>

      <div className="mt-6 space-y-5">
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label="Quality profile">
            <Select
              value={profile}
              disabled={!options}
              options={[
                { value: '', label: 'Library default' },
                ...allProfiles.map((name) => ({ value: name, label: name })),
              ]}
              onChange={setProfile}
            />
          </Field>
          <Field label="Preferred groups">
            <Input value={groups} onChange={(e) => setGroups(e.target.value)} placeholder="SubsPlease, Erai-raws" />
          </Field>
        </div>

        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Sources</p>
          <fieldset aria-label="Sources" disabled={!options} className="flex min-w-0 flex-wrap gap-1.5 disabled:opacity-50">
            <ToggleChip on={sources.length === 0} onClick={() => setSources([])}>
              All sources
            </ToggleChip>
            {allSources.map((name) => {
              const index = sources.indexOf(name)
              return (
                <ToggleChip
                  key={name}
                  on={index >= 0}
                  onClick={() => setSources(index >= 0 ? sources.filter((x) => x !== name) : [...sources, name])}
                >
                  {index >= 0 && <span className="opacity-60">{index + 1}</span>}
                  {name}
                </ToggleChip>
              )
            })}
          </fieldset>
          {!options && (
            <p role={optionsFailed ? 'alert' : 'status'} className="mt-1.5 text-xs text-ink-3">
              {optionsFailed ? 'Could not load profiles and sources.' : 'Loading profiles and sources…'}
            </p>
          )}
          {options?.sources.length === 0 && (
            <p className="mt-1.5 text-xs text-ink-3">
              {me?.isAdmin ? (
                <Link to="/settings" search={{ tab: 'sources' }} className="underline underline-offset-4">
                  Add a source first
                </Link>
              ) : (
                'No sources configured.'
              )}
            </p>
          )}
        </div>

        <Field
          label="Also known as"
          hint={
            series.knownAs.length > 0
              ? `Already searched: ${series.knownAs.slice(0, 4).join(', ')}${series.knownAs.length > 4 ? '…' : ''}`
              : 'Titles releases might use, comma-separated.'
          }
        >
          <Input value={aliases} onChange={(e) => setAliases(e.target.value)} placeholder="Other titles, comma-separated" />
        </Field>

        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Episode numbers in releases</p>
          <Segmented
            size="sm"
            value={numbering}
            onChange={setNumbering}
            options={[
              { value: 'AUTO', label: 'Work it out' },
              { value: 'SEASONAL', label: 'Per season' },
              { value: 'ABSOLUTE', label: 'From the first episode' },
            ]}
          />
        </div>

        <Field
          label="File names"
          hint={
            inferred && !series.naming
              ? `Learned from ${series.style.samples} files; ${Math.round((series.style.agreement ?? 0) * 100)}% follow it.`
              : '{show} {year} {season:00} {episode:00} {title} {group} {quality} {codec} {original}'
          }
        >
          <Input value={naming} onChange={(e) => setNaming(e.target.value)} className="font-mono text-[13px]" />
        </Field>
        {preview && (
          <Squircle radius={10} className="-mt-2 bg-canvas px-3 py-2">
            {preview.error ? (
              <p className="text-xs text-danger">{preview.error}</p>
            ) : (
              preview.samples.map((s) => (
                <p key={s} className="truncate font-mono text-xs text-ink-2">
                  {s}
                </p>
              ))
            )}
          </Squircle>
        )}

        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Seeding</p>
          <Segmented size="sm" value={seeding} onChange={setSeeding} options={seedingPresets.map((p) => ({ value: p.value, label: p.label }))} />
        </div>
        {save.error && <p className="text-sm text-danger">{(save.error as Error).message}</p>}
        {remove.error && <p role="alert" className="text-sm text-danger">{remove.error.message}</p>}
      </div>

      <div className="mt-7 flex items-center gap-2">
        <Button
          variant="danger"
          disabled={busy}
          onClick={async () =>
            (await ask({ title: `Stop managing ${series.name}?`, body: 'Its files stay exactly where they are.', confirm: 'Stop managing', danger: true })) &&
            remove.mutate()
          }
        >
          <Trash2 className="size-4" /> Stop managing
        </Button>
        <div className="flex-1" />
        <Button variant="plain" disabled={remove.isPending} onClick={onClose}>
          Cancel
        </Button>
        <Button variant="primary" disabled={busy || !!preview?.error} onClick={() => save.mutate()}>
          Save
        </Button>
      </div>
    </Dialog>
  )
}
