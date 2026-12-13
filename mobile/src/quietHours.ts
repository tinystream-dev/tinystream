// SPDX-License-Identifier: AGPL-3.0-or-later

/** Minutes after local midnight, including the start and excluding the end. */
export type QuietHours = { start: number; end: number }

export function minutes(value: string) {
  const match = /^(\d{1,2}):?(\d{2})$/.exec(value.trim())
  if (!match || Number(match[1]) > 23 || Number(match[2]) > 59) return null
  return Number(match[1]) * 60 + Number(match[2])
}

export function clock(value: number) {
  return [Math.floor(value / 60), value % 60].map((n) => String(n).padStart(2, '0')).join(':')
}

function quietAt({ start, end }: QuietHours, date: Date) {
  const time = date.getHours() * 60 + date.getMinutes()
  return start <= end ? time >= start && time < end : time >= start || time < end
}

/** Android may defer an entire night's checks until morning. */
export function muted(hours: QuietHours | undefined, createdAt: number, now = new Date()) {
  return !!hours && (quietAt(hours, now) || quietAt(hours, new Date(createdAt * 1000)))
}
