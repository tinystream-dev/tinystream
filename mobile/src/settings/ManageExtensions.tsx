// SPDX-License-Identifier: AGPL-3.0-or-later
// Installing, updating and removing extensions (web's components/ManageExtensions),
// for people who manage them. The app installs from a link; uploading a file is
// left to web and desktop.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { type ExtensionStatus, type Trust, shortKey, signedBy, status } from '@tinystream/shared/extensions'
import { KeyRound, Plus, ShieldAlert, ShieldCheck, TriangleAlert } from 'lucide-react-native'
import { type ReactNode, useState } from 'react'
import { Pressable, ScrollView, Text, View } from 'react-native'
import { ask, toast, toastError } from '../components/Feedback'
import { Sheet } from '../components/Sheet'
import { Badge, Button, Checkbox, Divider, ErrorText, Field, Group, Input, ListRow } from '../components/ui'
import { Squircle } from '../effects/Squircle'
import { graphql } from '../gql'
import type { ExtensionPackageFieldsFragment, ExtensionSigningFieldsFragment, InstalledExtensionFieldsFragment } from '../gql/graphql'
import { useGo } from '../nav'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'

const InstalledQuery = graphql(`
  query InstalledExtensions {
    installedExtensions {
      ...InstalledExtensionFields
    }
    keptExtensionData
  }
`)

const Inspect = graphql(`
  mutation InspectExtension($url: String) {
    inspectExtension(url: $url) {
      ...ExtensionPackageFields
    }
  }
`)

const Install = graphql(`
  mutation InstallExtension($token: String!, $trustNewKey: Boolean!) {
    installExtension(token: $token, trustNewKey: $trustNewKey) {
      ...InstalledExtensionFields
    }
  }
`)

const RemoveData = graphql(`
  mutation RemoveExtensionData($extension: String!) {
    removeExtensionData(extension: $extension)
  }
`)

type Installed = InstalledExtensionFieldsFragment
type Package = ExtensionPackageFieldsFragment
type Signing = ExtensionSigningFieldsFragment

const tones = { good: 'ok', bad: 'danger', idle: 'quiet' } as const

export function useInstalledExtensions(enabled = true) {
  const api = useApi()
  return useQuery({ queryKey: ['installed-extensions'], queryFn: () => api.request(InstalledQuery), enabled })
}

/** Refetches everything that shows installed extensions. */
function useRefresh() {
  const qc = useQueryClient()
  return () => {
    void qc.invalidateQueries({ queryKey: ['installed-extensions'] })
    void qc.invalidateQueries({ queryKey: ['installed-extension'] })
    void qc.invalidateQueries({ queryKey: ['extension-contributions'] })
    void qc.invalidateQueries({ queryKey: ['extension-settings'] })
  }
}

function StatusBadge({ value }: { value: ExtensionStatus }) {
  const s = status(value)
  return <Badge tone={tones[s.tone]}>{s.label}</Badge>
}

function TrustIcon({ trust, size = 20 }: { trust: Trust; size?: number }) {
  const { tokens } = useTheme()
  if (trust === 'reviewed') return <ShieldCheck size={size} color={tokens.ok} />
  if (trust === 'author') return <KeyRound size={size} color={tokens['ink-3']} />
  return <ShieldAlert size={size} color={tokens.warn} />
}

