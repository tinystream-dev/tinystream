// SPDX-License-Identifier: AGPL-3.0-or-later
// The launcher icon as hctr drew it for Android (assets/android-icon, CC
// BY-NC-ND 4.0, see assets/logos/LICENSE.md): an adaptive icon with its own
// vector foreground and monochrome layer, copied in as it is.

import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { AndroidConfig, type ConfigPlugin, withAndroidManifest, withDangerousMod } from 'expo/config-plugins'

const plugin: ConfigPlugin = (config) => {
  config = withDangerousMod(config, [
    'android',
    (config) => {
      const res = join(config.modRequest.platformProjectRoot, 'app/src/main/res')
      cpSync(join(config.modRequest.projectRoot, 'assets/android-icon/res'), res, { recursive: true })
      return config
    },
  ])
  return withAndroidManifest(config, (config) => {
    const app = AndroidConfig.Manifest.getMainApplicationOrThrow(config.modResults)
    app.$['android:icon'] = '@mipmap/ic_cobia'
    app.$['android:roundIcon'] = '@mipmap/ic_cobia'
    return config
  })
}

export default plugin
