// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQueryClient } from '@tanstack/react-query'
import { type RefObject, useCallback, useEffect } from 'react'
import { graphql } from '../gql'
import { type Playback, request } from '../lib/api'

const SaveProgress = graphql(`
  mutation SaveProgress($videoId: Int!, $position: Float!, $duration: Float!) {
    saveProgress(videoId: $videoId, position: $position, duration: $duration) {
      id
    }
  }
`)

export function usePlaybackProgress(videoRef: RefObject<HTMLVideoElement | null>, mediaId: number, pb: Playback | undefined, signedIn: boolean) {
  const qc = useQueryClient()
  const duration = pb?.media.duration ?? 0
  // Save progress regularly, when pausing, and when leaving.
  const save = useCallback(() => {
    const v = videoRef.current
    // Guests have nowhere to keep their place.
    if (!v || !duration || v.currentTime < 1 || !signedIn) return
    void request(SaveProgress, { videoId: mediaId, position: v.currentTime, duration })
      .then(() => {
        // So pages behind the player show where we are now.
        void qc.invalidateQueries({ queryKey: ['home'] })
        void qc.invalidateQueries({ queryKey: ['item', pb?.title.id] })
        void qc.invalidateQueries({ queryKey: ['library'] })
      })
      .catch(() => {})
  }, [videoRef, mediaId, duration, qc, pb?.title.id, signedIn])
  useEffect(() => {
    const id = setInterval(() => !videoRef.current?.paused && save(), 10_000)
    window.addEventListener('pagehide', save)
    return () => {
      clearInterval(id)
      window.removeEventListener('pagehide', save)
      save()
    }
  }, [save, videoRef])
  return save
}
