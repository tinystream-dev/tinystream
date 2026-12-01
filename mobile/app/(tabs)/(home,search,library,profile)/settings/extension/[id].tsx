// SPDX-License-Identifier: AGPL-3.0-or-later
// An installed extension, for people who manage extensions.

import { useLocalSearchParams } from 'expo-router'
import { Page } from '../../../../../src/components/Page'
import { useExtensionPage } from '../../../../../src/settings/ManageExtensions'

export default function Extension() {
  const { id } = useLocalSearchParams<{ id: string }>()
  const { title, body, footer } = useExtensionPage(id)
  return (
    <Page title={title} footer={footer}>
      {body}
    </Page>
  )
}