/** The extensions installed on the server, and the data uninstalled ones kept. */
export function InstalledExtensions() {
  const api = useApi()
  const go = useGo()
  const refresh = useRefresh()
  const { tokens } = useTheme()
  const { data } = useInstalledExtensions()
  const [installing, setInstalling] = useState(false)
  const remove = useMutation({ mutationFn: (extension: string) => api.request(RemoveData, { extension }), onSuccess: refresh, onError: toastError })
  if (!data) return null

  return (
    <>
      <Group
        title="Installed"
        description="Extensions add to tinystream, like a Discord bot or another place to get notifications. Each one only gets what you allow when you install it."
        aside={
          <Button size="sm" variant="plain" icon={<Plus size={15} color={tokens['ink-2']} />} onPress={() => setInstalling(true)}>
            Install
          </Button>
        }
      >
        {data.installedExtensions.length === 0 && <Text className="font-sans p-4 text-sm text-ink-3">No extensions yet.</Text>}
        {data.installedExtensions.map((e, i) => {
          const signer = signedBy(e.signing)
          return (
            <View key={e.id}>
              {i > 0 && <Divider inset={52} />}
              <ListRow
                icon={<TrustIcon trust={signer.trust} />}
                label={e.name}
                hint={`${e.version} · ${signer.label}`}
                right={<StatusBadge value={e.status} />}
                chevron
                onPress={() => go(`settings/extension/${e.id}`)}
              />
            </View>
          )
        })}
      </Group>
      {data.keptExtensionData.length > 0 && (
        <Group title="Kept data" description="Uninstalled extensions keep their settings, store and linked accounts, so installing one again brings them back." className="mt-6">
          {data.keptExtensionData.map((id, i) => (
            <View key={id}>
              {i > 0 && <Divider />}
              <ListRow
                label={id}
                right={
                  <Button
                    size="sm"
                    variant="danger"
                    onPress={async () =>
                      (await ask({
                        title: `Remove ${id}’s data?`,
                        body: 'Its settings, secrets, store, linked accounts and people’s notification channels are deleted. This can’t be undone.',
                        confirm: 'Remove data',
                        danger: true,
                      })) && remove.mutate(id)
                    }
                  >
                    Remove data
                  </Button>
                }
              />
            </View>
          ))}
        </Group>
      )}
      <Sheet open={installing} onClose={() => setInstalling(false)}>
        {installing && <InstallForm onDone={() => setInstalling(false)} />}
      </Sheet>
    </>
  )
}

/** Downloads a `.wasm` from a link, shows who signed it and what it asks for, and installs it. */
function InstallForm({ updating, onDone }: { updating?: Installed; onDone: () => void }) {
  const api = useApi()
  const go = useGo()
  const refresh = useRefresh()
  const [url, setUrl] = useState('')
  const [trust, setTrust] = useState(false)
  const inspect = useMutation({ mutationFn: async () => (await api.request(Inspect, { url: url.trim() })).inspectExtension, onSuccess: () => setTrust(false) })
  const pkg = inspect.data
  const install = useMutation({
    mutationFn: async (p: Package) => (await api.request(Install, { token: p.token, trustNewKey: trust })).installExtension,
    onSuccess: (e) => {
      refresh()
      toast({ title: `${e.name} ${e.version} is installed`, tone: 'ok' })
      onDone()
      if (!updating) go(`settings/extension/${e.id}`)
    },
  })

  if (!pkg)
    return (
      <View className="gap-4 pb-2">
        <Text className="font-sans text-lg font-semibold text-ink">{updating ? `Update ${updating.name}` : 'Install an extension'}</Text>
        <Field label="Download it from" hint="Nothing is installed until you’ve seen who signed it and what it asks for.">
          <Input value={url} onChangeText={setUrl} placeholder="https://example.com/extension.wasm" autoCapitalize="none" autoCorrect={false} keyboardType="url" />
        </Field>
        {inspect.error && <ErrorText>{(inspect.error as Error).message}</ErrorText>}
        <Button variant="primary" size="lg" disabled={!url.trim() || inspect.isPending} onPress={() => inspect.mutate()}>
          Continue
        </Button>
      </View>
    )

  const signer = signedBy(pkg.signing)
  return (
    <ScrollView style={{ maxHeight: 640 }}>
      <View className="gap-4 pb-2">
        <View>
          <Text className="font-sans text-lg font-semibold text-ink">{pkg.installedVersion ? `Update ${pkg.name}` : `Install ${pkg.name}`}</Text>
          <Text className="font-sans text-sm text-ink-3">{pkg.installedVersion ? `${pkg.installedVersion} → ${pkg.version}` : pkg.version}</Text>
          {pkg.description && <Text className="font-sans mt-1 text-sm text-ink-2">{pkg.description}</Text>}
          <Text className="font-sans mt-1 text-xs text-ink-3">
            {pkg.id}
            {pkg.authors.length > 0 && ` · by ${pkg.authors.join(', ')}`}
            {pkg.license && ` · ${pkg.license}`}
          </Text>
        </View>
        {updating && pkg.id !== updating.id && (
          <Notice tone="warn">{`This is ${pkg.id}, not ${updating.id}, so it’s installed next to ${updating.name} instead of updating it.`}</Notice>
        )}
        <Signer signing={pkg.signing} trust={signer.trust} label={signer.label} />
        {pkg.keyChanged && (
          <Notice tone="danger">
            {`${pkg.name} is pinned to the author key ${shortKey(pkg.signing.pinned!)}, but this one ${pkg.signing.author ? `is signed with ${shortKey(pkg.signing.author)} instead` : 'isn’t signed by its author at all'}. That’s expected when its author changes keys, but it could also be someone else’s build.`}
          </Notice>
        )}
        {pkg.keyChanged && (
          <Pressable onPress={() => setTrust(!trust)} className="flex-row items-center gap-3">
            <Checkbox checked={trust} />
            <Text className="font-sans text-[15px] text-ink">{pkg.signing.author ? 'Trust the new key' : 'Install it anyway'}</Text>
          </Pressable>
        )}
        <Allowed title={pkg.installedVersion ? 'This update also wants to' : 'Installing it lets it'} items={pkg.asks} none={pkg.installedVersion ? 'Nothing it wasn’t allowed already.' : 'Do nothing beyond keeping a log and timers.'} />
        {install.error && <ErrorText>{(install.error as Error).message}</ErrorText>}
        <Button variant="primary" size="lg" disabled={(pkg.keyChanged && !trust) || install.isPending} onPress={() => install.mutate(pkg)}>
          {pkg.installedVersion ? 'Update' : 'Install'}
        </Button>
        <Button variant="plain" onPress={() => inspect.reset()}>
          Back
        </Button>
      </View>
    </ScrollView>
  )
}

