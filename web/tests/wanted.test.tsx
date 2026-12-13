// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { QueryClient, QueryClientProvider, QueryObserver } from '@tanstack/react-query'
import type { ReactElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { WantedError, WantedPage } from '../src/routes/wanted'

const SAMPLE_ENTRY = {
  seriesId: 42,
  title: null,
  show: 'Severance',
  season: 2,
  episode: 1,
  name: 'Hello, Ms. Cobel',
  airAt: null,
  aired: true,
  state: 'MISSING' as const,
  attempts: 1,
  searchedAt: null,
  nextSearch: null,
}

function renderWanted(client: QueryClient) {
  return renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <WantedPage />
    </QueryClientProvider>,
  )
}

function findButton(node: unknown): ReactElement<{ onClick?: () => void; disabled?: boolean }> | null {
  if (!node || typeof node !== 'object') return null
  if (Array.isArray(node)) {
    for (const child of node) {
      const found = findButton(child)
      if (found) return found
    }
    return null
  }
  const el = node as ReactElement<{ children?: unknown; onClick?: () => void; disabled?: boolean }>
  if (typeof el.props?.onClick === 'function') return el
  return findButton(el.props?.children)
}

test('WantedPage renders skeleton while initial query is pending', () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  const html = renderWanted(client)
  expect(html).toContain('class="bone ')
  expect(html).not.toContain("Couldn&#x27;t load wanted episodes")
  client.clear()
})

test('WantedPage renders an actionable error after initial failure, retries into rows, and preserves rows on background refresh failure', async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false, staleTime: Infinity } } })
  let attempt = 0
  const observer = new QueryObserver(client, {
    queryKey: ['wanted'],
    queryFn: async () => {
      attempt += 1
      if (attempt === 1) throw new Error('Network unavailable')
      if (attempt === 2) return [SAMPLE_ENTRY]
      throw new Error('Temporary outage')
    },
  })
  const stop = observer.subscribe(() => {})

  // 1. Initial failure -> terminal error with Retry control instead of skeleton.
  await observer.refetch()
  expect(observer.getCurrentResult().isError).toBe(true)
  const failedHtml = renderWanted(client)
  expect(failedHtml).toContain("Couldn&#x27;t load wanted episodes")
  expect(failedHtml).toContain('Network unavailable')
  expect(failedHtml).toContain('Retry')
  expect(failedHtml).not.toContain('class="bone ')

  // 2. Clicking Retry triggers refetch and loads the list without navigation.
  let retried = false
  const errorTree = WantedError({
    error: observer.getCurrentResult().error,
    isFetching: false,
    onRetry: () => {
      retried = true
    },
  })
  const retryButton = findButton(errorTree)
  expect(retryButton).not.toBeNull()
  retryButton?.props.onClick?.()
  expect(retried).toBe(true)

  await observer.refetch()
  const loadedHtml = renderWanted(client)
  expect(loadedHtml).toContain('Severance')
  expect(loadedHtml).toContain('Hello, Ms. Cobel')
  expect(loadedHtml).not.toContain("Couldn&#x27;t load wanted episodes")

  // 3. Failed background refresh preserves previously loaded rows.
  await observer.refetch()
  expect(observer.getCurrentResult().isError).toBe(true)
  const preservedHtml = renderWanted(client)
  expect(preservedHtml).toContain('Severance')
  expect(preservedHtml).toContain('Hello, Ms. Cobel')
  expect(preservedHtml).not.toContain("Couldn&#x27;t load wanted episodes")
  expect(preservedHtml).not.toContain('class="bone ')

  stop()
  client.clear()
})
