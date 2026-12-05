// SPDX-License-Identifier: AGPL-3.0-or-later
// What web shows as a popover menu: a sheet of actions, opened by a long
// press or an overflow button.

import type { ReactNode } from 'react'
import { Text, View } from 'react-native'
import { useTheme } from '../theme/ThemeProvider'
import { DISABLED_OPACITY } from '../theme/materials'
import { Sheet } from './Sheet'
import { Press } from './ui'

export type MenuItem = {
  label: string
  icon?: (color: string) => ReactNode
  onPress: () => void
  danger?: boolean
  disabled?: boolean
}

export function Menu({
  open,
  onClose,
  header,
  items,
  note,
}: {
  open: boolean
  onClose: () => void
  header?: ReactNode
  items: (MenuItem | false | null | undefined)[]
  /** Said when there's nothing to do. */
  note?: string
}) {
  const { tokens } = useTheme()
  const shown = items.filter((i): i is MenuItem => !!i)
  return (
    <Sheet open={open} onClose={onClose} inset={8}>
      {header && <View className="mb-2 px-3">{header}</View>}
      {shown.length === 0 && note && <Text className="font-sans px-3 py-3 text-sm text-ink-3">{note}</Text>}
      {shown.map((item) => (
        <Press
          key={item.label}
          radius={8}
          disabled={item.disabled}
          onPress={() => {
            onClose()
            item.onPress()
          }}
          style={{ opacity: item.disabled ? DISABLED_OPACITY : 1 }}
          contentStyle={{ height: 44, flexDirection: 'row', alignItems: 'center', gap: 12, paddingHorizontal: 12 }}
        >
          {item.icon && <View style={{ width: 18, alignItems: 'center' }}>{item.icon(item.danger ? tokens.danger : tokens['ink-3'])}</View>}
          <Text className={`font-sans flex-1 text-body ${item.danger ? 'text-danger' : 'text-ink-2'}`} numberOfLines={1}>
            {item.label}
          </Text>
        </Press>
      ))}
    </Sheet>
  )
}
