// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation } from '@tanstack/react-query'
import { Check, CircleAlert, Plus, Rss, Trash2, Zap } from 'lucide-react'
import { useState } from 'react'
import { graphql } from '../../../gql'
import type { DetectSourceQuery } from '../../../gql/graphql'
import { type SourceConfig, request } from '../../../lib/api'
import { bytes } from '../../../lib/downloads'
import { ask } from '../../feedback'
import { Card, Row, useSave, useSettings } from '../../SettingsKit'
import { Squircle } from '../../Squircle'
import { Badge, Button, Dialog, Field, Input, Select, Spinner, Toggle } from '../../ui'
import { SeedingEditor } from './SeedingEditor'

const AddSource = graphql(`
  mutation AddSource($input: SourceInput!) {
    addSource(input: $input) {
      raw
    }
  }
`)

const UpdateSource = graphql(`
  mutation UpdateSource($name: String!, $input: SourceInput!) {
    updateSource(name: $name, input: $input) {
      raw
    }
  }
`)

const RemoveSource = graphql(`
  mutation RemoveSource($name: String!) {
    removeSource(name: $name) {
      raw
    }
  }
`)

const DetectSource = graphql(`
  query DetectSource($url: String!, $apiKey: String) {
    detectSource(url: $url, apiKey: $apiKey) {
      kind
      url
      feed
      name
      searchable
      sample {
        link
        title
        size
        seeders
        published
      }
    }
  }
`)

type Detected = DetectSourceQuery['detectSource']

export function SourcesSettings() {
  const { data } = useSettings()
  const [editing, setEditing] = useState<{ source: SourceConfig | null } | null>(null)
  const refresh = useSave()
  const toggle = useMutation({
    mutationFn: (s: SourceConfig) => request(UpdateSource, { name: s.name, input: { ...s, enabled: !s.enabled } }),
    onSuccess: refresh,
  })
  if (!data) return null
  const sources = data.sources
  return (
    <>
      <Card
        title="Sources"
        aside={
          <Button variant="primary" onClick={() => setEditing({ source: null })}>
            <Plus className="size-4" /> Add
          </Button>
        }
      >
        {sources.length === 0 && (
          <div className="grid place-items-center py-8 text-center">
            <Rss className="size-6 text-ink-3" />
            <p className="mt-3 text-sm text-ink-2">No sources yet</p>
          </div>
        )}
        <div className="-mx-2 space-y-0.5">
          {sources.map((s) => {
            const on = s.enabled
            return (
              <div key={s.name} className="flex items-center gap-3 rounded-xl px-2 py-2 hover:bg-hover">
                <button className="flex min-w-0 flex-1 items-center gap-3 text-left" onClick={() => setEditing({ source: s })}>
                  <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-panel text-ink-3">
                    {s.kind === 'TORZNAB' ? <Zap className="size-4" /> : <Rss className="size-4" />}
                  </span>
                  <div className="min-w-0">
                    <p className={`text-sm font-medium ${on ? '' : 'text-ink-3'}`}>
                      {s.name} <span className="ml-1 text-xs font-normal text-ink-3">{s.kind === 'TORZNAB' ? 'Torznab' : 'RSS'}</span>
                    </p>
                    <p className="truncate text-xs text-ink-3">{s.url.replace(/(apikey|passkey)=[^&]+/i, '$1=…')}</p>
                  </div>
                </button>
                {s.seeding && <Badge>own seeding</Badge>}
                <Toggle label={`Use ${s.name}`} checked={on} onChange={() => toggle.mutate(s)} />
              </div>
            )
          })}
        </div>
      </Card>
      {editing && <SourceDialog source={editing.source} onClose={() => setEditing(null)} />}
    </>
  )
}

