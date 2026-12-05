// SPDX-License-Identifier: AGPL-3.0-or-later
// Your account (web's Account tab): your picture, channels for notifications,
// passwords for music apps, passkeys, your password and extensions' sections.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { keys } from '@tinystream/shared/queryKeys'
import * as Clipboard from 'expo-clipboard'
import { Copy, KeyRound, Trash2 } from 'lucide-react-native'
import { useState } from 'react'
import { Text, View } from 'react-native'
import { AvatarPicker } from '../components/AvatarPicker'
import { ask, toast, toastError } from '../components/Feedback'
import { Button, ErrorText, Field, IconButton, Input } from '../components/ui'
import { Squircle } from '../effects/Squircle'
import { graphql } from '../gql'
import { useMe } from '../queries'
import { useApi, useSession } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { ExtensionSections, NotificationChannels } from './Extensions'
import { Card } from './kit'

const PasskeysQuery = graphql(`
  query Passkeys {
    viewer {
      passkeys {
        id
        name
        createdAt
        lastUsed
      }
    }
  }
`)

const DeletePasskey = graphql(`
  mutation DeletePasskey($id: Int!) {
    deletePasskey(id: $id) {
      id
    }
  }
`)

const ChangePassword = graphql(`
  mutation ChangePassword($current: String!, $new: String!) {
    changePassword(current: $current, new: $new)
  }
`)

const AppPasswordsQuery = graphql(`
  query AppPasswords {
    appPasswords {
      id
      name
      createdAt
      lastUsed
      client
    }
  }
`)

const CreateAppPassword = graphql(`
  mutation CreateAppPassword($name: String!) {
    createAppPassword(name: $name) {
      secret
      password {
        id
        name
      }
    }
  }
`)

const DeleteAppPassword = graphql(`
  mutation DeleteAppPassword($id: Int!) {
    deleteAppPassword(id: $id)
  }
`)

const date = (s: number) => new Date(s * 1000).toLocaleDateString(undefined, { dateStyle: 'medium' })

export function Account() {
  const me = useMe()
  return (
    <>
      {me && (
        <Card title="Profile">
          <AvatarPicker user={me} />
        </Card>
      )}
      <NotificationChannels />
      <AppPasswords />
      <Passkeys />
      <Password />
      <ExtensionSections />
    </>
  )
}

function Copyable({ label, value }: { label: string; value: string }) {
  const { tokens } = useTheme()
  return (
    <View className="flex-row items-center gap-3">
      <Text className="font-sans w-24 text-sm text-ink-3">{label}</Text>
      <Text className="min-w-0 flex-1 text-[13px] text-ink" style={{ fontFamily: 'monospace' }} numberOfLines={1}>
        {value}
      </Text>
      <IconButton label={`Copy ${label.toLowerCase()}`} onPress={() => void Clipboard.setStringAsync(value).then(() => toast({ title: 'Copied', tone: 'ok' }))}>
        <Copy size={14} color={tokens['ink-2']} />
      </IconButton>
    </View>
  )
}

