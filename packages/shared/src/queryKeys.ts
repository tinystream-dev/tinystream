// SPDX-License-Identifier: AGPL-3.0-or-later
// React Query's keys, and what to refresh when something changes, for web and
// mobile alike. A key's first part names its family: `keys.music()` is every
// music query, `keys.music('album', id)` one of them, and refreshing a family
// refreshes all of it. Misspelling a family is a type error rather than a
// cache that silently never refreshes.

export type QueryKey = readonly unknown[]

const family =
  <F extends string>(name: F) =>
  <R extends readonly unknown[]>(...rest: R) =>
    [name, ...rest] as const

export const keys = {
  appPasswords: family('app-passwords'),
  appearance: family('appearance'),
  appearanceSettings: family('appearance-settings'),
  attention: family('attention'),
  auth: family('auth'),
  books: family('books'),
  calendar: family('calendar'),
  clip: family('clip'),
  clips: family('clips'),
  clipsAdmin: family('clips-admin'),
  direct: family('direct'),
  discover: family('discover'),
  downloads: family('downloads'),
  email: family('email'),
  engine: family('engine'),
  extensionContributions: family('extension-contributions'),
  extensionSettings: family('extension-settings'),
  extensionView: family('extension-view'),
  history: family('history'),
  home: family('home'),
  installedExtension: family('installed-extension'),
  installedExtensions: family('installed-extensions'),
  invite: family('invite'),
  invites: family('invites'),
  item: family('item'),
  libraries: family('libraries'),
  library: family('library'),
  linkedAccounts: family('linked-accounts'),
  music: family('music'),
  notificationChannels: family('notification-channels'),
  overview: family('overview'),
  passkeys: family('passkeys'),
  passwordReset: family('password-reset'),
  people: family('people'),
  permissionDefaults: family('permission-defaults'),
  playback: family('playback'),
  renames: family('renames'),
  requests: family('requests'),
  schemes: family('schemes'),
  series: family('series'),
  serverAppearance: family('server-appearance'),
  settings: family('settings'),
  skipped: family('skipped'),
  users: family('users'),
  wanted: family('wanted'),
}

/** What goes stale when something changes. */
export const stale = {
  /** A library was scanned, or its titles changed. */
  library: (name: string): QueryKey[] => [
    keys.home(),
    keys.libraries(),
    keys.library(name),
    keys.item(),
    keys.series(),
    keys.overview(),
    keys.requests(),
    keys.discover(),
    keys.settings(),
    keys.skipped(),
    keys.music(),
    keys.books('library', name),
    keys.books('home'),
    keys.books('book'),
  ],
  /** A title's details were fetched again. */
  metadata: (titleId: number): QueryKey[] => [keys.item(titleId), keys.home(), keys.library()],
  /** Someone watched, or marked watched, a title (any title, without one). */
  watched: (titleId?: number): QueryKey[] => [
    titleId == null ? keys.item() : keys.item(titleId),
    keys.home(),
    keys.library(),
  ],
  /** config.toml changed, here or by hand. */
  config: [keys.auth(), keys.settings(), keys.libraries()] as QueryKey[],
  downloads: [keys.downloads(), keys.history(), keys.attention()] as QueryKey[],
  renames: [keys.renames(), keys.skipped()] as QueryKey[],
  requests: [keys.requests(), keys.discover(), keys.attention()] as QueryKey[],
  /** Permissions decide what's on screen, so everything that depends on them goes. */
  users: [
    keys.auth(),
    keys.users(),
    keys.people(),
    keys.permissionDefaults(),
    keys.libraries(),
    keys.requests(),
    keys.invites(),
  ] as QueryKey[],
  playlists: [keys.music()] as QueryKey[],
  appearance: [keys.appearance(), keys.schemes(), keys.appearanceSettings(), keys.serverAppearance()] as QueryKey[],
  series: [keys.series(), keys.wanted(), keys.calendar()] as QueryKey[],
  clips: (clipId?: number): QueryKey[] => (clipId == null ? [keys.clips()] : [keys.clips(), keys.clip(clipId)]),
  /** Episodes were imported into a library. */
  imported: [keys.calendar(), keys.home()] as QueryKey[],
}

/** The lists the server tells clients about when one changes (`ListChanged.list`). */
export type ChangedList =
  | 'DOWNLOADS'
  | 'RENAME_SUGGESTIONS'
  | 'REQUESTS'
  | 'USERS'
  | 'NOTIFICATIONS'
  | 'PLAYLISTS'
  | 'APPEARANCE'

/** What goes stale when one of the server's lists changes; notifications refresh their own way. */
export function staleList(list: ChangedList | string): QueryKey[] {
  switch (list) {
    case 'DOWNLOADS':
      return stale.downloads
    case 'RENAME_SUGGESTIONS':
      return stale.renames
    case 'REQUESTS':
      return stale.requests
    case 'USERS':
      return stale.users
    case 'PLAYLISTS':
      return stale.playlists
    case 'APPEARANCE':
      return stale.appearance
    default:
      return []
  }
}

type Invalidates = { invalidateQueries(filters: { queryKey: QueryKey }): Promise<unknown> }

/** Refetches every query under each of `which` (one of `stale`'s groups, usually). */
export function invalidate(client: Invalidates, which: QueryKey[]) {
  return Promise.all(which.map((queryKey) => client.invalidateQueries({ queryKey })))
}
