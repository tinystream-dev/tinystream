// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { createTrackRemover } from '../src/music/playlist-edits'

const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

function fakeSave() {
  const saved: number[][] = []
  const answers: { resolve: () => void; reject: (e: Error) => void }[] = []
  const save = (ids: number[]) =>
    new Promise<void>((resolve, reject) => {
      saved.push(ids)
      answers.push({ resolve, reject })
    })
  return { saved, answers, save }
}

test('two removals before the first answer write the list in order, each from the last write', async () => {
  const { saved, answers, save } = fakeSave()
  const remover = createTrackRemover()
  const shown = [1, 2, 3]

  const first = remover.remove(1, shown, save)
  const second = remover.remove(2, shown, save)
  await tick()
  expect(saved).toEqual([[2, 3]])

  answers[0].resolve()
  await tick()
  expect(saved).toEqual([[2, 3], [3]])

  answers[1].resolve()
  await Promise.all([first, second])
  expect(saved.at(-1)).toEqual([3])
})

test('the second write is not sent until the first has answered, so answers cannot arrive out of order', async () => {
  const { saved, answers, save } = fakeSave()
  const remover = createTrackRemover()
  const shown = [1, 2, 3]

  const first = remover.remove(1, shown, save)
  const second = remover.remove(2, shown, save)
  await tick()
  expect(saved).toHaveLength(1)
  expect(answers).toHaveLength(1)

  answers[0].resolve()
  await first
  await tick()
  expect(saved).toEqual([[2, 3], [3]])
  answers[1].resolve()
  await second
  expect(saved.at(-1)).toEqual([3])
})

test('a removal made before the screen refreshes starts from the last write, not the stale screen', async () => {
  const { saved, answers, save } = fakeSave()
  const remover = createTrackRemover()
  const stale = [1, 2, 3]

  const first = remover.remove(1, stale, save)
  await tick()
  answers[0].resolve()
  await first

  const second = remover.remove(2, stale, save)
  await tick()
  expect(saved).toEqual([[2, 3], [3]])
  answers[1].resolve()
  await second
})

test('a failed save is reported to the caller and does not advance the list', async () => {
  const { saved, answers, save } = fakeSave()
  const remover = createTrackRemover()
  const shown = [1, 2, 3]

  const first = remover.remove(1, shown, save)
  await tick()
  answers[0].reject(new Error('down'))
  await expect(first).rejects.toThrow('down')

  const second = remover.remove(2, shown, save)
  await tick()
  expect(saved.at(-1)).toEqual([1, 3])
  answers[1].resolve()
  await second
})
