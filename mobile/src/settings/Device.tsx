// SPDX-License-Identifier: AGPL-3.0-or-later
// Settings that belong to this phone rather than to an account on a server.

import * as Clipboard from 'expo-clipboard'
import Constants from 'expo-constants'
import { useRouter } from 'expo-router'
import { Bell, Bug, ClipboardCopy, Settings2 } from 'lucide-react-native'
import { useState } from 'react'
import { Text, View } from 'react-native'
import { type HapticIntensity, haptic, hapticIntensity, setHapticIntensity } from '../../modules/haptics'
import { openNotificationSettings } from '../../modules/notify'
import { backgroundChecks, setBackgroundChecks } from '../background'
import { toast, toastError } from '../components/Feedback'
import { Button, Field, Group, Input, ListRow, Segmented, Toggle } from '../components/ui'
import { logText } from '../log'
import { quietHours } from '../notificationSettings'
import { useStatus } from '../queries'
import { clock, minutes } from '../quietHours'
import { useSession } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { themeSongs } from '../themeSongs'
import { checkForUpdates } from '../updates'
import { Card, FormRow } from './kit'

const ICON_INSET = 50

export function Device() {
  const router = useRouter()
  const { tokens } = useTheme()
  const { data: status } = useStatus()
  const [haptics, setHaptics] = useState<HapticIntensity>(hapticIntensity)
  const themes = themeSongs.use()
  const updates = checkForUpdates.use()
  const background = backgroundChecks.use()
  const icon = (Icon: typeof Bell) => <Icon size={20} color={tokens['ink-2']} />
  return (
    <>
      <Card title="Haptics" description="How much the phone answers your touch.">
        <Segmented<HapticIntensity>
          value={haptics}
          options={[
            { value: 'off', label: 'Off' },
            { value: 'subtle', label: 'Subtle' },
            { value: 'full', label: 'Full' },
          ]}
          onChange={(level) => {
            setHapticIntensity(level)
            setHaptics(level)
            haptic('success')
          }}
        />
      </Card>

      <Group title="Notifications" description="The app asks your servers for new notifications every 15 minutes or so, while it's closed too. Android may wait longer to save battery." divided dividerInset={ICON_INSET}>
        <ListRow
          icon={icon(Bell)}
          label="Check in the background"
          right={<Toggle label="Check in the background" value={background} onChange={(on) => void setBackgroundChecks(on).catch(toastError)} />}
        />
        <ListRow icon={icon(Settings2)} label="Android notification settings" onPress={openNotificationSettings} />
      </Group>

      <QuietHoursSettings />

      <Group title="Playback">
        <ListRow label="Play theme songs" right={<Toggle label="Play theme songs" value={themes} onChange={themeSongs.set} />} />
      </Group>

      <Group title="Updates" description="Once a day, asks GitHub whether there's a newer release. Nothing else is sent.">
        <ListRow label="Check for updates" right={<Toggle label="Check for updates" value={updates} onChange={(on) => checkForUpdates.set(on)} />} />
      </Group>

      <Group title="Troubleshooting" description="The log has no passwords or tokens in it, nor the addresses' query strings." divided dividerInset={ICON_INSET}>
        <ListRow
          icon={icon(ClipboardCopy)}
          label="Copy debug log"
          chevron={false}
          onPress={async () => {
            await Clipboard.setStringAsync(logText())
            toast({ title: 'Debug log copied', tone: 'ok' })
          }}
        />
        <ListRow icon={icon(Bug)} label="Debug screen" onPress={() => router.push('/debug')} />
      </Group>

      <Group title="About" divided>
        <ListRow label="This app" value={Constants.expoConfig?.version ?? '—'} />
        <ListRow label="The server" value={status?.server.version ?? '—'} />
      </Group>
    </>
  )
}

function QuietHoursSettings() {
  const { server } = useSession()
  const hours = quietHours.use()[server.id]
  const [from, setFrom] = useState(clock(hours?.start ?? 22 * 60))
  const [until, setUntil] = useState(clock(hours?.end ?? 7 * 60))
  const start = minutes(from)
  const end = minutes(until)
  const valid = start !== null && end !== null && start !== end
  const save = (on: boolean) => {
    const next = { ...quietHours.get() }
    if (on) {
      if (!valid) return
      next[server.id] = { start, end }
      setFrom(clock(start))
      setUntil(clock(end))
    } else {
      delete next[server.id]
      setFrom(clock(hours?.start ?? 22 * 60))
      setUntil(clock(hours?.end ?? 7 * 60))
    }
    quietHours.set(next)
  }
  return (
    <Card title="Quiet hours" description="Silence alerts on this phone during local hours. Notices stay unread in the inbox.">
      <View className="gap-4">
        <FormRow label={server.name} hint={server.username}>
          <Toggle label={`Quiet hours for ${server.name}`} value={!!hours} onChange={save} />
        </FormRow>
        {hours && (
          <>
            <View className="flex-row gap-3">
              <View className="flex-1">
                <Field label="From">
                  <Input accessibilityLabel="Quiet hours start" keyboardType="number-pad" selectTextOnFocus value={from} onChangeText={setFrom} maxLength={5} />
                </Field>
              </View>
              <View className="flex-1">
                <Field label="Until">
                  <Input accessibilityLabel="Quiet hours end" keyboardType="number-pad" selectTextOnFocus value={until} onChangeText={setUntil} maxLength={5} />
                </Field>
              </View>
            </View>
            {!valid && <Text className="font-sans text-sm text-danger">Enter two different 24-hour times, such as 2200 and 0700.</Text>}
            {(hours.start !== start || hours.end !== end) && (
              <Button variant="primary" disabled={!valid} onPress={() => save(true)}>Save quiet hours</Button>
            )}
          </>
        )}
      </View>
    </Card>
  )
}
