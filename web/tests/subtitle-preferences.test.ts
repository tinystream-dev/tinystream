// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, spyOn, test } from 'bun:test'
import type { Playback } from '../src/lib/api'
import { defaultSubtitle, pref } from '../src/player/preferences'
import { subtitleChoice } from '../src/player/sync'

const english = { id: 'en', language: 'eng', title: 'English', forced: false, codec: 'ass', supported: true, image: false, default: false }
const french = { ...english, id: 'fr', language: 'fra', title: 'French', default: true }
const show = (id: number) => ({ title: { id }, media: { subtitles: [english, french] } }) as Playback

const saved = new Map<string, string>()
const get = spyOn(pref, 'get').mockImplementation((key) => saved.get(key) ?? null)
afterEach(() => get.mockRestore())

test('Off overrides a remembered global track on new shows but keeps per-show choices', () => {
  saved.set('subtitleTrack', JSON.stringify(subtitleChoice(english)))
  saved.set('subtitles', 'on')
  saved.set('subtitles.1', JSON.stringify(subtitleChoice(english)))
  saved.set('subtitles.2', JSON.stringify(subtitleChoice(french)))
  expect(defaultSubtitle(show(3))).toBe('en')

  saved.set('subtitles.1', 'off')
  saved.set('subtitles', 'off')
  expect(defaultSubtitle(show(1))).toBeNull()
  expect(defaultSubtitle(show(3))).toBeNull()
  expect(defaultSubtitle(show(2))).toBe('fr')

  saved.set('subtitles', 'on')
  expect(defaultSubtitle(show(1))).toBeNull()
  expect(defaultSubtitle(show(3))).toBe('en')
})
