// SPDX-License-Identifier: AGPL-3.0-or-later

export const DOUBLE_TAP_MS = 300
const STACK_TAP_MS = 600

export type Tap = { t: number; side: number; skipping: boolean }

export function tap(prev: Tap | null, x: number, width: number, t: number): Tap {
  const side = x < width / 3 ? -1 : x > (width * 2) / 3 ? 1 : 0
  const skipping = !!prev && side !== 0 && prev.side === side && t - prev.t < (prev.skipping ? STACK_TAP_MS : DOUBLE_TAP_MS)
  return { t, side, skipping }
}
