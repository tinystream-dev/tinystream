// SPDX-License-Identifier: AGPL-3.0-or-later
// Installed extensions as the apps show them: what each is doing, and who
// vouches for it.

export type ExtensionStatus = 'STARTING' | 'RUNNING' | 'FAILED' | 'CRASHED' | 'NEEDS_APPROVAL' | 'BROKEN' | 'DISABLED' | 'STOPPED'

export type Tone = 'good' | 'idle' | 'bad'

const statuses: Record<ExtensionStatus, [string, Tone]> = {
  STARTING: ['Starting', 'idle'],
  RUNNING: ['Running', 'good'],
  FAILED: ['Couldn’t start', 'bad'],
  CRASHED: ['Crashed', 'bad'],
  NEEDS_APPROVAL: ['Waiting for approval', 'bad'],
  BROKEN: ['Can’t be loaded', 'bad'],
  DISABLED: ['Off', 'idle'],
  STOPPED: ['Not running', 'idle'],
}

/** What an extension is doing, in a word or two, and whether that's a problem. */
export function status(s: ExtensionStatus): { label: string; tone: Tone } {
  const [label, tone] = statuses[s] ?? ['Unknown', 'idle']
  return { label, tone }
}

type Signing = { author?: string | null; maintainers: readonly string[] }

export type Trust = 'reviewed' | 'author' | 'none'

/** "A", "A and B", "A, B and C". */
export function names(list: readonly string[]): string {
  return list.length < 2 ? (list[0] ?? '') : `${list.slice(0, -1).join(', ')} and ${list[list.length - 1]}`
}

/** Who vouches for an extension: maintainers who reviewed it, its author, or nobody. */
export function signedBy(s: Signing): { label: string; trust: Trust } {
  if (s.maintainers.length) return { label: `Reviewed by ${names(s.maintainers)}`, trust: 'reviewed' }
  if (s.author) return { label: 'Signed by its author', trust: 'author' }
  return { label: 'Unsigned', trust: 'none' }
}

/** A key short enough to compare by eye. */
export function shortKey(key: string): string {
  const k = key.replace(/=+$/, '')
  return k.length > 16 ? `${k.slice(0, 8)}…${k.slice(-6)}` : k
}
