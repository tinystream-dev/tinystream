// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, spyOn, test } from 'bun:test'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { ListenClient } = await import('../src/music/listen')

const { music } = await import('../src/music/player')

test('each room error gets four seconds and leaving cancels the last timer', () => {
  const client = new ListenClient('room', async () => [])
  const leave = spyOn(music, 'leaveRoom').mockResolvedValue(undefined)
  const original = { setTimeout, clearTimeout }
  const timers = new Map<number, () => void>()
  let now = 0
  function advance(time: number) {
    now = time
    for (const [at, run] of timers) {
      if (at > now) continue
      timers.delete(at)
      run()
    }
  }
  const error = (message: string) => client['receive']({ type: 'error', message })
  try {
    Object.assign(globalThis, {
      setTimeout: (callback: () => void, delay: number) => {
        timers.set(now + delay, callback)
        return now + delay
      },
      clearTimeout: (id: number) => timers.delete(id),
    })
    error('first')
    advance(3900)
    error('second')
    advance(4000)
    expect(client.get().error).toBe('second')
    advance(7899)
    expect(client.get().error).toBe('second')
    advance(7900)
    expect(client.get().error).toBeNull()
    error('third')
    client.leave()
    error('late')
    expect(timers.size).toBe(0)
    expect(client.get().error).toBeNull()
  } finally {
    leave.mockRestore()
    Object.assign(globalThis, original)
  }
})
