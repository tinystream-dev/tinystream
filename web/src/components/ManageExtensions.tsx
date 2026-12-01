// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { type ExtensionStatus, type Trust, shortKey, signedBy, status } from '@tinystream/shared/extensions'
import { ChevronRight, FileUp, KeyRound, Plus, ShieldAlert, ShieldCheck, Trash2, TriangleAlert } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { graphql } from '../gql'
import type { ExtensionPackageFieldsFragment, ExtensionSigningFieldsFragment, InstalledExtensionFieldsFragment } from '../gql/graphql'
import { request } from '../lib/api'
import { ask, toast, toastError } from './feedback'
import { Card } from './SettingsKit'
import { Squircle } from './Squircle'
import { Badge, Button, Checkbox, Dialog, Field, Input, Tip } from './ui'

const InstalledQuery = graphql(`
  query InstalledExtensions {
    installedExtensions {
      ...InstalledExtensionFields
    }
    keptExtensionData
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
  const navigate = useNavigate()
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
        description="Extensions add to tinystream, like a Discord bot or another place to get notifications. Each one only gets what you allow when you install it."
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
              <Squircle
                key={e.id}
                as="button"
                radius={12}
                onClick={() => navigate({ to: '/settings', search: { tab: 'extension', extension: e.id } })}
                className="flex w-full items-center gap-4 px-3 py-2.5 text-left transition-colors hover:bg-hover"
              >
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
          <Button variant="plain" onClick={() => inspect.reset()}>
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
            if (dropped) setFile(dropped)
          }}
        >
          <FileUp className="size-5 text-ink-3" />
          <span className="text-sm">{file ? file.name : 'Choose a .wasm file, or drop it here'}</span>
          <input
            type="file"
            accept=".wasm,application/wasm"
            className="hidden"
            onChange={(e) => {
              setFile(e.target.files?.[0] ?? null)
              setUrl('')
            }}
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
