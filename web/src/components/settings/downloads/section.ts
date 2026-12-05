// SPDX-License-Identifier: AGPL-3.0-or-later

import { graphql } from '../../../gql'
import { type Settings, request } from '../../../lib/api'
import { useConfigDraft } from '../../SettingsKit'

const SaveSection = graphql(`
  mutation SaveSection($patch: ConfigPatch!) {
    updateSettings(patch: $patch) {
      raw
    }
  }
`)

/** The sections of config.toml these screens edit as a whole. */
type Section = 'downloads' | 'automation' | 'requests'

/** A draft of one config section with save and discard, like the Server tab. */
export function useSection<K extends Section>(key: K) {
  return useConfigDraft(
    (settings: Settings) => settings[key],
    (draft) => request(SaveSection, { patch: { [key]: draft } }),
  )
}
