// SPDX-License-Identifier: AGPL-3.0-or-later
// Extensions' views and forms as both apps draw them: the flat list of nodes
// the server sends as a tree, the cards it's drawn in, and form values.

type Node = { id: number; parent?: number | null; component: { __typename?: string } }

export type Branch<N> = { node: N; children: Branch<N>[] }

/** The nodes as a tree, in order. A node whose parent isn't there is left out. */
export function tree<N extends Node>(nodes: readonly N[]): Branch<N>[] {
  const branches = new Map<number, Branch<N>>()
  const top: Branch<N>[] = []
  for (const node of nodes) {
    const branch: Branch<N> = { node, children: [] }
    if (node.parent == null) top.push(branch)
    else if (branches.has(node.parent)) branches.get(node.parent)!.children.push(branch)
    else continue
    branches.set(node.id, branch)
  }
  return top
}

/**
 * The cards a view is drawn in: each top-level section in one of its own, and
 * each run of other top-level nodes together in one without a section.
 */
export function cards<N extends Node>(branches: readonly Branch<N>[]): { section: N | null; children: Branch<N>[] }[] {
  const out: { section: N | null; children: Branch<N>[] }[] = []
  for (const branch of branches) {
    if (branch.node.component.__typename === 'ViewSection') out.push({ section: branch.node, children: branch.children })
    else if (out.length && !out[out.length - 1].section) out[out.length - 1].children.push(branch)
    else out.push({ section: null, children: [branch] })
  }
  return out
}

type Input = { __typename: 'ViewInput'; value?: unknown; field: { name: string; default?: unknown } }

/** What each input shows to start with, by name: its value, or its field's default. */
export function inputValues(nodes: readonly Node[]): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const { component } of nodes) {
    if (component.__typename !== 'ViewInput') continue
    const input = component as Input
    out[input.field.name] = input.value ?? input.field.default ?? null
  }
  return out
}

/** A setting left empty is removed, so it falls back to its default. */
const blank = (v: unknown) => (v === '' || v === undefined ? null : v)

type Values = Record<string, unknown>
type SettingEdit = { value: unknown; secret: boolean }
export type SettingsDraft = ReadonlyMap<string, SettingEdit>

const differs = (saved: Values, name: string, value: unknown) =>
  JSON.stringify(blank(value)) !== JSON.stringify(blank(Object.hasOwn(saved, name) ? saved[name] : null))

export function editSetting(draft: SettingsDraft, saved: Values, name: string, edit: SettingEdit, submitting?: Values): SettingsDraft {
  const next = new Map(draft)
  // Returning to the saved value while a different value is being saved is still an edit.
  const dirty = edit.secret ? edit.value !== '' : Object.hasOwn(submitting ?? {}, name) || differs(saved, name, edit.value)
  if (dirty) next.set(name, edit)
  else next.delete(name)
  return next
}

/** Only changed settings and entered or cleared secrets go into a save. */
export function changes(saved: Values, draft: SettingsDraft): Values {
  return Object.fromEntries(
    [...draft]
      .filter(([name, edit]) => (edit.secret ? edit.value !== '' : differs(saved, name, edit.value)))
      .map(([name, edit]) => [name, blank(edit.value)]),
  )
}

/** A later edit to a submitted field has a different identity, even if its value matches. */
export function acknowledgeSettings(draft: SettingsDraft, submitted: SettingsDraft, patch: Values): SettingsDraft {
  return new Map([...draft].filter(([name, edit]) => !Object.hasOwn(patch, name) || submitted.get(name) !== edit))
}

export function selectField(value: unknown, choices: { value: string; label: string }[], required: boolean, fallback?: unknown) {
  const defaultChoice = choices.find((choice) => choice.value === fallback)
  const emptyLabel = defaultChoice ? `${defaultChoice.label} (default)` : !required ? 'None' : value == null ? 'Choose…' : null
  return {
    value: typeof value === 'string' ? value : '',
    options: emptyLabel ? [{ value: '', label: emptyLabel }, ...choices] : choices,
  }
}

/** A number as typed: empty is none, and anything that isn't a number stays as typed for the server to refuse. */
export function typedNumber(s: string): number | string | null {
  if (!s.trim()) return null
  const n = Number(s)
  return Number.isFinite(n) ? n : s
}
