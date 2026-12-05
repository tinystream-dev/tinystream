// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { View } from 'react-native'
import { ListSkeleton } from '../../components/Skeleton'
import { Field, Input, Segmented, Toggle } from '../../components/ui'
import { graphql } from '../../gql'
import { useApi } from '../../session'
import { Card, DraftBar, FormRow, Half, Row2, SettingsPage, num, useDraft } from '../kit'
import { SeedingEditor } from './SeedingEditor'

const EngineQuery = graphql(`
  query SettingsEngine {
    downloadEngine {
      downloadPath
      killSwitch
    }
  }
`)

export function Torrents({ title }: { title: string }) {
  const api = useApi()
  const torrents = useDraft(
    (s) => s.downloads,
    (downloads) => ({ downloads }),
  )
  const { draft: d, set } = torrents
  const { data: engine } = useQuery({ queryKey: ['engine', 'path'], queryFn: async () => (await api.request(EngineQuery)).downloadEngine })
  if (!d)
    return (
      <SettingsPage title={title}>
        <ListSkeleton rows={4} height={120} />
      </SettingsPage>
    )
  const kib = (v: number) => (v ? `${v}` : '')
  return (
    <SettingsPage title={title} footer={<DraftBar draft={torrents} />}>
      <Card title="Storage">
        <View className="gap-4">
          <Field label="Download folder">
            <Input value={d.path ?? ''} autoCapitalize="none" placeholder={engine?.downloadPath} onChangeText={(v) => set((c) => void (c.path = v.trim() || null))} />
          </Field>
          <Field
            label="Import method"
            hint={
              {
                AUTO: 'Hardlink on the same disk, otherwise copy while seeding or move.',
                HARDLINK: 'Same disk only.',
                COPY: 'Reflinks on btrfs and xfs.',
                MOVE: 'Can’t seed afterwards.',
              }[d.import]
            }
          >
            <Segmented
              size="sm"
              value={d.import}
              onChange={(v) => set((c) => void (c.import = v))}
              options={[
                { value: 'AUTO', label: 'Automatic' },
                { value: 'HARDLINK', label: 'Hardlink' },
                { value: 'COPY', label: 'Copy' },
                { value: 'MOVE', label: 'Move' },
              ]}
            />
          </Field>
        </View>
      </Card>

      <Card title="Seeding">
        <SeedingEditor value={d.seeding} onChange={(s) => set((c) => void (c.seeding = s))} />
      </Card>

      <Card title="Speed">
        <View className="gap-4">
          <Field label="Download limit (KB/s)">
            <Input keyboardType="number-pad" value={kib(d.downloadLimit)} placeholder="unlimited" onChangeText={(v) => set((c) => void (c.downloadLimit = num(v)))} />
          </Field>
          <Field label="Upload limit (KB/s)">
            <Input keyboardType="number-pad" value={kib(d.uploadLimit)} placeholder="unlimited" onChangeText={(v) => set((c) => void (c.uploadLimit = num(v)))} />
          </Field>
          <Field label="Active downloads">
            <Input keyboardType="number-pad" value={d.maxActive ? String(d.maxActive) : ''} placeholder="no limit" onChangeText={(v) => set((c) => void (c.maxActive = num(v)))} />
          </Field>
        </View>
      </Card>

      <Card title="Scheduled limits">
        <View className="gap-4">
          <Row2>
            <Half>
              <Field label="From">
                <Input value={d.slowFrom ?? ''} placeholder="08:00" onChangeText={(v) => set((c) => void (c.slowFrom = v.trim() || null))} />
              </Field>
            </Half>
            <Half>
              <Field label="Until">
                <Input value={d.slowTo ?? ''} placeholder="23:00" onChangeText={(v) => set((c) => void (c.slowTo = v.trim() || null))} />
              </Field>
            </Half>
          </Row2>
          <Row2>
            <Half>
              <Field label="Download (KB/s)">
                <Input keyboardType="number-pad" value={kib(d.slowDownloadLimit)} placeholder="same" onChangeText={(v) => set((c) => void (c.slowDownloadLimit = num(v)))} />
              </Field>
            </Half>
            <Half>
              <Field label="Upload (KB/s)">
                <Input keyboardType="number-pad" value={kib(d.slowUploadLimit)} placeholder="same" onChangeText={(v) => set((c) => void (c.slowUploadLimit = num(v)))} />
              </Field>
            </Half>
          </Row2>
        </View>
      </Card>

      <Card title="Network" description={engine?.killSwitch ? `${engine.killSwitch} is down right now; every torrent is paused.` : undefined}>
        <View className="gap-4">
          <Field label="Bind to interface">
            <Input value={d.bindInterface ?? ''} autoCapitalize="none" placeholder="wg0" onChangeText={(v) => set((c) => void (c.bindInterface = v.trim() || null))} />
          </Field>
          <Field label="Proxy" hint="socks5://user:pass@host:1080 or http://host:8080">
            <Input value={d.proxy ?? ''} autoCapitalize="none" placeholder="none" onChangeText={(v) => set((c) => void (c.proxy = v.trim() || null))} />
          </Field>
          <Field label="Port">
            <Input keyboardType="number-pad" value={String(d.port)} onChangeText={(v) => set((c) => void (c.port = num(v)))} />
          </Field>
          <FormRow label="Open the port on the router (UPnP)">
            <Toggle label="UPnP" value={d.upnp} onChange={(v) => set((c) => void (c.upnp = v))} />
          </FormRow>
          <FormRow label="Find peers without trackers (DHT)">
            <Toggle label="DHT" value={d.dht} onChange={(v) => set((c) => void (c.dht = v))} />
          </FormRow>
        </View>
      </Card>
    </SettingsPage>
  )
}
