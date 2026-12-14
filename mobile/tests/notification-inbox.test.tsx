// SPDX-License-Identifier: AGPL-3.0-or-later

import * as query from '@tanstack/react-query'
import { expect, mock, spyOn, test } from 'bun:test'
import { Children, isValidElement, type ReactElement, type ReactNode } from 'react'
import type { Inbox } from '../src/notifications'

const Page = 'main'
const Button = 'button'
const ListSkeleton = 'progress'
const SwipeRow = 'article'

mock.module('react-native', () => ({ Text: 'span', View: 'div', Linking: {}, TurboModuleRegistry: { get: () => null } }))
mock.module('react-native-reanimated', () => ({ default: { View: 'div' }, LinearTransition: { duration: () => undefined } }))
mock.module('lucide-react-native', () => Object.fromEntries(['BellOff', 'CircleCheck', 'CirclePlay', 'CircleX', 'Inbox', 'Radio', 'Scissors', 'Send', 'Trash2', 'Users'].map((name) => [name, 'svg'])))
mock.module('../src/components/Avatar', () => ({ Avatar: 'span' }))
mock.module('../src/components/Feedback', () => ({ ask: mock(), toastError: mock() }))
mock.module('../src/components/Img', () => ({ Img: 'img' }))
mock.module('../src/components/Page', () => ({ Page }))
mock.module('../src/components/Skeleton', () => ({ ListSkeleton, useArrived: () => {} }))
mock.module('../src/components/SwipeRow', () => ({ SwipeRow }))
mock.module('../src/components/ui', () => ({ Button, Press: 'button' }))
mock.module('../src/effects/Squircle', () => ({ Squircle: 'div' }))
mock.module('../src/effects/motion', () => ({ useMotion: () => ({}) }))
mock.module('../src/theme/ThemeProvider', () => ({ useTheme: () => ({ tokens: {} }) }))

const client = new query.QueryClient()
let fail = true
let inbox: Inbox = { items: [], unread: 0 }
const queryFn = mock(async () => {
  if (fail) throw new Error('Inbox unavailable')
  return inbox
})
const observer = new query.QueryObserver(client, { queryKey: ['notifications'], queryFn, retry: 1, retryDelay: 0 })
mock.module('expo-router', () => ({ useRouter: () => null }))
mock.module('expo-router/react-navigation', () => ({ NavigationContext: null }))

const nav = await import('../src/nav')
const queries = await import('../src/queries')
const session = await import('../src/session')
const { default: Notifications } = await import('../app/(tabs)/(home,search,library,profile)/notifications')

type ElementProps = { children?: ReactNode; onPress?: () => unknown; accessibilityRole?: string; n?: { title: string } }
function elements(node: ReactNode): ReactElement<ElementProps>[] {
  return Children.toArray(node).flatMap((child) => isValidElement<ElementProps>(child) ? [child, ...elements(child.props.children)] : [])
}

test('Android distinguishes an initial inbox failure from loading and cached data', async () => {
  const mutate = mock()
  const stubs = [
    spyOn(query, 'useQuery').mockImplementation((() => observer.getCurrentResult()) as typeof query.useQuery),
    spyOn(query, 'useMutation').mockReturnValue({ mutate } as unknown as ReturnType<typeof query.useMutation>),
    spyOn(query, 'useQueryClient').mockReturnValue(client),
    spyOn(session, 'useApi').mockReturnValue({} as ReturnType<typeof session.useApi>),
    spyOn(nav, 'useFollow').mockReturnValue(() => true),
    spyOn(queries, 'useNow').mockReturnValue(0),
  ]
  const screen = () => elements(Notifications())
  try {
    expect(screen().some((node) => node.type === ListSkeleton)).toBe(true)
    await observer.refetch()
    expect(queryFn).toHaveBeenCalledTimes(2)
    expect(screen().some((node) => node.type === ListSkeleton)).toBe(false)
    expect(screen().some((node) => node.props.accessibilityRole === 'alert')).toBe(true)

    fail = false
    const retry = screen().find((node) => node.type === Button && node.props.children === 'Retry')!
    await retry.props.onPress?.()
    expect(screen().some((node) => node.props.children === 'Nothing yet')).toBe(true)

    inbox = { items: [{ id: 1, title: 'Cached notice', kind: 'AIRED', priority: true, body: null, image: null, link: null, actor: null, createdAt: 1, expiresAt: null, readAt: null }], unread: 1 }
    await observer.refetch()
    fail = true
    await observer.refetch()
    expect(screen().some((node) => node.props.n?.title === 'Cached notice')).toBe(true)
    expect(screen().some((node) => node.props.accessibilityRole === 'alert')).toBe(false)
  } finally {
    for (const stub of stubs) stub.mockRestore()
    observer.destroy()
    client.clear()
  }
})
