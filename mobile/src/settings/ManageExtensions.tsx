// SPDX-License-Identifier: AGPL-3.0-or-later
// Installing, updating and removing extensions (web's components/ManageExtensions),
// for people who manage them. The app installs from a link; uploading a file is
// left to web and desktop.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { type ExtensionStatus, type Trust, shortKey, signedBy, status } from '@cobia/shared/extensions'
import { ChevronRight, KeyRound, Plus, RotateCcw, ShieldAlert, ShieldCheck, Trash2, TriangleAlert } from 'lucide-react-native'
import { type ReactNode, useState } from 'react'
import { ScrollView, Text, View } from 'react-native'
import { ask, toast, toastError } from '../components/Feedback'
import { Sheet } from '../components/Sheet'
import { Badge, Button, Checkbox, ErrorText, Field, Group, Input, ListRow, Press, Toggle } from '../components/ui'
import { Squircle } from '../effects/Squircle'
import { graphql } from '../gql'
import type { ExtensionPackageFieldsFragment, ExtensionSigningFieldsFragment, InstalledExtensionFieldsFragment } from '../gql/graphql'
import { useGo } from '../nav'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { useExtensionSettings } from './Extensions'
import { Card } from './kit'

const InstalledQuery = graphql(`
  query InstalledExtensions {
    installedExtensions {
      ...InstalledExtensionFields
    }
    keptExtensionData
  }
`)