function Notice({ tone, children }: { tone: 'warn' | 'danger'; children: string }) {
  const { tokens } = useTheme()
  return (
    <Squircle radius={12} className={`flex-row gap-3 p-3.5 ${tone === 'danger' ? 'bg-danger/10' : 'bg-warn/15'}`}>
      <TriangleAlert size={16} color={tone === 'danger' ? tokens.danger : tokens.warn} />
      <Text className="font-sans flex-1 text-sm leading-5 text-ink-2">{children}</Text>
    </Squircle>
  )
}

function Signer({ signing, trust, label, children }: { signing: Signing; trust: Trust; label: string; children?: ReactNode }) {
  const detail =
    trust === 'none'
      ? 'Nobody vouches for what’s in it, so only install it if you trust where it came from.'
      : signing.author
        ? `Author key ${shortKey(signing.author)}${signing.pinned ? '' : '. Updates signed with another key will need your confirmation.'}`
        : 'Not signed by its author.'
  return (
    <Squircle radius={12} edge className="flex-row gap-3 bg-panel p-3.5">
      <TrustIcon trust={trust} size={16} />
      <View className="min-w-0 flex-1">
        <Text className="font-sans text-sm font-medium text-ink">{label}</Text>
        <Text className="font-sans mt-0.5 text-sm leading-5 text-ink-3">{detail}</Text>
        {children}
      </View>
    </Squircle>
  )
}

function Allowed({ title, items, none }: { title: string; items: readonly string[]; none: string }) {
  return (
    <View>
      <Text className="font-sans text-[13px] font-medium text-ink-2">{title}</Text>
      {items.length ? (
        items.map((a) => (
          <Text key={a} className="font-sans mt-1.5 text-sm leading-5 text-ink">
            {`•  ${a}`}
          </Text>
        ))
      ) : (
        <Text className="font-sans mt-1.5 text-sm text-ink-3">{none}</Text>
      )}
    </View>
  )
}
