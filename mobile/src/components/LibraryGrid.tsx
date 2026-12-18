// SPDX-License-Identifier: AGPL-3.0-or-later
// What the video and book libraries share, so that the page can keep one of
// either mounted for each library that's been looked at.

import type { ReactNode } from 'react'
import { type FlatListProps, Text, View } from 'react-native'
import { GUTTER } from '../theme/layout'
import { PosterGridSkeleton } from './Skeleton'
import { Button, ErrorText } from './ui'

export const GAP = 12

/** What a library gives the page: its filters, and the grid of what's in it. */
export type LibraryView = {
  /** Its titles have arrived. */
  ready: boolean
  /** Under the switcher: filters, how many there are, and what stands in for them until they arrive. */
  controls: ReactNode
  list: GridList
  refetch: () => Promise<unknown>
}

export function LibraryPlaceholder({ error, refetch }: { error: Error | null; refetch: () => Promise<unknown> }) {
  if (!error) return <PosterGridSkeleton />
  return (
    <View className="gap-3">
      <ErrorText>{error.message}</ErrorText>
      <Button onPress={() => void refetch()}>Retry</Button>
    </View>
  )
}

export type GridList = Omit<FlatListProps<never>, 'data' | 'onScroll' | 'ListHeaderComponent'> & { data: never[] }

const grid = {
  numColumns: 3,
  columnWrapperStyle: { gap: GAP, paddingHorizontal: GUTTER },
  contentContainerStyle: { rowGap: 20 },
  initialNumToRender: 6,
  maxToRenderPerBatch: 4,
  windowSize: 5,
}

/** A grid of covers in rows of three; a row is one item of the list, so these counts are in rows. */
export function coverGrid<T>(list: Omit<FlatListProps<T>, 'data' | 'numColumns' | 'onScroll' | 'ListHeaderComponent'> & { data: T[] }) {
  return { ...grid, ...list } as unknown as GridList
}

/** web's row of filters and sort: side by side where they fit, the sort under the filters where they don't. */
export function ControlRow({ children }: { children: ReactNode }) {
  return <View style={{ flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: GAP }}>{children}</View>
}

/** How many there are, in a line that keeps its height while they're not known. */
export function Count({ shown, total, noun }: { shown: number; total: number | undefined; noun: string }) {
  return (
    <View style={{ minHeight: 16 }}>
      {total !== undefined && (
        <Text className="font-sans text-xs text-ink-3">{shown === total ? `${total} ${noun}${total === 1 ? '' : 's'}` : `${shown} of ${total}`}</Text>
      )}
    </View>
  )
}
