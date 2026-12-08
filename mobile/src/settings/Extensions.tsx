// SPDX-License-Identifier: AGPL-3.0-or-later
// What extensions add to Settings (web's components/Extensions): sections in
// your account, settings pages for admins, and channels for notifications,
// drawn from the views and forms the server sends.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { SecretState } from '@tinystream/shared/schema'
import { type Branch, cards, changes, inputValues, tree, typedNumber } from '@tinystream/shared/views'
import { CircleAlert, CircleCheck, Info, TriangleAlert } from 'lucide-react-native'
import { useEffect, useState } from 'react'
import { Linking, Text, View } from 'react-native'
import { ask, toast, toastError } from '../components/Feedback'
import { Button, Divider, ErrorText, Group, Input, ListRow, Select, Toggle, ToggleChip } from '../components/ui'
import { Squircle } from '../effects/Squircle'
import { graphql } from '../gql'
import type { ChannelFieldsFragment, ExtensionFieldFragment, ExtensionViewFieldsFragment, NotificationKind } from '../gql/graphql'
import { useFollow } from '../nav'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { Labeled, SaveBar } from './kit'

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
export function FormInput({ field, value, onChange, secret }: { field: ExtensionFieldFragment; value: unknown; onChange: (v: unknown) => void; secret?: SecretState }) {
  const hint = field.help ?? undefined
  switch (field.kind) {
    case 'TOGGLE':
      return <ListRow label={field.label} hint={hint} right={<Toggle label={field.label} value={!!value} onChange={onChange} />} />
    case 'LIBRARY_MAP': {
      const map = (value ?? {}) as Values
      const each = field.each
      if (!each) return null
      return (
        <Labeled label={field.label} hint={field.libraries.length ? hint : 'No libraries yet.'}>
          {field.libraries.map((library) => {
            const set = (v: unknown) => {
              const next = { ...map }
              if (v === null || v === '') delete next[library]
              else next[library] = v
              onChange(Object.keys(next).length ? next : null)
            }
            return (
              <View key={library} className="flex-row items-center gap-3 py-1">
                <Text className="font-sans flex-1 text-sm text-ink-2" numberOfLines={1}>
                  {library}
                </Text>
                <View style={each.kind === 'TOGGLE' ? undefined : { width: '55%' }}>
                  <Control kind={each.kind} label={`${field.label} for ${library}`} choices={each.choices} required={false} value={map[library] ?? null} onChange={set} />
                </View>
              </View>
            )
          })}
        </Labeled>
      )
    }
    default:
      return (
        <Labeled label={field.label} hint={hint}>
          <Control kind={field.kind} label={field.label} choices={field.choices} required={field.required} value={value} onChange={onChange} secret={secret} fallback={field.default} />
        </Labeled>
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
  const text = typeof value === 'string' ? value : ''
  switch (kind) {
    case 'TOGGLE':
      return <Toggle label={label} value={!!value} onChange={onChange} />
    case 'NUMBER':
      return <NumberInput value={value} onChange={onChange} placeholder={placeholder} />
    case 'SELECT': {
      const none = value == null || !required ? [{ value: '', label: required ? 'Choose…' : 'None' }] : []
      return <Select title={label} value={text} options={[...none, ...choices]} onChange={(v) => onChange(v || null)} />
    }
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
  return runs.map((run) =>
    run[0].node.component.__typename === 'ViewButton' ? (
      <View key={run[0].node.id} className="flex-row flex-wrap justify-end gap-2 px-3 py-2">
        {run.map((b) => (
          <Part key={b.node.id} branch={b} draw={draw} />
        ))}
      </View>
    ) : (
      <Part key={run[0].node.id} branch={run[0]} draw={draw} />
    ),
  )
}

function Part({ branch, draw }: { branch: Branch<Node>; draw: Draw }) {
  const { tokens } = useTheme()
  const c = branch.node.component
  switch (c.__typename) {
    case 'ViewSection':
      return (
        <View className="pt-2">
          {c.title && <Text className="font-sans px-4 pt-2 text-[15px] font-semibold text-ink">{c.title}</Text>}
          {c.description && <Text className="font-sans px-4 pt-1 text-xs leading-4 text-ink-3">{c.description}</Text>}
          <Parts branches={branch.children} draw={draw} />
        </View>
      )
    case 'ViewList':
      return branch.children.map((b, i) => (
        <View key={b.node.id}>
          {i > 0 && <Divider />}
          <Part branch={b} draw={draw} />
        </View>
      ))
    case 'ViewRow':
      return (
        <ListRow
          label={c.label}
          hint={c.detail ?? undefined}
          right={
            branch.children.length ? (
              <View className="flex-row gap-2">
                {branch.children.map((b) => (
                  <Part key={b.node.id} branch={b} draw={draw} />
                ))}
              </View>
            ) : undefined
          }
        />
      )
    case 'ViewText':
      return <Text className="font-sans px-4 py-3 text-sm leading-5 text-ink-2">{c.text}</Text>
    case 'ViewNotice': {
      const { icon: Icon, className, tone } = notices[c.level]
      return (
        <Squircle radius={12} edge className={`m-3 flex-row gap-2.5 p-3 ${className}`}>
          <Icon size={16} color={tokens[tone]} style={{ marginTop: 2 }} />
          <Text className="font-sans flex-1 text-sm leading-5 text-ink">{c.text}</Text>
        </Squircle>
      )
    }
    case 'ViewButton':
      return (
        <Button size="sm" variant={c.style === 'PRIMARY' ? 'primary' : c.style === 'DANGER' ? 'danger' : 'quiet'} disabled={draw.busy} onPress={() => draw.press(c)}>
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
  const qc = useQueryClient()
  const follow = useFollow()
  const key = ['extension-view', extension]
  const { data: fetched, error } = useQuery({ queryKey: key, queryFn: async () => (await api.request(ViewQuery, { extension })).extensionView })
  const [replaced, setReplaced] = useState<Shown | null>(null)
  const view = replaced ?? fetched
  const [values, setValues] = useState<Values>({})
  useEffect(() => setReplaced(null), [fetched])
  useEffect(() => {
    if (view) setValues(inputValues(view.nodes))
  }, [view])

  const act = useMutation({
    mutationFn: (action: string) => api.request(Act, { extension, action, values }),
    onSuccess: ({ extensionAction: r }) => {
      if (r.kind === 'REFRESH') void qc.invalidateQueries({ queryKey: key })
      else if (r.kind === 'REPLACE' && r.view) setReplaced(r.view)
      else if (r.kind === 'NAVIGATE' && r.to) {
        if (!follow(r.to) && /^https?:\/\//.test(r.to)) void Linking.openURL(r.to)
      } else if (r.kind === 'TOAST' && r.message) toast({ title: r.message })
    },
    onError: toastError,
  })

  if (error)
    return (
      <Group title={name}>
        <View className="p-4">
          <ErrorText>{(error as Error).message}</ErrorText>
        </View>
      </Group>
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
      <Group key={card.section?.id ?? `run-${card.children[0]?.node.id}`} title={section?.title ?? name} description={section?.description ?? undefined}>
        <Parts branches={card.children} draw={draw} />
      </Group>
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
  const [draft, setDraft] = useState<Values | null>(null)
  const [secrets, setSecrets] = useState<Record<string, string | null>>({})
  const [error, setError] = useState<string | null>(null)

  const saved = (data?.values ?? {}) as Values
  const values = draft ?? saved
  const typed = Object.fromEntries(Object.entries(secrets).filter(([, v]) => v !== ''))
  const patch = { ...changes(saved, values), ...typed }
  const save = useMutation({
    mutationFn: () => api.request(SaveSettings, { extension, values: patch }),
    onSuccess: ({ saveExtensionSettings: page }) => {
      qc.setQueryData(key, page)
      setDraft(null)
      setSecrets({})
      setError(null)
      toast({ title: 'Saved', body: `${page.extensionName} starts again with these settings.`, tone: 'ok' })
    },
    onError: (e) => setError((e as Error).message),
  })
  const discard = () => {
    setDraft(null)
    setSecrets({})
    setError(null)
  }

  const footer = <SaveBar dirty={!!Object.keys(patch).length} error={error} busy={save.isPending} onSave={() => save.mutate()} onDiscard={discard} />
  if (failed)
    return {
      title: 'Settings',
      body: (
        <View className="p-1">
          <ErrorText>{(failed as Error).message}</ErrorText>
        </View>
      ),
    }
  if (!data) return { title: 'Settings', body: null }

  return {
    title: data.extensionName,
    footer,
    body: (
      <Group title="Settings" description="Saving starts it again with these settings.">
        {data.fields.length === 0 && <Text className="font-sans p-4 text-sm text-ink-3">It has no settings.</Text>}
        {data.fields.map((f) => {
          if (f.kind !== 'SECRET') return <FormInput key={f.name} field={f} value={values[f.name] ?? null} onChange={(v) => setDraft({ ...values, [f.name]: v })} />
          const state = data.secrets.find((s) => s.name === f.name)?.state ?? 'NOT_SET'
          const cleared = secrets[f.name] === null
          return (
            <View key={f.name}>
              <FormInput field={f} value={secrets[f.name] ?? ''} secret={cleared ? 'NOT_SET' : state} onChange={(v) => setSecrets({ ...secrets, [f.name]: v as string })} />
              {state !== 'NOT_SET' && !cleared && (
                <View className="flex-row justify-end px-3 pb-2">
                  <Button size="sm" variant="plain" onPress={() => setSecrets({ ...secrets, [f.name]: null })}>
                    {`Clear ${f.label}`}
                  </Button>
                </View>
              )}
            </View>
          )
        })}
      </Group>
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
    <Group title="Notification channels" description="Get your notifications somewhere else too, besides tinystream.">
      {data.map((c, i) => (
        <View key={c.extension}>
          {i > 0 && <Divider />}
          <Channel channel={c} />
        </View>
      ))}
    </Group>
  )
}

function Channel({ channel }: { channel: ChannelFieldsFragment }) {
  const api = useApi()
  const qc = useQueryClient()
  const [open, setOpen] = useState(channel.on)
  const [recipient, setRecipient] = useState<Values>(channel.recipient as Values)
  const [kinds, setKinds] = useState<NotificationKind[] | null>(channel.kinds ?? null)
  const [error, setError] = useState<string | null>(null)
  const done = () => void qc.invalidateQueries({ queryKey: ['notification-channels'] })
  const save = useMutation({
    mutationFn: () => api.request(SaveChannel, { extension: channel.extension, recipient, kinds }),
    onSuccess: () => {
      setError(null)
      toast({ title: channel.on ? 'Saved' : `${channel.extensionName} is on`, tone: 'ok' })
      done()
    },
    onError: (e) => setError((e as Error).message),
  })
  const remove = useMutation({
    mutationFn: () => api.request(RemoveChannel, { extension: channel.extension }),
    onSuccess: () => {
      setOpen(false)
      done()
    },
    onError: toastError,
  })
  const picked = (k: NotificationKind) => kinds === null || kinds.includes(k)
  const pick = (k: NotificationKind) => {
    const next = picked(k) ? KINDS.map((x) => x.kind).filter((x) => x !== k && picked(x)) : [...(kinds ?? []), k]
    setKinds(next.length === KINDS.length ? null : next)
  }

  return (
    <View>
      <ListRow
        label={channel.extensionName}
        hint={channel.on ? 'On' : undefined}
        right={<Toggle label={channel.extensionName} value={open} onChange={(v) => (v ? setOpen(true) : channel.on ? remove.mutate() : setOpen(false))} />}
      />
      {open && (
        <View className="pb-2">
          {channel.form.map((f) => (
            <FormInput key={f.name} field={f} value={recipient[f.name] ?? null} onChange={(v) => setRecipient({ ...recipient, [f.name]: v === '' ? null : v })} />
          ))}
          <Labeled label="What it gets">
            <View className="flex-row flex-wrap gap-1.5">
              {KINDS.map((k) => (
                <ToggleChip key={k.kind} on={picked(k.kind)} onPress={() => pick(k.kind)}>
                  {k.label}
                </ToggleChip>
              ))}
            </View>
          </Labeled>
          <View className="gap-2 px-3 pt-1">
            {error && <ErrorText>{error}</ErrorText>}
            <Button variant="primary" disabled={save.isPending || kinds?.length === 0} onPress={() => save.mutate()}>
              {channel.on ? 'Save' : 'Turn on'}
            </Button>
          </View>
        </View>
      )}
    </View>
  )
}
