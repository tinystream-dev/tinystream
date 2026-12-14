// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import type { MusicTrack } from '../src/music/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { TrackList } = await import('../src/music/components')

test.each([true, false])('each track has a named, focusable playback button (track numbers: %s)', (numbers) => {
  const tracks = [
    { id: 1, title: 'Run', artist: 'Band', artists: [], duration: 100, codec: 'mp3', starred: false },
    { id: 2, title: 'Walk', artist: 'Band', artists: [], duration: 90, codec: 'mp3', starred: false },
  ] as MusicTrack[]
  const html = renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <TrackList tracks={tracks} numbers={numbers} onRemove={() => {}} />
    </QueryClientProvider>,
  )
  expect(html).toMatch(/<button type="button" aria-label="Play Run"[^>]*focus-visible:outline-2[^>]*>/)
  expect(html).toMatch(/<button type="button" aria-label="Play Walk"[^>]*focus-visible:outline-2[^>]*>/)
  expect(html).toMatch(/<button[^>]*aria-label="Star"/)
  expect(html).toMatch(/<button[^>]*aria-label="Remove from the playlist"/)
})
