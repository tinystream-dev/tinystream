// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowRight, Check, RefreshCw, Undo2 } from 'lucide-react'
import { useMemo, useState } from 'react'
import { graphql } from '../../../gql'
import { request } from '../../../lib/api'
import { relative } from '../../../lib/downloads'
import { ask } from '../../feedback'
import { Card } from '../../SettingsKit'
import { Badge, Button, Checkbox, IconButton, Tip } from '../../ui'

const RenameSuggestions = graphql(`
  query RenameSuggestions {
    renameSuggestions {
      id
      library
      managed
      root
      src
      dst
      reason
      confidence
    }
  }
`)

const FileHistory = graphql(`
  query FileHistory {
    fileHistory {
      batch
      label
      at
      count
      undone
      operations {
        kind
        src
        dst
      }
    }
  }
`)

const RefreshRenames = graphql(`
  mutation RefreshRenameSuggestions {
    refreshRenameSuggestions
  }
`)

const ApplyRenames = graphql(`
  mutation ApplyRenames($ids: [Int!]!) {
    applyRenames(ids: $ids) {
      renamed
      problems
    }
  }
`)

const DismissRenames = graphql(`
  mutation DismissRenames($ids: [Int!]!) {
    dismissRenames(ids: $ids)
  }
`)

const Undo = graphql(`
  mutation UndoFileChanges($batch: String!) {
    undoFileChanges(batch: $batch) {
      undone
      problems
    }
  }
`)

function Diff({ from, to, root }: { from: string; to: string; root: string | null }) {
  const strip = (p: string) => (root && p.startsWith(root) ? p.slice(root.length + 1) : p)
  const a = strip(from)
  const b = strip(to)
  let i = 0
  while (i < a.length && i < b.length && a[i] === b[i]) i++
  const cut = a.lastIndexOf('/', i) + 1
  return (
    <div className="min-w-0 font-mono text-xs leading-relaxed">
      <Tip label={from} className="block truncate text-ink-3">
        {a.slice(0, cut)}
        <span className="text-danger/90 line-through decoration-danger/50">{a.slice(cut)}</span>
      </Tip>
      <Tip label={to} className="flex items-center gap-1 truncate text-ink-2">
        <ArrowRight className="size-3 shrink-0 text-ink-3" />
        <span className="truncate">
          {b.slice(0, cut)}
          <span className="text-ok">{b.slice(cut)}</span>
        </span>
      </Tip>
    </div>
  )
}

