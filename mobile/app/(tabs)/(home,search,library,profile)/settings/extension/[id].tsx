// SPDX-License-Identifier: AGPL-3.0-or-later
// An extension's settings page, for admins.

import { useLocalSearchParams } from 'expo-router'
import { Page } from '../../../../../src/components/Page'
import { useExtensionSettings } from '../../../../../src/settings/Extensions'

export default function ExtensionSettings() {
  const { id } = useLocalSearchParams<{ id: string }>()
  const { title, body, footer } = useExtensionSettings(id)
  return (
    <Page title={title} footer={footer}>
      {body}
    </Page>
  )
}
