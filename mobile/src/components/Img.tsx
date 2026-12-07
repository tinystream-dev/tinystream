// SPDX-License-Identifier: AGPL-3.0-or-later
// Every picture from a server: images, artwork and covers need the token,
// so they're fetched with it, and kept on disk.

import { Image, type ImageProps } from 'expo-image'
import { PixelRatio } from 'react-native'
import { resolve } from '../lib/address'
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

export function Img({ src, transition = 200, ...rest }: ImgProps) {
  const connection = useConnection()
  const source =
    src && connection ? { uri: resolve(connection.origin, src), headers: authHeaders(connection.token) } : null
  return <Image source={source} cachePolicy="disk" transition={transition} {...rest} />
}
