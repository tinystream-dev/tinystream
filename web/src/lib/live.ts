// SPDX-License-Identifier: AGPL-3.0-or-later

import type { QueryClient } from '@tanstack/react-query'
import { invalidate, stale } from '@tinystream/shared/queryKeys'

export function refreshLibrary(client: QueryClient, library: string) {
  return invalidate(client, stale.library(library))
}
