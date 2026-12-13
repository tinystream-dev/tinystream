// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { startOfDay } from '../src/lib/downloads'
import { CalendarPage } from '../src/routes/calendar'

const DAY = 86_400_000

function currentWeekStartMs(offset = 0) {
  const s = startOfDay(new Date())
  s.setDate(s.getDate() - ((s.getDay() + 6) % 7))
  return s.getTime() + offset * 7 * DAY
}

function renderCalendar(client: QueryClient, initialOffset = 0) {
  return renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <CalendarPage initialOffset={initialOffset} />
    </QueryClientProvider>,
  )
}

const NEXT_MONTH_ENTRY = {
  seriesId: 1,
  show: 'Severance',
  season: 2,
  episode: 5,
  name: 'Trojan’s Horse',
  airAt: Math.floor(Date.now() / 1000) + 21 * 86_400,
  poster: null,
  backdrop: null,
  backdropTint: null,
  monitor: 'ALL' as const,
  state: 'WANTED' as const,
  title: null,
  video: null,
  download: null,
}

test('empty previous week shows a visible message even when the upcoming query has entries', () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  client.setQueryData(['calendar', currentWeekStartMs(-1)], [])
  client.setQueryData(['calendar', 'next'], [NEXT_MONTH_ENTRY])

  const html = renderCalendar(client, -1)
  expect(html).toContain('Nothing scheduled this week')
  expect(html).not.toContain('hidden md:block')
  expect(html).not.toContain('Up next')
  client.clear()
})

test('empty week with no upcoming episodes shows Nothing on the schedule', () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  client.setQueryData(['calendar', currentWeekStartMs(0)], [])
  client.setQueryData(['calendar', 'next'], [])

  const html = renderCalendar(client, 0)
  expect(html).toContain('Nothing on the schedule')
  client.clear()
})

test('loading and error states are distinct from an empty week', async () => {
  const loadingClient = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  const loadingHtml = renderCalendar(loadingClient, 0)
  expect(loadingHtml).toContain('aria-label="Loading schedule"')
  expect(loadingHtml).not.toContain('Nothing scheduled this week')
  expect(loadingHtml).not.toContain('Nothing on the schedule')
  expect(loadingHtml).not.toContain("Couldn&#x27;t load the schedule")
  loadingClient.clear()

  const errorClient = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  await errorClient
    .fetchQuery({
      queryKey: ['calendar', currentWeekStartMs(0)],
      queryFn: async () => {
        throw new Error('Calendar backend unreachable')
      },
    })
    .catch(() => {})
  const errorHtml = renderCalendar(errorClient, 0)
  expect(errorHtml).toContain("Couldn&#x27;t load the schedule")
  expect(errorHtml).toContain('Calendar backend unreachable')
  expect(errorHtml).toContain('Retry')
  expect(errorHtml).not.toContain('aria-label="Loading schedule"')
  expect(errorHtml).not.toContain('Nothing scheduled this week')
  errorClient.clear()
})
