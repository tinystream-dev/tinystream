// SPDX-License-Identifier: AGPL-3.0-or-later

import { dismiss, toast } from '../components/feedback'
import type { SubtitleRenderer } from './subtitles'

/** Only the last selection can update the menu and preferences, including after a retry. */
export function loadSubtitle(renderer: Pick<SubtitleRenderer, 'show'>, id: string | null, onLoaded: () => void) {
  let cancelled = false
  let notice: number | undefined
  const load = async () => {
    if (cancelled) return
    try {
      await renderer.show(id)
    } catch (e) {
      if (!cancelled) {
        notice = toast({
          title: 'Couldn’t change subtitles',
          body: (e as Error).message,
          tone: 'danger',
          action: { label: 'Retry', run: load },
        })
      }
      return
    }
    if (!cancelled) onLoaded()
  }
  void load()
  return () => {
    cancelled = true
    if (notice !== undefined) dismiss(notice)
  }
}
