// SPDX-License-Identifier: AGPL-3.0-or-later

import type { Playback } from '../lib/api'
import { type AudioChoice, type SubtitleChoice, sameAudio, sameSubtitle, showable } from './sync'

export const pref = {
  get: (k: string) => (typeof localStorage === 'undefined' ? null : localStorage.getItem(`cobia.${k}`)),
  set: (k: string, v: string) => localStorage.setItem(`cobia.${k}`, v),
}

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
export function defaultAudio(pb: Playback): number | null {
  const choice = readChoice<AudioChoice>(`audio.${pb.title.id}`) ?? readChoice<AudioChoice>('audioTrack')
  const lang = pref.get('audioLanguage')
  const a =
    (choice && choice !== 'off' && sameAudio(pb.media.audio, choice)) ||
    (lang && pb.media.audio.find((t) => t.language === lang)) ||
    pb.media.audio.find((t) => t.default)
  return a?.index ?? null
}

/** The subtitles picked last for this show, or anywhere when it's new. */
export function defaultSubtitle(pb: Playback): string | null {
  const usable = pb.media.subtitles.filter(showable)
  const saved = readChoice<SubtitleChoice>(`subtitles.${pb.title.id}`)
  const choice = saved ?? (pref.get('subtitles') === 'off' ? 'off' : readChoice<SubtitleChoice>('subtitleTrack'))
  if (!usable.length || choice === 'off') return null
  const lang = pref.get('subtitleLanguage')
  return (
    (choice && sameSubtitle(usable, choice)) ||
    (lang && usable.find((s) => s.language === lang && !s.forced)?.id) ||
    usable.find((s) => s.default)?.id ||
    usable.find((s) => !s.forced)?.id ||
    usable[0].id
  )
}
