// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { confirmAndGrab } from '../src/components/downloads'
import type { ReleaseCandidate } from '../src/lib/api'

function candidate(size: number, warnings: string[]): ReleaseCandidate {
  return {
    batch: false,
    release: {
      title: 'Show 4th_unknown_18',
      source: 'test',
      link: 'magnet:?xt=urn:btih:abc',
      infoHash: null,
      size,
      seeders: 10,
      leechers: null,
      published: null,
      page: null,
    },
    attributes: {
      group: null,
      resolution: 1080,
      codec: null,
      source: null,
      dualAudio: false,
      version: 1,
      proper: false,
      tenBit: false,
    },
    episodes: [{ season: 1, episode: 5 }],
    verdict: {
      accepted: false,
      score: 0,
      rejections: ["Couldn't resolve this show's season and episode; choose them manually or search again"],
      warnings,
      nonstandard: false,
    },
  }
}

test('cancelling the large download confirmation after manual assignment leaves the queue unchanged', async () => {
  const huge = candidate(60 * 1024 ** 3, ['60.0 GiB per episode'])
  const prompts: Array<{ title: string; body?: string; confirm?: string }> = []
  const grabbed: ReleaseCandidate[] = []

  const ok = await confirmAndGrab(
    huge,
    async (opts) => {
      prompts.push(opts)
      return false
    },
    (c) => grabbed.push(c),
  )

  expect(ok).toBe(false)
  expect(prompts).toHaveLength(1)
  expect(prompts[0].body).toContain('60.0 GiB per episode')
  expect(grabbed).toHaveLength(0)
})

test('confirming the large download warning after manual assignment proceeds with the chosen episode', async () => {
  const huge = candidate(60 * 1024 ** 3, ['60.0 GiB per episode'])
  const grabbed: ReleaseCandidate[] = []

  const ok = await confirmAndGrab(
    huge,
    async () => true,
    (c) => grabbed.push(c),
  )

  expect(ok).toBe(true)
  expect(grabbed).toHaveLength(1)
  expect(grabbed[0].episodes).toEqual([{ season: 1, episode: 5 }])
})

test('normal-sized manually assigned release proceeds without confirmation', async () => {
  const normal = candidate(2 * 1024 ** 3, [])
  let asked = false
  const grabbed: ReleaseCandidate[] = []

  const ok = await confirmAndGrab(
    normal,
    async () => {
      asked = true
      return false
    },
    (c) => grabbed.push(c),
  )

  expect(ok).toBe(true)
  expect(asked).toBe(false)
  expect(grabbed).toHaveLength(1)
  expect(grabbed[0].episodes).toEqual([{ season: 1, episode: 5 }])
})
