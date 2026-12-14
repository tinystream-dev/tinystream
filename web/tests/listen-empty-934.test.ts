// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, spyOn, test } from 'bun:test'
import type { MusicTrack } from '../src/music/api'
import type { ListenState } from '../src/music/listen'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))

const { ListenClient } = await import('../src/music/listen')
const { Engine } = await import('../src/music/engine')
const { getState, music } = await import('../src/music/player')

test('an empty room stops playback, stays joined, and plays again when a track is added', async () => {
  const calls: number[][] = []
  const sent: { type: string; status: string }[] = []
  const track = (id: number) => ({
    id, title: `Track ${id}`, duration: 200, codec: 'flac', suffix: 'flac',
    file: `/file/${id}`, size: 1000, sampleRate: 44100, gains: { pending: false },
  }) as MusicTrack
  const client = new ListenClient('room', async (ids) => {
    calls.push(ids)
    return ids.map(track)
  })
  const original = { fetch, location: globalThis.location, WebSocket: globalThis.WebSocket, localStorage: globalThis.localStorage }
  Object.assign(globalThis, {
    fetch: async () => Response.json({ data: { playQueue: { tracks: [] } } }),
    location: new URL('https://example.test'),
    WebSocket: class {
      static OPEN = 1
      readyState = 1
      send(data: string) { sent.push(JSON.parse(data)) }
      close() {}
    },
    localStorage: { removeItem() {} },
  })

  let audible = false
  let loaded: { key: string; time: number } | null = null
  const load = spyOn(Engine.prototype, 'load').mockImplementation(async ([item], time = 0) => {
    loaded = { key: item.key, time }
  })
  spyOn(Engine.prototype, 'position').mockImplementation(() => loaded)
  spyOn(Engine.prototype, 'play').mockImplementation(async function (this: InstanceType<typeof Engine>) {
    audible = loaded !== null
    this['emit']('starved', false)
  })
  spyOn(Engine.prototype, 'stop').mockImplementation(() => {
    audible = false
    loaded = null
  })

  async function snapshot(queue: number[], running: boolean) {
    const room: ListenState = {
      code: 'room', queue, current: 0, host: { id: 1, name: 'Host' }, public: true, invited: [],
      settings: { control: 'everyone', waitForAll: false },
      clock: { at: performance.timeOrigin + performance.now(), position: 0, paused: !running, running, rate: 1 },
      members: [], action: null,
    }
    client['receive']({ type: 'state', ...room })
    await client['following']
  }

  try {
    await music.leaveRoom()
    await client.join()
    await snapshot([1], true)
    expect(audible).toBe(true)

    await snapshot([], false)
    expect(audible).toBe(false)
    expect(getState()).toMatchObject({ room: 'room', queue: [], index: 0, playing: false, waiting: false, resumeAt: 0 })
    expect(client.get().room?.queue).toEqual([])

    await snapshot([2], false)
    expect(load.mock.calls.at(-1)?.[0][0].url).toBe('/file/2')
    await snapshot([2], true)
    expect(audible).toBe(true)
    expect(getState()).toMatchObject({ room: 'room', playing: true })
    expect(calls).toEqual([[1], [2]])
    expect(sent.filter((m) => m.type === 'status').map((m) => m.status)).toEqual(['ready', 'ready'])
  } finally {
    client.leave()
    await music.leaveRoom()
    mock.restore()
    Object.assign(globalThis, original)
  }
})
