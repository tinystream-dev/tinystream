// SPDX-License-Identifier: AGPL-3.0-or-later

import { shortcut } from '@tinystream/shared/format'
import { Dialog } from './ui'

const SHORTCUTS: { group: string; keys: [string, string][] }[] = [
  {
    group: 'Anywhere',
    keys: [
      ['Ctrl+K', 'Search and commands'],
      ['/', 'Search'],
      ['?', 'This list'],
      ['N', 'Notifications'],
      ['G then H', 'Home'],
      ['G then C', 'Calendar'],
      ['G then A', 'Discover'],
      ['G then R', 'Requests'],
      ['G then D', 'Downloads'],
      ['G then W', 'Wanted'],
      ['G then X', 'Clips'],
      ['G then S', 'Settings'],
    ],
  },
  {
    group: 'Watching',
    keys: [
      ['Space  K', 'Play or pause'],
      ['←  →', 'Back or forward 5 s'],
      ['J  L', 'Back or forward 10 s'],
      ['↑  ↓', 'Volume'],
      ['M', 'Mute'],
      ['F', 'Full screen'],
      ['C', 'Next subtitle track'],
      ['S', 'Skip opening or credits'],
      ['N', 'Next episode'],
      ['<  >', 'Slower or faster'],
      ['P', 'Picture in picture'],
      ['X', 'Make a clip'],
      ['Shift+S', 'Take a screenshot'],
      ['0–9', 'Jump to 0–90%'],
    ],
  },
]

export function Shortcuts({ onClose }: { onClose: () => void }) {
  return (
    <Dialog onClose={onClose} width="max-w-2xl">
      <p className="text-[15px] font-medium">Keyboard shortcuts</p>
      <div className="mt-5 grid gap-x-8 gap-y-6 sm:grid-cols-2">
        {SHORTCUTS.map((g) => (
          <div key={g.group}>
            <p className="mb-2 text-xs text-ink-3">{g.group}</p>
            <div className="space-y-1.5">
              {g.keys.map(([k, what]) => (
                <div key={k} className="flex items-center gap-3 text-sm">
                  <span className="flex-1 text-ink-2">{what}</span>
                  <span className="flex gap-1">
                    {k.split(/\s+/).map((part, i) =>
                      part === 'then' ? (
                        <span key={i} className="text-2xs text-ink-3">
                          then
                        </span>
                      ) : (
                        <kbd key={i} className="min-w-6 rounded-md border border-line-strong bg-panel px-1.5 py-0.5 text-center font-sans text-2xs text-ink">
                          {shortcut(part)}
                        </kbd>
                      ),
                    )}
                  </span>
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>
    </Dialog>
  )
}
