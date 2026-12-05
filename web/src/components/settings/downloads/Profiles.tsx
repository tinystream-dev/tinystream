// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation } from '@tanstack/react-query'
import { Plus, Trash2 } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { graphql } from '../../../gql'
import { type ProfileConfig, request } from '../../../lib/api'
import { Card, Row, useSave, useSettings } from '../../SettingsKit'
import { Squircle } from '../../Squircle'
import { Badge, Button, Dialog, Field, Input, Toggle } from '../../ui'
import { num } from './SeedingEditor'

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

export function ProfilesSettings() {
  const { data } = useSettings()
  const [editing, setEditing] = useState<{ existing: boolean; profile: ProfileConfig } | null>(null)
  if (!data) return null
  const profiles = data.profiles
  return (
    <>
      <Card
        title="Quality profiles"
        aside={
          <Button variant="primary" onClick={() => setEditing({ existing: false, profile: blankProfile })}>
            <Plus className="size-4" /> Add
          </Button>
        }
      >
        {profiles.length === 0 && (
          <p className="text-sm text-ink-3">Built-in: 1080p › 720p › 2160p › 480p</p>
        )}
        <div className="-mx-2 space-y-0.5">
          {profiles.map((p) => (
            <button key={p.name} onClick={() => setEditing({ existing: true, profile: p })} className="flex w-full items-center gap-3 rounded-xl px-2 py-2.5 text-left hover:bg-hover">
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{p.name}</p>
                <p className="truncate text-xs text-ink-3">
                  {[p.resolutions.join(' › ') || 'any resolution', p.groups.length ? p.groups.join(' › ') : null, p.preferDualAudio && 'dual audio', !p.batches && 'no packs']
                    .filter(Boolean)
                    .join(' · ')}
                </p>
              </div>
              {data.libraries.filter((l) => l.profile === p.name).map((l) => (
                <Badge key={l.name}>{l.name}</Badge>
              ))}
            </button>
          ))}
        </div>
      </Card>
      {editing && <ProfileDialog existing={editing.existing} initial={editing.profile} onClose={() => setEditing(null)} />}
    </>
  )
}

/** Toggle chips whose order is the order you clicked them in. */
function OrderedChips({ all, value, onChange, label }: { all: string[]; value: string[]; onChange: (v: string[]) => void; label: (s: string) => ReactNode }) {
  return (
    <div className="flex flex-wrap gap-1.5">
      {all.map((x) => {
        const i = value.indexOf(x)
        return (
          <Squircle
            key={x}
            as="button"
            radius={8}
            onClick={() => onChange(i >= 0 ? value.filter((v) => v !== x) : [...value, x])}
            className={`flex h-7 items-center gap-1.5 px-2.5 text-xs transition-colors ${i >= 0 ? 'bg-ink text-canvas' : 'bg-panel text-ink-2 hover:text-ink'}`}
          >
            {i >= 0 && <span className="opacity-50 tabular">{i + 1}</span>}
            {label(x)}
          </Squircle>
        )
      })}
    </div>
  )
}

const csv = (v: string[]) => v.join(', ')
const uncsv = (s: string) =>
  s
    .split(',')
    .map((x) => x.trim())
    .filter(Boolean)

function ProfileDialog({ existing, initial, onClose }: { existing: boolean; initial: ProfileConfig; onClose: () => void }) {
  const refresh = useSave()
  const [p, setP] = useState<ProfileConfig>(initial)
  const [groups, setGroups] = useState(csv(initial.groups))
  const [require, setRequire] = useState(csv(initial.require))
  const [reject, setReject] = useState(csv(initial.reject))
  const set = (x: Partial<ProfileConfig>) => setP((o) => ({ ...o, ...x }))
  const body = () => ({ ...p, groups: uncsv(groups), require: uncsv(require), reject: uncsv(reject) })
  const save = useMutation({
    mutationFn: async () => void (existing ? await request(UpdateProfile, { name: initial.name, input: body() }) : await request(AddProfile, { input: body() })),
    onSuccess: () => {
      refresh()
      onClose()
    },
  })
  const remove = useMutation({
    mutationFn: () => request(RemoveProfile, { name: initial.name }),
    onSuccess: () => {
      refresh()
      onClose()
    },
  })
  return (
    <Dialog onClose={onClose} width="max-w-2xl">
      <p className="text-[15px] font-medium">{existing ? `Edit ${initial.name}` : 'New profile'}</p>
      <div className="mt-5 space-y-5">
        <Field label="Name">
          <Input autoFocus value={p.name} onChange={(e) => set({ name: e.target.value })} placeholder="1080p subs" />
        </Field>
        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Resolutions, best first</p>
          <OrderedChips all={RESOLUTIONS} value={p.resolutions} onChange={(resolutions) => set({ resolutions })} label={(x) => x} />
        </div>
        <Field label="Release groups, best first">
          <Input value={groups} onChange={(e) => setGroups(e.target.value)} placeholder="SubsPlease, Erai-raws" />
        </Field>
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label="Must contain" hint="Words or regular expressions.">
            <Input value={require} onChange={(e) => setRequire(e.target.value)} />
          </Field>
          <Field label="Must not contain">
            <Input value={reject} onChange={(e) => setReject(e.target.value)} placeholder="cam, hardsub" />
          </Field>
        </div>
        <div className="grid gap-4 sm:grid-cols-3">
          <Field label="Min size per episode (MB)">
            <Input value={p.minSize ?? ''} placeholder="none" onChange={(e) => set({ minSize: e.target.value.trim() ? num(e.target.value) : null })} />
          </Field>
          <Field label="Max size per episode (MB)">
            <Input value={p.maxSize ?? ''} placeholder="none" onChange={(e) => set({ maxSize: e.target.value.trim() ? num(e.target.value) : null })} />
          </Field>
          <Field label="Min seeders">
            <Input value={p.minSeeders} onChange={(e) => set({ minSeeders: num(e.target.value) })} />
          </Field>
        </div>
        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Codecs, best first</p>
          <OrderedChips all={CODECS} value={p.codecs} onChange={(codecs) => set({ codecs })} label={(x) => x.toUpperCase()} />
        </div>
        <div className="space-y-3">
          <Row label="Prefer dual audio">
            <Toggle label="Prefer dual audio" checked={p.preferDualAudio} onChange={(v) => set({ preferDualAudio: v })} />
          </Row>
          <Row label="Allow season packs">
            <Toggle label="Season packs" checked={p.batches} onChange={(v) => set({ batches: v })} />
          </Row>
        </div>
        {save.error && <p className="text-sm text-danger">{(save.error as Error).message}</p>}
        {remove.error && <p className="text-sm text-danger">{(remove.error as Error).message}</p>}
      </div>
      <div className="mt-6 flex items-center gap-2">
        {existing && (
          <Button variant="danger" onClick={() => remove.mutate()}>
            <Trash2 className="size-4" /> Remove
          </Button>
        )}
        <div className="flex-1" />
        <Button variant="plain" onClick={onClose}>
          Cancel
        </Button>
        <Button variant="primary" disabled={!p.name.trim() || save.isPending} onClick={() => save.mutate()}>
          Save
        </Button>
      </div>
    </Dialog>
  )
}
