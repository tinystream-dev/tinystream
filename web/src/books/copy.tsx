// SPDX-License-Identifier: AGPL-3.0-or-later

import { ask, toast } from '../components/feedback'

export async function copyQuote(value: string, kind: 'text' | 'link' = 'text'): Promise<boolean> {
  const link = kind === 'link'
  for (;;) {
    try {
      await navigator.clipboard.writeText(value)
    } catch {
      const retry = await ask({
        title: 'Couldn’t copy to the clipboard',
        body: (
          <label>
            Select and copy the {link ? 'link' : 'quote'} below, or allow clipboard access and try again.
            <textarea
              className="mt-3 w-full rounded-lg border border-line p-2 text-ink"
              rows={link ? 2 : 5}
              readOnly
              value={value}
              onFocus={(e) => e.currentTarget.select()}
            />
          </label>
        ),
        confirm: 'Try again',
      })
      if (!retry) return false
      continue
    }
    toast({ title: link ? 'Link copied' : 'Copied', body: link ? value : undefined, tone: 'ok' })
    return true
  }
}
