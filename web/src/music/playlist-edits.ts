// SPDX-License-Identifier: AGPL-3.0-or-later

/**
 * Removes tracks from a playlist one request at a time. Each request replaces the whole
 * playlist, so a removal must start from the list the previous removal wrote, not from the
 * list on screen, and no request may start before the one before it has answered.
 */
export function createTrackRemover() {
  let ids: number[] | null = null
  let seen = ''
  let pending = 0
  let queue: Promise<void> = Promise.resolve()

  return {
    remove(trackId: number, shown: number[], save: (ids: number[]) => Promise<void>) {
      const key = shown.join(',')
      if (pending === 0 && key !== seen) ids = null
      seen = key
      pending++
      const run = queue.then(async () => {
        const current = ids ?? shown
        const at = current.indexOf(trackId)
        if (at < 0) return
        const next = current.filter((_, j) => j !== at)
        await save(next)
        ids = next
      })
      queue = run.catch(() => undefined).finally(() => {
        pending--
      })
      return run
    },
  }
}