function SourceDialog({ source, onClose }: { source: SourceConfig | null; onClose: () => void }) {
  const refresh = useSave()
  const { data: settings } = useSettings()
  const [s, setS] = useState<SourceConfig>(
    source ?? { name: '', kind: 'RSS', url: '', feed: null, apiKey: null, categories: [], enabled: true, downloadPath: null, seeding: null },
  )
  const [link, setLink] = useState(source?.url ?? '')
  const [detected, setDetected] = useState<Detected | null>(null)
  const set = (patch: Partial<SourceConfig>) => setS((x) => ({ ...x, ...patch }))
  const detect = useMutation({
    mutationFn: async () => (await request(DetectSource, { url: link, apiKey: s.apiKey || null })).detectSource,
    onSuccess: (d) => {
      setDetected(d)
      setS((x) => ({
        ...x,
        kind: d.kind,
        url: d.url,
        feed: d.feed,
        name: x.name || d.name?.replace(/\s*[-–|].*$/, '').trim() || new URL(link.replace('{query}', '')).hostname,
      }))
    },
  })
  const save = useMutation({
    mutationFn: async () => void (source === null ? await request(AddSource, { input: s }) : await request(UpdateSource, { name: source.name, input: s })),
    onSuccess: () => {
      refresh()
      onClose()
    },
  })
  const remove = useMutation({
    mutationFn: () => request(RemoveSource, { name: source!.name }),
    onSuccess: () => {
      refresh()
      onClose()
    },
  })
  const ready = !!s.name.trim() && !!s.url.trim()
  const global = settings?.downloads.seeding

  return (
    <Dialog onClose={onClose} width="max-w-2xl">
      <p className="text-[15px] font-medium">{source ? `Edit ${source.name}` : 'Add a source'}</p>
      <div className="mt-5 space-y-4">
        <Field label="Link" hint="A Torznab API URL, an RSS search URL with {query}, or an RSS feed.">
          <div className="flex gap-2">
            <div className="flex-1">
              <Input autoFocus={!source} value={link} onChange={(e) => setLink(e.target.value)} placeholder="https://…" />
            </div>
            <Button onClick={() => detect.mutate()} disabled={!link.trim() || detect.isPending}>
              {detect.isPending ? <Spinner className="size-4" /> : 'Check'}
            </Button>
          </div>
        </Field>
        <Field label="API key" hint="Torznab only.">
          <Input type="password" value={s.apiKey ?? ''} onChange={(e) => set({ apiKey: e.target.value.trim() || null })} />
        </Field>
        {detect.error && (
          <p className="flex items-start gap-2 text-sm text-danger">
            <CircleAlert className="mt-0.5 size-4 shrink-0" /> {(detect.error as Error).message}
          </p>
        )}
        {detected && (
          <Squircle radius={12} className="bg-canvas p-3">
            <p className="flex items-center gap-2 text-sm">
              <Check className="size-4 text-ok" />
              {detected.kind === 'TORZNAB' ? 'A Torznab API' : detected.searchable ? 'An RSS feed that can search' : 'An RSS feed (watched, not searched)'}
              {detected.name && <span className="text-ink-3">· {detected.name}</span>}
            </p>
            <div className="mt-2 space-y-1">
              {detected.sample.slice(0, 5).map((r) => (
                <p key={r.link} className="flex gap-3 truncate text-xs text-ink-3">
                  <span className="min-w-0 flex-1 truncate">{r.title}</span>
                  <span className="shrink-0 tabular">{bytes(r.size)}</span>
                </p>
              ))}
              {detected.sample.length === 0 && <p className="text-xs text-ink-3">No results</p>}
            </div>
          </Squircle>
        )}
        {(detected || source) && (
          <>
            <div className="grid gap-4 sm:grid-cols-2">
              <Field label="Name">
                <Input value={s.name} onChange={(e) => set({ name: e.target.value })} />
              </Field>
              <Field label="Type">
                <Select
                  value={s.kind}
                  options={[
                    { value: 'RSS', label: 'RSS' },
                    { value: 'TORZNAB', label: 'Torznab' },
                  ]}
                  onChange={(kind) => set({ kind })}
                />
              </Field>
            </div>
            <Field label={s.kind === 'TORZNAB' ? 'API URL' : 'Search URL'}>
              <Input value={s.url} onChange={(e) => set({ url: e.target.value })} />
            </Field>
            {s.kind === 'RSS' && (
              <Field label="Feed of new releases">
                <Input value={s.feed ?? ''} onChange={(e) => set({ feed: e.target.value.trim() || null })} />
              </Field>
            )}
            {s.kind === 'TORZNAB' && (
              <Field label="Categories" hint="Comma-separated, e.g. 5070 for anime. Empty searches everything.">
                <Input
                  value={(s.categories ?? []).join(', ')}
                  onChange={(e) => set({ categories: e.target.value.split(',').map((x) => Number(x.trim())).filter((x) => x > 0) })}
                />
              </Field>
            )}
            <Field label="Download folder">
              <Input value={s.downloadPath ?? ''} onChange={(e) => set({ downloadPath: e.target.value.trim() || null })} />
            </Field>
            <div>
              <Row label="Custom seeding rules">
                <Toggle
                  label="Own seeding rules"
                  checked={!!s.seeding}
                  onChange={(v) => set({ seeding: v ? (global ?? { ratio: 1, time: null, idle: null, then: 'REMOVE' }) : null })}
                />
              </Row>
              {s.seeding && (
                <div className="mt-3">
                  <SeedingEditor value={s.seeding} onChange={(seeding) => set({ seeding })} />
                </div>
              )}
            </div>
          </>
        )}
        {save.error && <p className="text-sm text-danger">{(save.error as Error).message}</p>}
      </div>
      <div className="mt-6 flex items-center gap-2">
        {source !== null && (
          <Button variant="danger" onClick={async () => (await ask({ title: `Remove ${source?.name}?`, confirm: 'Remove', danger: true })) && remove.mutate()}>
            <Trash2 className="size-4" /> Remove
          </Button>
        )}
        <div className="flex-1" />
        <Button variant="plain" onClick={onClose}>
          Cancel
        </Button>
        <Button variant="primary" disabled={!ready || save.isPending} onClick={() => save.mutate()}>
          {source === null ? 'Add source' : 'Save'}
        </Button>
      </div>
    </Dialog>
  )
}
