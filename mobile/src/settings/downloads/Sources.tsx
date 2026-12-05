// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation } from '@tanstack/react-query'
import { bytes } from '@tinystream/shared/downloads'
import { Check, CircleAlert, Plus, Rss, Zap } from 'lucide-react-native'
import { useState } from 'react'
import { Text, View } from 'react-native'
import { toastError } from '../../components/Feedback'
import { Sheet } from '../../components/Sheet'
import { ListSkeleton } from '../../components/Skeleton'
import { Badge, Button, Field, Input, Press, Segmented, Spinner, Toggle } from '../../components/ui'
import { Squircle } from '../../effects/Squircle'
import { graphql } from '../../gql'
import type { DetectSourceQuery } from '../../gql/graphql'
import { type SourceConfig, useSettings } from '../../queries'
import { useApi } from '../../session'
import { useTheme } from '../../theme/ThemeProvider'
import { Card, FormRow, useSaved, FormSheet, useSaveRemove } from '../kit'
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

export function Sources() {
  const api = useApi()
  const { tokens } = useTheme()
  const { data } = useSettings()
  const saved = useSaved()
  const [editing, setEditing] = useState<{ source: SourceConfig | null } | null>(null)
  const toggle = useMutation({
    mutationFn: (s: SourceConfig) => api.request(UpdateSource, { name: s.name, input: { ...s, enabled: !s.enabled } }),
    onSuccess: saved,
    onError: toastError,
  })
  if (!data) return <ListSkeleton rows={3} height={64} />
  return (
    <>
      <Card
        title="Sources"
        aside={
          <Button variant="primary" onPress={() => setEditing({ source: null })} icon={<Plus size={16} color={tokens['on-accent']} />}>
            Add
          </Button>
        }
      >
        {data.sources.length === 0 ? (
          <View className="items-center gap-3 py-6">
            <Rss size={24} color={tokens['ink-3']} />
            <Text className="font-sans text-sm text-ink-2">No sources yet</Text>
          </View>
        ) : (
          <View className="-mx-2 gap-0.5">
            {data.sources.map((s) => (
              <Press
                key={s.name}
                radius={12}
                onPress={() => setEditing({ source: s })}
                contentStyle={{ flexDirection: 'row', alignItems: 'center', gap: 12, paddingHorizontal: 12, paddingVertical: 10 }}
              >
                <View className="h-8 w-8 items-center justify-center rounded-lg bg-panel">
                  {s.kind === 'TORZNAB' ? <Zap size={16} color={tokens['ink-3']} /> : <Rss size={16} color={tokens['ink-3']} />}
                </View>
                <View className="min-w-0 flex-1">
                  <Text className={`font-sans text-sm font-medium ${s.enabled ? 'text-ink' : 'text-ink-3'}`} numberOfLines={1}>
                    {s.name} <Text className="text-xs font-normal text-ink-3">{s.kind === 'TORZNAB' ? 'Torznab' : 'RSS'}</Text>
                  </Text>
                  <Text className="font-sans text-xs text-ink-3" numberOfLines={1}>
                    {s.url.replace(/(apikey|passkey)=[^&]+/i, '$1=…')}
                  </Text>
                </View>
                {s.seeding && <Badge>own seeding</Badge>}
                <Toggle label={`Use ${s.name}`} value={s.enabled} onChange={() => toggle.mutate(s)} />
              </Press>
            ))}
          </View>
        )}
      </Card>
      <Sheet open={!!editing} onClose={() => setEditing(null)}>
        {editing && <SourceForm source={editing.source} onClose={() => setEditing(null)} />}
      </Sheet>
    </>
  )
}

