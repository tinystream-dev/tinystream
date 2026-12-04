// SPDX-License-Identifier: AGPL-3.0-or-later
// The task the music service starts while it plays, which never finishes, so
// Android keeps the app's JavaScript running to queue what's next.

import { AppRegistry } from 'react-native'
AppRegistry.registerHeadlessTask('TinystreamMusic', () => () => new Promise<void>(() => {}))
