// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, spyOn, test } from 'bun:test'
import './mockReactNative'
import { SignOutDocument } from './gql/graphql'

const secure = new Map<string, string>()
const restored = { id: 'restored', url: 'https://restored.test', userId: 2, username: 'reader' }
let finishDelete!: () => void
const delay = new Promise<void>((resolve) => {
  finishDelete = resolve
})
mock.module('expo-secure-store', () => ({
  getItem: (key: string) => {
    if (key === 'token.restored') throw new Error('Invalidated key')
    return secure.get(key)
  },
  setItem: (key: string, value: string) => secure.set(key, value),
  deleteItemAsync: async (key: string) => {
    if (key === 'token.restored') await delay
    else await Promise.resolve()
    secure.delete(key)
  },
}))
mock.module('./storage', () => ({ read: (key: string) => (key === 'servers' ? [restored] : null), write: () => {} }))
const { apiOf, forget, save, servers, tokenOf } = await import('./servers')

test('a late authentication failure only invalidates the client that made the request', async () => {
  const url = 'https://example.test'
  const user = { id: 1, username: 'reader' }
  const id = await save(url, user, 'old')
  const server = servers().servers.find((s) => s.id === id)!
  const denied = () => Response.json({ errors: [{ message: 'expired', extensions: { code: 'UNAUTHENTICATED' } }] })
  let respond!: (response: Response) => void
  const pending = new Promise<Response>((resolve) => {
    respond = resolve
  })
  const fetch = spyOn(globalThis, 'fetch').mockReturnValueOnce(pending).mockResolvedValueOnce(denied())
  try {
    const request = apiOf(server).request(SignOutDocument)
    expect(await save(url, user, 'fresh')).toBe(id)
    const current = apiOf(server)
    respond(denied())
    await expect(request).rejects.toThrow('expired')
    expect(tokenOf(id)).toBe('fresh')
    expect(secure.get(`token.${id}`)).toBe('fresh')
    expect(apiOf(server)).toBe(current)

    await expect(current.request(SignOutDocument)).rejects.toThrow('expired')
    expect(tokenOf(id)).toBeNull()
  } finally {
    fetch.mockRestore()
  }
})

test('an unreadable token leaves the server signed out until cleanup finishes and sign-in saves a new token', async () => {
  expect(servers().signedIn.has(restored.id)).toBe(false)
  const saving = save(restored.url, { id: restored.userId, username: restored.username }, 'new')
  expect(secure.has('token.restored')).toBe(false)
  finishDelete()
  expect(await saving).toBe(restored.id)
  expect(secure.get('token.restored')).toBe('new')
})

test('forget cannot erase an immediate sign-in to the same account', async () => {
  const url = 'https://again.test'
  const user = { id: 3, username: 'reader' }
  const id = await save(url, user, 'old')
  forget(id)
  expect(await save(url, user, 'fresh')).toBe(id)
  expect(secure.get(`token.${id}`)).toBe('fresh')
})
