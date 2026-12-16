// SPDX-License-Identifier: AGPL-3.0-or-later

import { replaceEqualDeep, useIsMutating, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import type { SecretState } from '@cobia/shared/schema'
import { type Branch, cards, changes, inputValues, tree, typedNumber } from '@cobia/shared/views'
import { CircleAlert, CircleCheck, Info, TriangleAlert } from 'lucide-react'
import { Fragment, useEffect, useState } from 'react'
import { graphql } from '../gql'
import type { ChannelFieldsFragment, ExtensionFieldFragment, ExtensionViewFieldsFragment, NotificationKind } from '../gql/graphql'
import { request } from '../lib/api'
import { ask, toast, toastError } from './feedback'
import { Card, Row } from './SettingsKit'
import { Squircle } from './Squircle'
import { Button, Field, Input, Select, Toggle, ToggleChip } from './ui'

export const ContributionsQuery = graphql(`
  query ExtensionContributions {
    extensionContributions {
      settingsPages {
        extension
        extensionName
      }
      userSections {
        extension
        extensionName
      }
    }
  }
`)

const ViewQuery = graphql(`
  query ExtensionView($extension: String!) {
    extensionView(extension: $extension) {
      ...ExtensionViewFields
    }
  }
`)

const Act = graphql(`
  mutation ExtensionAction($extension: String!, $action: String!, $values: JSON!) {
    extensionAction(extension: $extension, action: $action, values: $values) {
      kind
      to
      message
      view {
        ...ExtensionViewFields
      }
    }
  }
`)

const SettingsQuery = graphql(`
  query ExtensionSettings($extension: String!) {
    extensionSettings(extension: $extension) {
      ...ExtensionSettingsPage
    }
  }
`)

const SaveSettings = graphql(`
  mutation SaveExtensionSettings($extension: String!, $values: JSON!) {
    saveExtensionSettings(extension: $extension, values: $values) {
      ...ExtensionSettingsPage
    }
  }
`)

graphql(`
  fragment ExtensionSettingsPage on ExtensionSettings {
    extension
    extensionName
    fields {
      ...ExtensionField
    }
    values
    secrets {
      name
      state
    }
  }
`)

type Values = Record<string, unknown>
type View = ExtensionViewFieldsFragment
type Node = View['nodes'][number]

export function useContributions() {
  return useQuery({ queryKey: ['extension-contributions'], queryFn: async () => (await request(ContributionsQuery)).extensionContributions })
}

/** A form field an extension describes, drawn with Cobia's own inputs. */
export function FormInput({ field, value, onChange, secret }: { field: ExtensionFieldFragment; value: unknown; onChange: (v: unknown) => void; secret?: SecretState }) {
  const hint = field.help ?? undefined
  switch (field.kind) {
    case 'TOGGLE':
      return (
        <Row label={field.label} hint={hint}>
          <Toggle label={field.label} checked={!!value} onChange={onChange} />
        </Row>
      )
    case 'LIBRARY_MAP': {
      const map = (value ?? {}) as Values
      const each = field.each
      if (!each) return null
      return (
        <div>
          <p className="text-sm">{field.label}</p>
          {hint && <p className="mt-0.5 text-xs text-ink-3">{hint}</p>}
          <div className="mt-2 space-y-2">
            {field.libraries.length === 0 && <p className="text-sm text-ink-3">No libraries yet.</p>}
            {field.libraries.map((library) => {
              const set = (v: unknown) => {
                const next = { ...map }
                if (v === null || v === '') delete next[library]
                else next[library] = v
                onChange(Object.keys(next).length ? next : null)
              }
              return (
                <div key={library} className="flex items-center gap-3">
                  <p className="min-w-0 flex-1 truncate text-sm text-ink-2">{library}</p>
                  <div className={each.kind === 'TOGGLE' ? '' : 'w-56'}>
                    <Control kind={each.kind} label={`${field.label} for ${library}`} choices={each.choices} required={false} value={map[library] ?? null} onChange={set} />
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      )
    }
    default:
      return (
        <Field label={field.label} hint={hint}>
          <Control kind={field.kind} label={field.label} choices={field.choices} required={field.required} value={value} onChange={onChange} secret={secret} fallback={field.default} />
        </Field>
      )
  }
}

function Control({
  kind,
  label,
  choices,
  required,
  value,
  onChange,
  secret,
  fallback,
}: {
  kind: ExtensionFieldFragment['kind']
  label: string
  choices: { value: string; label: string }[]
  required: boolean
  value: unknown
  onChange: (v: unknown) => void
  secret?: SecretState
  /** The default, shown while it's empty. */
  fallback?: unknown
}) {
  const placeholder = fallback == null ? undefined : String(fallback)
  switch (kind) {
    case 'TOGGLE':
      return <Toggle label={label} checked={!!value} onChange={onChange} />
    case 'NUMBER':
      return <NumberInput value={value} onChange={onChange} placeholder={placeholder} />
    case 'SELECT': {
      const none = value == null || !required ? [{ value: '', label: required ? 'Choose…' : 'None' }] : []
      return <Select value={typeof value === 'string' ? value : ''} options={[...none, ...choices]} onChange={(v) => onChange(v || null)} />
    }
    case 'SECRET': {
      const placeholder = secret === 'SET' ? 'Set; type to replace it' : secret === 'NEEDS_ENTERING' ? 'Needs entering again' : 'Not set'
      return <Input type="password" autoComplete="new-password" placeholder={placeholder} value={typeof value === 'string' ? value : ''} onChange={(e) => onChange(e.target.value)} />
    }
    case 'URL':
      return <Input type="url" placeholder={placeholder ?? 'https://'} value={typeof value === 'string' ? value : ''} onChange={(e) => onChange(e.target.value)} />
    default:
      return <Input placeholder={placeholder} value={typeof value === 'string' ? value : ''} onChange={(e) => onChange(e.target.value)} />
  }
}

/** Keeps what's typed, so `2.` stays while the number is still being written. */
function NumberInput({ value, onChange, placeholder }: { value: unknown; onChange: (v: unknown) => void; placeholder?: string }) {
  const [text, setText] = useState(value == null ? '' : String(value))
  useEffect(() => {
    if (typedNumber(text) !== (value ?? null)) setText(value == null ? '' : String(value))
  }, [value])
  return (
    <Input
      inputMode="decimal"
      placeholder={placeholder}
      value={text}
      onChange={(e) => {
        setText(e.target.value)
        onChange(typedNumber(e.target.value))
      }}
    />
  )
}

const notices = {
  INFO: { icon: Info, className: 'bg-info/10 text-info' },
  SUCCESS: { icon: CircleCheck, className: 'bg-ok/10 text-ok' },
  WARNING: { icon: TriangleAlert, className: 'bg-warn/10 text-warn' },
  ERROR: { icon: CircleAlert, className: 'bg-danger/10 text-danger' },
}

type Draw = { values: Values; setValue: (name: string, v: unknown) => void; press: (node: Extract<Node['component'], { __typename: 'ViewButton' }>) => void; busy: boolean }

/** Nodes in a row, with buttons next to each other gathered at its end. */
function Parts({ branches, draw }: { branches: Branch<Node>[]; draw: Draw }) {
  const runs: Branch<Node>[][] = []
  for (const b of branches) {
    const last = runs[runs.length - 1]
    if (b.node.component.__typename === 'ViewButton' && last?.[0].node.component.__typename === 'ViewButton') last.push(b)
    else runs.push([b])
  }
  return (
    <div className="space-y-4">
      {runs.map((run) =>
        run[0].node.component.__typename === 'ViewButton' ? (
          <div key={run[0].node.id} className="flex flex-wrap justify-end gap-2">
            {run.map((b) => (
              <Part key={b.node.id} branch={b} draw={draw} />
            ))}
          </div>
        ) : (
          <Part key={run[0].node.id} branch={run[0]} draw={draw} />
        ),
      )}
    </div>
  )
}

function Part({ branch, draw, listed }: { branch: Branch<Node>; draw: Draw; listed?: boolean }) {
  const c = branch.node.component
  switch (c.__typename) {
    case 'ViewSection':
      return (
        <div>
          {c.title && <h3 className="text-sm font-semibold">{c.title}</h3>}
          {c.description && <p className="mt-0.5 mb-3 text-sm leading-relaxed text-ink-3">{c.description}</p>}
          <Parts branches={branch.children} draw={draw} />
        </div>
      )
    case 'ViewList':
      return (
        <div className="-mx-2 space-y-0.5">
          {branch.children.map((b) => (
            <Part key={b.node.id} branch={b} draw={draw} listed />
          ))}
        </div>
      )
    case 'ViewRow':
      return (
        <div className={`flex items-center gap-3 rounded-xl ${listed ? 'px-2 py-2 hover:bg-hover' : ''}`}>
          <div className="min-w-0 flex-1">
            <p className="text-sm">{c.label}</p>
            {c.detail && <p className="text-xs text-ink-3">{c.detail}</p>}
          </div>
          {branch.children.map((b) => (
            <Part key={b.node.id} branch={b} draw={draw} />
          ))}
        </div>
      )
    case 'ViewText':
      return <p className="text-sm leading-relaxed text-ink-2">{c.text}</p>
    case 'ViewNotice': {
      const { icon: Icon, className } = notices[c.level]
      return (
        <Squircle radius={12} edge className={`flex gap-2.5 p-3 ${className}`}>
          <Icon className="mt-0.5 size-4 shrink-0" />
          <p className="text-sm leading-relaxed text-ink">{c.text}</p>
        </Squircle>
      )
    }
    case 'ViewButton':
      return (
        <Button variant={c.style === 'PRIMARY' ? 'primary' : c.style === 'DANGER' ? 'danger' : 'quiet'} disabled={draw.busy} onClick={() => draw.press(c)}>
          {c.label}
        </Button>
      )
    case 'ViewInput':
      return <FormInput field={c.field} value={draw.values[c.field.name] ?? null} onChange={(v) => draw.setValue(c.field.name, v)} />
  }
}

/** An extension's section in your settings, in cards: one per top-level section. */
export function ExtensionSection({ extension, name }: { extension: string; name: string }) {
  const qc = useQueryClient()
  const navigate = useNavigate()
  const key = ['extension-view', extension]
  const { data: fetched, error } = useQuery({ queryKey: key, queryFn: async () => (await request(ViewQuery, { extension })).extensionView })
  const [replaced, setReplaced] = useState<View | null>(null)
  const view = replaced ?? fetched
  const [values, setValues] = useState<Values>({})
  useEffect(() => setReplaced(null), [fetched])
  useEffect(() => {
    if (view) setValues(inputValues(view.nodes))
  }, [view])

  const act = useMutation({
    mutationFn: (action: string) => request(Act, { extension, action, values }),
    onSuccess: ({ extensionAction: r }) => {
      if (r.kind === 'REFRESH') void qc.invalidateQueries({ queryKey: key })
      else if (r.kind === 'REPLACE' && r.view) setReplaced(r.view)
      else if (r.kind === 'NAVIGATE' && r.to) {
        if (r.to.startsWith('/')) void navigate({ to: r.to })
        else window.open(r.to, '_blank', 'noopener')
      } else if (r.kind === 'TOAST' && r.message) toast({ title: r.message })
    },
    onError: toastError,
  })

  if (error)
    return (
      <Card title={name}>
        <p className="text-sm text-danger">{(error as Error).message}</p>
      </Card>
    )
  if (!view) return null

  const draw: Draw = {
    values,
    setValue: (n, v) => setValues((old) => ({ ...old, [n]: v })),
    press: async (b) => {
      if (b.style === 'DANGER' && !(await ask({ title: `${b.label}?`, confirm: b.label, danger: true }))) return
      act.mutate(b.action)
    },
    busy: act.isPending,
  }
  return cards(tree(view.nodes)).map((card) => {
    const section = card.section?.component.__typename === 'ViewSection' ? card.section.component : null
    return (
      <Card key={card.section?.id ?? `run-${card.children[0]?.node.id}`} title={section?.title ?? name} description={section?.description ?? undefined}>
        <Parts branches={card.children} draw={draw} />
      </Card>
    )
  })
}

/** Every extension's section in your settings. */
export function ExtensionSections() {
  const { data } = useContributions()
  return data?.userSections.map((s) => <ExtensionSection key={s.extension} extension={s.extension} name={s.extensionName} />)
}

/** An extension's settings page, for people who manage extensions. Saving starts it again with them. */
export function ExtensionSettings({ extension }: { extension: string }) {
  const qc = useQueryClient()
  const key = ['extension-settings', extension]
  const { data, error: failed } = useQuery({ queryKey: key, queryFn: async () => (await request(SettingsQuery, { extension })).extensionSettings })
  const [draft, setDraft] = useState<Values | null>(null)
  const [secrets, setSecrets] = useState<Record<string, string | null>>({})
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    setDraft(null)
    setSecrets({})
    setError(null)
  }, [extension])

  const saved = (data?.values ?? {}) as Values
  const values = draft ?? saved
  const typed = Object.fromEntries(Object.entries(secrets).filter(([, v]) => v !== ''))
  const patch = { ...changes(saved, values), ...typed }
  const save = useMutation({
    mutationFn: () => request(SaveSettings, { extension, values: patch }),
    onSuccess: ({ saveExtensionSettings: page }) => {
      qc.setQueryData(key, page)
      setDraft(null)
      setSecrets({})
      setError(null)
      toast({ title: 'Saved', body: `${page.extensionName} starts again with these settings.`, tone: 'ok' })
    },
    onError: (e) => setError((e as Error).message),
  })

  if (failed)
    return (
      <Card title="Settings">
        <p className="text-sm text-danger">{(failed as Error).message}</p>
      </Card>
    )
  if (!data) return null

  return (
    <Card title="Settings" description="Saving starts it again with these settings.">
      <div className="space-y-4">
        {data.fields.length === 0 && <p className="text-sm text-ink-3">It has no settings.</p>}
        {data.fields.map((f) => {
          if (f.kind !== 'SECRET') return <FormInput key={f.name} field={f} value={values[f.name] ?? null} onChange={(v) => setDraft({ ...values, [f.name]: v })} />
          const state = data.secrets.find((s) => s.name === f.name)?.state ?? 'NOT_SET'
          const cleared = secrets[f.name] === null
          return (
            <Fragment key={f.name}>
              <FormInput field={f} value={secrets[f.name] ?? ''} secret={cleared ? 'NOT_SET' : state} onChange={(v) => setSecrets({ ...secrets, [f.name]: v as string })} />
              {state !== 'NOT_SET' && !cleared && (
                <div className="-mt-2 flex justify-end">
                  <Button variant="plain" size="sm" onClick={() => setSecrets({ ...secrets, [f.name]: null })}>
                    Clear {f.label}
                  </Button>
                </div>
              )}
            </Fragment>
          )
        })}
      </div>
      <div className="mt-5 flex items-center justify-end gap-3">
        {error && <p className="text-sm text-danger">{error}</p>}
        <Button
          variant="plain"
          disabled={!Object.keys(patch).length}
          onClick={() => {
            setDraft(null)
            setSecrets({})
            setError(null)
          }}
        >
          Discard
        </Button>
        <Button variant="primary" disabled={!Object.keys(patch).length || save.isPending} onClick={() => save.mutate()}>
          Save
        </Button>
      </div>
    </Card>
  )
}

const ChannelsQuery = graphql(`
  query NotificationChannels {
    notificationChannels {
      ...ChannelFields
    }
  }
`)

const SaveChannel = graphql(`
  mutation SaveNotificationChannel($extension: String!, $recipient: JSON!, $kinds: [NotificationKind!]) {
    saveNotificationChannel(extension: $extension, recipient: $recipient, kinds: $kinds) {
      ...ChannelFields
    }
  }
`)

const RemoveChannel = graphql(`
  mutation RemoveNotificationChannel($extension: String!) {
    removeNotificationChannel(extension: $extension)
  }
`)

graphql(`
  fragment ChannelFields on NotificationChannel {
    extension
    extensionName
    on
    recipient
    kinds
    form {
      ...ExtensionField
    }
  }
`)

export const KINDS: { kind: NotificationKind; label: string }[] = [
  { kind: 'AIRED', label: 'New episodes' },
  { kind: 'READY', label: 'Ready to watch' },
  { kind: 'REQUEST', label: 'Requests' },
  { kind: 'REQUEST_APPROVED', label: 'Approved requests' },
  { kind: 'REQUEST_DECLINED', label: 'Declined requests' },
  { kind: 'INVITE', label: 'Invites' },
  { kind: 'CLIP', label: 'Shared clips' },
  { kind: 'CLIP_READY', label: 'Finished clips' },
]

const channelsKey = ['notification-channels'] as const
type Edit<T> = { before: T; value: T }
type Kinds = ChannelFieldsFragment['kinds']

function sameChannelValue(a: unknown, b: unknown) {
  return replaceEqualDeep(a ?? null, b ?? null) === (a ?? null)
}

function sameKinds(a: Kinds, b: Kinds) {
  return sameChannelValue(a?.toSorted(), b?.toSorted())
}

/** Extensions that deliver your notifications somewhere else too, like ntfy. */
export function NotificationChannels() {
  const { data } = useQuery({ queryKey: channelsKey, queryFn: async () => (await request(ChannelsQuery)).notificationChannels })
  if (!data?.length) return null
  return (
    <Card title="Notification channels" description="Get your notifications somewhere else too, besides cobia.">
      <div className="space-y-5">
        {data.map((c) => (
          <Channel key={c.extension} channel={c} />
        ))}
      </div>
    </Card>
  )
}

function Channel({ channel }: { channel: ChannelFieldsFragment }) {
  const qc = useQueryClient()
  const [configuring, setConfiguring] = useState(false)
  const [lastChannel, setLastChannel] = useState(channel)
  const [recipientEdits, setRecipientEdits] = useState(new Map<string, Edit<unknown>>())
  const [kindsEdit, setKindsEdit] = useState<Edit<Kinds> | null>(null)
  const savedRecipient = channel.recipient as Values
  const savedKinds = channel.kinds
  const fields = new Set(channel.form.map((field) => field.name))
  const recipient = { ...savedRecipient, ...Object.fromEntries([...recipientEdits].map(([name, edit]) => [name, edit.value])) }
  const kinds = kindsEdit ? kindsEdit.value : savedKinds
  const recipientConflicts = [...recipientEdits].filter(([name, { before, value }]) =>
    !fields.has(name) || (!sameChannelValue(savedRecipient[name], before) && !sameChannelValue(savedRecipient[name], value)),
  )
  const kindsConflict = kindsEdit && !sameKinds(savedKinds, kindsEdit.before) && !sameKinds(savedKinds, kindsEdit.value)
  const conflict = recipientConflicts.length > 0 || kindsConflict === true

  if (lastChannel !== channel) {
    setLastChannel(channel)
    if (channel.on) setConfiguring(false)
    setRecipientEdits(new Map([...recipientEdits].filter(([name, { value }]) => !sameChannelValue(savedRecipient[name], value))))
    if (kindsEdit && sameKinds(savedKinds, kindsEdit.value)) setKindsEdit(null)
  }

  const changeRecipient = (name: string, value: unknown) => {
    const next = new Map(recipientEdits)
    const saved = savedRecipient[name]
    const edit = next.get(name)
    if (sameChannelValue(value, saved)) next.delete(name)
    else next.set(name, { before: edit ? edit.before : saved, value })
    setRecipientEdits(next)
  }
  const resolveConflict = (keep: boolean) => {
    const next = new Map(recipientEdits)
    for (const [name, { value }] of recipientConflicts) {
      if (keep) next.set(name, { before: savedRecipient[name], value })
      else next.delete(name)
    }
    setRecipientEdits(next)
    if (kindsConflict) setKindsEdit(keep ? { before: savedKinds, value: kindsEdit.value } : null)
  }
  const clearEdits = () => {
    setRecipientEdits(new Map())
    setKindsEdit(null)
  }

  const open = channel.on || configuring
  const mutationKey = ['notification-channel', channel.extension] as const
  const busy = useIsMutating({ mutationKey }) > 0
  const canWrite = () =>
    qc.isMutating({ mutationKey }) === 0 &&
    qc.getQueryData<ChannelFieldsFragment[]>(channelsKey)?.find((current) => current.extension === channel.extension) === channel
  const refresh = () => qc.invalidateQueries({ queryKey: channelsKey })
  const updateChannel = async (update: (current: ChannelFieldsFragment) => ChannelFieldsFragment) => {
    await qc.cancelQueries({ queryKey: channelsKey })
    qc.setQueryData<ChannelFieldsFragment[]>(channelsKey, (channels) =>
      channels?.map((current) => current.extension === channel.extension ? update(current) : current),
    )
  }
  const save = useMutation({
    mutationKey,
    mutationFn: () => request(SaveChannel, { extension: channel.extension, recipient, kinds }),
    onSuccess: async ({ saveNotificationChannel }) => {
      await updateChannel(() => saveNotificationChannel)
      clearEdits()
      toast({ title: channel.on ? 'Saved' : `${channel.extensionName} is on`, tone: 'ok' })
    },
    onSettled: async () => {
      await refresh()
      setConfiguring(false)
    },
  })
  const remove = useMutation({
    mutationKey,
    mutationFn: () => request(RemoveChannel, { extension: channel.extension }),
    onSuccess: async () => {
      await updateChannel((current) => ({ ...current, on: false, recipient: {}, kinds: null }))
      clearEdits()
    },
    onError: toastError,
    onSettled: refresh,
  })
  const picked = (k: NotificationKind) => kinds === null || kinds.includes(k)
  const pick = (k: NotificationKind) => {
    const next = picked(k) ? KINDS.map((x) => x.kind).filter((x) => x !== k && picked(x)) : [...(kinds ?? []), k]
    const value = next.length === KINDS.length ? null : next
    setKindsEdit(sameKinds(value, savedKinds) ? null : { before: kindsEdit ? kindsEdit.before : savedKinds, value })
  }

  return (
    <div>
      <Row label={channel.extensionName} hint={channel.on ? 'On' : undefined}>
        <Toggle
          label={channel.extensionName}
          checked={open}
          disabled={busy}
          onChange={(v) => {
            if (!canWrite()) return
            if (channel.on) remove.mutate()
            else setConfiguring(v)
          }}
        />
      </Row>
      {open && (
        <fieldset disabled={busy} className="mt-4 min-w-0 space-y-4 border-l-2 border-line pl-4">
          {channel.form.map((f) => (
            <FormInput key={f.name} field={f} value={recipient[f.name] ?? null} onChange={(v) => !busy && changeRecipient(f.name, v === '' ? null : v)} />
          ))}
          <div>
            <p className="mb-2 text-[13px] text-ink-2">What it gets</p>
            <div className="flex flex-wrap gap-1.5">
              {KINDS.map((k) => (
                <ToggleChip key={k.kind} on={picked(k.kind)} onClick={() => pick(k.kind)}>
                  {k.label}
                </ToggleChip>
              ))}
            </div>
          </div>
          {conflict && (
            <div className="space-y-2">
              <p role="alert" className="text-sm text-warn">Some of the settings you edited have changed on the server.</p>
              <div className="flex flex-wrap gap-2">
                <Button size="sm" onClick={() => canWrite() && resolveConflict(false)}>Use latest settings</Button>
                {recipientConflicts.every(([name]) => fields.has(name)) && (
                  <Button size="sm" onClick={() => canWrite() && resolveConflict(true)}>Keep my edits</Button>
                )}
              </div>
            </div>
          )}
          <div className="flex items-center justify-end gap-3">
            <Button variant="primary" disabled={busy || conflict || kinds?.length === 0} onClick={() => canWrite() && save.mutate()}>
              {channel.on ? 'Save' : 'Turn on'}
            </Button>
          </div>
        </fieldset>
      )}
      {save.error && <p role="alert" className="mt-2 text-sm text-danger">{save.error.message}</p>}
    </div>
  )
}
