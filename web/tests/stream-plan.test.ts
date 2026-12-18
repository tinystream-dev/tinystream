// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, test } from 'bun:test'
import type { Playback } from '../src/lib/api'
import { directVideo, forgetFailure, plan, rememberFailure, videoKind } from '../src/player/engine'

const original = { MediaSource: globalThis.MediaSource, localStorage: globalThis.localStorage }
const video = {
  index: 0, codec: 'h264', codecString: 'avc1.640029',
  width: 1920, height: 1080, fps: 24, bitDepth: 8, hdr: false,
} satisfies NonNullable<Playback['media']['video']>
const failuresKey = 'cobia.directFailures'
const storage = new Map<string, string>()

beforeEach(() => {
  Object.assign(globalThis, {
    MediaSource: { isTypeSupported: (mime: string) => mime.includes(video.codecString) },
    localStorage: { getItem: (key: string) => storage.get(key) ?? null, setItem: (key: string, value: string) => storage.set(key, value) },
  })
})

afterEach(() => {
  Object.assign(globalThis, original)
  storage.clear()
})

for (const raw of ['{', 'null', 'true', '42', '"decode"', '["decode"]', JSON.stringify({ [videoKind(video)]: 'invalid' })]) {
  test(`playback and clearing ignore invalid direct failures ${raw}`, async () => {
    storage.set(failuresKey, raw)
    expect(await directVideo(video)).toBeNull()
    forgetFailure(video)
    expect(storage.get(failuresKey)).toBe('{}')
  })
}

test('direct failure cache keeps valid entries when updating another codec', async () => {
  storage.set(failuresKey, JSON.stringify({ [videoKind(video)]: 'decode', 'HEVC 10-bit': 'present', invalid: true }))
  expect(await directVideo(video)).toBe('decode')
  rememberFailure(video, 'demux')
  expect(await directVideo(video)).toBe('demux')
  forgetFailure(video)
  expect(await directVideo(video)).toBeNull()
  expect(JSON.parse(storage.get(failuresKey)!)).toEqual({ 'HEVC 10-bit': 'present' })
})

test('direct play only describes converting audio when a track needs it', () => {
  const playback = {
    media: { video, audio: [] },
    transcoding: { vaapi: false, nvenc: false },
  } as unknown as Playback
  expect(plan(playback, null, 'auto', null)).toMatchObject({
    mime: 'video/mp4; codecs="avc1.640029"',
    video: 'copy',
    audio: null,
    describe: 'Direct play',
  })

  playback.media.audio = [{ index: 1, codec: 'dts', codecString: 'dtsc', channels: 2, language: null, title: null, default: true }]
  expect(plan(playback, null, 'auto', null)).toMatchObject({
    mime: 'video/mp4; codecs="avc1.640029, mp4a.40.2"',
    video: 'copy',
    audio: 1,
    audioMode: 'aac',
    describe: 'Direct video, converting audio',
  })
})
