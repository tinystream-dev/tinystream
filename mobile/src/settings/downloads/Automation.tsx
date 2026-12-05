// SPDX-License-Identifier: AGPL-3.0-or-later

import { Plus, Trash2 } from 'lucide-react-native'
import { Text, View } from 'react-native'
import { MonitorPicker } from '../../components/downloads'
import { ListSkeleton } from '../../components/Skeleton'
import { Button, Field, IconButton, Input, Toggle } from '../../components/ui'
import { useTheme } from '../../theme/ThemeProvider'
import { Card, DraftBar, FormRow, SettingsPage, useDraft } from '../kit'

export function Automation({ title }: { title: string }) {
  const { tokens } = useTheme()
  const auto = useDraft(
    (s) => s.automation,
    (automation) => ({ automation }),
  )
  const req = useDraft(
    (s) => s.requests,
    (requests) => ({ requests }),
  )
  if (!auto.draft || !req.draft)
    return (
      <SettingsPage title={title}>
        <ListSkeleton rows={3} height={120} />
      </SettingsPage>
    )
  const a = auto.draft
  const r = req.draft
  // Each part saves on its own, as on web.
  const footer = (
    <View className="gap-2">
      <DraftBar draft={auto} label="Save automation" />
      <DraftBar draft={req} label="Save requests" />
    </View>
  )
  return (
    <SettingsPage title={title} footer={footer}>
      <Card title="Default monitoring">
        <MonitorPicker value={a.defaultMonitor} onChange={(m) => auto.set((c) => void (c.defaultMonitor = m))} />
      </Card>
      <Card title="Episode search">
        <View className="gap-4">
          <View className="gap-2">
            {a.retry.map((step, i) => (
              <View key={i} className="flex-row items-center gap-2">
                <Text className="font-sans text-sm text-ink-3">every</Text>
                <View className="min-w-0 flex-1">
                  <Input value={step.every} autoCapitalize="none" onChangeText={(v) => auto.set((c) => void (c.retry[i].every = v))} />
                </View>
                <Text className="font-sans text-sm text-ink-3">until</Text>
                <View className="min-w-0 flex-1">
                  <Input value={step.until} autoCapitalize="none" onChangeText={(v) => auto.set((c) => void (c.retry[i].until = v))} />
                </View>
                <IconButton label="Remove step" onPress={() => auto.set((c) => void c.retry.splice(i, 1))}>
                  <Trash2 size={16} color={tokens['ink-2']} />
                </IconButton>
              </View>
            ))}
            <Text className="font-sans text-xs text-ink-3">…after it airs</Text>
            <Button size="sm" variant="plain" fit icon={<Plus size={14} color={tokens['ink-2']} />} onPress={() => auto.set((c) => void c.retry.push({ every: '1day', until: '14days' }))}>
              Add a step
            </Button>
          </View>
          <Field label="RSS check interval" hint="e.g. 15m">
            <Input value={a.rssInterval} autoCapitalize="none" onChangeText={(v) => auto.set((c) => void (c.rssInterval = v))} />
          </Field>
        </View>
      </Card>
      <Card title="Renames">
        <FormRow label="Suggest renames for badly named files">
          <Toggle label="Rename suggestions" value={a.renameSuggestions} onChange={(v) => auto.set((c) => void (c.renameSuggestions = v))} />
        </FormRow>
      </Card>
      <Card title="Requests" description="Monitoring for approved requests">
        <MonitorPicker size="sm" value={r.monitor} onChange={(m) => req.set((c) => void (c.monitor = m))} />
      </Card>
    </SettingsPage>
  )
}

/** The part of a path that changes, struck out and replaced. */
