// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import * as feedback from '../src/components/feedback'
import { loadSubtitle } from '../src/player/loadSubtitle'

mock.module('../../assets/fonts/NotoSans-Regular.ttf?url', () => ({ default: '/font.ttf' }))
const { SubtitleRenderer } = await import('../src/player/subtitles')

const original = globalThis.window
afterEach(() => {
  mock.restore()
  globalThis.window = original
})

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

test('a failed subtitle request keeps the active track until retry succeeds', async () => {
  const toast = spyOn(feedback, 'toast').mockReturnValue(1)
  const show = mock(async (_id: string | null) => {}).mockRejectedValueOnce(new Error('503'))
  const commit = mock()
  const cancel = loadSubtitle({ show }, 'B', commit)
  await settle()
  expect(commit).not.toHaveBeenCalled()
  expect(toast.mock.calls[0][0].body).toBe('503')
  await toast.mock.calls[0][0].action!.run()
  expect(show.mock.calls).toEqual([['B'], ['B']])
  expect(commit).toHaveBeenCalledTimes(1)
  cancel()
})

test('rapid A to B to C only commits C, even if B finishes last', async () => {
  const toast = spyOn(feedback, 'toast').mockReturnValue(1)
  const slow = Promise.withResolvers<void>()
  const show = (id: string | null) => id === 'B' ? slow.promise : Promise.resolve()
  const applied = ['A']
  const cancelB = loadSubtitle({ show }, 'B', () => applied.push('B'))
  cancelB()
  loadSubtitle({ show }, 'C', () => applied.push('C'))
  await settle()
  slow.resolve()
  await settle()
  expect(applied).toEqual(['A', 'C'])
  expect(toast).not.toHaveBeenCalled()
})

test('a repeated request waits for the worker and a failed switch can be retried', async () => {
  globalThis.window = { matchMedia: () => ({ matches: true }) } as never
  const renderer = new SubtitleRenderer({} as HTMLVideoElement, '', [])
  const pending = Promise.withResolvers<void>()
  const apply = mock(async () => {}).mockResolvedValueOnce(undefined).mockReturnValueOnce(pending.promise)
  Object.assign(renderer, { started: true, load: async () => ({ type: 'track', script: new Uint8Array() }), apply })
  await renderer.show('A')
  const b = renderer.show('B')
  expect(renderer.show('B')).toBe(b)
  await settle()
  pending.reject(new Error('bad track'))
  await expect(b).rejects.toThrow('bad track')
  await renderer.show('A')
  expect(apply).toHaveBeenCalledTimes(2)
  await renderer.show('B')
  expect(apply).toHaveBeenCalledTimes(3)
})

test('a late worker response restores A when the newer C request failed', async () => {
  globalThis.window = { matchMedia: () => ({ matches: true }) } as never
  const renderer = new SubtitleRenderer({} as HTMLVideoElement, '', [])
  const pending = Promise.withResolvers<void>()
  const applied: string[] = []
  Object.assign(renderer, {
    started: true,
    load: async (id: string) => {
      if (id === 'C') throw new Error('503')
      return id
    },
    apply: async (id: string) => {
      if (id === 'B') await pending.promise
      applied.push(id)
      Object.assign(renderer, { content: id })
    },
  })
  await renderer.show('A')
  const b = renderer.show('B')
  await settle()
  await expect(renderer.show('C')).rejects.toThrow('503')
  pending.resolve()
  await b
  expect(applied).toEqual(['A', 'B', 'A'])
})
