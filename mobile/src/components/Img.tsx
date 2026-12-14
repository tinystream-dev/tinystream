// SPDX-License-Identifier: AGPL-3.0-or-later
// Only artwork on the connected server receives the session token.

import { Image, type ImageProps } from 'expo-image'
import { useMemo } from 'react'
import { PixelRatio } from 'react-native'
import { resolve, sameOrigin } from '../lib/address'
import { authHeaders } from '../lib/graphql'
import { useConnection } from '../session'

export const POSTER_WIDTH = 192
export const STILL_WIDTH = 180
export const CARD_WIDTH = 320
export const BACKDROP_WIDTH = 640

/** A server artwork path scaled to `width` logical pixels (capped at 2x DPR); external URLs stay as-is. */
export function sizedImage(url: string | null | undefined, width: number): string | null {
  if (!url) return null
  if (!url.startsWith('/api/')) return url
  const px = Math.round(width * Math.min(PixelRatio.get(), 2))
  return `${url}${url.includes('?') ? '&' : '?'}size=${px}`
}

export type ImgProps = Omit<ImageProps, 'source'> & {
  /** A path on the server (`/api/images/…`) or a full URL. */
  src: string | null | undefined
}

/** Pictures that have been on screen, which show straight away next time: only new ones fade in. */
const seen = new Set<string>()
const REMEMBERED = 2000

function remember(uri: string) {
  seen.delete(uri)
  seen.add(uri)
  if (seen.size > REMEMBERED) seen.delete(seen.values().next().value!)
}

export function Img({ src, transition = 200, onDisplay, ...rest }: ImgProps) {
  const connection = useConnection()
  const uri = src && connection ? resolve(connection.origin, src) : null
  const source = useMemo(() => {
    if (!uri || !connection) return null
    return sameOrigin(connection.origin, uri) ? { uri, headers: authHeaders(connection.token) } : { uri }
  }, [uri, connection])
  return (
    <Image
      source={source}
      cachePolicy="memory-disk"
      transition={uri && seen.has(uri) ? 0 : transition}
      onDisplay={() => {
        if (uri) remember(uri)
        onDisplay?.()
      }}
      {...rest}
    />
  )
}