function SourceForm({ source, onClose }: { source: SourceConfig | null; onClose: () => void }) {
  const api = useApi()
  const { tokens } = useTheme()
  const { data: settings } = useSettings()
  const [s, setS] = useState<SourceConfig>(source ?? { name: '', kind: 'RSS', url: '', feed: null, apiKey: null, categories: [], enabled: true, downloadPath: null, seeding: null })
  const [link, setLink] = useState(source?.url ?? '')
  const [detected, setDetected] = useState<Detected | null>(null)
  const set = (patch: Partial<SourceConfig>) => setS((x) => ({ ...x, ...patch }))
  const detect = useMutation({
    mutationFn: async () => (await api.request(DetectSource, { url: link, apiKey: s.apiKey || null })).detectSource,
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
  const { save, remove } = useSaveRemove(
    () => (source === null ? api.request(AddSource, { input: s }) : api.request(UpdateSource, { name: source.name, input: s })),
    () => api.request(RemoveSource, { name: source!.name }),
    onClose,
  )
  const ready = !!s.name.trim() && !!s.url.trim()
  const global = settings?.downloads.seeding

  return (
    <FormSheet
      title={source ? `Edit ${source.name}` : 'Add a source'}
      save={save}
      saveLabel={source === null ? 'Add source' : 'Save'}
      canSave={ready}
      remove={source ? remove : undefined}
      removing={source ? `Remove ${source.name}?` : undefined}
    >
      <Field label="Link" hint="A Torznab API URL, an RSS search URL with {query}, or an RSS feed.">
        <View className="flex-row gap-2">
          <View className="flex-1">
            <Input value={link} onChangeText={setLink} placeholder="https://…" autoCapitalize="none" autoCorrect={false} keyboardType="url" />
          </View>
          <Button className="self-center" onPress={() => detect.mutate()} disabled={!link.trim() || detect.isPending}>
            {detect.isPending ? <Spinner /> : 'Check'}
          </Button>
        </View>
      </Field>
      <Field label="API key" hint="Torznab only.">
        <Input secureTextEntry autoCapitalize="none" value={s.apiKey ?? ''} onChangeText={(v) => set({ apiKey: v.trim() || null })} />
      </Field>
      {detect.error && (
        <View className="flex-row items-start gap-2">
          <CircleAlert size={16} color={tokens.danger} />
          <Text className="font-sans flex-1 text-sm text-danger">{(detect.error as Error).message}</Text>
        </View>
      )}
      {detected && (
        <Squircle radius={12} className="gap-1.5 bg-canvas p-3">
          <View className="flex-row items-center gap-2">
            <Check size={16} color={tokens.ok} />
            <Text className="font-sans flex-1 text-sm text-ink">
              {detected.kind === 'TORZNAB' ? 'A Torznab API' : detected.searchable ? 'An RSS feed that can search' : 'An RSS feed (watched, not searched)'}
              {detected.name && <Text className="text-ink-3"> · {detected.name}</Text>}
            </Text>
          </View>
          {detected.sample.slice(0, 5).map((r) => (
            <View key={r.link} className="flex-row gap-3">
              <Text className="font-sans flex-1 text-xs text-ink-3" numberOfLines={1}>
                {r.title}
              </Text>
              <Text className="font-sans text-xs text-ink-3">{bytes(r.size)}</Text>
            </View>
          ))}
          {detected.sample.length === 0 && <Text className="font-sans text-xs text-ink-3">No results</Text>}
        </Squircle>
      )}
      {(detected || source) && (
        <>
          <Field label="Name">
            <Input value={s.name} onChangeText={(name) => set({ name })} />
          </Field>
          <Field label="Type">
            <Segmented
              value={s.kind}
              onChange={(kind) => set({ kind })}
              options={[
                { value: 'RSS', label: 'RSS' },
                { value: 'TORZNAB', label: 'Torznab' },
              ]}
            />
          </Field>
          <Field label={s.kind === 'TORZNAB' ? 'API URL' : 'Search URL'}>
            <Input value={s.url} onChangeText={(url) => set({ url })} autoCapitalize="none" autoCorrect={false} />
          </Field>
          {s.kind === 'RSS' && (
            <Field label="Feed of new releases">
              <Input value={s.feed ?? ''} onChangeText={(v) => set({ feed: v.trim() || null })} autoCapitalize="none" autoCorrect={false} />
            </Field>
          )}
          {s.kind === 'TORZNAB' && (
            <Field label="Categories" hint="Comma-separated, e.g. 5070 for anime. Empty searches everything.">
              <Input
                keyboardType="numbers-and-punctuation"
                value={(s.categories ?? []).join(', ')}
                onChangeText={(v) => set({ categories: v.split(',').map((x) => Number(x.trim())).filter((x) => x > 0) })}
              />
            </Field>
          )}
          <Field label="Download folder">
            <Input value={s.downloadPath ?? ''} onChangeText={(v) => set({ downloadPath: v.trim() || null })} autoCapitalize="none" />
          </Field>
          <FormRow label="Custom seeding rules">
            <Toggle
              label="Own seeding rules"
              value={!!s.seeding}
              onChange={(v) => set({ seeding: v ? (global ?? { ratio: 1, time: null, idle: null, then: 'REMOVE' }) : null })}
            />
          </FormRow>
          {s.seeding && <SeedingEditor value={s.seeding} onChange={(seeding) => set({ seeding })} />}
        </>
      )}
    </FormSheet>
  )
}
