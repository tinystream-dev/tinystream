// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { keys } from '@tinystream/shared/queryKeys'
import {
  ArrowDownToLine,
  Clock3,
  Gauge,
  HardDrive,
  HardDriveDownload,
  Inbox,
  Layers,
  Library,
  Link2,
  ListChecks,
  Minus,
  Plus,
  Puzzle,
  RotateCcw,
  Scissors,
  Sparkles,
  Ticket,
  UserPlus,
  Users,
  Wand2,
  Zap,
} from 'lucide-react'
import { type ReactNode, useEffect, useState } from 'react'
import { graphql } from '../gql'
import type { PermissionOverridesInput } from '../gql/graphql'
import { type Permissions, request } from '../lib/api'
import { Squircle } from './Squircle'
import { Tip, Toggle } from './ui'

const DefaultsQuery = graphql(`
  query PermissionDefaults {
    permissionDefaults {
      ...PermissionsFields
    }
  }
`)

export const usePermissionDefaults = () =>
  useQuery({ queryKey: keys.permissionDefaults(), queryFn: async () => (await request(DefaultsQuery)).permissionDefaults })

/** Someone's departures from the defaults; a missing key follows them. */
export type Overrides = PermissionOverridesInput

/** Only what's set: the server says null for everything that follows the defaults. */
export const setOnly = (o: Record<string, unknown>) => Object.fromEntries(Object.entries(o).filter(([, v]) => v != null)) as Overrides

export type Key = keyof Permissions
/** Libraries are one setting made of two keys; they're overridden together. */
const LIBRARY_KEYS: Key[] = ['allLibraries', 'libraries']

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

/**
 * Sets some of someone's permissions. Anything set back to what the defaults
 * say stops being an override, so it follows the defaults again.
 */
export function override(o: Overrides, defaults: Permissions, changes: Partial<Permissions>): Overrides {
  const next: Overrides = { ...o, ...changes }
  const keys = Object.keys(changes) as Key[]
  const group = keys.some((k) => LIBRARY_KEYS.includes(k)) ? LIBRARY_KEYS : []
  // Libraries go back to the defaults only when both halves match them.
  if (group.length && group.every((k) => same({ ...defaults, ...next }[k], defaults[k]))) group.forEach((k) => delete next[k])
  for (const k of keys) if (!group.includes(k) && same(next[k], defaults[k])) delete next[k]
  return next
}

export function without(o: Overrides, keys: Key[]): Overrides {
  const next = { ...o }
  keys.forEach((k) => delete next[k])
  return next
}

type EditorProps = {
  value: Permissions
  libraries: string[]
  downloads: boolean
  onChange: (changes: Partial<Permissions>) => void
  /** When editing a person: the defaults, and which keys they override. */
  defaults?: Permissions
  overrides?: Overrides
  onReset?: (keys: Key[]) => void
  /** A line under a setting, e.g. how many people differ from a default. */
  note?: (keys: Key[]) => string | undefined
  disabled?: boolean
  /** When someone who isn't an admin picks an invite's scope: what they have, which is as much as they can give. */
  ceiling?: Permissions
}

