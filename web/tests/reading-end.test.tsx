// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { createProgressSaver } from '@cobia/shared/books'
import { ReadingEnd } from '../src/books/ReadingEnd'

test('a one-screen book only saves on request and reopens finished', () => {
  const save = mock(async (_position: number) => {})
  const saver = createProgressSaver(save)
  const props = { length: 42, saver }
  const action = ReadingEnd({ ...props, finished: false })
  expect(renderToStaticMarkup(action)).toContain('Mark read')
  expect(save).not.toHaveBeenCalled()
  action.props.onClick()
  expect(save.mock.calls).toEqual([[42]])
  expect(renderToStaticMarkup(<ReadingEnd {...props} finished />)).toContain('The end')
  expect(save).toHaveBeenCalledTimes(1)
})

test('finishing replaces pending scroll progress and a later end scroll is deduplicated', () => {
  const save = mock(async (_position: number) => {})
  const saver = createProgressSaver(save)
  saver.update(950)
  ReadingEnd({ length: 1000, finished: false, saver }).props.onClick()
  saver.update(1000)
  saver.flush()
  expect(save.mock.calls).toEqual([[1000]])
})
