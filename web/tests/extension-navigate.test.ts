// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { classifyNavigateTarget } from '../src/lib/extensionNavigate'

test('allows internal app paths', () => {
  expect(classifyNavigateTarget('/')).toEqual({ kind: 'internal', to: '/' })
  expect(classifyNavigateTarget('/settings')).toEqual({ kind: 'internal', to: '/settings' })
  expect(classifyNavigateTarget('/item/42?tab=info#top')).toEqual({ kind: 'internal', to: '/item/42?tab=info#top' })
})

test('allows http and https external URLs', () => {
  expect(classifyNavigateTarget('https://example.com/auth?code=1')).toEqual({
    kind: 'external',
    url: 'https://example.com/auth?code=1',
  })
  expect(classifyNavigateTarget('http://localhost:8080/callback')).toEqual({
    kind: 'external',
    url: 'http://localhost:8080/callback',
  })
  expect(classifyNavigateTarget('HTTPS://EXAMPLE.COM/path')).toEqual({
    kind: 'external',
    url: 'https://example.com/path',
  })
})

test('rejects protocol-relative and backslash-prefixed paths', () => {
  expect(classifyNavigateTarget('//evil.example')).toBeNull()
  expect(classifyNavigateTarget('//evil.example/path')).toBeNull()
  expect(classifyNavigateTarget('///evil.example')).toBeNull()
  expect(classifyNavigateTarget('/\\evil.example')).toBeNull()
  expect(classifyNavigateTarget('/\\/evil.example')).toBeNull()
})

test('rejects non-http(s) URL schemes', () => {
  expect(classifyNavigateTarget('javascript:alert(1)')).toBeNull()
  expect(classifyNavigateTarget('JAVASCRIPT:alert(1)')).toBeNull()
  expect(classifyNavigateTarget('data:text/html,<script>alert(1)</script>')).toBeNull()
  expect(classifyNavigateTarget('vbscript:msgbox(1)')).toBeNull()
  expect(classifyNavigateTarget('blob:https://example.com/id')).toBeNull()
  expect(classifyNavigateTarget('file:///etc/passwd')).toBeNull()
})

test('rejects control characters, surrounding whitespace, and invalid URLs', () => {
  expect(classifyNavigateTarget('')).toBeNull()
  expect(classifyNavigateTarget(' /settings')).toBeNull()
  expect(classifyNavigateTarget('/settings ')).toBeNull()
  expect(classifyNavigateTarget(' https://example.com')).toBeNull()
  expect(classifyNavigateTarget('https://example.com\n')).toBeNull()
  expect(classifyNavigateTarget('java\tscript:alert(1)')).toBeNull()
  expect(classifyNavigateTarget('/settings\r\n')).toBeNull()
  expect(classifyNavigateTarget('/settings\x00')).toBeNull()
  expect(classifyNavigateTarget('/settings\x7f')).toBeNull()
  expect(classifyNavigateTarget('not a url')).toBeNull()
  expect(classifyNavigateTarget('relative/path')).toBeNull()
})