export function PermissionEditor(props: EditorProps) {
  const { value: p, libraries, downloads, onChange, disabled } = props
  const row = (keys: Key[]) => ({ keys, ...props })
  const onOff = (v: boolean) => (v ? 'On' : 'Off')
  const limit = (n: number) => (n ? String(n) : 'No limit')
  return (
    <div className={disabled ? 'pointer-events-none opacity-45' : ''} aria-disabled={disabled}>
      <Group title="Watching">
        <Setting
          {...row(LIBRARY_KEYS)}
          icon={<Library />}
          label="Libraries"
          was={(d) => (d.allLibraries ? 'All libraries' : d.libraries.length ? d.libraries.join(', ') : 'None')}
          wide
        >
          <LibraryPicker value={p} libraries={libraries} all={!props.ceiling || props.ceiling.allLibraries} onChange={onChange} />
        </Setting>
        <Setting
          {...row(['watchTogether'])}
          icon={<Users />}
          label="Watch together"
          was={(d) => onOff(d.watchTogether)}
        >
          <Toggle label="Watch together" checked={p.watchTogether} onChange={(v) => onChange({ watchTogether: v })} />
        </Setting>
        <Setting
          {...row(['shareLinks'])}
          icon={<Link2 />}
          label="Public links"
          hint="For their rooms"
          was={(d) => onOff(d.shareLinks)}
          dim={!p.watchTogether}
        >
          <Toggle label="Public links" checked={p.shareLinks} onChange={(v) => onChange({ shareLinks: v })} />
        </Setting>
        <Setting
          {...row(['offlineDownloads'])}
          icon={<HardDriveDownload />}
          label="Offline downloads"
          hint="Keep copies in the desktop app"
          was={(d) => onOff(d.offlineDownloads)}
        >
          <Toggle label="Offline downloads" checked={p.offlineDownloads} onChange={(v) => onChange({ offlineDownloads: v })} />
        </Setting>
      </Group>

      {downloads && (
        <Group title="Requests">
          <Setting {...row(['request'])} icon={<Inbox />} label="Request titles" was={(d) => onOff(d.request)}>
            <Toggle label="Request titles" checked={p.request} onChange={(v) => onChange({ request: v })} />
          </Setting>
          <Setting
            {...row(['autoApprove'])}
            icon={<Zap />}
            label="Skip approval"
            was={(d) => onOff(d.autoApprove)}
            dim={!p.request}
          >
            <Toggle label="Skip approval" checked={p.autoApprove} onChange={(v) => onChange({ autoApprove: v })} />
          </Setting>
          <Setting
            {...row(['requestLimit'])}
            icon={<Gauge />}
            label="Waiting requests"
            was={(d) => limit(d.requestLimit)}
            dim={!p.request || p.autoApprove}
          >
            <Stepper value={p.requestLimit} onChange={(n) => onChange({ requestLimit: n })} />
          </Setting>
        </Group>
      )}

      <Group title="Clips">
        <Setting {...row(['clip'])} icon={<Scissors />} label="Make clips" was={(d) => onOff(d.clip)}>
          <Toggle label="Make clips" checked={p.clip} onChange={(v) => onChange({ clip: v })} />
        </Setting>
        <Setting
          {...row(['clipMaxLength'])}
          icon={<Clock3 />}
          label="Longest clip"
          hint="In seconds"
          was={(d) => (d.clipMaxLength ? `${d.clipMaxLength} s` : 'No limit')}
          dim={!p.clip}
        >
          <Stepper value={p.clipMaxLength} step={5} max={3600} label="Longest clip, in seconds" onChange={(n) => onChange({ clipMaxLength: n })} />
        </Setting>
        <Setting
          {...row(['clipStorage'])}
          icon={<HardDrive />}
          label="Space for clips"
          hint="In GB"
          was={(d) => (d.clipStorage ? `${gb(d.clipStorage)} GB` : 'No limit')}
          dim={!p.clip}
        >
          <Stepper
            value={Math.round(p.clipStorage / 1024)}
            max={10000}
            label="Space for clips, in GB"
            onChange={(n) => onChange({ clipStorage: n * 1024 })}
          />
        </Setting>
        <Setting
          {...row(['clipLimit'])}
          icon={<Layers />}
          label="Rendered clips"
          was={(d) => limit(d.clipLimit)}
          dim={!p.clip}
        >
          <Stepper value={p.clipLimit} max={9999} label="Rendered clips" onChange={(n) => onChange({ clipLimit: n })} />
        </Setting>
        <Setting
          {...row(['clipLinks'])}
          icon={<Link2 />}
          label="Public clip links"
          was={(d) => onOff(d.clipLinks)}
          dim={!p.clip}
        >
          <Toggle label="Public clip links" checked={p.clipLinks} onChange={(v) => onChange({ clipLinks: v })} />
        </Setting>
      </Group>

      <Group title="Management">
        {downloads && (
          <>
            <Setting
              {...row(['manageRequests'])}
              icon={<ListChecks />}
              label="Approve requests"
              was={(d) => onOff(d.manageRequests)}
            >
              <Toggle label="Approve requests" checked={p.manageRequests} onChange={(v) => onChange({ manageRequests: v })} />
            </Setting>
            <Setting
              {...row(['manageShows'])}
              icon={<Sparkles />}
              label="Manage shows"
              hint="Add, monitor and search"
              was={(d) => onOff(d.manageShows)}
            >
              <Toggle label="Manage shows" checked={p.manageShows} onChange={(v) => onChange({ manageShows: v })} />
            </Setting>
            <Setting
              {...row(['downloads'])}
              icon={<ArrowDownToLine />}
              label="Downloads"
              hint="Everyone's, and grab releases"
              was={(d) => onOff(d.downloads)}
            >
              <Toggle label="Downloads" checked={p.downloads} onChange={(v) => onChange({ downloads: v })} />
            </Setting>
          </>
        )}
        <Setting
          {...row(['editMetadata'])}
          icon={<Wand2 />}
          label="Fix details"
          hint="Rematch and refresh titles"
          was={(d) => onOff(d.editMetadata)}
        >
          <Toggle label="Fix details" checked={p.editMetadata} onChange={(v) => onChange({ editMetadata: v })} />
        </Setting>
        <Setting
          {...row(['manageExtensions'])}
          icon={<Puzzle />}
          label="Manage extensions"
          hint="Install, set up and remove them"
          was={(d) => onOff(d.manageExtensions)}
        >
          <Toggle label="Manage extensions" checked={p.manageExtensions} onChange={(v) => onChange({ manageExtensions: v })} />
        </Setting>
        {!props.ceiling && (
          <>
            <Setting
              {...row(['invite'])}
              icon={<UserPlus />}
              label="Invite people"
              hint="With no more than they have themselves"
              was={(d) => onOff(d.invite)}
            >
              <Toggle label="Invite people" checked={p.invite} onChange={(v) => onChange({ invite: v })} />
            </Setting>
            <Setting
              {...row(['inviteLimit'])}
              icon={<Ticket />}
              label="Working invites"
              hint="At once"
              was={(d) => limit(d.inviteLimit)}
              dim={!p.invite}
            >
              <Stepper value={p.inviteLimit} label="Working invites" onChange={(n) => onChange({ inviteLimit: n })} />
            </Setting>
          </>
        )}
      </Group>
    </div>
  )
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="mt-5 first:mt-0">
      <p className="mb-1 text-2xs font-medium tracking-wide text-ink-3 uppercase">{title}</p>
      <div className="divide-y divide-line">{children}</div>
    </div>
  )
}