export function RenamesSettings() {
  const qc = useQueryClient()
  const { data } = useQuery({ queryKey: ['renames'], queryFn: async () => (await request(RenameSuggestions)).renameSuggestions })
  const { data: history } = useQuery({ queryKey: ['history'], queryFn: async () => (await request(FileHistory)).fileHistory })
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const [showLow, setShowLow] = useState(false)
  const done = () => {
    setSelected(new Set())
    void qc.invalidateQueries({ queryKey: ['renames'] })
    void qc.invalidateQueries({ queryKey: ['history'] })
  }
  const refresh = useMutation({ mutationFn: () => request(RefreshRenames), onSuccess: done })
  const apply = useMutation({ mutationFn: async (ids: number[]) => (await request(ApplyRenames, { ids })).applyRenames, onSuccess: done })
  const dismiss = useMutation({ mutationFn: (ids: number[]) => request(DismissRenames, { ids }), onSuccess: done })
  const undo = useMutation({ mutationFn: async (batch: string) => (await request(Undo, { batch })).undoFileChanges, onSuccess: done })

  const visible = useMemo(() => (data ?? []).filter((s) => showLow || s.confidence === 'HIGH'), [data, showLow])
  const low = (data ?? []).filter((s) => s.confidence === 'LOW').length
  const libraries = [...new Set(visible.map((s) => s.library))]
  const toggle = (id: number) => setSelected((s) => (s.has(id) ? (s.delete(id), new Set(s)) : new Set(s).add(id)))
  const ids = [...selected]

  return (
    <>
      <Card
        title="Suggestions"
        aside={
          <IconButton label="Look again" onClick={() => refresh.mutate()} disabled={refresh.isPending}>
            <RefreshCw className={`size-4 ${refresh.isPending ? 'animate-spin' : ''}`} />
          </IconButton>
        }
      >
        {data && visible.length === 0 && (
          <p className="text-sm text-ink-3">{data.length === 0 ? 'Nothing to fix.' : 'Only guesses left; show them below.'}</p>
        )}
        {visible.length > 0 && (
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <Button size="sm" onClick={() => setSelected(selected.size === visible.length ? new Set() : new Set(visible.map((s) => s.id)))}>
              {selected.size === visible.length ? 'Select none' : 'Select all'}
            </Button>
            <div className="flex-1" />
            <Button size="sm" variant="plain" disabled={!ids.length} onClick={() => dismiss.mutate(ids)}>
              Dismiss
            </Button>
            <Button size="sm" variant="primary" disabled={!ids.length || apply.isPending} onClick={() => apply.mutate(ids)}>
              <Check className="size-3.5" /> Rename {ids.length || ''}
            </Button>
          </div>
        )}
        {apply.data && apply.data.problems.length > 0 && (
          <div className="mb-3 space-y-1">
            {apply.data.problems.map((p) => (
              <p key={p} className="text-xs text-danger">
                {p}
              </p>
            ))}
          </div>
        )}
        {libraries.map((lib) => (
          <div key={lib} className="mb-4">
            <p className="mb-1 text-xs font-medium text-ink-3">{lib}</p>
            {visible.some((s) => s.library === lib && !s.managed) && (
              <p className="mb-2 text-xs text-warn">Not managed; can't rename.</p>
            )}
            <div className="-mx-2 space-y-0.5">
              {visible
                .filter((s) => s.library === lib)
                .map((s) => (
                  <label key={s.id} className="flex cursor-pointer items-start gap-3 rounded-xl px-2 py-2 hover:bg-hover">
                    <Checkbox checked={selected.has(s.id)} onChange={() => toggle(s.id)} className="mt-1" />
                    <div className="min-w-0 flex-1">
                      <Diff from={s.src} to={s.dst} root={s.root} />
                      <p className="mt-1 flex items-center gap-2 text-xs text-ink-3">
                        {s.reason}
                        {s.confidence === 'LOW' && <Badge tone="warn">guess</Badge>}
                      </p>
                    </div>
                  </label>
                ))}
            </div>
          </div>
        ))}
        {low > 0 && (
          <button className="text-xs text-ink-3 hover:text-ink-2" onClick={() => setShowLow((v) => !v)}>
            {showLow ? 'Hide' : 'Show'} {low} less certain suggestion{low === 1 ? '' : 's'}
          </button>
        )}
      </Card>

      <Card title="History">
        {history?.length === 0 && <p className="text-sm text-ink-3">Nothing yet.</p>}
        <div className="-mx-2 space-y-0.5">
          {history?.map((b) => (
            <div key={b.batch} className="flex items-start gap-3 rounded-xl px-2 py-2 hover:bg-hover">
              <div className="min-w-0 flex-1">
                <p className={`truncate text-sm ${b.undone ? 'text-ink-3 line-through' : ''}`}>{b.label}</p>
                <p className="text-xs text-ink-3">
                  {relative(b.at)} · {b.count} change{b.count === 1 ? '' : 's'}
                </p>
              </div>
              {!b.undone && (
                <Button
                  size="sm"
                  variant="plain"
                  disabled={undo.isPending}
                  onClick={async () =>
                    (await ask(
                      b.batch.startsWith('import')
                        ? { title: 'Undo this import?', body: 'The imported files are removed from the library (the download keeps its copy).', confirm: 'Undo import' }
                        : { title: 'Put these files back the way they were?', confirm: 'Undo' },
                    )) && undo.mutate(b.batch)
                  }
                >
                  <Undo2 className="size-3.5" /> Undo
                </Button>
              )}
            </div>
          ))}
        </div>
        {undo.data && undo.data.problems.length > 0 && <p className="mt-2 text-xs text-danger">{undo.data.problems.join(' ')}</p>}
      </Card>
    </>
  )
}
