// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { ApiError } from '../src/lib/api'
import { clipRenderFailure } from '../src/lib/clips'

const evicted = { state: 'EVICTED', source: { status: 'OK' }, canManage: false } as const

test('a failed attempt to restore an evicted clip displays a retryable error', () => {
  expect(clipRenderFailure(evicted, null)).toBeNull()
  expect(clipRenderFailure(evicted, new TypeError('Network error'))).toEqual({ message: 'The render could not be started.', retry: true })
  expect(clipRenderFailure({ ...evicted, state: 'QUEUED' }, null)).toBeNull()
})

test('an evicted clip with an unavailable source displays a permanent failure', () => {
  expect(clipRenderFailure({ ...evicted, source: { status: 'GONE' } }, null)).toEqual({
    message: 'The source video is no longer available.',
    retry: false,
  })
  expect(clipRenderFailure(evicted, new ApiError('CONFLICT', 'The source was removed.'))).toEqual({
    message: 'The source was removed.',
    retry: false,
  })
})
