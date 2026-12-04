// SPDX-License-Identifier: AGPL-3.0-or-later

import { Copy } from 'lucide-react'
import { toast } from './feedback'
import { IconButton } from './ui'

export function Copyable({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center gap-3 text-sm">
      <span className="w-24 shrink-0 text-ink-3">{label}</span>
      <code className="min-w-0 flex-1 truncate font-mono text-[13px]">{value}</code>
      <IconButton
        label={`Copy ${label.toLowerCase()}`}
        onClick={() => void navigator.clipboard.writeText(value).then(() => toast({ title: 'Copied', tone: 'ok' }))}
      >
        <Copy className="size-3.5" />
      </IconButton>
    </div>
  )
}
