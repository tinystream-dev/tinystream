// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, setSystemTime, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { CalendarPage, calendarWeek } from '../src/routes/calendar'

afterEach(() => {
  setSystemTime()
})

test('week anchor refreshes when Sunday rolls past midnight into Monday', () => {
  const sundayNight = new Date(2026, 4, 10, 23, 59, 59)
  const mondayMorning = new Date(2026, 4, 11, 0, 0, 1)

  const before = calendarWeek(sundayNight.getTime(), 0)
  const after = calendarWeek(mondayMorning.getTime(), 0)

  expect(before.start.getFullYear()).toBe(2026)
  expect(before.start.getMonth()).toBe(4)
  expect(before.start.getDate()).toBe(4)
  expect(before.end.getDate()).toBe(11)

  expect(after.start.getFullYear()).toBe(2026)
  expect(after.start.getMonth()).toBe(4)
  expect(after.start.getDate()).toBe(11)
  expect(after.end.getDate()).toBe(18)
  expect(after.days[0].getDate()).toBe(11)
  expect(after.range).not.toBe(before.range)

  const client = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  const mondayEpisode = {
    seriesId: 7,
    show: 'Monday Show',
    season: 1,
    episode: 2,
    name: 'Fresh Week',
    airAt: Math.floor(new Date(2026, 4, 11, 12, 0, 0).getTime() / 1000),
    poster: null,
    backdrop: null,
    backdropTint: null,
    monitor: 'ALL' as const,
    state: 'WANTED' as const,
    title: null,
    video: null,
    download: null,
  }
  client.setQueryData(['calendar', before.start.getTime()], [])
  client.setQueryData(['calendar', after.start.getTime()], [mondayEpisode])
  client.setQueryData(['calendar', 'next'], [])

  setSystemTime(sundayNight)
  const sundayHtml = renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <CalendarPage />
    </QueryClientProvider>,
  )
  expect(sundayHtml).toContain(before.range)
  expect(sundayHtml).not.toContain('Fresh Week')

  setSystemTime(mondayMorning)
  const mondayHtml = renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <CalendarPage />
    </QueryClientProvider>,
  )
  expect(mondayHtml).toContain(after.range)
  expect(mondayHtml).toContain('Fresh Week')
  client.clear()
})
