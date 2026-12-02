// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { createFileRoute, useNavigate } from '@tanstack/react-router'
import { useEffect, useState } from 'react'
import { Frame } from '../components/Login'
import { Button } from '../components/ui'
import { graphql } from '../gql'
import { request } from '../lib/api'
import { useMe } from '../lib/hooks'

export const Route = createFileRoute('/link')({ component: LinkPage })

const AccountLinkQuery = graphql(`
  query AccountLink($code: String!) {
    accountLink(code: $code) {
      extensionName
      identity
      can
    }
  }
`)

const ConfirmAccountLink = graphql(`
  mutation ConfirmAccountLink($code: String!) {
    confirmAccountLink(code: $code) {
      extension
    }
  }
`)

const DOES: Record<string, string> = { request: 'ask for shows and movies', invite: 'make invites' }

function powers(can: string[]) {
  const does = can.map((c) => DOES[c]).filter(Boolean)
  if (does.length === 0) return ''
  const list = does.length === 1 ? does[0] : `${does.slice(0, -1).join(', ')} and ${does.at(-1)}`
  return ` It will be able to ${list} as you, within your permissions.`
}

/** /link#code, from an extension: the code stays in the fragment, like an invite's. */
function LinkPage() {
  const me = useMe()
  const qc = useQueryClient()
  const navigate = useNavigate()
  const [code, setCode] = useState<string | null>(null)
  useEffect(() => {
    const read = () => setCode(location.hash.slice(1))
    read()
    window.addEventListener('hashchange', read)
    return () => window.removeEventListener('hashchange', read)
  }, [])
  const { data, isPending } = useQuery({
    queryKey: ['account-link', code],
    queryFn: async () => (await request(AccountLinkQuery, { code: code! })).accountLink,
    enabled: !!code,
    retry: false,
  })
  const confirm = useMutation({
    mutationFn: () => request(ConfirmAccountLink, { code: code! }),
    onSuccess: () => {
      history.replaceState(history.state, '', location.pathname)
      void qc.invalidateQueries({ queryKey: ['linked-accounts'] })
    },
  })

  const home = () => void navigate({ to: '/' })

  if (code === null || (code && isPending)) return null

  if (confirm.isSuccess)
    return (
      <Frame title="Linked" subtitle={`${data?.identity} is linked to ${me?.username}. You can close this page.`}>
        <Button variant="primary" size="lg" className="w-full" onClick={home}>
          Go home
        </Button>
      </Frame>
    )

  if (!data)
    return (
      <Frame title="This link doesn’t work anymore" subtitle="Links work once, for 10 minutes. Ask for a new one where you got it.">
        <Button variant="primary" size="lg" className="w-full" onClick={home}>
          Go home
        </Button>
      </Frame>
    )

  return (
    <Frame
      title={`Link ${data.identity}?`}
      subtitle={`${data.extensionName} wants to link ${data.identity} to your account, ${me?.username}.${powers(data.can)}`}
    >
      {confirm.error && <p className="mb-3 text-sm text-danger">{(confirm.error as Error).message}</p>}
      <Button variant="primary" size="lg" className="w-full" disabled={confirm.isPending} onClick={() => confirm.mutate()}>
        Link
      </Button>
      <div className="mt-3 flex justify-center">
        <Button variant="plain" onClick={home}>
          Cancel
        </Button>
      </div>
    </Frame>
  )
}
