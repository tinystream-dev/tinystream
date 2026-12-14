// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))

const { ListenClient } = await import('../src/music/listen')
const { getState, music } = await import('../src/music/player')

test('leaving during the queue save preserves personal playback ownership', async () => {
  const personal = { tracks: [{ id: 1 }], current: 0, position: 42, shuffled: false, repeat: 'OFF' }
  const save = Promise.withResolvers<Response>()
  const started = Promise.withResolvers<void>()
  const original = { fetch, WebSocket: globalThis.WebSocket, location: globalThis.location, setInterval }
  const connections: string[] = []
  const intervals = mock(() => 0)
  const client = new ListenClient('room', async () => [])
  let tracks = personal.tracks

  Object.assign(globalThis, {
    fetch: async (_: string, init: RequestInit) => {
      if (JSON.parse(init.body as string).query.includes('mutation SavePlayQueue')) {
        started.resolve()
        return save.promise
      }
      return Response.json({ data: { playQueue: { ...personal, tracks } } })
    },
    location: new URL('https://example.test'),
    WebSocket: class {
      constructor(url: string) {
        connections.push(url)
      }
      close() {}
    },
    setInterval: intervals,
  })

  try {
    await music.leaveRoom()
    expect(getState().queue.map(({ track }) => track.id)).toEqual([1])
    const joining = client.join()
    await started.promise

    client.leave()
    save.resolve(Response.json({ data: { savePlayQueue: { updatedAt: 0 } } }))
    await joining

    expect(connections).toEqual([])
    expect(intervals).not.toHaveBeenCalled()
    expect(getState()).toMatchObject({ room: null, resumeAt: 42 })
    expect(getState().queue.map(({ track }) => track.id)).toEqual([1])
  } finally {
    client.leave()
    tracks = []
    await music.leaveRoom()
    Object.assign(globalThis, original)
  }
})
