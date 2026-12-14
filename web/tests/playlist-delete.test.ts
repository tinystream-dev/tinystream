// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, spyOn, test } from 'bun:test'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { deletePlaylist } = await import('../src/routes/playlist.$id')

test('playlist deletion navigates once on success and never after cancellation or failure', async () => {
  const fetch = spyOn(globalThis, 'fetch')
  const navigateHome = mock(() => {})
  try {
    await deletePlaylist(7, async () => false, navigateHome)
    expect(fetch).not.toHaveBeenCalled()
    expect(navigateHome).not.toHaveBeenCalled()

    fetch.mockResolvedValueOnce(Response.json({ errors: [{ message: 'Delete failed' }] }))
    await deletePlaylist(7, async () => true, navigateHome)
    expect(fetch).toHaveBeenCalledTimes(1)
    expect(navigateHome).not.toHaveBeenCalled()

    fetch.mockResolvedValueOnce(Response.json({ data: { deletePlaylist: true } }))
    await deletePlaylist(7, async () => true, navigateHome)
    expect(fetch).toHaveBeenCalledTimes(2)
    expect(navigateHome).toHaveBeenCalledTimes(1)
  } finally {
    fetch.mockRestore()
  }
})
