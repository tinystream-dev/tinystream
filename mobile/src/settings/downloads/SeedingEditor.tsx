// SPDX-License-Identifier: AGPL-3.0-or-later

import { describeSeeding, seedingPreset, seedingPresets } from '@tinystream/shared/seeding'
import { useState } from 'react'
import { Text, View } from 'react-native'
import { Field, Input, Segmented, Select } from '../../components/ui'
import { type Seeding } from '../../queries'
import { num } from '../kit'

export function SeedingEditor({ value, onChange }: { value: Seeding; onChange: (s: Seeding) => void }) {
  const [custom, setCustom] = useState(seedingPreset(value) === null)
  const current = custom ? 'custom' : (seedingPreset(value) ?? 'custom')
  return (
    <View className="gap-3">
      <Segmented
        size="sm"
        value={current}
        onChange={(v) => {
          if (v === 'custom') return setCustom(true)
          setCustom(false)
          onChange(seedingPresets.find((p) => p.value === v)!.rules)
        }}
        options={[...seedingPresets.map((p) => ({ value: p.value, label: p.label })), { value: 'custom', label: 'Custom' }]}
      />
      {current === 'custom' && (
        <View className="gap-3">
          <View className="flex-row gap-2">
            <View className="flex-1">
              <Field label="Up to ratio">
                <Input value={value.ratio == null ? '' : String(value.ratio)} keyboardType="decimal-pad" placeholder="no limit" onChangeText={(v) => onChange({ ...value, ratio: v.trim() ? num(v) : null })} />
              </Field>
            </View>
            <View className="flex-1">
              <Field label="For at most">
                <Input value={value.time ?? ''} autoCapitalize="none" placeholder="e.g. 3days" onChangeText={(v) => onChange({ ...value, time: v.trim() || null })} />
              </Field>
            </View>
          </View>
          <View className="flex-row gap-2">
            <View className="flex-1">
              <Field label="Or idle for">
                <Input value={value.idle ?? ''} autoCapitalize="none" placeholder="e.g. 1day" onChangeText={(v) => onChange({ ...value, idle: v.trim() || null })} />
              </Field>
            </View>
            <View className="flex-1">
              <Field label="Then">
                <Select
                  title="Then"
                  value={value.then}
                  options={[
                    { value: 'REMOVE', label: 'Remove it' },
                    { value: 'PAUSE', label: 'Pause it' },
                  ]}
                  onChange={(then) => onChange({ ...value, then })}
                />
              </Field>
            </View>
          </View>
        </View>
      )}
      <Text className="font-sans text-xs leading-4 text-ink-3">{describeSeeding(value)}</Text>
    </View>
  )
}
