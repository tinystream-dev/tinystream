// SPDX-License-Identifier: AGPL-3.0-or-later

/** The player's choices kept in this browser: tracks, quality, volume and the like. */
export const pref = {
  get: (k: string) => (typeof localStorage === 'undefined' ? null : localStorage.getItem(`tinystream.${k}`)),
  set: (k: string, v: string) => localStorage.setItem(`tinystream.${k}`, v),
}
