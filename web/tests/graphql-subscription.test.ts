// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, test } from 'bun:test'
import { CloseCode, MessageType } from 'graphql-ws'
import { TypedDocumentString } from '../src/gql/graphql'
import { disconnect, subscribe } from '../src/lib/graphql'

const events = new TypedDocumentString<{ events: string }, Record<string, never>>('subscription { events }')
const originalLocation = Object.getOwnPropertyDescriptor(globalThis, 'location')
let stopServer: (() => void) | undefined
let unsubscribe: (() => void) | undefined

function serve(onSubscribe: (id: string, send: (message: object) => void, close: (code: number) => void) => void) {
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch(request, server) {
      if (server.upgrade(request, { headers: { 'Sec-WebSocket-Protocol': 'graphql-transport-ws' } })) return
      return new Response(null, { status: 400 })
    },
    websocket: {
      message(socket, message) {
        const { type, id } = JSON.parse(String(message))
        const send = (payload: object) => socket.send(JSON.stringify(payload))
        if (type === MessageType.ConnectionInit) send({ type: MessageType.ConnectionAck })
        if (type === MessageType.Subscribe) onSubscribe(id, send, (code) => socket.close(code, 'Rejected'))
      },
    },
  })
  Object.defineProperty(globalThis, 'location', { configurable: true, value: server.url })
  stopServer = () => void server.stop(true)
}

afterEach(() => {
  unsubscribe?.()
  disconnect()
  stopServer?.()
  if (originalLocation) Object.defineProperty(globalThis, 'location', originalLocation)
  else Reflect.deleteProperty(globalThis, 'location')
})

test('a forbidden socket close reports an auth failure', async () => {
  serve((_id, _send, close) => close(CloseCode.Forbidden))
  const auth = Promise.withResolvers<void>()
  unsubscribe = subscribe(events, {}, () => {}, undefined, auth.resolve)
  await auth.promise
})

test('an unauthenticated GraphQL result reports an auth failure', async () => {
  serve((id, send) =>
    send({
      id,
      type: MessageType.Next,
      payload: { errors: [{ message: 'Session expired', extensions: { code: 'UNAUTHENTICATED' } }] },
    }),
  )
  const auth = Promise.withResolvers<void>()
  unsubscribe = subscribe(events, {}, () => {}, undefined, auth.resolve)
  await auth.promise
})

test('a transient GraphQL operation error retries the subscription', async () => {
  let attempts = 0
  serve((id, send) => {
    if (++attempts === 1) send({ id, type: MessageType.Error, payload: [{ message: 'Temporarily unavailable' }] })
    else send({ id, type: MessageType.Next, payload: { data: { events: 'recovered' } } })
  })
  const result = Promise.withResolvers<{ events: string }>()
  unsubscribe = subscribe(events, {}, result.resolve)
  expect(await result.promise).toEqual({ events: 'recovered' })
  expect(attempts).toBe(2)
})
