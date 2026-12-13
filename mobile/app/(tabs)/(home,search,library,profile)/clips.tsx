// SPDX-License-Identifier: AGPL-3.0-or-later
// Clips' place, until they're built (#49).

import { useLocalSearchParams } from 'expo-router'
import { Scissors } from 'lucide-react-native'
import { useEffect } from 'react'
import { Linking } from 'react-native'
import { toastError } from '../../../src/components/Feedback'
import { Page } from '../../../src/components/Page'
import { Soon } from '../../../src/components/Soon'
import { Button } from '../../../src/components/ui'
import { useApi } from '../../../src/session'

export default function Clips() {
  const { clip } = useLocalSearchParams<{ clip?: string }>()
  const { origin } = useApi()
  const url = clip ? `${origin}/clips?clip=${encodeURIComponent(clip)}` : null
  useEffect(() => {
    if (url) void Linking.openURL(url).catch(toastError)
  }, [url])

  return (
    <Page title="Clips">
      <Soon icon={Scissors} title="Clips come soon" body="Making, watching and sharing clips isn't in the app yet. Open Clips in Cobia in a browser for now." />
      {url && <Button onPress={() => void Linking.openURL(url).catch(toastError)}>Open clip in browser</Button>}
    </Page>
  )
}
