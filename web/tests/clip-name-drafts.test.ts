// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { clipNameDraftAfterSave, clipNameDraftToSave } from '../src/lib/clips'

test('a delayed clip name save preserves the next draft', () => {
  const first = { text: 'First title' }
  const second = { text: 'Second title' }

  expect(clipNameDraftToSave(first, undefined, 'Original')).toBe(first)
  expect(clipNameDraftAfterSave(second, first)).toBe(second)
  expect(clipNameDraftToSave(second, undefined, first.text)).toBe(second)
  expect(clipNameDraftAfterSave(second, second)).toBeNull()
})

test('a pending clip name save does not discard an edit back to the original name', () => {
  const first = { text: 'First title' }
  const reverted = { text: 'Original' }

  expect(clipNameDraftToSave(first, first, 'Original')).toBeUndefined()
  expect(clipNameDraftToSave(reverted, first, 'Original')).toBe(reverted)
  expect(clipNameDraftToSave(reverted, undefined, 'Original')).toBeUndefined()
  expect(clipNameDraftAfterSave({ ...first }, first)).toEqual(first)
})
