// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { cards, changes, inputValues, tree, typedNumber } from './views'

const node = (id: number, parent: number | null, __typename: string, rest: object = {}) => ({ id, parent, component: { __typename, ...rest } })

const view = [
  node(0, null, 'ViewText'),
  node(1, null, 'ViewNotice'),
  node(2, null, 'ViewSection'),
  node(3, 2, 'ViewList'),
  node(4, 3, 'ViewRow'),
  node(5, 4, 'ViewButton'),
  node(6, 9, 'ViewText'),
  node(7, null, 'ViewInput', { field: { name: 'dms', default: false }, value: true }),
  node(8, null, 'ViewInput', { field: { name: 'topic', default: 'news' }, value: null }),
]

test('nodes sit in their parents, in order', () => {
  const t = tree(view)
  expect(t.map((b) => b.node.id)).toEqual([0, 1, 2, 7, 8])
  expect(t[2].children[0].children[0].children[0].node.id).toBe(5)
})

test('top-level sections get cards of their own', () => {
  const c = cards(tree(view))
  expect(c.map((card) => [card.section?.id ?? null, card.children.map((b) => b.node.id)])).toEqual([
    [null, [0, 1]],
    [2, [3]],
    [null, [7, 8]],
  ])
})

test('inputs start with their value or their default', () => {
  expect(inputValues(view)).toEqual({ dms: true, topic: 'news' })
})

test('only what changed is saved, and emptied settings are removed', () => {
  expect(changes({ a: 'x', b: 1, c: { Anime: true } }, { a: 'x', b: 2, c: { Anime: true }, d: '' })).toEqual({ b: 2 })
  expect(changes({ a: 'x' }, { a: '' })).toEqual({ a: null })
})

test('numbers as typed', () => {
  expect(typedNumber('')).toBeNull()
  expect(typedNumber('2.5')).toBe(2.5)
  expect(typedNumber('2,5')).toBe('2,5')
})
