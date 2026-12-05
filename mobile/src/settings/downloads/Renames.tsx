// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { relative } from '@tinystream/shared/downloads'
import { ArrowRight, RefreshCw, Undo2 } from 'lucide-react-native'
import { useMemo, useState } from 'react'
import { Text, View } from 'react-native'
import { haptic } from '../../../modules/haptics'
import { ask, toast, toastError } from '../../components/Feedback'
import { ListSkeleton } from '../../components/Skeleton'
import { Badge, Button, Checkbox, ErrorText, IconButton, Press } from '../../components/ui'
import { graphql } from '../../gql'
import { useApi } from '../../session'
import { useTheme } from '../../theme/ThemeProvider'
import { Card } from '../kit'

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
  const { tokens } = useTheme()
  const strip = (p: string) => (root && p.startsWith(root) ? p.slice(root.length + 1) : p)
  const a = strip(from)
  const b = strip(to)
  let i = 0
  while (i < a.length && i < b.length && a[i] === b[i]) i++
  const cut = a.lastIndexOf('/', i) + 1
  const mono = { fontFamily: 'monospace', fontSize: 11.5, lineHeight: 17 }
  return (
    <View className="min-w-0 flex-1">
      <Text style={mono} className="text-ink-3">
        {a.slice(0, cut)}
        <Text className="text-danger line-through">{a.slice(cut)}</Text>
      </Text>
      <View className="flex-row items-start gap-1">
        <ArrowRight size={12} color={tokens['ink-3']} style={{ marginTop: 3 }} />
        <Text style={mono} className="flex-1 text-ink-2">
          {b.slice(0, cut)}
          <Text className="text-ok">{b.slice(cut)}</Text>
        </Text>
      </View>
    </View>
  )
}

