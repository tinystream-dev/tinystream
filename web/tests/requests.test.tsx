// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { RequestsPage, requestsQuery } from '../src/routes/requests'

const realFetch = globalThis.fetch

afterEach(() => {
  globalThis.fetch = realFetch
})

function makeClient() {
  const client = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        retryOnMount: false,
      },
    },
  })
  client.setQueryData(['auth'], {
    server: {
      setupRequired: false,
      clips: false,
      subtitles: false,
      downloads: true,
      sources: true,
      smtp: false,
      email: false,
      publicUrl: null,
    },
    viewer: {
      id: 1,
      username: 'alice',
      avatar: null,
      permissions: {
        manageShows: false,
        manageRequests: false,
        request: false,
        clip: false,
      },
    },
  })
  return client
}

function renderRequests(client: QueryClient) {
  return renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <RequestsPage />
    </QueryClientProvider>,
  )
}

const sampleRequest = {
  id: 42,
  user: { id: 1, username: 'alice', avatar: null },
  name: 'Andor',
  kind: 'SHOW',
  year: 2022,
  poster: null,
  library: 'Shows',
  state: 'PENDING',
  title: null,
  note: null,
  createdAt: new Date().toISOString(),
  have: null,
  aired: null,
}

test('shows a load error with Retry after a failed initial fetch, recovers on retry, and keeps cached rows on a failed refresh', async () => {
  const client = makeClient()

  // Initial state with no data and no error renders the loading skeleton.
  const initialHtml = renderRequests(client)
  expect(initialHtml).not.toContain('Couldn’t load requests')
  expect(initialHtml).not.toContain('Andor')

  // First fetch fails.
  let calls = 0
  globalThis.fetch = (async () => {
    calls += 1
    if (calls === 1) {
      return new Response(JSON.stringify({ errors: [{ message: 'requests backend unavailable', extensions: { code: 'INTERNAL' } }] }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    }
    if (calls === 2) {
      return new Response(JSON.stringify({ data: { requests: [sampleRequest] } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    }
    return new Response(JSON.stringify({ errors: [{ message: 'refresh timed out', extensions: { code: 'INTERNAL' } }] }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    })
  }) as unknown as typeof fetch

  await expect(client.fetchQuery(requestsQuery)).rejects.toThrow('requests backend unavailable')

  const failedHtml = renderRequests(client)
  expect(failedHtml).toContain('Couldn’t load requests')
  expect(failedHtml).toContain('requests backend unavailable')
  expect(failedHtml).toContain('Retry')

  // Retry succeeds.
  await client.fetchQuery(requestsQuery)
  const loadedHtml = renderRequests(client)
  expect(loadedHtml).toContain('Andor')
  expect(loadedHtml).not.toContain('Couldn’t load requests')
  expect(loadedHtml).not.toContain('Couldn’t refresh requests')

  // Subsequent refresh fails while cached data exists.
  await expect(client.fetchQuery(requestsQuery)).rejects.toThrow('refresh timed out')
  const staleHtml = renderRequests(client)
  expect(staleHtml).toContain('Andor')
  expect(staleHtml).toContain('role="alert"')
  expect(staleHtml).toContain('Couldn’t refresh requests')
  expect(staleHtml).toContain('refresh timed out')
  expect(staleHtml).toContain('Retry')

  client.clear()
})
