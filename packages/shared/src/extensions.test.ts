// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { names, shortKey, signedBy, status } from './extensions'

test('statuses say whether something is wrong', () => {
  expect(status('RUNNING')).toEqual({ label: 'Running', tone: 'good' })
  expect(status('CRASHED').tone).toBe('bad')
  expect(status('DISABLED').tone).toBe('idle')
})

test('maintainers vouch before authors', () => {
  expect(signedBy({ author: 'k', maintainers: ['Ana', 'Bo', 'Cy'] })).toEqual({ label: 'Reviewed by Ana, Bo and Cy', trust: 'reviewed' })
  expect(signedBy({ author: 'k', maintainers: [] }).trust).toBe('author')
  expect(signedBy({ author: null, maintainers: [] })).toEqual({ label: 'Unsigned', trust: 'none' })
  expect(names(['Ana', 'Bo'])).toBe('Ana and Bo')
})

test('keys are shortened without their padding', () => {
  expect(shortKey('iojj3XQJ8ZX9UtstPLpdcspnCb8dlBIb83SIAbQPb1w=')).toBe('iojj3XQJ…bQPb1w')
  expect(shortKey('short==')).toBe('short')
})
