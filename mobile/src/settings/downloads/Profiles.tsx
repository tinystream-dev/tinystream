// SPDX-License-Identifier: AGPL-3.0-or-later

import { ChevronRight, Plus } from 'lucide-react-native'
import { useState } from 'react'
import { Text, View } from 'react-native'
import { Sheet } from '../../components/Sheet'
import { ListSkeleton } from '../../components/Skeleton'
import { Badge, Button, Chip, Field, Input, Press, Toggle } from '../../components/ui'
import { graphql } from '../../gql'
import { type ProfileConfig, useSettings } from '../../queries'
import { useApi } from '../../session'
import { useTheme } from '../../theme/ThemeProvider'
import { Card, FormRow, Half, Row2, csv, num, uncsv, FormSheet, useSaveRemove } from '../kit'

const AddProfile = graphql(`
  mutation AddProfile($input: ProfileInput!) {
    addProfile(input: $input) {
      raw
    }
  }
`)

const UpdateProfile = graphql(`
  mutation UpdateProfile($name: String!, $input: ProfileInput!) {
    updateProfile(name: $name, input: $input) {
      raw
    }
  }
`)

const RemoveProfile = graphql(`
  mutation RemoveProfile($name: String!) {
    removeProfile(name: $name) {
      raw
    }
  }
`)

const RESOLUTIONS = ['2160p', '1080p', '720p', '576p', '480p']
const CODECS = ['hevc', 'av1', 'h264']

const blankProfile: ProfileConfig = {
  name: '',
  resolutions: ['1080p', '720p'],
  groups: [],
  require: [],
  reject: [],
  minSize: null,
  maxSize: null,
  codecs: [],
  preferDualAudio: false,
  batches: true,
  minSeeders: 1,
}

export function Profiles() {
  const { tokens } = useTheme()
  const { data } = useSettings()
  const [editing, setEditing] = useState<{ existing: boolean; profile: ProfileConfig } | null>(null)
  if (!data) return <ListSkeleton rows={3} height={64} />
  return (
    <>
      <Card
        title="Quality profiles"
        aside={
          <Button variant="primary" onPress={() => setEditing({ existing: false, profile: blankProfile })} icon={<Plus size={16} color={tokens['on-accent']} />}>
            Add
          </Button>
        }
      >
        {data.profiles.length === 0 ? (
          <Text className="font-sans text-sm text-ink-3">Built-in: 1080p › 720p › 2160p › 480p</Text>
        ) : (
          <View className="-mx-2 gap-0.5">
            {data.profiles.map((p) => (
              <Press
                key={p.name}
                radius={12}
                onPress={() => setEditing({ existing: true, profile: p })}
                contentStyle={{ flexDirection: 'row', alignItems: 'center', gap: 12, paddingHorizontal: 12, paddingVertical: 10 }}
              >
                <View className="min-w-0 flex-1">
                  <Text className="font-sans text-sm font-medium text-ink" numberOfLines={1}>
                    {p.name}
                  </Text>
                  <Text className="font-sans text-xs text-ink-3" numberOfLines={2}>
                    {[p.resolutions.join(' › ') || 'any resolution', p.groups.length ? p.groups.join(' › ') : null, p.preferDualAudio && 'dual audio', !p.batches && 'no packs'].filter(Boolean).join(' · ')}
                  </Text>
                </View>
                <View className="flex-row gap-1">
                  {data.libraries
                    .filter((l) => l.profile === p.name)
                    .map((l) => (
                      <Badge key={l.name}>{l.name}</Badge>
                    ))}
                </View>
                <ChevronRight size={16} color={tokens['ink-3']} />
              </Press>
            ))}
          </View>
        )}
      </Card>
      <Sheet open={!!editing} onClose={() => setEditing(null)}>
        {editing && <ProfileForm existing={editing.existing} initial={editing.profile} onClose={() => setEditing(null)} />}
      </Sheet>
    </>
  )
}

