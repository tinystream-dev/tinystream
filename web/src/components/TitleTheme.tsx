// SPDX-License-Identifier: AGPL-3.0-or-later

import { useEffect, useRef, useState } from 'react'
import { usePlayer } from '../music/player'
import { Button } from './ui'

export function TitleTheme({ id }: { id: number }) {
  const musicPlaying = usePlayer((s) => s.playing || (s.remote != null && !s.remote.paused))
  const audio = useRef<HTMLAudioElement>(null)
  const [blocked, setBlocked] = useState(false)

  useEffect(() => {
    const player = audio.current
    if (!player || musicPlaying) return

    const controller = new AbortController()
    const src = `/api/titles/${id}/theme`
    player.src = src
    void player.play().catch(async (error) => {
      if (error.name !== 'NotAllowedError' || controller.signal.aborted) return
      const response = await fetch(src, { method: 'HEAD', signal: controller.signal }).catch(() => null)
      if (!controller.signal.aborted && response?.ok && response.headers.get('content-type')?.startsWith('audio/')) {
        setBlocked(true)
      }
    })
    return () => {
      controller.abort()
      player.pause()
      player.removeAttribute('src')
      player.load()
      setBlocked(false)
    }
  }, [id, musicPlaying])

  return (
    <>
      <audio ref={audio} />
      {blocked && !musicPlaying && (
        <Button size="lg" onClick={() => {
          void audio.current?.play().catch(() => {})
          setBlocked(false)
        }}>
          Play theme song
        </Button>
      )}
    </>
  )
}
