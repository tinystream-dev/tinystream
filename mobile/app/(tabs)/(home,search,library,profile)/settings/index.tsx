// SPDX-License-Identifier: AGPL-3.0-or-later
// Settings (web/src/routes/settings.tsx): its sections as a grouped list,
// each a screen of its own.

import { Page } from '../../../../src/components/Page'
import { Group, ListRow } from '../../../../src/components/ui'
import { useGo } from '../../../../src/nav'
import { ConfigError } from '../../../../src/settings/kit'
import { useSections } from '../../../../src/settings/sections'
import { useTheme } from '../../../../src/theme/ThemeProvider'

const ICON_INSET = 50

export default function Settings() {
  const go = useGo()
  const groups = useSections()
  const { tokens } = useTheme()
  return (
    <Page title="Settings">
      <ConfigError />
      {groups.map((g) => (
        <Group key={g.title} title={g.sections.length > 1 ? g.title : undefined} divided dividerInset={ICON_INSET}>
          {g.sections.map((s) => (
            <ListRow
              key={s.id === 'extension' ? s.extension : s.id}
              icon={<s.icon size={20} color={tokens['ink-2']} />}
              label={s.label}
              onPress={() => go(s.id === 'extension' ? `settings/extension/${s.extension}` : `settings/${s.id}`)}
            />
          ))}
        </Group>
      ))}
    </Page>
  )
}
