// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { graphql } from '../../../gql'
import { request } from '../../../lib/api'
import { Card, Row, SaveBar } from '../../SettingsKit'
import { Field, Input, Segmented, Toggle } from '../../ui'
import { useSection } from './section'
import { SeedingEditor } from './SeedingEditor'
import { num } from './SeedingEditor'

const EngineQuery = graphql(`
  query SettingsEngine {
    downloadEngine {
      downloadPath
      killSwitch
    }
  }
`)

export function DownloadsSettings() {
  const section = useSection('downloads')
  const { draft, set } = section
  const { data: engine } = useQuery({ queryKey: ['engine', 'path'], queryFn: async () => (await request(EngineQuery)).downloadEngine })
  if (!draft) return null
  const d = draft
  const kib = (v: number) => (v ? `${v}` : '')
  return (
    <>
      <Card title="Storage">
        <Field label="Download folder">
          <Input value={d.path ?? ''} placeholder={engine?.downloadPath} onChange={(e) => set((c) => void (c.path = e.target.value.trim() || null))} />
        </Field>
        <div className="mt-5">
          <p className="mb-1.5 text-[13px] text-ink-2">Import method</p>
          <Segmented
            value={d.import}
            onChange={(v) => set((c) => void (c.import = v))}
            options={[
              { value: 'AUTO', label: 'Automatic' },
              { value: 'HARDLINK', label: 'Hardlink' },
              { value: 'COPY', label: 'Copy' },
              { value: 'MOVE', label: 'Move' },
            ]}
          />
          <p className="mt-2 text-xs leading-relaxed text-ink-3">
            {
              {
                AUTO: 'Hardlink on the same disk, otherwise copy while seeding or move.',
                HARDLINK: 'Same disk only.',
                COPY: 'Reflinks on btrfs and xfs.',
                MOVE: 'Can’t seed afterwards.',
              }[d.import]
            }
          </p>
        </div>
      </Card>

      <Card title="Seeding">
        <SeedingEditor value={d.seeding} onChange={(s) => set((c) => void (c.seeding = s))} />
      </Card>

      <Card title="Speed">
        <div className="grid gap-4 sm:grid-cols-3">
          <Field label="Download limit (KB/s)">
            <Input inputMode="numeric" value={kib(d.downloadLimit)} placeholder="unlimited" onChange={(e) => set((c) => void (c.downloadLimit = num(e.target.value)))} />
          </Field>
          <Field label="Upload limit (KB/s)">
            <Input inputMode="numeric" value={kib(d.uploadLimit)} placeholder="unlimited" onChange={(e) => set((c) => void (c.uploadLimit = num(e.target.value)))} />
          </Field>
          <Field label="Active downloads">
            <Input inputMode="numeric" value={d.maxActive || ''} placeholder="no limit" onChange={(e) => set((c) => void (c.maxActive = num(e.target.value)))} />
          </Field>
        </div>
        <p className="mt-6 mb-3 text-sm font-medium">Scheduled limits</p>
        <div className="grid gap-4 sm:grid-cols-4">
          <Field label="From">
            <Input value={d.slowFrom ?? ''} placeholder="08:00" onChange={(e) => set((c) => void (c.slowFrom = e.target.value.trim() || null))} />
          </Field>
          <Field label="Until">
            <Input value={d.slowTo ?? ''} placeholder="23:00" onChange={(e) => set((c) => void (c.slowTo = e.target.value.trim() || null))} />
          </Field>
          <Field label="Download (KB/s)">
            <Input inputMode="numeric" value={kib(d.slowDownloadLimit)} placeholder="same" onChange={(e) => set((c) => void (c.slowDownloadLimit = num(e.target.value)))} />
          </Field>
          <Field label="Upload (KB/s)">
            <Input inputMode="numeric" value={kib(d.slowUploadLimit)} placeholder="same" onChange={(e) => set((c) => void (c.slowUploadLimit = num(e.target.value)))} />
          </Field>
        </div>
      </Card>

      <Card
        title="Network"
        description={
          engine?.killSwitch ? (
            <span className="text-danger">{engine.killSwitch} is down right now; every torrent is paused.</span>
          ) : undefined
        }
      >
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label="Bind to interface">
            <Input value={d.bindInterface ?? ''} placeholder="wg0" onChange={(e) => set((c) => void (c.bindInterface = e.target.value.trim() || null))} />
          </Field>
          <Field label="Proxy" hint="socks5://user:pass@host:1080 or http://host:8080">
            <Input value={d.proxy ?? ''} placeholder="none" onChange={(e) => set((c) => void (c.proxy = e.target.value.trim() || null))} />
          </Field>
        </div>
        <div className="mt-5 grid gap-4 sm:grid-cols-[10rem_1fr]">
          <Field label="Port">
            <Input inputMode="numeric" value={d.port} onChange={(e) => set((c) => void (c.port = num(e.target.value)))} />
          </Field>
          <div className="space-y-3 pt-6">
            <Row label="Open the port on the router (UPnP)">
              <Toggle label="UPnP" checked={d.upnp} onChange={(v) => set((c) => void (c.upnp = v))} />
            </Row>
            <Row label="Find peers without trackers (DHT)">
              <Toggle label="DHT" checked={d.dht} onChange={(v) => set((c) => void (c.dht = v))} />
            </Row>
          </div>
        </div>
      </Card>
      <SaveBar draft={section} />
    </>
  )
}
