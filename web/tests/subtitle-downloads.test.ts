// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import {
  createSubtitleDownloadState,
  finishSubtitleDownload,
  startSubtitleDownload,
  subtitleDownloadStatus,
} from '../src/lib/subtitleDownloads'

test('overlapping subtitle downloads keep every in-flight row pending until settled', () => {
  let state = createSubtitleDownloadState()
  state = startSubtitleDownload(state, 101)
  state = startSubtitleDownload(state, 102)

  expect(subtitleDownloadStatus(state, 101)).toBe('pending')
  expect(subtitleDownloadStatus(state, 102)).toBe('pending')
  expect(subtitleDownloadStatus(state, 103)).toBe('idle')

  state = finishSubtitleDownload(state, 101, true)
  expect(subtitleDownloadStatus(state, 101)).toBe('done')
  expect(subtitleDownloadStatus(state, 102)).toBe('pending')

  state = finishSubtitleDownload(state, 102, false)
  expect(subtitleDownloadStatus(state, 101)).toBe('done')
  expect(subtitleDownloadStatus(state, 102)).toBe('idle')
})

test('starting an already pending or saved subtitle download is a no-op', () => {
  const initial = createSubtitleDownloadState()
  const pending = startSubtitleDownload(initial, 101)
  expect(startSubtitleDownload(pending, 101)).toBe(pending)

  const done = finishSubtitleDownload(pending, 101, true)
  expect(startSubtitleDownload(done, 101)).toBe(done)
})
