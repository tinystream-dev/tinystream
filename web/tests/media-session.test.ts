// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterAll, expect, mock, test } from 'bun:test'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))

const ACTIONS = ['play', 'pause', 'nexttrack', 'previoustrack', 'seekto', 'seekbackward', 'seekforward'] as const

const handlers = new Map<MediaSessionAction, MediaSessionActionHandler | null>()
const mediaSession = {
  metadata: null as MediaMetadata | null,
  playbackState: 'none' as MediaSessionPlaybackState,
  setActionHandler(action: MediaSessionAction, handler: MediaSessionActionHandler | null) {
    handlers.set(action, handler)
  },
  setPositionState() {},
}

class MediaMetadataStub {
  title: string
  artist: string
  album: string
  artwork: MediaImage[]
  constructor(init: MediaMetadataInit = {}) {
    this.title = init.title ?? ''
    this.artist = init.artist ?? ''
    this.album = init.album ?? ''
    this.artwork = init.artwork ?? []
  }
}

const originalMediaSession = Object.getOwnPropertyDescriptor(navigator, 'mediaSession')
const originalMediaMetadata = globalThis.MediaMetadata
const originalFetch = globalThis.fetch

Object.defineProperty(navigator, 'mediaSession', { value: mediaSession, configurable: true })
globalThis.MediaMetadata = MediaMetadataStub as never

const { restore, restoreMediaSession } = await import('../src/music/player')

afterAll(() => {
  if (originalMediaSession) Object.defineProperty(navigator, 'mediaSession', originalMediaSession)
  else delete (navigator as { mediaSession?: unknown }).mediaSession
  globalThis.MediaMetadata = originalMediaMetadata
  globalThis.fetch = originalFetch
})

test('registers music mediaSession handlers on startup', () => {
  for (const action of ACTIONS) expect(typeof handlers.get(action)).toBe('function')
  expect(mediaSession.metadata).toBeNull()
  expect(mediaSession.playbackState).toBe('none')
})

test('restores music mediaSession handlers after video player clears them on unmount', () => {
  const videoHandler: MediaSessionActionHandler = () => {}
  mediaSession.metadata = new MediaMetadata({ title: 'Episode 1', artist: 'Show' })
  for (const action of ACTIONS) mediaSession.setActionHandler(action, videoHandler)
  for (const action of ACTIONS) mediaSession.setActionHandler(action, null)

  for (const action of ACTIONS) expect(handlers.get(action)).toBeNull()

  restoreMediaSession()

  for (const action of ACTIONS) {
    const handler = handlers.get(action)
    expect(typeof handler).toBe('function')
    expect(handler).not.toBe(videoHandler)
  }
  expect(mediaSession.metadata).toBeNull()
  expect(mediaSession.playbackState).toBe('none')
})

test('restores loaded track metadata and playbackState after video player unmounts', async () => {
  const track = {
    id: 42,
    title: 'Midnight City',
    artist: 'M83',
    album: "Hurry Up, We're Dreaming",
    albumId: 7,
    number: 2,
    duration: 243,
    codec: 'flac',
    suffix: 'flac',
    size: 25_000_000,
    file: '/music/42',
    flac: '/music/42.flac',
    sampleRate: 44100,
    cover: '/cover/7',
    starred: false,
    gains: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null, pending: false },
  }
  globalThis.fetch = (async () =>
    new Response(
      JSON.stringify({
        data: {
          playQueue: {
            tracks: [track],
            current: 0,
            position: 15,
            shuffled: false,
            repeat: 'OFF',
            changedBy: null,
            updatedAt: 1,
          },
        },
      }),
      { headers: { 'content-type': 'application/json' } },
    )) as never

  await restore()

  mediaSession.metadata = new MediaMetadata({ title: 'Movie', artist: '' })
  mediaSession.playbackState = 'playing'
  for (const action of ACTIONS) mediaSession.setActionHandler(action, null)

  restoreMediaSession()

  for (const action of ACTIONS) expect(typeof handlers.get(action)).toBe('function')
  expect(mediaSession.metadata?.title).toBe('Midnight City')
  expect(mediaSession.metadata?.artist).toBe('M83')
  expect(mediaSession.metadata?.album).toBe("Hurry Up, We're Dreaming")
  expect(mediaSession.playbackState).toBe('paused')
})
