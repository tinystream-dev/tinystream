// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Route } = await import('../src/routes/playlist.$id')

test('the playlist page distinguishes a failed load, a successful retry and a missing playlist', async () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retryOnMount: false } } })
  const queryKey = ['music', 'playlist', 7]
  const root = createRootRoute()
  const playlist = createRoute({ getParentRoute: () => root, path: '/playlist/$id', component: Route.options.component })
  const router = createRouter({ routeTree: root.addChildren([playlist]), history: createMemoryHistory({ initialEntries: ['/playlist/7'] }) })
  await router.load()
  const render = () => renderToStaticMarkup(<QueryClientProvider client={queryClient}><RouterProvider router={router} /></QueryClientProvider>)

  await expect(queryClient.fetchQuery({
    queryKey,
    retry: 1,
    retryDelay: 0,
    queryFn: async () => { throw new Error('Offline') },
  })).rejects.toThrow('Offline')
  expect(render()).toContain('Try again')
  expect(render()).not.toContain('here anymore')

  await queryClient.fetchQuery({
    queryKey,
    queryFn: async () => ({ id: 7, name: 'Road trip', public: false, mine: true, tracks: [], covers: [], trackCount: 0, duration: 0 }),
  })
  expect(render()).toContain('Road trip')
  expect(render()).not.toContain('Try again')

  queryClient.setQueryData(queryKey, null)
  expect(render()).toContain('here anymore')
  expect(render()).not.toContain('Try again')
})