export function Renames() {
  const api = useApi()
  const qc = useQueryClient()
  const { tokens } = useTheme()
  const { data } = useQuery({ queryKey: ['renames'], queryFn: async () => (await api.request(RenameSuggestions)).renameSuggestions })
  const { data: history } = useQuery({ queryKey: ['history'], queryFn: async () => (await api.request(FileHistory)).fileHistory })
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const [showLow, setShowLow] = useState(false)
  const done = () => {
    setSelected(new Set())
    void qc.invalidateQueries({ queryKey: ['renames'] })
    void qc.invalidateQueries({ queryKey: ['history'] })
  }
  const refresh = useMutation({ mutationFn: () => api.request(RefreshRenames), onSuccess: done, onError: toastError })
  const apply = useMutation({
    mutationFn: async (ids: number[]) => (await api.request(ApplyRenames, { ids })).applyRenames,
    onSuccess: (r) => (done(), r.problems.length === 0 && toast({ title: `Renamed ${r.renamed} file${r.renamed === 1 ? '' : 's'}`, tone: 'ok' })),
    onError: toastError,
  })
  const dismiss = useMutation({ mutationFn: (ids: number[]) => api.request(DismissRenames, { ids }), onSuccess: done, onError: toastError })
  const undo = useMutation({ mutationFn: async (batch: string) => (await api.request(Undo, { batch })).undoFileChanges, onSuccess: done, onError: toastError })
  const visible = useMemo(() => (data ?? []).filter((s) => showLow || s.confidence === 'HIGH'), [data, showLow])
  const low = (data ?? []).filter((s) => s.confidence === 'LOW').length
  const libraries = [...new Set(visible.map((s) => s.library))]
  const toggle = (id: number) => {
    haptic('tick')
    setSelected((s) => {
      const n = new Set(s)
      if (n.has(id)) n.delete(id)
      else n.add(id)
      return n
    })
  }
  const ids = [...selected]
  if (!data) return <ListSkeleton rows={3} height={80} />
  return (
    <>
      <Card
        title="Suggestions"
        aside={
          <IconButton label="Look again" onPress={() => refresh.mutate()} disabled={refresh.isPending}>
            <RefreshCw size={16} color={tokens['ink-2']} />
          </IconButton>
        }
      >
        <View className="gap-4">
          {visible.length === 0 && <Text className="font-sans text-sm text-ink-3">{data.length === 0 ? 'Nothing to fix.' : 'Only guesses left; show them below.'}</Text>}
          {visible.length > 0 && (
            <View className="flex-row flex-wrap items-center gap-2">
              <Button size="sm" onPress={() => setSelected(selected.size === visible.length ? new Set() : new Set(visible.map((s) => s.id)))}>
                {selected.size === visible.length ? 'Select none' : 'Select all'}
              </Button>
              <View className="flex-1" />
              <Button size="sm" variant="plain" disabled={!ids.length} onPress={() => dismiss.mutate(ids)}>
                Dismiss
              </Button>
              <Button size="sm" variant="primary" disabled={!ids.length || apply.isPending} onPress={() => apply.mutate(ids)}>
                {`Rename ${ids.length || ''}`}
              </Button>
            </View>
          )}
          {apply.data?.problems.map((p) => (
            <ErrorText key={p}>{p}</ErrorText>
          ))}
          {libraries.map((lib) => (
            <View key={lib} className="gap-1">
              <Text className="font-sans text-xs font-medium text-ink-3">{lib}</Text>
              {visible.some((s) => s.library === lib && !s.managed) && <Text className="font-sans text-xs text-warn">Not managed; can't rename.</Text>}
              <View className="-mx-2">
                {visible
                  .filter((s) => s.library === lib)
                  .map((s) => (
                    <Press
                      key={s.id}
                      radius={12}
                      feel={null}
                      onPress={() => toggle(s.id)}
                      contentStyle={{ flexDirection: 'row', alignItems: 'flex-start', gap: 12, paddingHorizontal: 8, paddingVertical: 8 }}
                    >
                      <Checkbox checked={selected.has(s.id)} />
                      <View className="min-w-0 flex-1 gap-1">
                        <Diff from={s.src} to={s.dst} root={s.root} />
                        <View className="flex-row items-center gap-2">
                          <Text className="font-sans text-xs text-ink-3">{s.reason}</Text>
                          {s.confidence === 'LOW' && <Badge tone="warn">guess</Badge>}
                        </View>
                      </View>
                    </Press>
                  ))}
              </View>
            </View>
          ))}
          {low > 0 && (
            <Press hitSlop={8} feel="tick" onPress={() => setShowLow((v) => !v)} style={{ alignSelf: 'flex-start' }}>
              <Text className="font-sans text-xs text-ink-3">
                {showLow ? 'Hide' : 'Show'} {low} less certain suggestion{low === 1 ? '' : 's'}
              </Text>
            </Press>
          )}
        </View>
      </Card>

      <Card title="History">
        {history?.length === 0 && <Text className="font-sans text-sm text-ink-3">Nothing yet.</Text>}
        <View className="-mx-2 gap-0.5">
          {history?.map((b) => (
            <View key={b.batch} className="flex-row items-center gap-3 px-2 py-2.5">
              <View className="min-w-0 flex-1">
                <Text className={`font-sans text-sm ${b.undone ? 'text-ink-3 line-through' : 'text-ink'}`} numberOfLines={2}>
                  {b.label}
                </Text>
                <Text className="font-sans text-xs text-ink-3">{`${relative(b.at)} · ${b.count} change${b.count === 1 ? '' : 's'}`}</Text>
              </View>
              {!b.undone && (
                <Button
                  size="sm"
                  variant="plain"
                  disabled={undo.isPending}
                  icon={<Undo2 size={14} color={tokens['ink-2']} />}
                  onPress={async () =>
                    (await ask(
                      b.batch.startsWith('import')
                        ? { title: 'Undo this import?', body: 'The imported files are removed from the library (the download keeps its copy).', confirm: 'Undo import' }
                        : { title: 'Put these files back the way they were?', confirm: 'Undo' },
                    )) && undo.mutate(b.batch)
                  }
                >
                  Undo
                </Button>
              )}
            </View>
          ))}
        </View>
      </Card>
      {undo.data && undo.data.problems.length > 0 && <ErrorText>{undo.data.problems.join(' ')}</ErrorText>}
    </>
  )
}
