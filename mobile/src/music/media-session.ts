// SPDX-License-Identifier: AGPL-3.0-or-later

import type { MusicTrack, Player, Repeat, State } from '@cobia/shared/music'
import type { Engine } from './engine'

export function repeatFromCommand(mode: number | null | undefined, current: Repeat): Repeat {
  if (mode === 0) return 'OFF'
  if (mode === 1) return 'ONE'
  if (mode === 2) return 'ALL'
  return current === 'OFF' ? 'ALL' : current === 'ALL' ? 'ONE' : 'OFF'
}

export function observeMediaSession<T extends MusicTrack>(
  player: Player<T>,
  engine: () => Pick<Engine, 'metadata' | 'position'> | null,
) {
  let last: State<T> | undefined

  function publish(started = false) {
    const s = player.getState()
    const entry = player.current()
    const active = engine()
    if (!entry || s.remote || !active?.position()) {
      last = undefined
      return
    }
    if (!started && last?.queue[last.index]?.uid !== entry.uid) return
    if (last?.queue === s.queue && last.index === s.index && last.shuffled === s.shuffled && last.repeat === s.repeat) return
    last = s
    const t = entry.track
    active.metadata({
      queue: s.queue.map((e) => ({
        key: e.uid,
        title: e.track.title,
        artist: e.track.artist,
        album: e.track.album,
        duration: e.track.duration,
      })),
      index: s.index,
      key: entry.uid,
      title: t.title,
      artist: t.artist,
      album: t.album,
      artwork: t.cover,
      duration: t.duration,
      starred: t.starred,
      shuffled: s.shuffled,
      repeat: s.repeat === 'ALL' ? 2 : s.repeat === 'ONE' ? 1 : 0,
    })
  }
  const dispose = player.subscribe(() => publish())
  return { started: () => publish(true), dispose }
}
