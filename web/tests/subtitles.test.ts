// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { SubtitleRenderer } from '../src/player/subtitles'

test('changing subtitle delay redraws a paused frame and reset restores video time', async () => {
  const renderer = new SubtitleRenderer({ currentTime: 0.25 } as HTMLVideoElement, '', [])
  const times: number[] = []
  Object.assign(renderer, {
    worker: { postMessage: ({ ms }: { ms: number }) => times.push(ms) },
  })
  for (const delay of [300, -100, 0]) {
    renderer.setOffset(delay)
    renderer['replies'].shift()!.resolve()
    await Promise.resolve()
  }
  expect(times).toEqual([-50, 350, 250])
})
