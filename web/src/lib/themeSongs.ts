// SPDX-License-Identifier: AGPL-3.0-or-later

import { useSyncExternalStore } from 'react'

const KEY = 'tinystream.themeSongs'

const listeners = new Set<() => void>()

export function themeSongsEnabled() {
  try {
    return typeof window !== 'undefined' && localStorage.getItem(KEY) === 'on'
  } catch {
    return false
  }
}

export function setThemeSongs(enabled: boolean) {
  localStorage.setItem(KEY, enabled ? 'on' : 'off')
  listeners.forEach((l) => l())
}

function subscribe(l: () => void) {
  // Other tabs change it through storage events.
  listeners.add(l)
  addEventListener('storage', l)
  return () => {
    listeners.delete(l)
    removeEventListener('storage', l)
  }
}

/** Whether theme songs are on, kept up to date when the setting changes here or in another tab. */
export const useThemeSongs = () => useSyncExternalStore(subscribe, themeSongsEnabled, () => false)