/** A password per music app (Subsonic), each one taken back on its own. */
export function AppPasswords() {
  const api = useApi()
  const me = useMe()
  const { server } = useSession()
  const qc = useQueryClient()
  const { tokens } = useTheme()
  const { data } = useQuery({ queryKey: keys.appPasswords(), queryFn: async () => (await api.request(AppPasswordsQuery)).appPasswords })
  const [name, setName] = useState('')
  const [made, setMade] = useState<{ name: string; secret: string } | null>(null)
  const create = useMutation({
    mutationFn: () => api.request(CreateAppPassword, { name }),
    onSuccess: ({ createAppPassword: r }) => {
      setMade({ name: r.password.name, secret: r.secret })
      setName('')
      void qc.invalidateQueries({ queryKey: keys.appPasswords() })
    },
    onError: toastError,
  })
  const remove = useMutation({ mutationFn: (id: number) => api.request(DeleteAppPassword, { id }), onSuccess: () => void qc.invalidateQueries({ queryKey: keys.appPasswords() }) })
  return (
    <Card
      title="Music apps"
      description="Apps that speak Subsonic, like Feishin, Symfonium or Tempo, play your music from here. Give each its own password; you can take it back any time without changing yours."
    >
      {made && (
        <Squircle radius={12} edge className="mb-4 gap-1.5 bg-panel p-4">
          <Text className="font-sans mb-2 text-sm font-medium text-ink">Sign in to {made.name} with:</Text>
          <Copyable label="Server" value={server.url} />
          <Copyable label="Username" value={me?.username ?? ''} />
          <Copyable label="Password" value={made.secret} />
          <Text className="font-sans pt-2 text-xs text-ink-3">This is the only time the password is shown.</Text>
        </Squircle>
      )}
      <View className="-mx-2 mb-4 gap-0.5">
        {data?.length === 0 && <Text className="font-sans px-2 text-sm text-ink-3">No app passwords yet.</Text>}
        {data?.map((p) => (
          <View key={p.id} className="flex-row items-center gap-3 px-2 py-2">
            <View className="min-w-0 flex-1">
              <Text className="font-sans text-sm text-ink">{p.name}</Text>
              <Text className="font-sans text-xs text-ink-3">
                Made {date(p.createdAt)}
                {p.lastUsed ? ` · last used ${date(p.lastUsed)}${p.client ? ` by ${p.client}` : ''}` : ' · never used'}
              </Text>
            </View>
            <IconButton
              label="Revoke"
              onPress={async () =>
                (await ask({ title: `Revoke “${p.name}”?`, body: 'Whatever uses it is signed out.', confirm: 'Revoke', danger: true })) && remove.mutate(p.id)
              }
            >
              <Trash2 size={16} color={tokens['ink-2']} />
            </IconButton>
          </View>
        ))}
      </View>
      <View className="flex-row items-center gap-2">
        <View className="min-w-0 flex-1">
          <Input value={name} onChangeText={setName} placeholder="Which app, e.g. Symfonium on my phone" />
        </View>
        <Button variant="primary" disabled={!name.trim() || create.isPending} onPress={() => create.mutate()}>
          New
        </Button>
      </View>
    </Card>
  )
}

function Passkeys() {
  const api = useApi()
  const qc = useQueryClient()
  const { tokens } = useTheme()
  const { data: passkeys } = useQuery({ queryKey: keys.passkeys(), queryFn: async () => (await api.request(PasskeysQuery)).viewer?.passkeys ?? [] })
  const remove = useMutation({ mutationFn: (id: number) => api.request(DeletePasskey, { id }), onSuccess: () => void qc.invalidateQueries({ queryKey: keys.passkeys() }), onError: toastError })
  return (
    <Card title="Passkeys" description="Adding a passkey from the app comes with passkey sign-in; add them in tinystream in a browser for now.">
      <View className="-mx-2 gap-0.5">
        {passkeys?.length === 0 && <Text className="font-sans px-2 text-sm text-ink-3">No passkeys yet.</Text>}
        {passkeys?.map((k) => (
          <View key={k.id} className="flex-row items-center gap-3 px-2 py-2">
            <KeyRound size={16} color={tokens['ink-3']} />
            <View className="min-w-0 flex-1">
              <Text className="font-sans text-sm text-ink">{k.name}</Text>
              <Text className="font-sans text-xs text-ink-3">
                Added {date(k.createdAt)}
                {k.lastUsed ? `, last used ${date(k.lastUsed)}` : ''}
              </Text>
            </View>
            <IconButton label={`Remove ${k.name}`} onPress={async () => (await ask({ title: `Remove ${k.name}?`, confirm: 'Remove', danger: true })) && remove.mutate(k.id)}>
              <Trash2 size={16} color={tokens['ink-2']} />
            </IconButton>
          </View>
        ))}
      </View>
    </Card>
  )
}

function Password() {
  const api = useApi()
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const change = useMutation({
    mutationFn: () => api.request(ChangePassword, { current, new: next }),
    onSuccess: () => {
      setCurrent('')
      setNext('')
      toast({ title: 'Password changed', tone: 'ok' })
    },
  })
  return (
    <Card title="Password">
      <View className="gap-4">
        <Field label="Current password">
          <Input secureTextEntry autoComplete="current-password" value={current} onChangeText={setCurrent} />
        </Field>
        <Field label="New password">
          <Input secureTextEntry autoComplete="new-password" value={next} onChangeText={setNext} />
        </Field>
      </View>
      <View className="mt-4 flex-row items-center justify-end gap-3">
        {change.error && (
          <View className="min-w-0 flex-1">
            <ErrorText>{(change.error as Error).message}</ErrorText>
          </View>
        )}
        <Button variant="primary" disabled={!current || !next || change.isPending} onPress={() => change.mutate()}>
          Change password
        </Button>
      </View>
    </Card>
  )
}
