// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { clipShortcutKey } from '../src/player/clip-shortcuts'

function shortcut(options: { target?: object; defaultPrevented?: boolean; key?: string; ctrlKey?: boolean } = {}) {
  return clipShortcutKey({ key: ' ', ...options } as KeyboardEvent)
}

test('clip shortcuts leave Space to the focused control or its descendants', () => {
  for (const control of ['button', 'a[href]', '[role="slider"]']) {
    expect(shortcut({ target: { closest: (selectors: string) => selectors.split(',').includes(control) ? {} : null } })).toBeUndefined()
  }
  expect(shortcut({ target: { closest: () => null, isContentEditable: true } })).toBeUndefined()
})

test('the clip surface keeps handling shortcuts unless the event was handled or modified', () => {
  expect(shortcut({ target: { closest: () => null } })).toBe(' ')
  expect(shortcut({ key: 'K' })).toBe('k')
  expect(shortcut({ defaultPrevented: true })).toBeUndefined()
  expect(shortcut({ ctrlKey: true })).toBeUndefined()
})
