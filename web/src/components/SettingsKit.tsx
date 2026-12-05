// SPDX-License-Identifier: AGPL-3.0-or-later

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { settingsQuery } from '../lib/api'
import { Squircle } from './Squircle'
import { Button } from './ui'

export function useSettings() {
  return useQuery(settingsQuery)
}

/** Refetches everything that depends on config.toml after a save. */
export function useSave() {
  const qc = useQueryClient()
  return () => {
    void qc.invalidateQueries({ queryKey: ['settings'] })
    void qc.invalidateQueries({ queryKey: ['libraries'] })
    void qc.invalidateQueries({ queryKey: ['features'] })
  }
}

/** config.toml as the server read it, with what transcoding can use. */
type Loaded = NonNullable<ReturnType<typeof useSettings>['data']>

/** A part of config.toml being edited, saved or discarded as a whole. */
export type ConfigDraft<T> = {
  settings: Loaded | undefined
  draft: T | null
  /** Changes a copy of the draft. */
  set: (change: (draft: T) => void) => void
  dirty: boolean
  discard: () => void
  save: () => void
  saving: boolean
  /** True for a moment after saving. */
  saved: boolean
  error: string | null
}

/**
 * A draft of the part of config.toml `pick` takes out of the settings, which `write` saves.
 * Saving refetches everything that depends on config.toml, and `onSaved` runs after.
 */
export function useConfigDraft<T>(
  pick: (settings: Loaded) => T,
  write: (draft: T) => Promise<unknown>,
  onSaved?: () => void,
): ConfigDraft<T> {
  const { data: settings } = useSettings()
  const refresh = useSave()
  const latest = useRef({ pick, write, onSaved })
  latest.current = { pick, write, onSaved }
  const [draft, setDraft] = useState<T | null>(null)
  const [saved, setSaved] = useState(false)
  useEffect(() => {
    if (settings && draft === null) setDraft(structuredClone(latest.current.pick(settings)))
  }, [settings, draft])
  const save = useMutation({
    mutationFn: () => latest.current.write(draft!),
    onSuccess: () => {
      setSaved(true)
      setTimeout(() => setSaved(false), 1600)
      refresh()
      latest.current.onSaved?.()
    },
  })
  return {
    settings,
    draft,
    set: (change) => {
      const next = structuredClone(draft!)
      change(next)
      setDraft(next)
    },
    dirty: !!settings && draft !== null && JSON.stringify(draft) !== JSON.stringify(pick(settings)),
    discard: () => settings && setDraft(structuredClone(pick(settings))),
    save: () => save.mutate(),
    saving: save.isPending,
    saved,
    error: save.error?.message ?? null,
  }
}

/** Save and Discard for a draft, kept in view at the bottom while scrolling. */
export function SaveBar({ draft }: { draft: ConfigDraft<unknown> }) {
  return (
    <div className="sticky bottom-4 flex items-center justify-end gap-3">
      {draft.error && <p className="min-w-0 flex-1 text-sm whitespace-pre-wrap text-danger">{draft.error}</p>}
      {draft.saved && <p className="text-sm text-ink-2">Saved to config.toml</p>}
      <Button variant="plain" disabled={!draft.dirty} onClick={draft.discard}>
        Discard
      </Button>
      <Button variant="primary" disabled={!draft.dirty || draft.saving} onClick={draft.save}>
        Save changes
      </Button>
    </div>
  )
}

export function Card({ title, description, children, aside }: { title: string; description?: ReactNode; children: ReactNode; aside?: ReactNode }) {
  return (
    <Squircle radius={16} edge className="mb-5 bg-raised p-5">
      <div className="mb-4 flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <h2 className="text-[15px] font-semibold tracking-tight">{title}</h2>
          {description && <p className="mt-1 text-sm leading-relaxed text-ink-3">{description}</p>}
        </div>
        {aside}
      </div>
      {children}
    </Squircle>
  )
}

export function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center gap-4">
      <div className="min-w-0 flex-1">
        <p className="text-sm">{label}</p>
        {hint && <p className="mt-0.5 text-xs text-ink-3">{hint}</p>}
      </div>
      {children}
    </div>
  )
}
