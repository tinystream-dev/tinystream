// SPDX-License-Identifier: AGPL-3.0-or-later

import { Search } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { type BookDocument, chapterAt, percent } from '@cobia/shared/books'
import { IconButton, Panel, Popover } from '../components/ui'
import { findMatches } from './search'

const PAGE = 50

export function Find({ doc, onJump }: { doc: BookDocument; onJump: (position: number) => void }) {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [limit, setLimit] = useState(PAGE)
  const input = useRef<HTMLInputElement>(null)
  const matches = useMemo(() => findMatches(doc, query, limit + 1), [doc, query, limit])

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey || event.key.toLowerCase() !== 'f') return
      event.preventDefault()
      setOpen(true)
      input.current?.select()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  const jump = (position: number) => {
    setOpen(false)
    onJump(position)
  }

  return (
    <Popover
      open={open}
      onOpenChange={setOpen}
      trigger={({ toggle }) => (
        <IconButton label="Find in book (Ctrl+F)" onClick={toggle}>
          <Search className="size-4.5" />
        </IconButton>
      )}
    >
      {() => (
        <Panel className="w-96 max-w-[calc(100vw-5rem)] p-1.5">
          <input
            ref={input}
            autoFocus
            type="search"
            maxLength={1024}
            aria-label="Find in book"
            placeholder="Find in book"
            className="w-full rounded-lg bg-hover px-3 py-2 text-sm"
            value={query}
            onFocus={(event) => event.target.select()}
            onChange={(event) => {
              setQuery(event.target.value)
              setLimit(PAGE)
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.nativeEvent.isComposing && matches.length) jump(matches[0].position)
            }}
          />
          <div key={query} className="max-h-[50dvh] overflow-y-auto overscroll-contain">
            {query.trim() && !matches.length && <p role="status" className="p-3 text-sm text-ink-3">No matches</p>}
            {matches.slice(0, limit).map((match) => (
              <button key={match.position} onClick={() => jump(match.position)} className="block w-full rounded-lg p-2 text-left hover:bg-hover">
                <span className="block truncate text-xs text-ink-3">
                  {chapterAt(doc.chapters, match.position)?.title ?? 'Book'} · {percent(match.position, doc.length)}%
                </span>
                <span className="text-sm break-words">
                  {match.before}<mark className="bg-highlight/25 text-inherit">{match.hit}</mark>{match.after}
                </span>
              </button>
            ))}
            {matches.length > limit && (
              <button className="w-full rounded-lg p-2 text-sm hover:bg-hover" onClick={() => setLimit(limit + PAGE)}>Show more</button>
            )}
          </div>
        </Panel>
      )}
    </Popover>
  )
}
