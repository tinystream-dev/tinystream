// SPDX-License-Identifier: AGPL-3.0-or-later

const controls = 'button,input,textarea,select,a[href],summary,[role="button"],[role="link"],[role="slider"],[role="switch"],[role="checkbox"],[role="radio"]'

export function clipShortcutKey(event: KeyboardEvent) {
  if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return
  const target = event.target
  if (target && 'closest' in target && typeof target.closest === 'function' && target.closest(controls)) return
  if (target && 'isContentEditable' in target && target.isContentEditable) return
  return event.key.toLowerCase()
}
