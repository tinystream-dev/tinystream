// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link2 } from 'lucide-react'
import { graphql } from '../gql'
import { ApiError, request } from '../lib/api'
import { Card } from './SettingsKit'
import { Button } from './ui'

const LinkedAccountsQuery = graphql(`
  query LinkedAccounts {
    linkedAccounts {
      extension
      extensionName
      identity
      linkedAt
    }
  }
`)

const UnlinkAccount = graphql(`
  mutation UnlinkAccount($extension: String!) {
    unlinkAccount(extension: $extension)
  }
`)

export function LinkedAccounts() {
  const qc = useQueryClient()
  const { data } = useQuery({ queryKey: ['linked-accounts'], queryFn: async () => (await request(LinkedAccountsQuery)).linkedAccounts })
  const unlink = useMutation({
    mutationFn: (extension: string) => request(UnlinkAccount, { extension }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['linked-accounts'] }),
  })
  if (!data?.length) return null
  const date = (s: number) => new Date(s * 1000).toLocaleDateString(undefined, { dateStyle: 'medium' })

  return (
    <Card title="Linked accounts" description="Accounts elsewhere that extensions connected to yours.">
      <div className="-mx-2 space-y-0.5">
        {data.map((a) => (
          <div key={a.extension} className="flex items-center gap-3 rounded-xl px-2 py-2 hover:bg-hover">
            <Link2 className="size-4 text-ink-3" />
            <div className="min-w-0 flex-1">
              <p className="text-sm">{a.identity}</p>
              <p className="text-xs text-ink-3">
                {a.extensionName}, linked {date(a.linkedAt)}
              </p>
              {unlink.isError && unlink.variables === a.extension && (
                <p role="alert" className="mt-1 text-sm text-danger">
                  Couldn’t unlink this account. {unlink.error instanceof ApiError ? unlink.error.message : 'Check your connection and try again.'}
                </p>
              )}
            </div>
            <Button variant="plain" disabled={unlink.isPending} onClick={() => unlink.mutate(a.extension)}>
              Unlink
            </Button>
          </div>
        ))}
      </div>
    </Card>
  )
}
