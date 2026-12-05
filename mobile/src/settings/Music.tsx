// SPDX-License-Identifier: AGPL-3.0-or-later
import type { GainMode } from '@tinystream/shared/music'
import { View } from 'react-native'
import { Field, Input, Select, Toggle } from '../components/ui'
import { useMusic } from '../music/context'
import { useMe } from '../queries'
import { AppPasswords } from './Account'
import { Card, DraftBar, FormRow, useDraft } from './kit'

export function MusicSettings() {
  const admin = useMe()?.isAdmin
  const { music, usePlayer } = useMusic(),
    settings = usePlayer((s) => s.settings)
  return (
    <>
      <Card title="Playback" description="How music plays on this phone.">
        <View className="gap-4">
          <Field label="Volume levelling">
            <Select
              title="Volume levelling"
              value={settings.gain}
              onChange={(gain: GainMode) => music.settings({ gain })}
              options={[
                { value: 'off', label: 'ReplayGain off' },
                { value: 'track', label: 'Track gain' },
                { value: 'album', label: 'Album gain' },
                { value: 'auto', label: 'Automatic gain' },
              ]}
            />
          </Field>
          <Field label="Crossfade" hint="Seconds between songs, up to 12">
            <Input
              accessibilityLabel="Crossfade seconds"
              keyboardType="numeric"
              value={String(settings.crossfade)}
              onChangeText={(value) => {
                const n = Number(value)
                if (Number.isFinite(n)) music.settings({ crossfade: Math.max(0, Math.min(12, n)) })
              }}
            />
          </Field>
        </View>
      </Card>
      {admin && <ServerMusicSettings />}
      <AppPasswords />
    </>
  )
}

function ServerMusicSettings() {
  const music = useDraft(
    (s) => s.music,
    (music) => ({ music }),
  )
  const { draft, set } = music
  if (!draft) return null
  return (
    <>
      <Card title="Music" description="How music plays everywhere: in tinystream and in every music app.">
        <View className="gap-5">
          <FormRow label="Even out volume" hint="Measures songs without ReplayGain in their tags, while nothing else is going on; one about to play is measured right away">
            <Toggle
              label="Even out volume"
              value={draft.analyzeLoudness}
              onChange={(v) =>
                set((d) => {
                  d.analyzeLoudness = v
                })
              }
            />
          </FormRow>
          <FormRow label="Look up lyrics online" hint="When a song has none in its tags or beside it, they're fetched from LRCLIB and kept">
            <Toggle
              label="Look up lyrics online"
              value={draft.onlineLyrics}
              onChange={(v) =>
                set((d) => {
                  d.onlineLyrics = v
                })
              }
            />
          </FormRow>
          {draft.onlineLyrics && (
            <Field label="Lyrics server">
              <Input
                value={draft.lyricsUrl}
                placeholder="https://lrclib.net"
                onChangeText={(v) =>
                  set((d) => {
                    d.lyricsUrl = v
                  })
                }
              />
            </Field>
          )}
        </View>
      </Card>
      <DraftBar draft={music} />
    </>
  )
}
