// SPDX-License-Identifier: AGPL-3.0-or-later

import { describeSeeding, seedingPreset, seedingPresets } from '@tinystream/shared/seeding'
import { useState } from 'react'
import type { Seeding } from '../../../lib/api'
import { Field, Input, Segmented, Select } from '../../ui'

export const num = (s: string) => Number(s.replace(/[^\d.]/g, '')) || 0

/** Pick a preset, or open up the rules behind them. */
export function SeedingEditor({ value, onChange }: { value: Seeding; onChange: (s: Seeding) => void }) {
  const [custom, setCustom] = useState(seedingPreset(value) === null)
  const current = custom ? 'custom' : (seedingPreset(value) ?? 'custom')
  return (
    <div>
      <Segmented
        value={current}
        onChange={(v) => {
          if (v === 'custom') return setCustom(true)
          setCustom(false)
          onChange(seedingPresets.find((p) => p.value === v)!.rules)
        }}
        options={[...seedingPresets.map((p) => ({ value: p.value as string, label: p.label })), { value: 'custom', label: 'Custom' }]}
      />
      {current === 'custom' && (
        <div className="mt-4 grid gap-4 sm:grid-cols-4">
          <Field label="Up to ratio">
            <Input
              value={value.ratio ?? ''}
              placeholder="no limit"
              onChange={(e) => onChange({ ...value, ratio: e.target.value.trim() ? num(e.target.value) : null })}
            />
          </Field>
          <Field label="For at most">
            <Input value={value.time ?? ''} placeholder="e.g. 3days" onChange={(e) => onChange({ ...value, time: e.target.value.trim() || null })} />
          </Field>
          <Field label="Or idle for">
            <Input value={value.idle ?? ''} placeholder="e.g. 1day" onChange={(e) => onChange({ ...value, idle: e.target.value.trim() || null })} />
          </Field>
          <Field label="Then">
            <Select
              value={value.then}
              options={[
                { value: 'REMOVE', label: 'Remove it' },
                { value: 'PAUSE', label: 'Pause it' },
              ]}
              onChange={(then) => onChange({ ...value, then })}
            />
          </Field>
        </div>
      )}
      <p className="mt-2 text-xs leading-relaxed text-ink-3">
        {describeSeeding(value)}
      </p>
    </div>
  )
}
