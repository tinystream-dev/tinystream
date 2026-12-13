// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { clock, minutes, muted } from './quietHours'

const night = { start: 22 * 60, end: 7 * 60 }
const at = (hour: number, minute = 0) => new Date(2026, 0, 10, hour, minute)
const seconds = (date: Date) => date.getTime() / 1000

test('local quiet hours include the start, exclude the end and skip the morning backlog', () => {
  const before = seconds(at(21, 59))
  expect(muted(night, before, at(21, 59))).toBe(false)
  expect(muted(night, before, at(22))).toBe(true)
  expect(muted(night, seconds(at(0)), at(6, 59))).toBe(true)
  expect(muted(night, seconds(at(6, 59)), at(7))).toBe(true)
  expect(muted(night, seconds(at(7)), at(7))).toBe(false)
  expect(muted(undefined, seconds(at(0)), at(0))).toBe(false)
  expect(muted({ start: 60, end: 120 }, seconds(at(1)), at(2))).toBe(true)
})

test('the same instant follows the local time zone', () => {
  const zone = process.env.TZ
  const instant = new Date('2026-01-10T21:30:00Z')
  try {
    process.env.TZ = 'UTC'
    expect(muted(night, seconds(instant), instant)).toBe(false)
    process.env.TZ = 'Europe/Budapest'
    expect(muted(night, seconds(instant), instant)).toBe(true)
  } finally {
    if (zone === undefined) delete process.env.TZ
    else process.env.TZ = zone
  }
})

test('quiet hours accept 24-hour times with or without a colon', () => {
  expect(minutes('7:05')).toBe(425)
  expect(minutes('2200')).toBe(1320)
  expect(clock(425)).toBe('07:05')
  expect(minutes('24:00')).toBeNull()
  expect(minutes('07:60')).toBeNull()
  expect(minutes('')).toBeNull()
})
