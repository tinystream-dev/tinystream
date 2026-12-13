// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, test } from 'bun:test'
import { entriesForDay, weekBounds } from '../src/routes/calendar'

const originalTz = process.env.TZ

beforeEach(() => {
  process.env.TZ = 'Europe/Budapest'
})

afterEach(() => {
  if (originalTz === undefined) delete process.env.TZ
  else process.env.TZ = originalTz
})

test('spring-forward DST keeps week boundaries at local midnight and assigns early Monday to Monday', () => {
  const anchor = new Date(2026, 2, 23, 12, 0, 0) // Mon Mar 23, 2026
  const week = weekBounds(anchor, 0)
  const nextWeek = weekBounds(anchor, 1)

  expect(week.start.getHours()).toBe(0)
  expect(week.start.getDate()).toBe(23)
  expect(week.end.getFullYear()).toBe(2026)
  expect(week.end.getMonth()).toBe(2)
  expect(week.end.getDate()).toBe(30)
  expect(week.end.getHours()).toBe(0)
  expect(nextWeek.start.getTime()).toBe(week.end.getTime())
  expect(nextWeek.start.getHours()).toBe(0)

  const lateSunday = { id: 'sun', airAt: Math.floor(new Date(2026, 2, 29, 23, 30, 0).getTime() / 1000) }
  const earlyMonday = { id: 'mon', airAt: Math.floor(new Date(2026, 2, 30, 0, 30, 0).getTime() / 1000) }
  const entries = [lateSunday, earlyMonday]

  expect(entriesForDay(entries, week.days[6]).map((e) => e.id)).toEqual(['sun'])
  expect(entriesForDay(entries, nextWeek.days[0]).map((e) => e.id)).toEqual(['mon'])
})

test('fall-back DST keeps week boundaries at local midnight and includes late Sunday in Sunday', () => {
  const anchor = new Date(2026, 9, 19, 12, 0, 0) // Mon Oct 19, 2026
  const week = weekBounds(anchor, 0)
  const nextWeek = weekBounds(anchor, 1)

  expect(week.start.getHours()).toBe(0)
  expect(week.start.getDate()).toBe(19)
  expect(week.end.getFullYear()).toBe(2026)
  expect(week.end.getMonth()).toBe(9)
  expect(week.end.getDate()).toBe(26)
  expect(week.end.getHours()).toBe(0)
  expect(nextWeek.start.getTime()).toBe(week.end.getTime())
  expect(nextWeek.start.getHours()).toBe(0)

  const lateSunday = { id: 'sun', airAt: Math.floor(new Date(2026, 9, 25, 23, 30, 0).getTime() / 1000) }
  const earlyMonday = { id: 'mon', airAt: Math.floor(new Date(2026, 9, 26, 0, 30, 0).getTime() / 1000) }
  const entries = [lateSunday, earlyMonday]

  expect(lateSunday.airAt * 1000).toBeLessThan(week.end.getTime())
  expect(entriesForDay(entries, week.days[6]).map((e) => e.id)).toEqual(['sun'])
  expect(entriesForDay(entries, nextWeek.days[0]).map((e) => e.id)).toEqual(['mon'])
})
