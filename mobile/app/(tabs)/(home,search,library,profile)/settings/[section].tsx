// SPDX-License-Identifier: AGPL-3.0-or-later
// One section of Settings.

import { useLocalSearchParams } from 'expo-router'
import { Scissors } from 'lucide-react-native'
import type { ComponentType } from 'react'
import { Page } from '../../../../src/components/Page'
import { Soon } from '../../../../src/components/Soon'
import { Empty } from '../../../../src/components/ui'
import { MusicSettings } from '../../../../src/settings/Music'
import { Account } from '../../../../src/settings/Account'
import { Appearance } from '../../../../src/settings/Appearance'
import { Credits } from '../../../../src/settings/Credits'
import { Device } from '../../../../src/settings/Device'
import { Automation } from '../../../../src/settings/downloads/Automation'
import { Profiles } from '../../../../src/settings/downloads/Profiles'
import { Renames } from '../../../../src/settings/downloads/Renames'
import { Sources } from '../../../../src/settings/downloads/Sources'
import { Torrents } from '../../../../src/settings/downloads/Torrents'
import { Libraries } from '../../../../src/settings/Libraries'
import { InstalledExtensions } from '../../../../src/settings/ManageExtensions'
import { ConfigFile, General, Skipped } from '../../../../src/settings/Server'
import { Users } from '../../../../src/settings/Users'
import { SettingsPage } from '../../../../src/settings/kit'
import { type SectionId, type SectionInfo, useSections } from '../../../../src/settings/sections'

type Screen = ComponentType<{ title: string }>

/** A section that's only content, with nothing to save above the tab bar. */
const plain = (Content: ComponentType): Screen =>
  function Plain({ title }) {
    return (
      <SettingsPage title={title}>
        <Content />
      </SettingsPage>
    )
  }

/** Each section's screen; the ones with something to save render their own page. */
const SCREENS: Record<SectionId, Screen> = {
  account: plain(Account),
  appearance: plain(Appearance),
  libraries: plain(Libraries),
  music: plain(MusicSettings),
  clips: plain(() => <Soon icon={Scissors} title="Clip settings come with clips" body="Set them in tinystream in a browser for now." />),
  skipped: plain(Skipped),
  downloads: Torrents,
  sources: plain(Sources),
  profiles: plain(Profiles),
  automation: Automation,
  renames: plain(Renames),
  server: General,
  users: plain(Users),
  file: ConfigFile,
  extensions: plain(InstalledExtensions),
  device: plain(Device),
  credits: plain(Credits),
}

export default function Section() {
  const { section } = useLocalSearchParams<{ section: SectionId }>()
  const info = useSections()
    .flatMap((g) => g.sections)
    .find((s): s is SectionInfo => s.id !== 'extension' && s.id === section)
  if (!info)
    return (
      <Page title="Settings">
        <Empty title="This isn't something you can change here" />
      </Page>
    )
  const Screen = SCREENS[info.id]
  return <Screen title={info.label} />
}
