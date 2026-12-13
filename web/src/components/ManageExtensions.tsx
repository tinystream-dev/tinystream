// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { type ExtensionStatus, type Trust, shortKey, signedBy, status } from '@cobia/shared/extensions'
import { ChevronRight, FileUp, KeyRound, Plus, RefreshCw, RotateCcw, ShieldAlert, ShieldCheck, Trash2, TriangleAlert } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { graphql } from '../gql'
import type { ExtensionPackageFieldsFragment, ExtensionSigningFieldsFragment, InstalledExtensionFieldsFragment } from '../gql/graphql'
import { request } from '../lib/api'
import { ExtensionSettings } from './Extensions'
import { ask, toast, toastError } from './feedback'
import { Link } from './Link'
import { Card } from './SettingsKit'
import { Squircle } from './Squircle'
import { Badge, Button, Checkbox, Dialog, Field, Input, Tip, Toggle } from './ui'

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
      logs(limit: 200) {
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
  mutation InspectExtension($file: Upload, $url: String) {
    inspectExtension(file: $file, url: $url) {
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

const PinKey = graphql(`
  mutation PinExtensionKey($extension: String!, $key: String!) {
    pinExtensionKey(extension: $extension, key: $key) {
      ...InstalledExtensionFields
    }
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
  return useQuery({ queryKey: ['installed-extensions'], queryFn: () => request(InstalledQuery), enabled })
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

function TrustIcon({ trust, className = 'size-4' }: { trust: Trust; className?: string }) {
  if (trust === 'reviewed') return <ShieldCheck className={`${className} text-ok`} />
  if (trust === 'author') return <KeyRound className={`${className} text-ink-3`} />
  return <ShieldAlert className={`${className} text-warn`} />
}

function Key({ value }: { value: string }) {
  return (
    <Tip label={<span className="font-mono">{value}</span>}>
      <span className="font-mono text-xs">{shortKey(value)}</span>
    </Tip>
  )
}

/** The extensions installed on the server, and the data uninstalled ones kept. */
export function InstalledExtensions() {
  const refresh = useRefresh()
  const { data } = useInstalledExtensions()
  const [installing, setInstalling] = useState(false)
  const remove = useMutation({
    mutationFn: (extension: string) => request(RemoveData, { extension }),
    onSuccess: refresh,
    onError: toastError,
  })
  if (!data) return null

  return (
    <>
      <Card
        title="Extensions"
        description="Extensions add to Cobia, like a Discord bot or another place to get notifications. Each one only gets what you allow when you install it."
        aside={
          <Button variant="primary" onClick={() => setInstalling(true)}>
            <Plus className="size-4" /> Install
          </Button>
        }
      >
        {data.installedExtensions.length === 0 && <p className="py-6 text-center text-sm text-ink-3">No extensions yet.</p>}
        <div className="-mx-2 space-y-0.5">
          {data.installedExtensions.map((e) => {
            const signer = signedBy(e.signing)
            return (
              <Link
                key={e.id}
                to="/settings"
                search={{ tab: 'extension', extension: e.id }}
                className="block rounded-[13px] outline-none focus-visible:outline-2 focus-visible:outline-glow/70"
              >
                <Squircle radius={12} className="flex w-full items-center gap-4 px-3 py-2.5 transition-colors hover:bg-hover">
                  <Tip label={signer.label} className="flex">
                    <TrustIcon trust={signer.trust} className="size-4.5 shrink-0" />
                  </Tip>
                  <div className="min-w-0 flex-1">
                    <p className="text-sm font-medium">{e.name}</p>
                    <p className="truncate text-xs text-ink-3">
                      {e.version} · {signer.label}
                    </p>
                  </div>
                  <StatusBadge value={e.status} />
                  <ChevronRight className="size-4 shrink-0 text-ink-3" />
                </Squircle>
              </Link>
            )
          })}
        </div>
      </Card>
      {data.keptExtensionData.length > 0 && (
        <Card title="Kept data" description="Uninstalled extensions keep their settings, store and linked accounts, so installing one again brings them back.">
          <div className="divide-y divide-line">
            {data.keptExtensionData.map((id) => (
              <div key={id} className="flex items-center gap-4 py-2">
                <p className="min-w-0 flex-1 truncate font-mono text-xs">{id}</p>
                <Button
                  size="sm"
                  variant="danger"
                  onClick={async () =>
                    (await ask({
                      title: `Remove ${id}’s data?`,
                      body: 'Its settings, secrets, store, linked accounts and people’s notification channels are deleted. This can’t be undone.',
                      confirm: 'Remove data',
                      danger: true,
                    })) && remove.mutate(id)
                  }
                >
                  <Trash2 className="size-3.5" /> Remove data
                </Button>
              </div>
            ))}
          </div>
        </Card>
      )}
      {installing && <InstallDialog onClose={() => setInstalling(false)} />}
    </>
  )
}

/** Uploads or downloads a `.wasm`, shows who signed it and what it asks for, and installs it. */
function InstallDialog({ onClose, updating }: { onClose: () => void; updating?: Installed }) {
  const navigate = useNavigate()
  const refresh = useRefresh()
  const [file, setFile] = useState<File | null>(null)
  const [url, setUrl] = useState('')
  const [trust, setTrust] = useState(false)
  const chooseFile = (file: File | null) => {
    setFile(file)
    setUrl('')
  }
  const inspect = useMutation({
    mutationFn: async () => (await request(Inspect, { file: file ?? null, url: file ? null : url.trim() })).inspectExtension,
    onSuccess: () => setTrust(false),
  })
  const pkg = inspect.data
  const install = useMutation({
    mutationFn: async (p: Package) => (await request(Install, { token: p.token, trustNewKey: trust })).installExtension,
    onSuccess: (e) => {
      refresh()
      toast({ title: `${e.name} ${e.version} is installed`, tone: 'ok' })
      navigate({ to: '/settings', search: { tab: 'extension', extension: e.id } })
      onClose()
    },
  })

  if (pkg) {
    const signer = signedBy(pkg.signing)
    return (
      <Dialog onClose={onClose}>
        <p className="text-[15px] font-medium">
          {pkg.installedVersion ? `Update ${pkg.name}` : `Install ${pkg.name}`}
          <span className="ml-2 text-sm font-normal text-ink-3">{pkg.installedVersion ? `${pkg.installedVersion} → ${pkg.version}` : pkg.version}</span>
        </p>
        {pkg.description && <p className="mt-1 text-sm text-ink-2">{pkg.description}</p>}
        <p className="mt-1 text-xs text-ink-3">
          {pkg.id}
          {pkg.authors.length > 0 && ` · by ${pkg.authors.join(', ')}`}
          {pkg.license && ` · ${pkg.license}`}
        </p>
        {updating && pkg.id !== updating.id && (
          <Notice tone="warn">
            This is {pkg.id}, not {updating.id}, so it’s installed next to {updating.name} instead of updating it.
          </Notice>
        )}
        <Squircle radius={12} edge className="mt-4 flex gap-3 bg-panel p-3.5">
          <TrustIcon trust={signer.trust} className="mt-0.5 size-4 shrink-0" />
          <div className="min-w-0 text-sm">
            <p className="font-medium">{signer.label}</p>
            <SignerDetail signing={pkg.signing} trust={signer.trust} />
          </div>
        </Squircle>
        {pkg.keyChanged && (
          <Notice tone="danger">
            <p>
              {pkg.name} is pinned to the author key <Key value={pkg.signing.pinned!} />, but this one{' '}
              {pkg.signing.author ? (
                <>
                  is signed with <Key value={pkg.signing.author} /> instead
                </>
              ) : (
                'isn’t signed by its author at all'
              )}
              . That’s expected when its author changes keys, but it could also be someone else’s build.
            </p>
            <label className="mt-2.5 flex items-center gap-2.5 text-ink">
              <Checkbox checked={trust} onChange={(e) => setTrust(e.target.checked)} />
              {pkg.signing.author ? 'Trust the new key' : 'Install it anyway'}
            </label>
          </Notice>
        )}
        <p className="mt-5 text-[13px] font-medium text-ink-2">{pkg.installedVersion ? 'This update also wants to' : 'Installing it lets it'}</p>
        {pkg.asks.length ? (
          <ul className="mt-1.5 list-disc space-y-1 pl-5 text-sm">
            {pkg.asks.map((a) => (
              <li key={a}>{a}</li>
            ))}
          </ul>
        ) : (
          <p className="mt-1.5 text-sm text-ink-3">{pkg.installedVersion ? 'Nothing it wasn’t allowed already.' : 'Do nothing beyond keeping a log and timers.'}</p>
        )}
        {install.error && <p className="mt-4 text-sm text-danger">{(install.error as Error).message}</p>}
        <div className="flex justify-end gap-2 pt-6">
          <Button
            variant="plain"
            disabled={install.isPending}
            onClick={() => {
              install.reset()
              inspect.reset()
            }}
          >
            Back
          </Button>
          <Button variant="primary" disabled={(pkg.keyChanged && !trust) || install.isPending} onClick={() => install.mutate(pkg)}>
            {pkg.installedVersion ? 'Update' : 'Install'}
          </Button>
        </div>
      </Dialog>
    )
  }

  return (
    <Dialog onClose={onClose}>
      <p className="text-[15px] font-medium">{updating ? `Update ${updating.name}` : 'Install an extension'}</p>
      <form
        className="mt-5 space-y-4"
        onSubmit={(e) => {
          e.preventDefault()
          if (file || url.trim()) inspect.mutate()
        }}
      >
        <label
          className="flex cursor-pointer flex-col items-center gap-2 rounded-2xl border border-dashed border-line px-4 py-7 text-center transition-colors hover:bg-hover"
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault()
            const dropped = e.dataTransfer.files[0]
            if (dropped) chooseFile(dropped)
          }}
        >
          <FileUp className="size-5 text-ink-3" />
          <span className="text-sm">{file ? file.name : 'Choose a .wasm file, or drop it here'}</span>
          <input
            type="file"
            accept=".wasm,application/wasm"
            className="hidden"
            onChange={(e) => chooseFile(e.target.files?.[0] ?? null)}
          />
        </label>
        <Field label="Or download it from">
          <Input
            type="url"
            value={url}
            placeholder="https://example.com/extension.wasm"
            onChange={(e) => {
              setUrl(e.target.value)
              setFile(null)
            }}
          />
        </Field>
        <p className="text-xs text-ink-3">Nothing is installed until you’ve seen who signed it and what it asks for.</p>
        {inspect.error && <p className="text-sm text-danger">{(inspect.error as Error).message}</p>}
        <div className="flex justify-end gap-2 pt-2">
          <Button type="button" variant="plain" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={(!file && !url.trim()) || inspect.isPending}>
            Continue
          </Button>
        </div>
      </form>
    </Dialog>
  )
}

function Notice({ tone, children }: { tone: 'warn' | 'danger'; children: ReactNode }) {
  return (
    <Squircle radius={12} className={`mt-4 flex gap-3 p-3.5 text-sm ${tone === 'danger' ? 'bg-danger/10' : 'bg-warn-deep/12'}`}>
      <TriangleAlert className={`mt-0.5 size-4 shrink-0 ${tone === 'danger' ? 'text-danger' : 'text-warn'}`} />
      <div className="min-w-0 text-ink-2">{children}</div>
    </Squircle>
  )
}

function SignerDetail({ signing, trust }: { signing: Signing; trust: Trust }) {
  if (trust === 'none') return <p className="mt-0.5 text-ink-3">Nobody vouches for what’s in it, so only install it if you trust where it came from.</p>
  return (
    <p className="mt-0.5 text-ink-3">
      {signing.author ? (
        <>
          Author key <Key value={signing.author} />
          {!signing.pinned && '. Updates signed with another key will need your confirmation.'}
        </>
      ) : (
        'Not signed by its author.'
      )}
    </p>
  )
}

/** An installed extension: who signed it, what it may do, its settings, failed calls and log. */
export function ExtensionPage({ extension }: { extension: string }) {
  const navigate = useNavigate()
  const refresh = useRefresh()
  const { data, error } = useQuery({
    queryKey: ['installed-extension', extension],
    queryFn: async () => (await request(ExtensionQuery, { extension })).installedExtension,
  })
  const [dialog, setDialog] = useState<'update' | 'uninstall' | 'key' | null>(null)
  const enable = useMutation({
    mutationFn: (enabled: boolean) => request(SetEnabled, { extension, enabled }),
    onSuccess: refresh,
    onError: toastError,
  })
  const unpin = useMutation({ mutationFn: () => request(UnpinKey, { extension }), onSuccess: refresh, onError: toastError })
  const retry = useMutation({
    mutationFn: (call: number) => request(Retry, { extension, call }),
    onSuccess: () => {
      refresh()
      toast({ title: 'Trying it again', tone: 'ok' })
    },
    onError: toastError,
  })

  if (error)
    return (
      <Card title="Extension">
        <p className="text-sm text-danger">{(error as Error).message}</p>
      </Card>
    )
  if (!data) return null

  const signer = signedBy(data.signing)
  const date = (s: number) => new Date(s * 1000).toLocaleDateString(undefined, { dateStyle: 'medium' })
  const time = (s: number) => new Date(s * 1000).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'medium' })
  const levels = { DEBUG: 'text-ink-3', INFO: 'text-ink-2', WARN: 'text-warn', ERROR: 'text-danger' }

  return (
    <>
      <Card title={data.name} description={data.description} aside={<Toggle label="On" checked={data.enabled} onChange={(v) => enable.mutate(v)} />}>
        <div className="space-y-4">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-ink-3">
            <StatusBadge value={data.status} />
            <span>{data.version}</span>
            {data.authors.length > 0 && <span>by {data.authors.join(', ')}</span>}
            {data.license && <span>{data.license}</span>}
            <span>updated {date(data.updatedAt)}</span>
          </div>
          {data.problem && <p className="text-sm text-danger">{data.problem}</p>}
          <Squircle radius={12} edge className="flex gap-3 bg-panel p-3.5">
            <TrustIcon trust={signer.trust} className="mt-0.5 size-4 shrink-0" />
            <div className="min-w-0 flex-1 text-sm">
              <p className="font-medium">{signer.label}</p>
              <p className="mt-0.5 text-ink-3">
                {data.signing.pinned ? (
                  <>
                    Updates have to be signed with <Key value={data.signing.pinned} />
                    {data.signing.author && data.signing.author !== data.signing.pinned && (
                      <>
                        , though this version is signed with <Key value={data.signing.author} />
                      </>
                    )}
                    .
                  </>
                ) : data.signing.author ? (
                  <>
                    Signed with <Key value={data.signing.author} />, which isn’t pinned, so the next update pins its own key.
                  </>
                ) : (
                  'No key is pinned, so the next signed update pins its key.'
                )}
              </p>
            </div>
            <div className="flex shrink-0 items-start gap-1">
              <Button size="sm" variant="plain" onClick={() => setDialog('key')}>
                {data.signing.pinned ? 'Replace' : 'Pin a key'}
              </Button>
              {data.signing.pinned && (
                <Button
                  size="sm"
                  variant="plain"
                  onClick={async () =>
                    (await ask({
                      title: 'Unpin its key?',
                      body: 'The next update is installed whoever signed it, and pins its own key.',
                      confirm: 'Unpin',
                    })) && unpin.mutate()
                  }
                >
                  Unpin
                </Button>
              )}
            </div>
          </Squircle>
          <div>
            <p className="text-[13px] font-medium text-ink-2">It’s allowed to</p>
            {data.capabilities.length ? (
              <ul className="mt-1.5 list-disc space-y-1 pl-5 text-sm">
                {data.capabilities.map((c) => (
                  <li key={c}>{c}</li>
                ))}
              </ul>
            ) : (
              <p className="mt-1.5 text-sm text-ink-3">Do nothing beyond keeping a log and timers.</p>
            )}
          </div>
          <div className="flex justify-end gap-2 pt-1">
            <Button variant="danger" onClick={() => setDialog('uninstall')}>
              <Trash2 className="size-3.5" /> Uninstall
            </Button>
            <Button onClick={() => setDialog('update')}>Update</Button>
          </div>
        </div>
      </Card>
      {data.hasSettings && <ExtensionSettings extension={extension} />}
      {data.failedCalls.length > 0 && (
        <Card title="Failed calls" description="These kept failing for a day, so they wait here until you try them again.">
          <div className="divide-y divide-line">
            {data.failedCalls.map((c) => (
              <div key={c.id} className="flex items-center gap-4 py-2.5">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm">{c.summary}</p>
                  <p className="truncate text-xs text-ink-3">
                    {c.kind === 'EVENT' ? 'Event' : 'Notification'} · failed {c.attempts} times, last on {date(c.failedAt)}
                    {c.error && ` · ${c.error}`}
                  </p>
                </div>
                <Button size="sm" disabled={retry.isPending} onClick={() => retry.mutate(c.id)}>
                  <RotateCcw className="size-3.5" /> Retry
                </Button>
              </div>
            ))}
          </div>
        </Card>
      )}
      <Card
        title="Log"
        aside={
          <Button size="sm" variant="plain" onClick={refresh}>
            <RefreshCw className="size-3.5" /> Refresh
          </Button>
        }
      >
        {data.logs.length === 0 ? (
          <p className="text-sm text-ink-3">Nothing logged yet.</p>
        ) : (
          <div className="max-h-96 space-y-0.5 overflow-y-auto font-mono text-xs leading-relaxed">
            {data.logs.map((l) => (
              <p key={l.id} className="break-words">
                <span className="text-ink-3">{time(l.at)}</span> <span className={levels[l.level]}>{l.message}</span>
              </p>
            ))}
          </div>
        )}
      </Card>
      {dialog === 'update' && <InstallDialog updating={data} onClose={() => setDialog(null)} />}
      {dialog === 'key' && <KeyDialog extension={data} onClose={() => setDialog(null)} />}
      {dialog === 'uninstall' && (
        <UninstallDialog
          extension={data}
          onClose={() => setDialog(null)}
          onDone={() => {
            refresh()
            navigate({ to: '/settings', search: { tab: 'extensions' }, replace: true })
          }}
        />
      )}
    </>
  )
}

function KeyDialog({ extension, onClose }: { extension: Installed; onClose: () => void }) {
  const refresh = useRefresh()
  const [key, setKey] = useState('')
  const pin = useMutation({
    mutationFn: () => request(PinKey, { extension: extension.id, key: key.trim() }),
    onSuccess: () => {
      refresh()
      onClose()
    },
  })
  return (
    <Dialog onClose={onClose}>
      <p className="text-[15px] font-medium">Pin {extension.name} to a key</p>
      <form
        className="mt-5 space-y-4"
        onSubmit={(e) => {
          e.preventDefault()
          if (key.trim()) pin.mutate()
        }}
      >
        <Field label="Author key" hint="Its public key, in base64. Updates signed with any other need your confirmation.">
          <Input autoFocus className="font-mono" value={key} onChange={(e) => setKey(e.target.value)} />
        </Field>
        {pin.error && <p className="text-sm text-danger">{(pin.error as Error).message}</p>}
        <div className="flex justify-end gap-2 pt-2">
          <Button type="button" variant="plain" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!key.trim() || pin.isPending}>
            Pin
          </Button>
        </div>
      </form>
    </Dialog>
  )
}

function UninstallDialog({ extension, onClose, onDone }: { extension: Installed; onClose: () => void; onDone: () => void }) {
  const [removeData, setRemoveData] = useState(false)
  const uninstall = useMutation({
    mutationFn: () => request(Uninstall, { extension: extension.id, removeData }),
    onSuccess: () => {
      toast({ title: `${extension.name} is uninstalled`, tone: 'ok' })
      onDone()
    },
  })
  return (
    <Dialog onClose={onClose}>
      <p className="text-[15px] font-medium">Uninstall {extension.name}?</p>
      <p className="mt-2 text-sm text-ink-2">
        {removeData
          ? 'Its settings, secrets, store, linked accounts and people’s notification channels are deleted too. This can’t be undone.'
          : 'Its settings, store and linked accounts stay, so installing it again brings them back.'}
      </p>
      <label className="mt-4 flex items-center gap-2.5 text-sm">
        <Checkbox checked={removeData} onChange={(e) => setRemoveData(e.target.checked)} />
        Remove its data too
      </label>
      {uninstall.error && <p className="mt-4 text-sm text-danger">{(uninstall.error as Error).message}</p>}
      <div className="flex justify-end gap-2 pt-6">
        <Button variant="plain" onClick={onClose}>
          Cancel
        </Button>
        <Button variant="danger" disabled={uninstall.isPending} onClick={() => uninstall.mutate()}>
          {removeData ? 'Uninstall and remove data' : 'Uninstall'}
        </Button>
      </div>
    </Dialog>
  )
}