const ExtensionQuery = graphql(`
  query InstalledExtension($extension: String!) {
    installedExtension(extension: $extension) {
      ...InstalledExtensionFields
      logs(limit: 100) {
        id
        at
        level
        message
      }
      failedCalls {
        id
        kind
        summary
        attempts
        error
        failedAt
      }
    }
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

const Uninstall = graphql(`
  mutation UninstallExtension($extension: String!, $removeData: Boolean!) {
    uninstallExtension(extension: $extension, removeData: $removeData)
  }
`)

const RemoveData = graphql(`
  mutation RemoveExtensionData($extension: String!) {
    removeExtensionData(extension: $extension)
  }
`)

const SetEnabled = graphql(`
  mutation SetExtensionEnabled($extension: String!, $enabled: Boolean!) {
    setExtensionEnabled(extension: $extension, enabled: $enabled) {
      ...InstalledExtensionFields
    }
  }
`)

const Retry = graphql(`
  mutation RetryExtensionCall($extension: String!, $call: Int!) {
    retryExtensionCall(extension: $extension, call: $call)
  }
`)

const UnpinKey = graphql(`
  mutation UnpinExtensionKey($extension: String!) {
    unpinExtensionKey(extension: $extension) {
      ...InstalledExtensionFields
    }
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

/** Refetches installed extensions and the settings and contributions they provide. */
function useRefresh() {
  const qc = useQueryClient()
  return () => {
    void qc.invalidateQueries({ queryKey: ['installed-extensions'] })
    void qc.invalidateQueries({ queryKey: ['installed-extension'] })
    void qc.invalidateQueries({ queryKey: ['extension-contributions'] })
    void qc.invalidateQueries({ queryKey: ['extension-settings'] })
    void qc.invalidateQueries({ queryKey: ['extension-view'] })
    void qc.invalidateQueries({ queryKey: ['notification-channels'] })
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
      <Card
        title="Installed"
        description="Extensions add to Cobia, like a Discord bot or another place to get notifications. Each one only gets what you allow when you install it."
        aside={
          <Button variant="primary" icon={<Plus size={16} color={tokens['on-accent']} />} onPress={() => setInstalling(true)}>
            Install
          </Button>
        }
      >
        {data.installedExtensions.length === 0 && <Text className="font-sans py-6 text-center text-sm text-ink-3">No extensions yet.</Text>}
        <View className="-mx-2 gap-0.5">
          {data.installedExtensions.map((e) => {
            const signer = signedBy(e.signing)
            return (
              <Press
                key={e.id}
                radius={12}
                onPress={() => go(`settings/extension/${e.id}`)}
                contentStyle={{ flexDirection: 'row', alignItems: 'center', gap: 16, paddingHorizontal: 12, paddingVertical: 10 }}
              >
                <TrustIcon trust={signer.trust} size={18} />
                <View className="min-w-0 flex-1">
                  <Text className="font-sans text-sm font-medium text-ink" numberOfLines={1}>
                    {e.name}
                  </Text>
                  <Text className="font-sans text-xs text-ink-3" numberOfLines={1}>{`${e.version} · ${signer.label}`}</Text>
                </View>
                <StatusBadge value={e.status} />
                <ChevronRight size={16} color={tokens['ink-3']} />
              </Press>
            )
          })}
        </View>
      </Card>
      {data.keptExtensionData.length > 0 && (
        <Card title="Kept data" description="Uninstalled extensions keep their settings, store and linked accounts, so installing one again brings them back.">
          {data.keptExtensionData.map((id, i) => (
            <View key={id} className={`flex-row items-center gap-4 py-2 ${i > 0 ? 'border-t border-line' : ''}`}>
              <Text className="min-w-0 flex-1 text-xs text-ink" style={{ fontFamily: 'monospace' }} numberOfLines={1}>
                {id}
              </Text>
              <Button
                size="sm"
                variant="danger"
                icon={<Trash2 size={14} color={tokens.danger} />}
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
            </View>
          ))}
        </Card>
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
          <Press radius={8} feel="tick" onPress={() => setTrust(!trust)} contentStyle={{ flexDirection: 'row', alignItems: 'center', gap: 12, paddingVertical: 8 }}>
            <Checkbox checked={trust} />
            <Text className="font-sans text-[15px] text-ink">{pkg.signing.author ? 'Trust the new key' : 'Install it anyway'}</Text>
          </Press>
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

/** An installed extension's screen: who signed it, what it may do, its settings, failed calls and log. */
export function useExtensionPage(extension: string) {
  const api = useApi()
  const go = useGo()
  const refresh = useRefresh()
  const { tokens } = useTheme()
  const { data, error } = useQuery({ queryKey: ['installed-extension', extension], queryFn: async () => (await api.request(ExtensionQuery, { extension })).installedExtension })
  const settings = useExtensionSettings(extension, !!data?.hasSettings)
  const [sheet, setSheet] = useState<'update' | 'uninstall' | null>(null)
  const [removeData, setRemoveData] = useState(false)
  const enable = useMutation({ mutationFn: (enabled: boolean) => api.request(SetEnabled, { extension, enabled }), onSuccess: refresh, onError: toastError })
  const unpin = useMutation({ mutationFn: () => api.request(UnpinKey, { extension }), onSuccess: refresh, onError: toastError })
  const retry = useMutation({
    mutationFn: (call: number) => api.request(Retry, { extension, call }),
    onSuccess: () => {
      refresh()
      toast({ title: 'Trying it again', tone: 'ok' })
    },
    onError: toastError,
  })
  const uninstall = useMutation({
    mutationFn: () => api.request(Uninstall, { extension, removeData }),
    onSuccess: () => {
      toast({ title: `${data?.name ?? extension} is uninstalled`, tone: 'ok' })
      setSheet(null)
      refresh()
      go('settings/extensions')
    },
    onError: toastError,
  })

  if (error)
    return {
      title: 'Extension',
      body: (
        <Card title="Extension">
          <ErrorText>{(error as Error).message}</ErrorText>
        </Card>
      ),
    }
  if (!data) return { title: 'Extension', body: null }

  const signer = signedBy(data.signing)
  const date = (s: number) => new Date(s * 1000).toLocaleDateString(undefined, { dateStyle: 'medium' })
  const time = (s: number) => new Date(s * 1000).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'medium' })
  const levels = { DEBUG: 'text-ink-3', INFO: 'text-ink-2', WARN: 'text-warn', ERROR: 'text-danger' }
  const keyNote = data.signing.pinned
    ? `Updates have to be signed with ${shortKey(data.signing.pinned)}${data.signing.author && data.signing.author !== data.signing.pinned ? `, though this version is signed with ${shortKey(data.signing.author)}` : ''}.`
    : data.signing.author
      ? `Signed with ${shortKey(data.signing.author)}, which isn’t pinned, so the next update pins its own key.`
      : 'No key is pinned, so the next signed update pins its key.'

  return {
    title: data.name,
    footer: data.hasSettings ? settings.footer : undefined,
    body: (
      <>
        <Group description={data.description ?? undefined} divided>
          <ListRow label="On" hint={data.problem ?? undefined} right={<Toggle label="On" value={data.enabled} onChange={(v) => enable.mutate(v)} />} />
          <ListRow label="Status" right={<StatusBadge value={data.status} />} />
          <ListRow label="Version" value={data.version} />
          {data.authors.length > 0 && <ListRow label="By" value={data.authors.join(', ')} />}
          <ListRow label="Updated" value={date(data.updatedAt)} />
        </Group>
        <Signer signing={data.signing} trust={signer.trust} label={signer.label}>
          <Text className="font-sans mt-1 text-sm leading-5 text-ink-3">{keyNote}</Text>
          {data.signing.pinned && (
            <View className="mt-2 flex-row">
              <Button
                size="sm"
                variant="plain"
                fit
                onPress={async () =>
                  (await ask({ title: 'Unpin its key?', body: 'The next update is installed whoever signed it, and pins its own key.', confirm: 'Unpin' })) && unpin.mutate()
                }
              >
                Unpin its key
              </Button>
            </View>
          )}
        </Signer>
        <Allowed title="It’s allowed to" items={data.capabilities} none="Do nothing beyond keeping a log and timers." />
        <View className="flex-row gap-2">
          <Button className="flex-1" onPress={() => setSheet('update')}>
            Update
          </Button>
          <Button className="flex-1" variant="danger" icon={<Trash2 size={15} color={tokens.danger} />} onPress={() => setSheet('uninstall')}>
            Uninstall
          </Button>
        </View>
        {data.hasSettings && settings.body}
        {data.failedCalls.length > 0 && (
          <Card title="Failed calls" description="These kept failing for a day, so they wait here until you try them again.">
            {data.failedCalls.map((c, i) => (
              <View key={c.id} className={`flex-row items-center gap-4 py-2.5 ${i > 0 ? 'border-t border-line' : ''}`}>
                <View className="min-w-0 flex-1">
                  <Text className="font-sans text-sm text-ink" numberOfLines={1}>
                    {c.summary}
                  </Text>
                  <Text className="font-sans text-xs text-ink-3" numberOfLines={2}>
                    {`${c.kind === 'EVENT' ? 'Event' : 'Notification'} · failed ${c.attempts} times, last on ${date(c.failedAt)}${c.error ? ` · ${c.error}` : ''}`}
                  </Text>
                </View>
                <Button size="sm" icon={<RotateCcw size={14} color={tokens.ink} />} disabled={retry.isPending} onPress={() => retry.mutate(c.id)}>
                  Retry
                </Button>
              </View>
            ))}
          </Card>
        )}
        <Card title="Log">
          {data.logs.length === 0 ? (
            <Text className="font-sans text-sm text-ink-3">Nothing logged yet.</Text>
          ) : (
            <View className="gap-0.5">
              {data.logs.map((l) => (
                <Text key={l.id} className="text-xs leading-[19px]" style={{ fontFamily: 'monospace' }}>
                  <Text className="text-ink-3">{time(l.at)} </Text>
                  <Text className={levels[l.level]}>{l.message}</Text>
                </Text>
              ))}
            </View>
          )}
        </Card>
        <Sheet open={sheet === 'update'} onClose={() => setSheet(null)}>
          {sheet === 'update' && <InstallForm updating={data} onDone={() => setSheet(null)} />}
        </Sheet>
        <Sheet open={sheet === 'uninstall'} onClose={() => setSheet(null)}>
          <View className="gap-4 pb-2">
            <Text className="font-sans text-lg font-semibold text-ink">{`Uninstall ${data.name}?`}</Text>
            <Text className="font-sans text-sm leading-5 text-ink-2">
              {removeData
                ? 'Its settings, secrets, store, linked accounts and people’s notification channels are deleted too. This can’t be undone.'
                : 'Its settings, store and linked accounts stay, so installing it again brings them back.'}
            </Text>
            <Press radius={8} feel="tick" onPress={() => setRemoveData(!removeData)} contentStyle={{ flexDirection: 'row', alignItems: 'center', gap: 12, paddingVertical: 8 }}>
              <Checkbox checked={removeData} />
              <Text className="font-sans text-[15px] text-ink">Remove its data too</Text>
            </Press>
            <Button variant="danger-solid" size="lg" disabled={uninstall.isPending} onPress={() => uninstall.mutate()}>
              {removeData ? 'Uninstall and remove data' : 'Uninstall'}
            </Button>
          </View>
        </Sheet>
      </>
    ),
  }
}
