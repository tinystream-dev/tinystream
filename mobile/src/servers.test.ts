// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, spyOn, test } from 'bun:test'
import { SignOutDocument } from './gql/graphql'

const secure = new Map<string, string>()
mock.module('expo-secure-store', () => ({
  getItem: (key: string) => secure.get(key),
  setItem: (key: string, value: string) => secure.set(key, value),
  deleteItemAsync: async (key: string) => secure.delete(key),
}))
mock.module('react-native', () => ({ TurboModuleRegistry: { get: () => null } }))
mock.module('./storage', () => ({ read: () => null, write: () => {} }))
const { apiOf, save, servers, tokenOf } = await import('./servers')

test('a late authentication failure only invalidates the client that made the request', async () => {
  const url = 'https://example.test'
  const user = { id: 1, username: 'reader' }
  const id = save(url, user, 'old')
  const server = servers().servers[0]
  const denied = () => Response.json({ errors: [{ message: 'expired', extensions: { code: 'UNAUTHENTICATED' } }] })
  let respond!: (response: Response) => void
  const pending = new Promise<Response>((resolve) => {
    respond = resolve
  })
  const fetch = spyOn(globalThis, 'fetch').mockReturnValueOnce(pending).mockResolvedValueOnce(denied())
  try {
    const request = apiOf(server).request(SignOutDocument)
    expect(save(url, user, 'fresh')).toBe(id)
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
