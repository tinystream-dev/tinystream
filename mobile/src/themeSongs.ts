// SPDX-License-Identifier: AGPL-3.0-or-later

import { useFocusEffect } from 'expo-router'
import { useCallback } from 'react'
import { AppState } from 'react-native'
import { Audio } from '../modules/audio'
import { useMusic } from './music/context'
import { useConnection } from './session'
import { stored } from './storage'

export const themeSongs = stored('playback.themeSongs', false)

export function useTitleTheme(id: number | undefined) {
  const enabled = themeSongs.use()
  const origin = useConnection()?.origin
  const token = useConnection()?.token
  const playing = useMusic().usePlayer((s) => s.playing || (s.remote != null && !s.remote.paused))

  useFocusEffect(useCallback(() => {
    if (!enabled || id === undefined || !origin || !token || playing) return
    const update = (state: string) => {
      if (state === 'active') Audio.playTheme(`${origin}/api/titles/${id}/theme`, { Authorization: `Bearer ${token}` })
      else Audio.stopTheme()
    }
    update(AppState.currentState)
    const listener = AppState.addEventListener('change', update)
    return () => {
      listener.remove()
      Audio.stopTheme()
    }
  }, [enabled, id, origin, token, playing]))
}
