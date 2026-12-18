// SPDX-License-Identifier: AGPL-3.0-or-later

import { ChevronDown, ChevronUp, GripVertical, X } from 'lucide-react'
import { useState } from 'react'
import { duration } from './api'
import { Cover, Playing } from './components'
import { music, usePlayer } from './player'

const action = 'grid size-8 place-items-center rounded-lg text-ink-2 hover:bg-press hover:text-ink disabled:opacity-30'

export function QueueRows({ room = false, canMove = true }: { room?: boolean; canMove?: boolean }) {
  const queue = usePlayer((s) => s.queue)
  const index = usePlayer((s) => s.index)
  const paused = usePlayer((s) => !s.playing)
  const [dragging, setDragging] = useState<string | null>(null)
  const from = dragging ? queue.findIndex((e) => e.uid === dragging) : -1

  return queue.map((e, i) => {
    const movable = canMove && i > index && queue.length > index + 2
    const target = movable && from > index && from !== i
    return (
      <div
        key={e.uid}
        data-current={i === index || undefined}
        onDragOver={(event) => {
          if (target) event.preventDefault()
        }}
        onDrop={(event) => {
          if (!target) return
          event.preventDefault()
          setDragging(null)
          music.move(from, i)
        }}
        className={`flex items-center gap-1 rounded-xl px-2 py-1.5 transition-colors ${i < index ? 'opacity-45' : ''} ${i === index ? 'bg-press' : ''} ${target ? 'hover:bg-press' : 'hover:bg-hover'} ${dragging === e.uid ? 'opacity-45' : ''}`}
      >
        <button disabled={i === index} onClick={() => music.jumpTo(i)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
          <span className="relative shrink-0">
            <Cover src={e.track.cover} size={40} className="size-10" />
            {i === index && (
              <span className="absolute inset-0 grid place-items-center rounded-md bg-media-shade/55 text-media-ink">
                <Playing paused={paused} />
              </span>
            )}
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-sm">{e.track.title}</span>
            <span className="block truncate text-xs text-ink-3">{e.track.artist}</span>
          </span>
          {!room && <span className="text-xs text-ink-3 tabular max-sm:hidden">{duration(e.track.duration)}</span>}
        </button>
        {movable && (
          <span className="flex items-center">
            <button className={action} aria-label={`Move ${e.track.title} up`} disabled={i === index + 1} onClick={() => music.move(i, i - 1)}>
              <ChevronUp className="size-4" />
            </button>
            <button className={action} aria-label={`Move ${e.track.title} down`} disabled={i === queue.length - 1} onClick={() => music.move(i, i + 1)}>
              <ChevronDown className="size-4" />
            </button>
            <span
              draggable
              title="Drag to reorder"
              className="cursor-grab p-1 text-ink-3 active:cursor-grabbing"
              onDragStart={(event) => {
                event.dataTransfer.effectAllowed = 'move'
                event.dataTransfer.setData('text/plain', e.uid)
                setDragging(e.uid)
              }}
              onDragEnd={() => setDragging(null)}
            >
              <GripVertical className="size-4" />
            </span>
          </span>
        )}
        {!room && i !== index && (
          <button aria-label="Remove from queue" onClick={() => music.remove(e.uid)} className={action}>
            <X className="size-3.5" />
          </button>
        )}
      </div>
    )
  })
}
