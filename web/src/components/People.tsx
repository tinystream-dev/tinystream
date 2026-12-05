// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { keys } from '@tinystream/shared/queryKeys'
import { ChevronRight, Crown, KeyRound, Plus, RotateCcw, Trash2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { graphql } from '../gql'
import type { UserPatch } from '../gql/graphql'
import { type Permissions, type User, request } from '../lib/api'

const UsersQuery = graphql(`
  query Users {
    users {
      ...Viewer
      createdAt
      lastSeen
      overrides {
        allLibraries
        libraries
        request
        autoApprove
        requestLimit
        manageRequests
        manageShows
        downloads
        editMetadata
        watchTogether
        shareLinks
        clip
        clipMaxLength
        clipLimit
        clipStorage
        clipLinks
        offlineDownloads
        invite
        inviteLimit
        manageExtensions
      }
    }
  }
`)

const SetDefaults = graphql(`
  mutation SetPermissionDefaults($permissions: PermissionsInput!) {
    setPermissionDefaults(permissions: $permissions) {
      ...PermissionsFields
    }
  }
`)

const UpdateUser = graphql(`
  mutation UpdateUser($id: Int!, $input: UserPatch!) {
    updateUser(id: $id, input: $input) {
      id
    }
  }
`)

const DeleteUser = graphql(`
  mutation DeleteUser($id: Int!) {
    deleteUser(id: $id)
  }
`)

const CreateUser = graphql(`
  mutation CreateUser($input: NewUser!) {
    createUser(input: $input) {
      id
    }
  }
`)

import { relative } from '../lib/downloads'
import { useMe, useStatus } from '../lib/hooks'
import { Avatar, AvatarPicker } from './Avatar'
import { ask, toast, toastError } from './feedback'
import { Invites } from './Invites'
import { type Key, type Overrides, PermissionEditor, override, setOnly, usePermissionDefaults, without } from './PermissionEditor'
import { Card, useSettings } from './SettingsKit'
import { Squircle } from './Squircle'
import { Badge, Button, Dialog, Field, Input, Segmented } from './ui'

type ManagedUser = User & { createdAt: number; lastSeen: number | null; overrides: Overrides }

/** How many settings someone has their own value for (libraries count once). */
const customCount = (o: Overrides) => new Set(Object.keys(o).map((k) => (k === 'libraries' ? 'allLibraries' : k))).size

function summary(p: Permissions, isAdmin: boolean, libraries: string[], downloads: boolean): string {
  if (isAdmin) return 'Can do everything'
  const seen = libraries.filter((l) => p.allLibraries || p.libraries.includes(l))
  const parts = [
    p.allLibraries ? 'All libraries' : seen.length === 0 ? 'No libraries' : seen.length <= 2 ? seen.join(', ') : `${seen.length} libraries`,
  ]
  if (downloads) {
    if (p.request) parts.push(p.autoApprove ? 'requests go straight through' : 'can request')
    if (p.manageRequests) parts.push('approves requests')
    if (p.manageShows) parts.push('manages shows')
    if (p.downloads) parts.push('downloads')
  }
  if (p.editMetadata) parts.push('fixes details')
  if (p.shareLinks && p.watchTogether) parts.push('shares public links')
  else if (!p.watchTogether) parts.push('can’t start watch parties')
  if (!p.clip) parts.push('can’t clip')
  else if (p.clipLinks) parts.push('shares public clips')
  if (p.offlineDownloads) parts.push('keeps offline copies')
  if (p.invite) parts.push('invites people')
  if (p.manageExtensions) parts.push('manages extensions')
  return parts.join(' · ')
}
export function People() {
  const me = useMe()
  const { data: users } = useQuery({
    queryKey: keys.users(),
    queryFn: async (): Promise<ManagedUser[]> => (await request(UsersQuery)).users.map((u) => ({ ...u, overrides: setOnly(u.overrides) })),
  })
  const { data: defaults } = usePermissionDefaults()
  const { data: settings } = useSettings()
  const [adding, setAdding] = useState(false)
  const [open, setOpen] = useState<number | null>(null)
  const libraries = settings?.libraries.map((l) => l.name) ?? []
  const downloads = !!useStatus().data?.server.downloads
  const person = users?.find((u) => u.id === open)

  return (
    <>
      <Card
        title="Users"
        aside={
          <Button variant="primary" onClick={() => setAdding(true)}>
            <Plus className="size-4" /> Add someone
          </Button>
        }
      >
        <div className="-mx-2 space-y-0.5">
          {users?.map((u) => {
            const custom = u.isAdmin ? 0 : customCount(u.overrides)
            return (
              <Squircle
                key={u.id}
                as="button"
                radius={12}
                onClick={() => setOpen(u.id)}
                className="group flex w-full items-center gap-3 px-2 py-2.5 text-left transition-colors hover:bg-hover"
              >
                <Avatar user={u} size={36} />
                <div className="min-w-0 flex-1">
                  <p className="flex items-center gap-2 truncate text-sm font-medium">
                    {u.username}
                    {u.id === me?.id && <span className="font-normal text-ink-3">you</span>}
                    {u.isAdmin && (
                      <Badge tone="strong">
                        <Crown className="size-3" /> Admin
                      </Badge>
                    )}
                  </p>
                  <p className="mt-0.5 truncate text-xs text-ink-3">{summary(u.permissions, u.isAdmin, libraries, downloads)}</p>
                </div>
                {custom > 0 && (
                  <Badge tone="live" title="Settings that differ from the defaults">
                    {custom} custom
                  </Badge>
                )}
                <span className="hidden w-24 shrink-0 text-right text-xs text-ink-3 sm:block">
                  {u.lastSeen ? relative(u.lastSeen) : 'Never signed in'}
                </span>
                <ChevronRight className="size-4 shrink-0 text-ink-3 transition-transform group-hover:translate-x-0.5" />
              </Squircle>
            )
          })}
        </div>
      </Card>

      <Invites people={users} />

      {defaults && users && (
        <Card title="Default permissions">
          <DefaultsEditor defaults={defaults} users={users} libraries={libraries} downloads={downloads} />
        </Card>
      )}

      {adding && (
        <AddPerson
          onClose={() => setAdding(false)}
          onAdded={(id) => {
            setAdding(false)
            setOpen(id)
          }}
        />
      )}
      {person && defaults && (
        <PersonDialog
          key={person.id}
          person={person}
          defaults={defaults}
          libraries={libraries}
          downloads={downloads}
          onClose={() => setOpen(null)}
        />
      )}
    </>
  )
}

function DefaultsEditor({
  defaults,
  users,
  libraries,
  downloads,
}: {
  defaults: Permissions
  users: ManagedUser[]
  libraries: string[]
  downloads: boolean
}) {
  const qc = useQueryClient()
  const save = useMutation({
    mutationFn: (next: Permissions) => request(SetDefaults, { permissions: next }),
    onMutate: (next) => qc.setQueryData(keys.permissionDefaults(), next),
    onError: (e) => (toastError(e), void qc.invalidateQueries({ queryKey: keys.permissionDefaults() })),
    onSettled: () => void qc.invalidateQueries({ queryKey: keys.users() }),
  })
  const members = users.filter((u) => !u.isAdmin)
  // How many people have their own setting, and so won't follow a change here.
  const differ = (keys: Key[]) => {
    const n = members.filter((u) => keys.some((k) => k in u.overrides)).length
    return n ? `${n} ${n === 1 ? 'person has' : 'people have'} their own setting` : undefined
  }
  return (
    <PermissionEditor
      value={defaults}
      libraries={libraries}
      downloads={downloads}
      onChange={(changes) => save.mutate({ ...defaults, ...changes })}
      note={differ}
    />
  )
}
function PersonDialog({
  person,
  defaults,
  libraries,
  downloads,
  onClose,
}: {
  person: ManagedUser
  defaults: Permissions
  libraries: string[]
  downloads: boolean
  onClose: () => void
}) {
  const me = useMe()
  const qc = useQueryClient()
  const self = person.id === me?.id
  const update = useMutation({
    mutationFn: (body: UserPatch) => request(UpdateUser, { id: person.id, input: body }),
    // Show the change at once; the server's answer replaces it.
    onMutate: (body: UserPatch) => {
      qc.setQueryData<ManagedUser[]>(keys.users(), (list) =>
        list?.map((u) => {
          if (u.id !== person.id) return u
          const overrides = body.permissions ?? u.overrides
          const isAdmin = body.isAdmin ?? u.isAdmin
          return {
            ...u,
            username: body.username ?? u.username,
            isAdmin,
            overrides,
            // Overrides never hold nulls here (see setOnly).
            permissions: isAdmin ? u.permissions : { ...defaults, ...(overrides as Partial<Permissions>) },
          }
        }),
      )
    },
    onError: toastError,
    onSettled: () => void qc.invalidateQueries({ queryKey: keys.users() }),
  })
  const remove = useMutation({
    mutationFn: () => request(DeleteUser, { id: person.id }),
    onSuccess: () => (onClose(), void qc.invalidateQueries({ queryKey: keys.users() })),
    onError: toastError,
  })
  const setOverrides = (o: Overrides) => update.mutate({ permissions: o })
  const custom = Object.keys(person.overrides).length > 0

  return (
    <Dialog onClose={onClose} width="max-w-xl" label={person.username}>
      <div className="flex flex-col gap-4 sm:flex-row sm:items-center">
        <AvatarPicker user={person} userId={person.id} size={64} />
      </div>
      <div className="mt-5 grid gap-4 sm:grid-cols-[1fr_auto] sm:items-end">
        <NameField person={person} onSave={(username) => update.mutate({ username })} />
        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Role</p>
          <Segmented
            value={person.isAdmin ? 'admin' : 'member'}
            onChange={async (v) => {
              const admin = v === 'admin'
              if (
                admin &&
                !(await ask({
                  title: `Make ${person.username} an admin?`,
                  body: 'Admins can do everything, including removing you.',
                  confirm: 'Make admin',
                }))
              )
                return
              update.mutate({ isAdmin: admin })
            }}
            options={[
              { value: 'member', label: 'Member' },
              { value: 'admin', label: <><Crown className="size-3.5" /> Admin</> },
            ]}
          />
        </div>
      </div>
      <p className="mt-2 text-xs text-ink-3">
        Joined {new Date(person.createdAt * 1000).toLocaleDateString(undefined, { dateStyle: 'medium' })}
        {' · '}
        {person.lastSeen ? `active ${relative(person.lastSeen)}` : 'hasn’t signed in yet'}
      </p>

      <div className="my-5 h-px bg-line" />

      {person.isAdmin ? (
        <Squircle radius={12} className="mb-4 flex items-center gap-3 bg-panel px-3 py-2.5 text-sm text-ink-2">
          <Crown className="size-4 shrink-0 text-ink" />
          Admins can do everything.
        </Squircle>
      ) : (
        <div className="mb-3 flex items-center gap-3">
          <p className="flex-1 text-xs text-ink-3">
            {custom ? 'Some settings are custom' : 'Follows the defaults'}
          </p>
          {custom && (
            <Button size="sm" variant="plain" onClick={() => setOverrides({})}>
              <RotateCcw className="size-3.5" /> Reset all
            </Button>
          )}
        </div>
      )}
      <div className="pl-3">
        <PermissionEditor
          value={person.permissions}
          defaults={defaults}
          overrides={person.isAdmin ? undefined : person.overrides}
          libraries={libraries}
          downloads={downloads}
          disabled={person.isAdmin}
          onChange={(changes) => setOverrides(override(person.overrides, defaults, changes))}
          onReset={(keys) => setOverrides(without(person.overrides, keys))}
        />
      </div>

      <div className="my-5 h-px bg-line" />
      <PasswordReset person={person} self={self} />
      <div className="mt-5 flex items-center justify-between gap-2">
        {!self ? (
          <Button
            variant="danger"
            onClick={async () =>
              (await ask({ title: `Remove ${person.username}?`, body: 'Their watch history and requests go too.', confirm: 'Remove', danger: true })) &&
              remove.mutate()
            }
          >
            <Trash2 className="size-4" /> Remove {person.username}
          </Button>
        ) : (
          <span />
        )}
        <Button variant="primary" onClick={onClose}>
          Done
        </Button>
      </div>
    </Dialog>
  )
}

function NameField({ person, onSave }: { person: ManagedUser; onSave: (name: string) => void }) {
  const [name, setName] = useState(person.username)
  useEffect(() => setName(person.username), [person.username])
  const commit = () => {
    const n = name.trim()
    if (n && n !== person.username) onSave(n)
    else setName(person.username)
  }
  return (
    <Field label="Username">
      <Input value={name} onChange={(e) => setName(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === 'Enter' && commit()} />
    </Field>
  )
}

function PasswordReset({ person, self }: { person: ManagedUser; self: boolean }) {
  const [open, setOpen] = useState(false)
  const [password, setPassword] = useState('')
  const save = useMutation({
    mutationFn: () => request(UpdateUser, { id: person.id, input: { password } }),
    onSuccess: () => {
      setOpen(false)
      setPassword('')
      toast({ title: 'Password changed', body: self ? undefined : `${person.username} has been signed out everywhere.`, tone: 'ok' })
    },
    onError: toastError,
  })
  if (!open)
    return (
      <Button size="sm" variant="plain" onClick={() => setOpen(true)}>
        <KeyRound className="size-3.5" /> Set a new password
      </Button>
    )
  return (
    <div className="flex items-end gap-2">
      <div className="flex-1">
        <Field label={`New password for ${person.username}`}>
          <Input autoFocus type="text" value={password} onChange={(e) => setPassword(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && password && save.mutate()} />
        </Field>
      </div>
      <Button variant="plain" onClick={() => (setOpen(false), setPassword(''))}>
        Cancel
      </Button>
      <Button variant="primary" disabled={!password || save.isPending} onClick={() => save.mutate()}>
        Save
      </Button>
    </div>
  )
}

function AddPerson({ onClose, onAdded }: { onClose: () => void; onAdded: (id: number) => void }) {
  const qc = useQueryClient()
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [isAdmin, setIsAdmin] = useState(false)
  const create = useMutation({
    mutationFn: async () => (await request(CreateUser, { input: { username, password, isAdmin } })).createUser,
    onSuccess: async ({ id }) => {
      await qc.invalidateQueries({ queryKey: keys.users() })
      onAdded(id)
    },
  })
  return (
    <Dialog onClose={onClose}>
      <p className="text-[15px] font-medium">Add someone</p>
      <form
        className="mt-5 space-y-4"
        onSubmit={(e) => {
          e.preventDefault()
          if (username && password) create.mutate()
        }}
      >
        <Field label="Username">
          <Input autoFocus value={username} onChange={(e) => setUsername(e.target.value)} />
        </Field>
        <Field label="Password">
          <Input type="text" value={password} onChange={(e) => setPassword(e.target.value)} />
        </Field>
        <div>
          <p className="mb-1.5 text-[13px] text-ink-2">Role</p>
          <Segmented
            value={isAdmin ? 'admin' : 'member'}
            onChange={(v) => setIsAdmin(v === 'admin')}
            options={[
              { value: 'member', label: 'Member' },
              { value: 'admin', label: <><Crown className="size-3.5" /> Admin</> },
            ]}
          />
        </div>
        {create.error && <p className="text-sm text-danger">{(create.error as Error).message}</p>}
        <div className="flex justify-end gap-2 pt-2">
          <Button type="button" variant="plain" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!username || !password || create.isPending}>
            Add
          </Button>
        </div>
      </form>
    </Dialog>
  )
}
/** Your own picture, in Settings → Account. */
export function Profile() {
  const me = useMe()
  if (!me) return null
  return (
    <Card title="Profile">
      <AvatarPicker user={me} />
    </Card>
  )
}
