// SPDX-License-Identifier: AGPL-3.0-or-later
// How long finished torrents keep seeding: the presets everyone picks between,
// and the rules written out in words.

export type SeedAction = 'REMOVE' | 'PAUSE'

export type SeedingRules = {
  ratio: number | null
  time: string | null
  idle: string | null
  then: SeedAction
}

export type SeedingPreset = 'none' | 'ratio' | 'week' | 'forever'

export const seedingPresets: { value: SeedingPreset; label: string; rules: SeedingRules }[] = [
  { value: 'none', label: "Don't seed", rules: { ratio: 0, time: null, idle: null, then: 'REMOVE' } },
  { value: 'ratio', label: 'Ratio 1.0', rules: { ratio: 1, time: null, idle: null, then: 'REMOVE' } },
  { value: 'week', label: '7 days', rules: { ratio: null, time: '7days', idle: null, then: 'REMOVE' } },
  { value: 'forever', label: 'Forever', rules: { ratio: null, time: null, idle: null, then: 'PAUSE' } },
]

type Rules = { ratio?: number | null; time?: string | null; idle?: string | null }

/** The preset `rules` are, or null when they're anything else. */
export function seedingPreset(rules: Rules): SeedingPreset | null {
  const same = (p: SeedingRules) =>
    (p.ratio ?? null) === (rules.ratio ?? null) && (p.time ?? null) === (rules.time ?? null) && !rules.idle
  return seedingPresets.find((p) => same(p.rules))?.value ?? null
}

export function describeSeeding(s: Rules & { then: string }) {
  if (s.ratio === 0) return 'Torrents stop as soon as they finish.'
  const limits = [s.ratio != null && `ratio ${s.ratio}`, s.time && `${s.time}`, s.idle && `${s.idle} without anyone downloading`].filter(Boolean)
  if (!limits.length) return 'Torrents seed until you stop them.'
  const until = limits.length > 1 ? `${limits.join(', or ')}, whichever comes first` : limits[0]
  return `Torrents seed until ${until}; then they're ${s.then === 'PAUSE' ? 'paused' : 'removed'}.`
}
