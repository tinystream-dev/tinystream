// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { graphql } from '../gql'
import { type Playback, request } from '../lib/api'

const OverviewQuery = graphql(`
  query PlayerOverview($id: Int!, $videoId: Int!) {
    title(id: $id) {
      overview
    }
    video(id: $videoId) {
      overview
    }
  }
`)

export function useResting(resting: boolean, mediaId: number, pb: Playback | undefined, inRoom: boolean) {
  const [rested, setRested] = useState(false)
  useEffect(() => {
    setRested(false)
    if (!resting) return
    const t = setTimeout(() => setRested(true), 2400)
    return () => clearTimeout(t)
  }, [resting])
  const { data: details } = useQuery({
    queryKey: ['overview', pb?.title.id, mediaId],
    queryFn: () => request(OverviewQuery, { id: pb!.title.id, videoId: mediaId }),
    enabled: resting && !inRoom && !!pb,
  })
  const overview = details?.video?.overview ?? details?.title?.overview ?? null
  return { rested, overview }
}
