// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { type Download, type EngineOverview } from '../src/lib/api'
import { Route } from '../src/routes/downloads'

const DownloadsPage = Route.options.component!

const engine: EngineOverview = {
  version: '2.0',
  downloadRate: 0,
  uploadRate: 0,
  active: 0,
  killSwitch: null,
  listening: null,
  listenError: null,
  slowHours: false,
  downloadPath: '/downloads',
}

function client(downloads?: Download[]) {
  // Static rendering remounts the observer. Keep the error an already-mounted page would see.
  const qc = new QueryClient({ defaultOptions: { queries: { retryOnMount: false } } })
  qc.setQueryData(['engine'], engine)
  if (downloads) qc.setQueryData(['downloads'], downloads)
  return qc
}

function render(qc: QueryClient) {
  return renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <DownloadsPage />
    </QueryClientProvider>,
  )
}

async function failDownloads(qc: QueryClient) {
  await expect(qc.fetchQuery({
    queryKey: ['downloads'],
    queryFn: () => Promise.reject(new Error('Network failed')),
    retry: 2,
    retryDelay: 0,
  })).rejects.toThrow('Network failed')
}

test('shows a retry after the initial downloads query exhausts its retries', async () => {
  const qc = client()
  const pending = render(qc)
  expect(pending).not.toContain('Retry')
  expect(pending).not.toContain('No downloads yet')

  await failDownloads(qc)
  const failed = render(qc)
  expect(failed).toContain('Couldn’t load downloads')
  expect(failed).toContain('Retry</button>')
  expect(failed).not.toContain('No downloads yet')
})

test('shows the empty state after a successful downloads query', async () => {
  const qc = client()
  await qc.fetchQuery({ queryKey: ['downloads'], queryFn: () => [] })

  const html = render(qc)
  expect(html).toContain('No downloads yet')
  expect(html).not.toContain('Retry')
})

test('keeps cached downloads visible when a background refresh fails', async () => {
  const show: Download = {
    id: 1,
    category: 'EPISODES',
    name: 'Cached torrent',
    seriesId: null,
    seriesName: null,
    title: null,
    poster: null,
    episodes: [],
    source: null,
    size: null,
    savePath: '/downloads',
    state: 'DONE',
    importState: 'DONE',
    importError: null,
    importMode: null,
    error: null,
    addedAt: 1,
    finishedAt: 2,
    importedAt: 3,
    requestedBy: null,
    live: null,
    seedGoal: { ratio: null, seconds: null },
  }
  const qc = client([show])

  await failDownloads(qc)
  const html = render(qc)
  expect(html).toContain('Cached torrent')
  expect(html).not.toContain('Retry')
})
