// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { nextInSeries } from './books'
import { type Page, isWide, pageAt, pageLabel, pagesOf, positionAt, singles, spreads, viewOf } from './comics'

const tall = (index: number): Page => ({ index, src: `${index}.jpg`, w: 1000, h: 1500 })
const wide = (index: number): Page => ({ index, src: `${index}.jpg`, w: 2000, h: 1500 })

test('pages come from picture blocks', () => {
  const pages = pagesOf({
    length: 2,
    chapters: [],
    blocks: [
      { k: 'img', at: 0, src: 'a.jpg', w: 10, h: 20 },
      { k: 'img', at: 1, src: 'b.jpg' },
    ],
  })
  expect(pages).toEqual([
    { index: 0, src: 'a.jpg', w: 10, h: 20 },
    { index: 1, src: 'b.jpg', w: undefined, h: undefined },
  ])
  expect(isWide(pages[1])).toBe(false)
  expect(isWide(wide(0))).toBe(true)
})

test('spreads pair pages, the cover and wide ones alone', () => {
  const pages = [tall(0), tall(1), tall(2), wide(3), tall(4), tall(5), tall(6)]
  expect(spreads(pages)).toEqual([[0], [1, 2], [3], [4, 5], [6]])
  expect(spreads(pages, false)).toEqual([[0, 1], [2], [3], [4, 5], [6]])
  expect(spreads([])).toEqual([])
  expect(singles(pages.slice(0, 2))).toEqual([[0], [1]])
})

test('positions count pages, and the last view is the end', () => {
  const views = spreads([tall(0), tall(1), tall(2), tall(3)])
  expect(views).toEqual([[0], [1, 2], [3]])
  expect(viewOf(views, 2)).toBe(1)
  expect(viewOf(views, 99)).toBe(2)
  expect(positionAt(views, 1, 4)).toBe(1)
  expect(positionAt(views, 2, 4)).toBe(4)
  expect(pageAt(4, 4)).toBe(3)
  expect(pageAt(2.6, 4)).toBe(2)
  expect(pageLabel(views[1])).toBe('2–3')
  expect(pageLabel(views[0])).toBe('1')
})

test('the next book is the next number in the series', () => {
  const books: { id: number; series: string | null; seriesIndex: number | null }[] = [
    { id: 1, series: 'Dungeon Meshi', seriesIndex: 1 },
    { id: 3, series: 'Dungeon Meshi', seriesIndex: 3 },
    { id: 2, series: 'dungeon meshi', seriesIndex: 2 },
    { id: 4, series: 'Other', seriesIndex: 2 },
  ]
  expect(nextInSeries(books[0], books)?.id).toBe(2)
  expect(nextInSeries(books[1], books)).toBeNull()
  expect(nextInSeries({ id: 9, series: null, seriesIndex: null }, books)).toBeNull()
})