function Setting({
  keys,
  icon,
  label,
  hint,
  was,
  dim,
  wide,
  children,
  value,
  defaults,
  overrides,
  onReset,
  note,
  ceiling,
}: EditorProps & {
  keys: Key[]
  icon: ReactNode
  label: string
  hint?: string
  /** Describes the default, for the reset button. */
  was: (d: Permissions) => string
  dim?: boolean
  wide?: boolean
  children: ReactNode
}) {
  const custom = !!overrides && keys.some((k) => k in overrides)
  // What its creator doesn't have can't be switched on in an invite.
  const locked = !!ceiling && keys.length === 1 && ceiling[keys[0]] === false && value[keys[0]] === false
  const line = note?.(keys)
  const reset = custom && defaults && onReset && (
    <Tip label={`Go back to the default: ${was(defaults)}`} className="flex">
      <button
        onClick={() => onReset(keys)}
        className="group/reset inline-flex h-5 shrink-0 items-center gap-1 rounded-md bg-info-deep/12 px-1.5 text-2xs font-medium text-info transition-colors hover:bg-info-deep/20"
      >
        <span className="group-hover/reset:hidden">Custom</span>
        <RotateCcw className="hidden size-3 group-hover/reset:block" />
        <span className="hidden group-hover/reset:inline">Use default</span>
      </button>
    </Tip>
  )
  return (
    <div className={`relative py-3 transition-opacity ${dim || locked ? 'opacity-45' : ''} ${locked ? 'pointer-events-none' : ''}`} aria-disabled={locked || undefined}>
      {custom && <span className="absolute top-3 bottom-3 -left-3 w-0.5 rounded-full bg-info/70" />}
      <div className="flex items-center gap-3">
        <span className="grid size-7 shrink-0 place-items-center rounded-lg bg-panel text-ink-2 [&>svg]:size-3.5">{icon}</span>
        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-2 text-sm">
            {label}
            {reset}
          </p>
          {hint && <p className="mt-0.5 text-xs text-ink-3">{hint}</p>}
          {line && <p className="mt-0.5 text-xs text-info/80">{line}</p>}
        </div>
        {!wide && children}
      </div>
      {wide && <div className="mt-3 pl-10">{children}</div>}
    </div>
  )
}

