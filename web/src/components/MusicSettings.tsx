// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { graphql } from '../gql'
import { type MusicConfig, request } from '../lib/api'
import { toastError } from './feedback'
import { Card, Row, useSave, useSettings } from './SettingsKit'
import { Button, Field, Input, Toggle } from './ui'

const SaveMusicConfig = graphql(`
  mutation SaveMusicConfig($music: MusicConfigInput!) {
    updateSettings(patch: { music: $music }) {
      music {
        onlineLyrics
      }
    }
  }
`)

/** Settings → Music: lyrics from the internet, and levelling volume. */
export function MusicSettings() {
  const { data } = useSettings()
  const refresh = useSave()
  const [draft, setDraft] = useState<MusicConfig | null>(null)
  useEffect(() => {
    if (data && !draft) setDraft(structuredClone(data.music))
  }, [data, draft])
  const save = useMutation({ mutationFn: () => request(SaveMusicConfig, { music: draft! }), onSuccess: refresh, onError: toastError })
  if (!draft || !data) return null
  const changed = JSON.stringify(draft) !== JSON.stringify(data.music)
  return (
    <Card
      title="Music"
      description="How music plays everywhere: in tinystream and in every music app."
      aside={
        <Button variant="primary" disabled={!changed || save.isPending} onClick={() => save.mutate()}>
          Save
        </Button>
      }
    >
      <div className="space-y-5">
        <Row label="Even out volume" hint="Measures songs without ReplayGain in their tags, while nothing else is going on; one about to play is measured right away">
          <Toggle label="Even out volume" checked={draft.analyzeLoudness} onChange={(v) => setDraft({ ...draft, analyzeLoudness: v })} />
        </Row>
        <Row label="Look up lyrics online" hint="When a song has none in its tags or beside it, they're fetched from LRCLIB and kept">
          <Toggle label="Look up lyrics online" checked={draft.onlineLyrics} onChange={(v) => setDraft({ ...draft, onlineLyrics: v })} />
        </Row>
        {draft.onlineLyrics && (
          <Field label="Lyrics server">
            <Input value={draft.lyricsUrl} onChange={(e) => setDraft({ ...draft, lyricsUrl: e.target.value })} placeholder="https://lrclib.net" />
          </Field>
        )}
      </div>
    </Card>
  )
}
