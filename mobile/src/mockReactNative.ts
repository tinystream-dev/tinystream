// SPDX-License-Identifier: AGPL-3.0-or-later

import { mock } from 'bun:test'

mock.module('react-native', () => ({
  Linking: {},
  TurboModuleRegistry: { get: () => null },
}))
