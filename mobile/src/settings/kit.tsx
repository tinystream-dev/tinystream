// SPDX-License-Identifier: AGPL-3.0-or-later
// What the settings screens share (web's SettingsKit): refetching what
// config.toml decides after a save, and drafts of a section with a floating
// Save and Discard while they differ from what's saved.

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Trash2 } from 'lucide-react-native'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { ScrollView, Text, View, useWindowDimensions } from 'react-native'
import Animated from 'react-native-reanimated'
import { ask, toast } from '../components/Feedback'
import { Page } from '../components/Page'
import { Button, ErrorText } from '../components/ui'
import { Glass } from '../effects/Glass'
import { Squircle } from '../effects/Squircle'
import { useMotion } from '../effects/motion'
import { graphql } from '../gql'
import type { ConfigPatch } from '../gql/graphql'
import { useMe, useSettings } from '../queries'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'

const SaveSection = graphql(`
  mutation SaveSection($patch: ConfigPatch!) {
    updateSettings(patch: $patch) {
      raw
    }
  }
`)

/** Refetches everything that depends on config.toml after a save. */
export function useSaved() {
  const qc = useQueryClient()
  return () => {
    void qc.invalidateQueries({ queryKey: ['settings'] })
    void qc.invalidateQueries({ queryKey: ['libraries'] })
    void qc.invalidateQueries({ queryKey: ['auth'] })
  }
}

export const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v)) as T

/** config.toml as the server read it, with what transcoding can use. */
type Loaded = NonNullable<ReturnType<typeof useSettings>['data']>

/** A part of config.toml being edited, saved or discarded as a whole. */
export type Draft<T> = {
  settings: Loaded | undefined
  draft: T | null
  /** Changes a copy of the draft. */
  set: (change: (draft: T) => void) => void
  dirty: boolean
  save: () => void
  discard: () => void
  saving: boolean
  error: string | null
}

/** A draft of part of config.toml (`pick` takes it out of the settings), saved as one patch. */
export function useDraft<T>(pick: (s: Loaded) => T, patch: (draft: T) => ConfigPatch): Draft<T> {
  const api = useApi()
  const { data: settings } = useSettings()
  const saved = useSaved()
  const first = useRef(pick)
  first.current = pick
  const [draft, setDraft] = useState<T | null>(null)
  // The draft starts once, from the first settings to arrive.
  useEffect(() => {
    if (settings && draft === null) setDraft(clone(first.current(settings)))
  }, [settings, draft])
  const save = useMutation({
    mutationFn: () => api.request(SaveSection, { patch: patch(draft!) }),
    onSuccess: () => {
      toast({ title: 'Saved to config.toml', tone: 'ok' })
      saved()
    },
  })
  return {
    settings,
    draft,
    set: (change) => {
      const next = clone(draft!)
      change(next)
      setDraft(next)
    },
    dirty: !!settings && draft !== null && JSON.stringify(draft) !== JSON.stringify(pick(settings)),
    save: () => save.mutate(),
    discard: () => {
      if (settings) setDraft(clone(pick(settings)))
      save.reset()
    },
    saving: save.isPending,
    error: save.error?.message ?? null,
  }
}

/** A draft's Save and Discard. */
export function DraftBar({ draft, label }: { draft: Draft<unknown>; label?: string }) {
  return (
    <SaveBar dirty={draft.dirty} error={draft.error} busy={draft.saving} onSave={draft.save} onDiscard={draft.discard} label={label} />
  )
}

/** A settings section's page, with anything to save floating above the tab bar. */
export function SettingsPage({ title, footer, children }: { title: string; footer?: ReactNode; children: ReactNode }) {
  return (
    <Page title={title} footer={footer}>
      <ConfigError />
      {children}
    </Page>
  )
}

/** Save and Discard, floating above the tab bar while there's something to save. */
export function SaveBar({ dirty, error, busy, onSave, onDiscard, label = 'Save changes' }: { dirty: boolean; error?: string | null; busy?: boolean; onSave: () => void; onDiscard: () => void; label?: string }) {
  const motion = useMotion()
  if (!dirty && !error) return null
  return (
    <Animated.View style={motion.rise}>
      <Glass radius={18} style={{ padding: 10, gap: 8 }}>
        {error && <Text className="font-sans px-1 text-sm text-danger">{error}</Text>}
        <View className="flex-row gap-2">
          <Button className="flex-1" size="lg" variant="plain" disabled={!dirty} onPress={onDiscard}>
            Discard
          </Button>
          <Button className="flex-1" size="lg" variant="primary" disabled={!dirty || busy} onPress={onSave}>
            {label}
          </Button>
        </View>
      </Glass>
    </Animated.View>
  )
}

