// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Plus, RotateCcw, SlidersHorizontal, Trash2 } from 'lucide-react'
import { useEffect, useReducer, useState } from 'react'
import { graphql } from '../gql'
import type { CreateInviteMutationVariables } from '../gql/graphql'
import { librariesQuery, request } from '../lib/api'
import { relative } from '../lib/downloads'
import { useEmailOn, useMe, useOrigin, useStatus } from '../lib/hooks'
import { ask, toastError } from './feedback'
import { Copyable } from './MusicSettings'
import { type Overrides, PermissionEditor, override, setOnly, usePermissionDefaults, without } from './PermissionEditor'
import { Card } from './SettingsKit'
import { Squircle } from './Squircle'
import { Button, Dialog, Field, IconButton, Input, Select } from './ui'

const InvitesQuery = graphql(`
  query Invites {
    invites {
      id
      label
      createdBy
      expiresAt
      maxUses
      uses
      revoked
      scope {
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

const CreateInvite = graphql(`
  mutation CreateInvite($label: String!, $maxUses: Int!, $expiresInHours: Int!, $email: String, $scope: PermissionOverridesInput) {
    createInvite(label: $label, maxUses: $maxUses, expiresInHours: $expiresInHours, email: $email, scope: $scope) {
      link
    }
  }
`)

const RevokeInvite = graphql(`
  mutation RevokeInvite($id: Int!) {
    revokeInvite(id: $id)
  }
`)

const LIFETIMES = [
  { value: '24', label: '1 day' },
  { value: '168', label: '1 week' },
  { value: '720', label: '30 days' },
  { value: '8760', label: '1 year' },
]
const MAX_TIMEOUT = 2_147_483_647

/**
 * Links people make their own account with: everyone's in Settings → Users, or your own in
 * Account when you can invite without being an admin (pass `people` to name who made each).
 */
export function Invites({ people }: { people?: { id: number; username: string }[] }) {
  const me = useMe()
  const qc = useQueryClient()
  const { data } = useQuery({ queryKey: ['invites'], queryFn: async () => (await request(InvitesQuery)).invites })
  const [adding, setAdding] = useState(false)
  const [expiryCheck, checkExpiry] = useReducer((count: number) => count + 1, 0)
  const revoke = useMutation({
    mutationFn: (id: number) => request(RevokeInvite, { id }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['invites'] }),
    onError: toastError,
  })
  // Used up, expired and revoked links are of no use to anyone; the people they let in are in Users.
  const now = Date.now()
  const live = data?.filter((i) => !i.revoked && i.uses < i.maxUses && i.expiresAt * 1000 > now)
  const nextExpiry = live?.reduce((soonest, i) => Math.min(soonest, i.expiresAt * 1000), Infinity) ?? Infinity
  useEffect(() => {
    if (nextExpiry === Infinity) return
    const timer = setTimeout(checkExpiry, Math.max(0, Math.min(nextExpiry - Date.now(), MAX_TIMEOUT)))
    const onVisible = () => {
      if (document.visibilityState === 'visible') checkExpiry()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [nextExpiry, expiryCheck])
  return (
    <>
      <Card
        title="Invite links"
        description={
          me?.isAdmin
            ? 'Send someone a link and they make their own account, with the default permissions or ones you pick.'
            : 'Send someone a link and they make their own account. You can give them as much as you have yourself.'
        }
        aside={
          <Button onClick={() => setAdding(true)}>
            <Plus className="size-4" /> New link
          </Button>
        }
      >
        <div className="-mx-2 space-y-0.5">
          {live?.length === 0 && <p className="px-2 text-sm text-ink-3">No invite links.</p>}
          {live?.map((i) => (
            <div key={i.id} className="flex items-center gap-3 rounded-xl px-2 py-2 hover:bg-hover">
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm">{i.label}</p>
                <p className="text-xs text-ink-3">
                  {i.uses} of {i.maxUses} used · expires {relative(i.expiresAt, now)}
                  {Object.keys(setOnly(i.scope)).length > 0 && ' · own permissions'}
                  {people && i.createdBy !== me?.id && ` · by ${people.find((p) => p.id === i.createdBy)?.username ?? 'someone who left'}`}
                </p>
              </div>
              <IconButton
                label="Revoke"
                onClick={async () =>
                  (await ask({ title: `Revoke “${i.label}”?`, body: 'The link stops working. Accounts made with it stay.', confirm: 'Revoke', danger: true })) &&
                  revoke.mutate(i.id)
                }
              >
                <Trash2 className="size-4" />
              </IconButton>
            </div>
          ))}
        </div>
      </Card>

      {adding && <NewInvite onClose={() => setAdding(false)} />}
    </>
  )
}

function NewInvite({ onClose }: { onClose: () => void }) {
  const qc = useQueryClient()
  const [label, setLabel] = useState('')
  const [uses, setUses] = useState('5')
  const [lifetime, setLifetime] = useState('168')
  const [email, setEmail] = useState('')
  const [scope, setScope] = useState<Overrides>({})
  const [picking, setPicking] = useState(false)
  const { data: defaults } = usePermissionDefaults()
  const { data: libraries } = useQuery(librariesQuery)
  const me = useMe()
  const downloads = !!useStatus().data?.server.downloads
  const emailOn = useEmailOn()
  const origin = useOrigin()
  const maxUses = Number(uses)
  const valid = !!label.trim() && Number.isInteger(maxUses) && maxUses >= 1 && maxUses <= 1000
  const create = useMutation({
    mutationFn: async (input: CreateInviteMutationVariables) => {
      const { createInvite } = await request(CreateInvite, input)
      return { link: `${origin}${createInvite.link}`, label: input.label, email: input.email }
    },
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['invites'] }),
  })
  const invite = create.data
  return (
    <Dialog onClose={onClose} width={picking ? 'max-w-xl' : undefined}>
      <p className="text-[15px] font-medium">{invite ? `Invite link for ${invite.label}` : 'New invite link'}</p>
      {invite ? (
        <>
          <Squircle radius={12} edge className="mt-5 space-y-1.5 bg-panel p-4">
            <Copyable label="Link" value={invite.link} />
            <p className="pt-2 text-xs text-ink-3">
              {invite.email ? `It’s on its way to ${invite.email}. ` : ''}This is the only time the link is shown.
            </p>
          </Squircle>
          <div className="flex justify-end pt-6">
            <Button variant="primary" onClick={onClose}>
              Done
            </Button>
          </div>
        </>
      ) : (
        <form
          className="mt-5 space-y-4"
          onSubmit={(e) => {
            e.preventDefault()
            if (valid && !create.isPending) {
              create.mutate({ label: label.trim(), maxUses, expiresInHours: Number(lifetime), email: email.trim() || null, scope })
            }
          }}
        >
          <Field label="Name">
            <Input autoFocus maxLength={64} value={label} onChange={(e) => setLabel(e.target.value)} placeholder="Who it’s for, e.g. Family" />
          </Field>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Accounts">
              <Input type="number" min={1} max={1000} step={1} value={uses} onChange={(e) => setUses(e.target.value)} />
            </Field>
            <Field label="Expires after">
              <Select value={lifetime} onChange={setLifetime} options={LIFETIMES} />
            </Field>
          </div>
          {emailOn && (
            <Field label="Email it to" hint="Optional; the address isn’t kept">
              <Input type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="someone@example.com" />
            </Field>
          )}
          {defaults && (
            <div>
              <div className="flex items-center gap-3">
                <p className="flex-1 text-[13px] text-ink-2">
                  Permissions
                  <span className="ml-2 text-xs text-ink-3">{Object.keys(scope).length ? 'Some settings are custom' : 'The defaults'}</span>
                </p>
                {picking ? (
                  Object.keys(scope).length > 0 && (
                    <Button type="button" size="sm" variant="plain" onClick={() => setScope({})}>
                      <RotateCcw className="size-3.5" /> Reset all
                    </Button>
                  )
                ) : (
                  <Button type="button" size="sm" variant="plain" onClick={() => setPicking(true)}>
                    <SlidersHorizontal className="size-3.5" /> Choose
                  </Button>
                )}
              </div>
              {picking && (
                <div className="mt-3 pl-3">
                  <PermissionEditor
                    value={{ ...defaults, ...(scope as Partial<typeof defaults>) }}
                    defaults={defaults}
                    overrides={scope}
                    libraries={libraries?.map((l) => l.name) ?? []}
                    ceiling={me?.isAdmin ? undefined : me?.permissions}
                    downloads={downloads}
                    onChange={(changes) => setScope(override(scope, defaults, changes))}
                    onReset={(keys) => setScope(without(scope, keys))}
                  />
                </div>
              )}
            </div>
          )}
          <p className="text-xs text-ink-3">The link will point to {origin.replace(/^https?:\/\//, '')}.</p>
          {create.error && <p className="text-sm text-danger">{(create.error as Error).message}</p>}
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="plain" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!valid || create.isPending}>
              {email.trim() ? 'Create and send' : 'Create'}
            </Button>
          </div>
        </form>
      )}
    </Dialog>
  )
}
