// SPDX-License-Identifier: AGPL-3.0-or-later
// Keeps what's on screen in step with the server (web's useLiveUpdates):
// scans, metadata, config edits, lists that changed, and new notifications,
// which also show as a toast.

import { useQueryClient } from '@tanstack/react-query'
import { invalidate, keys, stale, staleList } from '@tinystream/shared/queryKeys'
import { useEffect, useRef } from 'react'
import { graphql } from '../gql'
import { useFollow } from '../nav'
import { receive, refresh as refreshNotifications } from '../notifications'
import { useMe } from '../queries'
import { useMusic } from '../music/context'
import { useApi } from '../session'
import { toast } from './Feedback'

const EventsSubscription = graphql(`
  subscription Events {
    events {
      __typename
      ... on ConfigChanged {
        error
      }
      ... on ScanFinished {
        library
      }
      ... on LibraryChanged {
        library
      }
      ... on MetadataChanged {
        titleId
        status
      }
      ... on ListChanged {
        list
      }
      ... on SeriesChanged {
        seriesId
      }
      ... on EpisodesImported {
        library
      }
      ... on NotificationReceived {
        notification {
          ...NotificationFields
        }
      }
      ... on QueueChanged { by }
      ... on PlaybackChanged { client trackId position paused }
      ... on ExtensionViewChanged { extension }
      ... on ClipChanged {
        clipId
      }
    }
  }
`)

export function LiveUpdates() {
  const api = useApi()
  const music = useMusic()
  const qc = useQueryClient()
  const signedIn = !!useMe()
  // The latest, without subscribing again each time the app goes somewhere.
  const latest = useFollow()
  const follow = useRef(latest)
  follow.current = latest

  useEffect(() => {
    if (!signedIn) return
    // Anything that arrived while disconnected.
    const onConnected = () => { refreshNotifications(qc); void music.refreshFromServer().catch(console.warn) }
    return api.subscribe(
      EventsSubscription,
      {},
      ({ events: e }) => {
        switch (e.__typename) {
          case 'QueueChanged':
            if (e.by !== 'Android') void music.refreshFromServer().catch(console.warn)
            break
          case 'PlaybackChanged':
            if (e.client !== 'Android') void music.followRemote(e.client, e.trackId ?? null, e.position, e.paused).catch(console.warn)
            break
          case 'LibraryChanged':
          case 'ScanFinished':
            void invalidate(qc, stale.library(e.library))
            break
          case 'MetadataChanged':
            if (e.status !== 'FETCHING') void invalidate(qc, stale.metadata(e.titleId))
            break
          case 'ConfigChanged':
            void invalidate(qc, stale.config)
            break
          case 'ListChanged':
            if (e.list === 'NOTIFICATIONS') refreshNotifications(qc)
            else void invalidate(qc, staleList(e.list))
            break
          case 'ExtensionViewChanged':
            void invalidate(qc, [keys.extensionView(e.extension)])
            break
          case 'SeriesChanged':
            void invalidate(qc, stale.series)
            break
          case 'NotificationReceived': {
            const n = e.notification
            receive(qc, n)
            toast({ title: n.title, body: n.body, image: n.image, onPress: n.link ? () => follow.current(n.link) : undefined })
            break
          }
          case 'ClipChanged':
            void invalidate(qc, stale.clips(e.clipId))
            break
          case 'EpisodesImported':
            void invalidate(qc, stale.imported)
            break
        }
      },
      onConnected,
    )
  }, [api, qc, signedIn, music])

  return null
}
