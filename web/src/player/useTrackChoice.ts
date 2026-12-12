// SPDX-License-Identifier: AGPL-3.0-or-later

import { useEffect, useState } from 'react'
import type { Playback } from '../lib/api'
import type { RoomContext } from './Room'
import { pref } from './storage'
import {
  type AudioChoice,
  type RoomState,
  type SubtitleChoice,
  audioChoice,
  pickShared,
  roomAudio,
  roomSubtitle,
  sameAudio,
  sameSubtitle,
  showable,
  subtitleChoice,
} from './sync'

export type Quality = 'auto' | 1080 | 720 | 480

function readChoice<T>(k: string): T | 'off' | null {
  const v = pref.get(k)
  if (!v) return null
  if (v === 'off') return v
  try {
    return JSON.parse(v) as T
  } catch {
    return null
  }
}

/** The audio picked last for this show, or anywhere when it's new. */
function defaultAudio(pb: Playback): number | null {
  const choice = readChoice<AudioChoice>(`audio.${pb.title.id}`) ?? readChoice<AudioChoice>('audioTrack')
  const lang = pref.get('audioLanguage')
  const a =
    (choice && choice !== 'off' && sameAudio(pb.media.audio, choice)) ||
    (lang && pb.media.audio.find((t) => t.language === lang)) ||
    pb.media.audio.find((t) => t.default)
  return a?.index ?? null
}

/** The quality picked last for this show, so a conversion that works carries on to the next episode. */
function defaultQuality(pb: Playback): Quality {
  const q = Number(pref.get(`quality.${pb.title.id}`))
  return q === 1080 || q === 720 || q === 480 ? q : 'auto'
}

/** The subtitles picked last for this show, or anywhere when it's new. */
function defaultSubtitle(pb: Playback): string | null {
  const usable = pb.media.subtitles.filter(showable)
  const choice = readChoice<SubtitleChoice>(`subtitles.${pb.title.id}`) ?? readChoice<SubtitleChoice>('subtitleTrack')
  if (!usable.length || choice === 'off' || (!choice && pref.get('subtitles') === 'off')) return null
  const lang = pref.get('subtitleLanguage')
  return (
    (choice && sameSubtitle(usable, choice)) ||
    (lang && usable.find((s) => s.language === lang && !s.forced)?.id) ||
    usable.find((s) => s.default)?.id ||
    usable.find((s) => !s.forced)?.id ||
    usable[0].id
  )
}

export function useTrackChoice(pb: Playback | undefined, room: RoomContext | undefined, rs: RoomState | null, controls: boolean, rememberPosition: () => void) {
  // undefined until the initial tracks are picked, so the stream is built once.
  const [audioIndex, setAudioIndex] = useState<number | null | undefined>(undefined)
  const [subtitle, setSubtitle] = useState<string | null>(null)
  // In a room: whether we picked our own tracks rather than the room's, and
  // whether picking changes them for everyone or just us.
  const [ownAudio, setOwnAudio] = useState(false)
  const [ownSubtitle, setOwnSubtitle] = useState(false)
  const [trackScope, setTrackScope] = useState<'everyone' | 'me'>('everyone')
  const scope = room && controls ? trackScope : 'me'
  const [quality, setQuality] = useState<Quality | undefined>(undefined)

  // Pick initial tracks once the file's info arrives. (Rooms pick below.)
  useEffect(() => {
    if (!pb || room) return
    setAudioIndex(defaultAudio(pb))
    setSubtitle(defaultSubtitle(pb))
  }, [pb, room])

  useEffect(() => {
    if (pb) setQuality(defaultQuality(pb))
  }, [pb])
  const chooseQuality = (q: Quality) => {
    rememberPosition()
    setQuality(q)
    if (pb) pref.set(`quality.${pb.title.id}`, String(q))
  }

  // In a room, follow its tracks unless we've picked our own.
  const shared = room && pb && rs ? pickShared(pb, rs.tracks) : null
  const hasShared = !!shared
  const sharedAudio = shared?.audio
  const sharedSubtitle = shared?.subtitle
  useEffect(() => {
    if (!hasShared) return
    if (!ownAudio) setAudioIndex(sharedAudio ?? null)
    if (!ownSubtitle) setSubtitle(sharedSubtitle ?? null)
  }, [hasShared, sharedAudio, sharedSubtitle, ownAudio, ownSubtitle])

  /** Changes the room's tracks for everyone. */
  const shareTracks = (change: { audio?: number | null; subtitle?: string | null }) => {
    if (!room || !pb || !rs || !shared) return
    const audio = change.audio !== undefined ? change.audio : shared.audio
    const sub = change.subtitle !== undefined ? change.subtitle : shared.subtitle
    const track = pb.media.subtitles.find((s) => s.id === sub)
    room.client.setTracks({
      // Kept while off, so turning them back on finds the same track.
      ...rs.tracks,
      ...(track && roomSubtitle(track)),
      mediaId: pb.id,
      audio,
      ...roomAudio(pb.media.audio.find((a) => a.index === audio)),
      subtitle: sub,
    })
  }
  const chooseAudio = (index: number) => {
    rememberPosition()
    setAudioIndex(index)
    const track = pb?.media.audio.find((a) => a.index === index)
    if (track?.language) pref.set('audioLanguage', track.language)
    if (pb && track) {
      const choice = JSON.stringify(audioChoice(track))
      pref.set(`audio.${pb.title.id}`, choice)
      pref.set('audioTrack', choice)
    }
    if (room) {
      setOwnAudio(scope === 'me')
      if (scope === 'everyone') shareTracks({ audio: index })
    }
  }
  const chooseSubtitle = (id: string | null) => {
    setSubtitle(id)
    pref.set('subtitles', id ? 'on' : 'off')
    const track = id ? pb?.media.subtitles.find((s) => s.id === id) : null
    if (track?.language) pref.set('subtitleLanguage', track.language)
    if (pb) {
      const choice = track ? JSON.stringify(subtitleChoice(track)) : 'off'
      pref.set(`subtitles.${pb.title.id}`, choice)
      if (track) pref.set('subtitleTrack', choice)
    }
    if (room) {
      setOwnSubtitle(scope === 'me')
      if (scope === 'everyone') shareTracks({ subtitle: id })
    }
  }

  return {
    audioIndex, subtitle, quality, chooseAudio, chooseSubtitle, chooseQuality,
    ownAudio, ownSubtitle, setOwnAudio, setOwnSubtitle, trackScope, setTrackScope,
  }
}