function LibraryPicker({
  value,
  libraries,
  all,
  onChange,
}: {
  value: Permissions
  libraries: string[]
  /** Whether "All" can be picked. */
  all: boolean
  onChange: (c: Partial<Permissions>) => void
}) {
  if (libraries.length === 0) return <p className="text-xs text-ink-3">Add a library first.</p>
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {all && (
        <>
          <Chip on={value.allLibraries} onClick={() => onChange({ allLibraries: !value.allLibraries, libraries: value.allLibraries ? libraries : value.libraries })}>
            All
          </Chip>
          <span className="mx-1 h-4 w-px bg-line-strong" />
        </>
      )}
      {libraries.map((l) => {
        const on = value.allLibraries || value.libraries.includes(l)
        return (
          <Chip
            key={l}
            on={on}
            soft={value.allLibraries}
            onClick={() => {
              // Picking one out of "all" means everything but that one.
              const current = value.allLibraries ? libraries : value.libraries
              onChange({ allLibraries: false, libraries: on ? current.filter((x) => x !== l) : [...current, l] })
            }}
          >
            {l}
          </Chip>
        )
      })}
    </div>
  )
}

function Chip({ on, soft, onClick, children }: { on: boolean; soft?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <Squircle
      as="button"
      radius={8}
      aria-pressed={on}
      onClick={onClick}
      className={`h-7 px-2.5 text-xs transition-colors ${on ? (soft ? 'bg-ink/75 text-canvas' : 'bg-ink text-canvas') : 'bg-panel text-ink-2 hover:text-ink'}`}
    >
      {children}
    </Squircle>
  )
}

const gb = (mb: number) => Math.round((mb / 1024) * 10) / 10

/** A number, where 0 (shown as ∞) is no limit. */
function Stepper({
  value,
  onChange,
  step: by = 1,
  max = 999,
  label = 'Waiting requests',
}: {
  value: number
  onChange: (n: number) => void
  step?: number
  max?: number
  label?: string
}) {
  const [text, setText] = useState(String(value || ''))
  useEffect(() => setText(String(value || '')), [value])
  const commit = () => {
    const n = Math.max(0, Math.min(max, Number.parseInt(text, 10) || 0))
    if (n !== value) onChange(n)
    else setText(String(value || ''))
  }
  const step = (d: number) => onChange(Math.max(0, Math.min(max, value + d * by)))
  return (
    <Squircle radius={9} edge className="flex h-8 shrink-0 items-center bg-raised">
      <button aria-label="Fewer" onClick={() => step(-1)} disabled={value === 0} className="grid h-full w-7 place-items-center text-ink-3 hover:text-ink disabled:opacity-30">
        <Minus className="size-3.5" />
      </button>
      <input
        value={text}
        inputMode="numeric"
        placeholder="∞"
        aria-label={label}
        onChange={(e) => setText(e.target.value.replace(/\D/g, ''))}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && commit()}
        className="w-10 bg-transparent text-center text-sm tabular outline-none placeholder:text-ink-3"
      />
      <button aria-label="More" onClick={() => step(1)} className="grid h-full w-7 place-items-center text-ink-3 hover:text-ink">
        <Plus className="size-3.5" />
      </button>
    </Squircle>
  )
}
