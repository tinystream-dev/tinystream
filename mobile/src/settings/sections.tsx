// SPDX-License-Identifier: AGPL-3.0-or-later
// Settings' sections, as web's settings page has them (and who gets which),
// plus the app's own "This device" and extensions' settings pages.

import {
  ArrowDownToLine,
  CircleUser,
  FileCode,
  FileX,
  FolderPen,
  Heart,
  Library,
  type LucideIcon,
  Music,
  Palette,
  Puzzle,
  Rss,
  Scissors,
  Server,
  SlidersHorizontal,
  Smartphone,
  Users,
  Zap,
} from 'lucide-react-native'
import { useMe, useSettings } from '../queries'
import { useContributions } from './Extensions'

export type SectionId =
  | 'account'
  | 'appearance'
  | 'libraries'
  | 'music'
  | 'clips'
  | 'skipped'
  | 'downloads'
  | 'sources'
  | 'profiles'
  | 'automation'
  | 'renames'
  | 'server'
  | 'users'
  | 'file'
  | 'device'
  | 'credits'

export type SectionInfo = { id: SectionId; label: string; icon: LucideIcon }
/** An extension's settings page, which has a screen of its own. */
export type ExtensionPage = { id: 'extension'; label: string; icon: LucideIcon; extension: string }
export type SectionGroup = { title: string; sections: (SectionInfo | ExtensionPage)[] }

/** The sections this person gets, grouped as web groups them. */
export function useSections(): SectionGroup[] {
  const me = useMe()
  const { data: settings } = useSettings()
  const { data: contributions } = useContributions()
  const admin = !!me?.isAdmin
  const pages = contributions?.settingsPages ?? []
  const downloads = admin && !!settings?.downloads
  const groups: (SectionGroup | false)[] = [
    {
      title: 'You',
      sections: [
        { id: 'account', label: 'Account', icon: CircleUser },
        { id: 'appearance', label: 'Appearance', icon: Palette },
      ],
    },
    admin && {
      title: 'Library',
      sections: [
        { id: 'libraries', label: 'Libraries', icon: Library },
        { id: 'music', label: 'Music', icon: Music },
        { id: 'clips', label: 'Clips', icon: Scissors },
        { id: 'skipped', label: 'Skipped files', icon: FileX },
      ],
    },
    downloads && {
      title: 'Downloads',
      sections: [
        { id: 'downloads', label: 'Torrents', icon: ArrowDownToLine },
        { id: 'sources', label: 'Sources', icon: Rss },
        { id: 'profiles', label: 'Quality profiles', icon: SlidersHorizontal },
        { id: 'automation', label: 'Automation', icon: Zap },
        { id: 'renames', label: 'Renames', icon: FolderPen },
      ],
    },
    admin && {
      title: 'Server',
      sections: [
        { id: 'server', label: 'General', icon: Server },
        { id: 'users', label: 'Users', icon: Users },
        { id: 'file', label: 'Config file', icon: FileCode },
      ],
    },
    admin &&
      pages.length > 0 && {
        title: 'Extensions',
        sections: pages.map((p) => ({ id: 'extension' as const, label: p.extensionName, icon: Puzzle, extension: p.extension })),
      },
    { title: 'This device', sections: [{ id: 'device', label: 'This device', icon: Smartphone }] },
    { title: 'About', sections: [{ id: 'credits', label: 'Credits', icon: Heart }] },
  ]
  return groups.filter((g): g is SectionGroup => !!g)
}
