// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { folderName, replaceRoot } from '../src/lib/paths'

test('only abbreviates home and its descendants', () => {
  expect(replaceRoot('/home/alex', '/home/alex', '~')).toBe('~')
  expect(replaceRoot('/home/alexander', '/home/alex', '~')).toBe('/home/alexander')
  expect(replaceRoot('/media', '/', '~')).toBe('~/media')
  expect(replaceRoot('C:\\Media\\Anime', 'C:\\Media', '~')).toBe('~\\Anime')
  expect(folderName('C:\\Media\\Anime\\')).toBe('Anime')
})

test('keeps skipped paths outside the library intact', () => {
  expect(replaceRoot('/media/file', '/media/', '')).toBe('/file')
  expect(replaceRoot('/other/file', '/media', '')).toBe('/other/file')
  expect(replaceRoot('/media2/file', '/media', '')).toBe('/media2/file')
})
