// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, test } from 'bun:test'
import { PictureInPicture, canPopOut } from '../src/player/pip'

const original = { window: globalThis.window, document: globalThis.document }
afterEach(() => Object.assign(globalThis, original))

function player() {
  const parent = { insertBefore: mock() }
  const nextSibling = { parentNode: parent }
  const host = { parentNode: parent, nextSibling, isConnected: true, children: [] as unknown[] }
  const video = { videoWidth: 1920, videoHeight: 1080, currentTime: 8, parentElement: host, requestPictureInPicture: mock() }
  host.children.push(video, { type: 'text' })
  const popup = Object.assign(new EventTarget(), {
    close: mock(),
    document: { createElement: () => ({}), head: { append: mock() }, body: { append: mock() } },
  })
  const requestWindow = mock(async () => popup)
  globalThis.window = { documentPictureInPicture: { requestWindow } } as never
  globalThis.document = { pictureInPictureEnabled: true } as never
  return { video: video as unknown as HTMLVideoElement, popup, requestWindow, host, parent, nextSibling }
}

test('the live video and its changing subtitle layer move together and return on pagehide', async () => {
  const { video, host, popup, requestWindow, parent, nextSibling } = player()
  const changed = mock()
  const pip = new PictureInPicture()
  await pip.toggle(video, changed)
  expect(requestWindow).toHaveBeenCalledWith({ width: 480, height: 270 })
  expect(popup.document.body.append).toHaveBeenCalledWith(host)
  expect(changed).toHaveBeenCalledWith(popup)
  video.currentTime = 31
  host.children[1] = { type: 'bitmap' }
  popup.dispatchEvent(new Event('pagehide'))
  expect(parent.insertBefore).toHaveBeenCalledWith(host, nextSibling)
  expect(host.children).toEqual([video, { type: 'bitmap' }])
  expect(video.currentTime).toBe(31)
  expect(changed).toHaveBeenLastCalledWith(null)
  pip.close()
  expect(parent.insertBefore).toHaveBeenCalledTimes(1)
})

test('closing during a pending request leaves the original video in place', async () => {
  const { video, popup } = player()
  const pip = new PictureInPicture()
  const opening = pip.toggle(video, mock())
  pip.close()
  await opening
  expect(popup.close).toHaveBeenCalledTimes(1)
  expect(popup.document.body.append).not.toHaveBeenCalled()
})

test('native PiP remains usable without document PiP or when opening it fails', async () => {
  const { video, requestWindow } = player()
  const pip = new PictureInPicture()
  requestWindow.mockRejectedValueOnce(new Error('unsupported'))
  await pip.toggle(video, mock())
  globalThis.window = {} as never
  expect(canPopOut()).toBe(true)
  await pip.toggle(video, mock())
  expect(video.requestPictureInPicture).toHaveBeenCalledTimes(2)
})
