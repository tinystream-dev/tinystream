// SPDX-License-Identifier: AGPL-3.0-or-later

export const pref = {
  get: (k: string) => (typeof localStorage === 'undefined' ? null : localStorage.getItem(`cobia.${k}`)),
  set: (k: string, v: string) => localStorage.setItem(`cobia.${k}`, v),
}
