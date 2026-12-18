// SPDX-License-Identifier: AGPL-3.0-or-later
// What extensions add to Settings (web's components/Extensions): sections in
// your account, settings pages for admins, and channels for notifications,
// drawn from the views and forms the server sends.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { SecretState } from '@cobia/shared/schema'
import { acknowledgeSettings, type Branch, cards, changes, editSetting, inputValues, selectField, type SettingsDraft, tree, typedNumber } from '@cobia/shared/views'
import { CircleAlert, CircleCheck, Info, TriangleAlert } from 'lucide-react-native'
import { useEffect, useState } from 'react'
import { Linking, Text, View } from 'react-native'
import { ask, toast, toastError } from '../components/Feedback'
import { Button, ErrorText, Field, Input, Select, Toggle, ToggleChip } from '../components/ui'
import { Squircle } from '../effects/Squircle'
import { graphql } from '../gql'
import type { ChannelFieldsFragment, ExtensionFieldFragment, ExtensionViewFieldsFragment, NotificationKind } from '../gql/graphql'
import { useFollow } from '../nav'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { Card, FormRow, SaveBar } from './kit'

const ContributionsQuery = graphql(`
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

type Values = Record<string, unknown>
type Shown = ExtensionViewFieldsFragment
type Node = Shown['nodes'][number]

export function useContributions() {
  const api = useApi()
  return useQuery({ queryKey: ['extension-contributions'], queryFn: async () => (await api.request(ContributionsQuery)).extensionContributions })
}

/** A form field an extension describes, drawn with the app's own inputs. */
export function FormInput({
  field,
  value,
  onChange,
  secret,
  inheritDefault,
}: {
  field: ExtensionFieldFragment
  value: unknown
  onChange: (v: unknown) => void
  secret?: SecretState
  inheritDefault?: boolean
}) {
  const hint = field.help ?? undefined
  switch (field.kind) {
    case 'TOGGLE':
      return (
        <FormRow label={field.label} hint={hint}>
          <Toggle label={field.label} value={!!(value ?? (inheritDefault ? field.default : undefined))} onChange={onChange} />
        </FormRow>
      )
    case 'LIBRARY_MAP': {
      const map = (value ?? {}) as Values
      const each = field.each
      if (!each) return null
      return (
        <View>
          <Text className="font-sans text-sm text-ink">{field.label}</Text>
          {hint && <Text className="font-sans mt-0.5 text-xs text-ink-3">{hint}</Text>}
          <View className="mt-2 gap-2">
            {field.libraries.length === 0 && <Text className="font-sans text-sm text-ink-3">No libraries yet.</Text>}
            {field.libraries.map((library) => {
              const set = (v: unknown) => {
                const next = { ...map }
                if (v === null || v === '') delete next[library]
                else next[library] = v
                onChange(Object.keys(next).length ? next : null)
              }
              return (
                <View key={library} className="flex-row items-center gap-3">
                  <Text className="font-sans min-w-0 flex-1 text-sm text-ink-2" numberOfLines={1}>
                    {library}
                  </Text>
                  <View style={each.kind === 'TOGGLE' ? undefined : { width: '55%' }}>
                    <Control kind={each.kind} label={`${field.label} for ${library}`} choices={each.choices} required={false} value={map[library] ?? null} onChange={set} />
                  </View>
                </View>
              )
            })}
          </View>
        </View>
      )
    }
    default:
      return (
        <Field label={field.label} hint={hint}>
          <Control
            kind={field.kind}
            label={field.label}
            choices={field.choices}
            required={field.required}
            value={value}
            onChange={onChange}
            secret={secret}
            fallback={field.default}
            inheritDefault={inheritDefault}
          />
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
  inheritDefault,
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
  inheritDefault?: boolean
}) {
  const placeholder = fallback == null ? undefined : String(fallback)
  const text = typeof value === 'string' ? value : ''
  switch (kind) {
    case 'TOGGLE':
      return <Toggle label={label} value={!!value} onChange={onChange} />
    case 'NUMBER':
      return <NumberInput value={value} onChange={onChange} placeholder={placeholder} />
    case 'SELECT':
      return <Select title={label} {...selectField(value, choices, required, inheritDefault ? fallback : undefined)} onChange={(v) => onChange(v || null)} />
    case 'SECRET': {
      const shown = secret === 'SET' ? 'Set; type to replace it' : secret === 'NEEDS_ENTERING' ? 'Needs entering again' : 'Not set'
      return <Input secureTextEntry autoCapitalize="none" autoComplete="off" placeholder={shown} value={text} onChangeText={onChange} />
    }
    case 'URL':
      return <Input autoCapitalize="none" keyboardType="url" placeholder={placeholder ?? 'https://'} value={text} onChangeText={onChange} />
    default:
      return <Input placeholder={placeholder} value={text} onChangeText={onChange} />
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
      keyboardType="decimal-pad"
      placeholder={placeholder}
      value={text}
      onChangeText={(s) => {
        setText(s)
        onChange(typedNumber(s))
      }}
    />
  )
}

const notices = {
  INFO: { icon: Info, className: 'bg-info/10', tone: 'info' },
  SUCCESS: { icon: CircleCheck, className: 'bg-ok/10', tone: 'ok' },
  WARNING: { icon: TriangleAlert, className: 'bg-warn/10', tone: 'warn' },
  ERROR: { icon: CircleAlert, className: 'bg-danger/10', tone: 'danger' },
} as const

type Pressed = Extract<Node['component'], { __typename: 'ViewButton' }>
type Draw = { values: Values; setValue: (name: string, v: unknown) => void; press: (button: Pressed) => void; busy: boolean }

/** Nodes in a group, with buttons next to each other gathered in a row at its end. */
function Parts({ branches, draw }: { branches: Branch<Node>[]; draw: Draw }) {
  const runs: Branch<Node>[][] = []
  for (const b of branches) {
    const last = runs[runs.length - 1]
    if (b.node.component.__typename === 'ViewButton' && last?.[0].node.component.__typename === 'ViewButton') last.push(b)
    else runs.push([b])
  }
  return (
    <View className="gap-4">
      {runs.map((run) =>
        run[0].node.component.__typename === 'ViewButton' ? (
          <View key={run[0].node.id} className="flex-row flex-wrap justify-end gap-2">
            {run.map((b) => (
              <Part key={b.node.id} branch={b} draw={draw} />
            ))}
          </View>
        ) : (
          <Part key={run[0].node.id} branch={run[0]} draw={draw} />
        ),
      )}
    </View>
  )
}

function Part({ branch, draw, listed }: { branch: Branch<Node>; draw: Draw; listed?: boolean }) {
  const { tokens } = useTheme()
  const c = branch.node.component
  switch (c.__typename) {
    case 'ViewSection':
      return (
        <View>
          {c.title && <Text className="font-sans text-sm font-semibold text-ink">{c.title}</Text>}
          {c.description && <Text className="font-sans mb-3 mt-0.5 text-sm leading-[23px] text-ink-3">{c.description}</Text>}
          <Parts branches={branch.children} draw={draw} />
        </View>
      )
    case 'ViewList':
      return (
        <View className="-mx-2 gap-0.5">
          {branch.children.map((b) => (
            <Part key={b.node.id} branch={b} draw={draw} listed />
          ))}
        </View>
      )
    case 'ViewRow':
      return (
        <View className={`flex-row items-center gap-3 ${listed ? 'px-2 py-2' : ''}`}>
          <View className="min-w-0 flex-1">
            <Text className="font-sans text-sm text-ink">{c.label}</Text>
            {c.detail && <Text className="font-sans text-xs text-ink-3">{c.detail}</Text>}
          </View>
          {branch.children.map((b) => (
            <Part key={b.node.id} branch={b} draw={draw} />
          ))}
        </View>
      )
    case 'ViewText':
      return <Text className="font-sans text-sm leading-[23px] text-ink-2">{c.text}</Text>
    case 'ViewNotice': {
      const { icon: Icon, className, tone } = notices[c.level]
      return (
        <Squircle radius={12} edge className={`flex-row gap-2.5 p-3 ${className}`}>
          <Icon size={16} color={tokens[tone]} style={{ marginTop: 2 }} />
          <Text className="font-sans flex-1 text-sm leading-[23px] text-ink">{c.text}</Text>
        </Squircle>
      )
    }
    case 'ViewButton':
      return (
        <Button variant={c.style === 'PRIMARY' ? 'primary' : c.style === 'DANGER' ? 'danger' : 'quiet'} disabled={draw.busy} onPress={() => draw.press(c)}>
          {c.label}
        </Button>
      )
    case 'ViewInput':
      return <FormInput field={c.field} value={draw.values[c.field.name] ?? null} onChange={(v) => draw.setValue(c.field.name, v)} />
  }
}

/** An extension's section in your settings, in groups: one per top-level section. */
export function ExtensionSection({ extension, name }: { extension: string; name: string }) {
  const api = useApi()
  const follow = useFollow()
  const key = ['extension-view', extension]
  const { data: fetched, error, refetch } = useQuery({ queryKey: key, queryFn: async () => (await api.request(ViewQuery, { extension })).extensionView })
  const [replaced, setReplaced] = useState<Shown | null>(null)
  const view = replaced ?? fetched
  const [values, setValues] = useState<Values>({})
  useEffect(() => setReplaced(null), [fetched])
  useEffect(() => {
    if (view) setValues(inputValues(view.nodes))
  }, [view])

  const act = useMutation({
    mutationFn: (action: string) => api.request(Act, { extension, action, values }),
    onSuccess: async ({ extensionAction: r }) => {
      if (r.kind === 'REFRESH') {
        const { data } = await refetch({ throwOnError: true })
        setReplaced(null)
        if (data) setValues(inputValues(data.nodes))
      } else if (r.kind === 'REPLACE' && r.view) setReplaced(r.view)
      else if (r.kind === 'NAVIGATE' && r.to) {
        if (!follow(r.to) && /^https?:\/\//.test(r.to)) void Linking.openURL(r.to)
      } else if (r.kind === 'TOAST' && r.message) toast({ title: r.message })
    },
    onError: toastError,
  })

  // A failed Refresh already reports its error through the action and can be retried from the replacement.
  if (error && (!replaced || (!act.isPending && error !== act.error)))
    return (
      <Card title={name}>
        <ErrorText>{(error as Error).message}</ErrorText>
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

/** An extension's settings, for people who manage extensions, with Save floating above the tab bar. Saving starts it again with them. */
export function useExtensionSettings(extension: string, enabled = true) {
  const api = useApi()
  const qc = useQueryClient()
  const key = ['extension-settings', extension]
  const { data, error: failed } = useQuery({ queryKey: key, queryFn: async () => (await api.request(SettingsQuery, { extension })).extensionSettings, enabled })
  const [draft, setDraft] = useState<SettingsDraft>(() => new Map())
  useEffect(() => setDraft(new Map()), [extension])

  const saved = (data?.values ?? {}) as Values
  const patch = changes(saved, draft)
  const save = useMutation({
    mutationKey: key,
    mutationFn: ({ extension, patch }: { extension: string; patch: Values; draft: SettingsDraft }) => api.request(SaveSettings, { extension, values: patch }),
    onSuccess: async ({ saveExtensionSettings: page }, submitted) => {
      const savedKey = ['extension-settings', submitted.extension]
      await qc.cancelQueries({ queryKey: savedKey, exact: true })
      qc.setQueryData(savedKey, page)
      setDraft((current) => acknowledgeSettings(current, submitted.draft, submitted.patch))
      toast({ title: 'Saved', body: `${page.extensionName} starts again with these settings.`, tone: 'ok' })
    },
  })
  const set = (field: ExtensionFieldFragment, value: unknown) => {
    const edit = { value, secret: field.kind === 'SECRET' }
    setDraft((current) => editSetting(current, saved, field.name, edit, save.isPending ? save.variables.patch : undefined))
  }
  const discard = () => {
    setDraft(new Map())
    if (!save.isPending) save.reset()
  }

  const footer = <SaveBar dirty={!!Object.keys(patch).length} error={save.error?.message} busy={save.isPending} onSave={() => save.mutate({ extension, draft, patch })} onDiscard={discard} />
  if (failed)
    return {
      title: 'Settings',
      body: (
        <Card title="Settings">
          <ErrorText>{(failed as Error).message}</ErrorText>
        </Card>
      ),
    }
  if (!data) return { title: 'Settings', body: null }

  return {
    title: data.extensionName,
    footer,
    body: (
      <Card title="Settings" description="Saving starts it again with these settings.">
        <View className="gap-4">
          {data.fields.length === 0 && <Text className="font-sans text-sm text-ink-3">It has no settings.</Text>}
          {data.fields.map((f) => {
            const edit = draft.get(f.name)
            if (f.kind !== 'SECRET') {
              const value = edit ? edit.value : Object.hasOwn(saved, f.name) ? saved[f.name] : undefined
              return <FormInput key={f.name} field={f} value={value} onChange={(v) => set(f, v)} inheritDefault />
            }
            const state = data.secrets.find((s) => s.name === f.name)?.state ?? 'NOT_SET'
            const cleared = edit?.value === null
            return (
              <View key={f.name} className="gap-4">
                <FormInput field={f} value={edit?.value ?? ''} secret={cleared ? 'NOT_SET' : state} onChange={(v) => set(f, v)} />
                {state !== 'NOT_SET' && !cleared && (
                  <View className="-mt-2 flex-row justify-end">
                    <Button size="sm" variant="plain" onPress={() => set(f, null)}>
                      {`Clear ${f.label}`}
                    </Button>
                  </View>
                )}
              </View>
            )
          })}
        </View>
      </Card>
    ),
  }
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

const KINDS: { kind: NotificationKind; label: string }[] = [
  { kind: 'AIRED', label: 'New episodes' },
  { kind: 'READY', label: 'Ready to watch' },
  { kind: 'REQUEST', label: 'Requests' },
  { kind: 'REQUEST_APPROVED', label: 'Approved requests' },
  { kind: 'REQUEST_DECLINED', label: 'Declined requests' },
  { kind: 'INVITE', label: 'Invites' },
  { kind: 'CLIP', label: 'Shared clips' },
  { kind: 'CLIP_READY', label: 'Finished clips' },
]

/** Extensions that deliver your notifications somewhere else too, like ntfy. */
export function NotificationChannels() {
  const api = useApi()
  const { data } = useQuery({ queryKey: ['notification-channels'], queryFn: async () => (await api.request(ChannelsQuery)).notificationChannels })
  if (!data?.length) return null
  return (
    <Card title="Notification channels" description="Get your notifications somewhere else too, besides cobia.">
      <View className="gap-5">
        {data.map((c) => (
          <Channel key={c.extension} channel={c} />
        ))}
      </View>
    </Card>
  )
}

type ChannelDraft = { recipient?: Values; kinds?: NotificationKind[] | null }

function Channel({ channel }: { channel: ChannelFieldsFragment }) {
  const api = useApi()
  const qc = useQueryClient()
  const [adding, setAdding] = useState(false)
  const [draft, setDraft] = useState<ChannelDraft>({})
  const [error, setError] = useState<string | null>(null)
  const open = channel.on || adding
  const recipient = { ...(channel.recipient as Values), ...draft.recipient }
  const kinds = draft.kinds === undefined ? (channel.kinds ?? null) : draft.kinds
  useEffect(() => {
    if (channel.on) setAdding(false)
  }, [channel.on])
  const done = (updated: ChannelFieldsFragment) => {
    qc.setQueryData<ChannelFieldsFragment[]>(['notification-channels'], (channels) =>
      channels?.map((c) => (c.extension === updated.extension ? updated : c)),
    )
    void qc.invalidateQueries({ queryKey: ['notification-channels'] })
  }
  const save = useMutation({
    mutationFn: (_submitted: ChannelDraft) => api.request(SaveChannel, { extension: channel.extension, recipient, kinds }),
    onSuccess: ({ saveNotificationChannel }, submitted) => {
      setError(null)
      setAdding(false)
      setDraft((current) => (current === submitted ? {} : current))
      toast({ title: channel.on ? 'Saved' : `${channel.extensionName} is on`, tone: 'ok' })
      done(saveNotificationChannel)
    },
    onError: (e) => setError((e as Error).message),
  })
  const remove = useMutation({
    mutationFn: () => api.request(RemoveChannel, { extension: channel.extension }),
    onSuccess: () => {
      setAdding(false)
      setDraft({})
      setError(null)
      done({ ...channel, on: false, recipient: {}, kinds: null })
    },
    onError: toastError,
  })
  const toggle = async (on: boolean) => {
    if (!on && channel.on) {
      if (await ask({ title: 'Stop getting notifications this way?', confirm: 'Turn off', danger: true })) remove.mutate()
      return
    }
    setDraft({})
    setError(null)
    setAdding(on)
  }
  const picked = (k: NotificationKind) => kinds === null || kinds.includes(k)
  const pick = (k: NotificationKind) => {
    const next = picked(k) ? KINDS.map((x) => x.kind).filter((x) => x !== k && picked(x)) : [...(kinds ?? []), k]
    setDraft((d) => ({ ...d, kinds: next.length === KINDS.length ? null : next }))
  }

  const busy = save.isPending || remove.isPending
  return (
    <View>
      <FormRow label={channel.extensionName} hint={channel.on ? 'On' : undefined}>
        <Toggle label={channel.extensionName} value={open} onChange={toggle} disabled={busy} />
      </FormRow>
      {open && (
        <View className="mt-4 gap-4 border-l-2 border-line pl-4">
          {channel.form.map((f) => (
            <FormInput
              key={f.name}
              field={f}
              value={recipient[f.name] ?? null}
              onChange={(v) => setDraft((d) => ({ ...d, recipient: { ...d.recipient, [f.name]: v === '' ? null : v } }))}
            />
          ))}
          <View>
            <Text className="font-sans mb-2 text-[13px] text-ink-2">What it gets</Text>
            <View className="flex-row flex-wrap gap-1">
              {KINDS.map((k) => (
                <ToggleChip key={k.kind} on={picked(k.kind)} onPress={() => pick(k.kind)}>
                  {k.label}
                </ToggleChip>
              ))}
            </View>
          </View>
          <View className="flex-row items-center justify-end gap-3">
            {error && (
              <View className="min-w-0 flex-1">
                <ErrorText>{error}</ErrorText>
              </View>
            )}
            <Button variant="primary" disabled={busy || kinds?.length === 0} onPress={() => save.mutate(draft)}>
              {channel.on ? 'Save' : 'Turn on'}
            </Button>
          </View>
        </View>
      )}
    </View>
  )
}
