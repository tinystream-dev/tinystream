// SPDX-License-Identifier: AGPL-3.0-or-later

import { createFileRoute } from '@tanstack/react-router'
import { preload } from '../lib/refreshing'
import { Player, playbackQuery } from '../player/Player'
import { queryClient } from '../lib/queryClient'

export const Route = createFileRoute('/watch/$id')({
  // `clip` opens the clip editor on one of your clips; `t` starts playback there.
  validateSearch: (s: Record<string, unknown>): { clip?: number; t?: number } => ({
    clip: s.clip ? Number(s.clip) : undefined,
    t: s.t != null && !isNaN(Number(s.t)) ? Number(s.t) : undefined,
  }),
  // The still the player opens on is decoded before the page changes, so the
  // one that was clicked grows into it rather than into black.
  loader: ({ params }) => {
    if (typeof window === 'undefined') return
    // Kept until the player takes it over, which drops it when it closes.
    const ready = queryClient
      .ensureQueryData({ ...playbackQuery(Number(params.id), null), gcTime: 10_000 })
      .then((pb) => preload([pb.still], 600))
      .catch(() => {})
    return Promise.race([ready, new Promise<void>((r) => setTimeout(r, 600))])
  },
  component: Watch,
})

function Watch() {
  const { id } = Route.useParams()
  const { clip, t } = Route.useSearch()
  // Keyed so moving to the next episode starts from a clean player.
  return <Player key={id} mediaId={Number(id)} editClip={clip} startAt={t} />
}
