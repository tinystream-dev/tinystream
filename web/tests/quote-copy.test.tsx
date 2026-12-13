// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { copyQuote } from '../src/books/copy'
import * as feedback from '../src/components/feedback'

const original = Object.getOwnPropertyDescriptor(navigator, 'clipboard')
afterEach(() => {
  mock.restore()
  if (original) Object.defineProperty(navigator, 'clipboard', original)
  else Reflect.deleteProperty(navigator, 'clipboard')
})

test('missing clipboard offers selectable quote text without reporting success', async () => {
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: undefined })
  const ask = spyOn(feedback, 'ask').mockResolvedValue(false)
  const toast = spyOn(feedback, 'toast').mockReturnValue(0)
  expect(await copyQuote('A line\n& another')).toBe(false)
  const html = renderToStaticMarkup(ask.mock.calls[0][0].body)
  expect(html).toContain('<textarea')
  expect(html).toContain('A line\n&amp; another')
  expect(toast).not.toHaveBeenCalled()
})

test('a rejected link write offers the URL and a successful retry announces it once', async () => {
  const url = 'https://reader.example/library/clip/123'
  const writeText = mock(async () => {}).mockRejectedValueOnce(new Error('denied'))
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } })
  const ask = spyOn(feedback, 'ask').mockResolvedValueOnce(true).mockResolvedValue(false)
  const toast = spyOn(feedback, 'toast').mockReturnValue(0)
  expect(await copyQuote(url, 'link')).toBe(true)
  expect(renderToStaticMarkup(ask.mock.calls[0][0].body)).toContain(url)
  expect(writeText.mock.calls).toEqual([[url], [url]])
  expect(toast).toHaveBeenCalledTimes(1)
  expect(toast).toHaveBeenCalledWith({ title: 'Link copied', body: url, tone: 'ok' })
})