type Action = { mutate: () => void; isPending: boolean; error: Error | null }

/**
 * Saving and removing what a form sheet edits: both refetch what config.toml decides, then
 * close the sheet.
 */
export function useSaveRemove(save: () => Promise<unknown>, remove: () => Promise<unknown>, onClose: () => void) {
  const saved = useSaved()
  const done = () => {
    saved()
    onClose()
  }
  return {
    save: useMutation({ mutationFn: save, onSuccess: done }),
    remove: useMutation({ mutationFn: remove, onSuccess: done }),
  }
}

/** A sheet that edits one thing: its title and fields, Save, and Remove once it exists. */
export function FormSheet({
  title,
  children,
  save,
  saveLabel = 'Save',
  canSave = true,
  remove,
  removing,
}: {
  title: string
  children: ReactNode
  save: Action
  saveLabel?: string
  canSave?: boolean
  /** Shown when what's edited exists already. */
  remove?: Action
  /** What to ask before removing it, when it needs asking. */
  removing?: string
}) {
  const { tokens } = useTheme()
  const { height } = useWindowDimensions()
  const error = save.error ?? remove?.error
  return (
    <ScrollView style={{ maxHeight: Math.round(height * 0.75) }} keyboardShouldPersistTaps="handled">
      <View className="gap-4 pb-2">
        <Text className="font-sans text-lg font-semibold text-ink">{title}</Text>
        {children}
        {error && <ErrorText>{error.message}</ErrorText>}
        <Button variant="primary" size="lg" disabled={!canSave || save.isPending} onPress={() => save.mutate()}>
          {saveLabel}
        </Button>
        {remove && (
          <Button
            variant="danger"
            size="lg"
            icon={<Trash2 size={17} color={tokens.danger} />}
            disabled={remove.isPending}
            onPress={async () => (!removing || (await ask({ title: removing, confirm: 'Remove', danger: true }))) && remove.mutate()}
          >
            Remove
          </Button>
        )}
      </View>
    </ScrollView>
  )
}

/** Two fields side by side. */
export const Row2 = ({ children }: { children: ReactNode }) => <View className="flex-row gap-4">{children}</View>
export const Half = ({ children }: { children: ReactNode }) => <View className="flex-1">{children}</View>

/** Numbers typed into a field; anything else is dropped. */
export const num = (s: string) => Number(s.replace(/[^\d.]/g, '')) || 0

export const csv = (v: string[]) => v.join(', ')
export const uncsv = (s: string) =>
  s
    .split(',')
    .map((x) => x.trim())
    .filter(Boolean)

/** A field's label over it, in a group's padding. */
export function Labeled({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <View className="gap-1.5 px-4 py-3">
      <Text className="font-sans text-[13px] text-ink-2">{label}</Text>
      {children}
      {hint ? typeof hint === 'string' ? <Text className="font-sans text-xs leading-4 text-ink-3">{hint}</Text> : hint : null}
    </View>
  )
}

/** A padded card for a form that isn't a list of rows (web's Card). */
export function Card({ title, description, children, aside }: { title: string; description?: ReactNode; children: ReactNode; aside?: ReactNode }) {
  return (
    <Squircle radius={16} edge className="bg-raised p-5">
      <View className="mb-4 flex-row items-start gap-4">
        <View className="min-w-0 flex-1">
          <Text className="font-sans text-[15px] font-semibold tracking-tight text-ink">{title}</Text>
          {description ? typeof description === 'string' ? <Text className="font-sans mt-1 text-sm leading-[23px] text-ink-3">{description}</Text> : description : null}
        </View>
        {aside}
      </View>
      {children}
    </Squircle>
  )
}

/** A label and its hint with a control beside them (web's `Row` in SettingsKit). */
export function FormRow({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <View className="flex-row items-center gap-4">
      <View className="min-w-0 flex-1">
        <Text className="font-sans text-sm text-ink">{label}</Text>
        {hint ? typeof hint === 'string' ? <Text className="font-sans mt-0.5 text-xs text-ink-3">{hint}</Text> : hint : null}
      </View>
      {children}
    </View>
  )
}

/** config.toml has a mistake: the last edit didn't apply. */
export function ConfigError() {
  const me = useMe()
  const { data } = useSettings()
  if (!me?.isAdmin || !data?.error) return null
  return (
    <Squircle radius={16} edge className="gap-2 bg-danger/10 p-4">
      <Text className="font-sans text-sm font-medium text-danger">config.toml has a mistake, so your last edit wasn't applied</Text>
      <Text className="text-xs leading-5 text-ink-2" style={{ fontFamily: 'monospace' }}>
        {data.error}
      </Text>
    </Squircle>
  )
}
