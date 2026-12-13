// SPDX-License-Identifier: AGPL-3.0-or-later

import type { QuietHours } from './quietHours'
import { stored } from './storage'

/** One local schedule per saved server account. */
export const quietHours = stored<Partial<Record<string, QuietHours>>>('notify.quiet', {})
