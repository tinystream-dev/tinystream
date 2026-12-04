// SPDX-License-Identifier: AGPL-3.0-or-later
// What the video and book libraries share, so that one page can show either
// and switching between them changes only what's in it.

import { type ReactNode, useEffect, useMemo, useState } from 'react'
import { type FlatListProps, Text, View } from 'react-native'

export const GAP = 12

/** What a library gives the page: its chips, and the grid of what's in it. */
export type LibraryView = {
  /** Its titles have arrived. */
  ready: boolean
  /** Under the switcher: filters, how many there are, and what stands in for them until they arrive. */
  controls: ReactNode
  list: GridList
  refetch: () => Promise<unknown>
}

export type GridList = Omit<FlatListProps<never>, 'data' | 'onScroll' | 'ListHeaderComponent'> & { data: never[] }

const grid = {
  numColumns: 3,
  columnWrapperStyle: { gap: GAP, paddingHorizontal: 20 },
  contentContainerStyle: { rowGap: 20 },
  initialNumToRender: 6,
  maxToRenderPerBatch: 4,
  windowSize: 5,
}

/** A grid of covers in rows of three; a row is one item of the list, so these counts are in rows. */
export function coverGrid<T>(list: Omit<FlatListProps<T>, 'data' | 'numColumns' | 'onScroll' | 'ListHeaderComponent'> & { data: T[] }) {
  return { ...grid, ...list } as unknown as GridList
}

const FIRST = 18

/**
 * `items` cut to the first screenful until the list has settled on `scope`
 * (a library): a list's rendered range is kept across new data, so one
 * switched to would otherwise mount as many covers as the last had scrolled
 * through before its first frame.
 */
export function useStaged<T>(items: T[], scope: string | null) {
  const [settled, setSettled] = useState<string | null>(null)
  useEffect(() => {
    if (settled === scope) return
    const t = setTimeout(() => setSettled(scope), 100)
    return () => clearTimeout(t)
  }, [settled, scope])
  return useMemo(() => (settled === scope ? items : items.slice(0, FIRST)), [items, settled, scope])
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
