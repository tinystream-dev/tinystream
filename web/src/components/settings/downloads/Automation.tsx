// SPDX-License-Identifier: AGPL-3.0-or-later

import { Plus, Trash2 } from 'lucide-react'
import { MonitorPicker } from '../../downloads'
import { Card, Row, SaveBar } from '../../SettingsKit'
import { Button, Field, IconButton, Input, Toggle } from '../../ui'
import { useSection } from './section'

export function AutomationSettings() {
  const auto = useSection('automation')
  const req = useSection('requests')
  if (!auto.draft || !req.draft) return null
  const a = auto.draft
  const r = req.draft
  return (
    <>
      <Card title="Default monitoring">
        <MonitorPicker value={a.defaultMonitor} onChange={(m) => auto.set((c) => void (c.defaultMonitor = m))} />
      </Card>
      <Card title="Episode search">
        <div className="space-y-2">
          {a.retry.map((step, i) => (
            <div key={i} className="flex items-center gap-2 text-sm text-ink-2">
              <span className="w-12 text-ink-3">every</span>
              <div className="w-28">
                <Input value={step.every} onChange={(e) => auto.set((c) => void (c.retry[i].every = e.target.value))} />
              </div>
              <span className="text-ink-3">until</span>
              <div className="w-28">
                <Input value={step.until} onChange={(e) => auto.set((c) => void (c.retry[i].until = e.target.value))} />
              </div>
              <span className="text-ink-3">after it airs</span>
              <IconButton label="Remove step" onClick={() => auto.set((c) => void c.retry.splice(i, 1))}>
                <Trash2 className="size-4" />
              </IconButton>
            </div>
          ))}
          <Button size="sm" variant="plain" onClick={() => auto.set((c) => void c.retry.push({ every: '1day', until: '14days' }))}>
            <Plus className="size-3.5" /> Add a step
          </Button>
        </div>
        <div className="mt-5 max-w-xs">
          <Field label="RSS check interval" hint="e.g. 15m">
            <Input value={a.rssInterval} onChange={(e) => auto.set((c) => void (c.rssInterval = e.target.value))} />
          </Field>
        </div>
      </Card>
      <Card title="Renames">
        <Row label="Suggest renames for badly named files">
          <Toggle label="Rename suggestions" checked={a.renameSuggestions} onChange={(v) => auto.set((c) => void (c.renameSuggestions = v))} />
        </Row>
      </Card>
      <SaveBar draft={auto} />

      <div className="mt-8" />
      <Card title="Requests">
        <p className="mb-1.5 text-[13px] text-ink-2">Monitoring for approved requests</p>
        <MonitorPicker size="sm" value={r.monitor} onChange={(m) => req.set((c) => void (c.monitor = m))} />
      </Card>
      <SaveBar draft={req} />
    </>
  )
}
/** Highlights the part of a path that changes. */
