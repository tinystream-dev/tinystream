// SPDX-License-Identifier: AGPL-3.0-or-later

type Row = { id: number; readAt: number | null }
export type NotificationRemoval = number | { throughId: number }

export function clearThrough(items: readonly Row[]): { throughId: number } {
  return { throughId: items.reduce((latest, item) => Math.max(latest, item.id), 0) }
}

export function removeFromInbox<T extends Row>(inbox: { items: T[]; unread: number }, removal: NotificationRemoval) {
  const remove = (item: Row) => typeof removal === 'number' ? item.id === removal : item.id <= removal.throughId
  const items = inbox.items.filter((item) => !remove(item))
  const removedUnread = inbox.items.filter((item) => remove(item) && item.readAt == null).length
  return { items, unread: Math.max(0, inbox.unread - removedUnread) }
}
