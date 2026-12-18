// SPDX-License-Identifier: AGPL-3.0-or-later

export function replaceRoot(path: string, root: string | null | undefined, replacement: string) {
  if (!root) return path
  if (path === root) return replacement
  const prefix = root.replace(/[\\/]+$/, '')
  if (!path.startsWith(prefix + '/') && !path.startsWith(prefix + '\\')) return path
  return replacement + path.slice(prefix.length)
}

export function folderName(path: string) {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? ''
}
