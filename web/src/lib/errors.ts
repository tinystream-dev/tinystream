// SPDX-License-Identifier: AGPL-3.0-or-later

/** What went wrong, for showing: what's thrown is `unknown`, but nearly always has a message. */
export function errorMessage(e: unknown): string {
  const message = (e as { message?: unknown } | null)?.message
  return typeof message === 'string' ? message : String(e)
}