/** Toggle chips whose order is the order you tapped them in. */
function OrderedChips({ all, value, onChange, label }: { all: string[]; value: string[]; onChange: (v: string[]) => void; label: (s: string) => string }) {
  return (
    <View className="flex-row flex-wrap gap-1.5">
      {all.map((x) => {
        const i = value.indexOf(x)
        return (
          <Chip key={x} on={i >= 0} onPress={() => onChange(i >= 0 ? value.filter((v) => v !== x) : [...value, x])}>
            {i >= 0 ? `${i + 1}  ${label(x)}` : label(x)}
          </Chip>
        )
      })}
    </View>
  )
}

function ProfileForm({ existing, initial, onClose }: { existing: boolean; initial: ProfileConfig; onClose: () => void }) {
  const api = useApi()
  const [p, setP] = useState<ProfileConfig>(initial)
  const [groups, setGroups] = useState(csv(initial.groups))
  const [require, setRequire] = useState(csv(initial.require))
  const [reject, setReject] = useState(csv(initial.reject))
  const set = (x: Partial<ProfileConfig>) => setP((o) => ({ ...o, ...x }))
  const body = () => ({ ...p, groups: uncsv(groups), require: uncsv(require), reject: uncsv(reject) })
  const { save, remove } = useSaveRemove(
    () => (existing ? api.request(UpdateProfile, { name: initial.name, input: body() }) : api.request(AddProfile, { input: body() })),
    () => api.request(RemoveProfile, { name: initial.name }),
    onClose,
  )
  return (
    <FormSheet
      title={existing ? `Edit ${initial.name}` : 'New profile'}
      save={save}
      canSave={!!p.name.trim()}
      remove={existing ? remove : undefined}
    >
      <Field label="Name">
        <Input value={p.name} onChangeText={(name) => set({ name })} placeholder="1080p subs" />
      </Field>
      <Field label="Resolutions, best first">
        <OrderedChips all={RESOLUTIONS} value={p.resolutions} onChange={(resolutions) => set({ resolutions })} label={(x) => x} />
      </Field>
      <Field label="Release groups, best first">
        <Input value={groups} onChangeText={setGroups} placeholder="SubsPlease, Erai-raws" autoCapitalize="none" />
      </Field>
      <Field label="Must contain" hint="Words or regular expressions.">
        <Input value={require} onChangeText={setRequire} autoCapitalize="none" />
      </Field>
      <Field label="Must not contain">
        <Input value={reject} onChangeText={setReject} placeholder="cam, hardsub" autoCapitalize="none" />
      </Field>
      <Row2>
        <Half>
          <Field label="Min size per episode (MB)">
            <Input keyboardType="number-pad" value={p.minSize == null ? '' : String(p.minSize)} placeholder="none" onChangeText={(v) => set({ minSize: v.trim() ? num(v) : null })} />
          </Field>
        </Half>
        <Half>
          <Field label="Max size per episode (MB)">
            <Input keyboardType="number-pad" value={p.maxSize == null ? '' : String(p.maxSize)} placeholder="none" onChangeText={(v) => set({ maxSize: v.trim() ? num(v) : null })} />
          </Field>
        </Half>
      </Row2>
      <Field label="Min seeders">
        <Input keyboardType="number-pad" value={String(p.minSeeders)} onChangeText={(v) => set({ minSeeders: num(v) })} />
      </Field>
      <Field label="Codecs, best first">
        <OrderedChips all={CODECS} value={p.codecs} onChange={(codecs) => set({ codecs })} label={(x) => x.toUpperCase()} />
      </Field>
      <FormRow label="Prefer dual audio">
        <Toggle label="Prefer dual audio" value={p.preferDualAudio} onChange={(v) => set({ preferDualAudio: v })} />
      </FormRow>
      <FormRow label="Allow season packs">
        <Toggle label="Season packs" value={p.batches} onChange={(v) => set({ batches: v })} />
      </FormRow>
    </FormSheet>
  )
}
