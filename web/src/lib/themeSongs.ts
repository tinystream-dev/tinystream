// SPDX-License-Identifier: AGPL-3.0-or-later

const KEY = 'tinystream.themeSongs'

export function themeSongsEnabled() {
  try {
    return typeof window !== 'undefined' && localStorage.getItem(KEY) === 'on'
  } catch {
    return false
  }
}

export function setThemeSongs(enabled: boolean) {
  localStorage.setItem(KEY, enabled ? 'on' : 'off')
}
