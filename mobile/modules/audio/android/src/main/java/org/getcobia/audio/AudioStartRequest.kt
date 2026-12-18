// SPDX-License-Identifier: AGPL-3.0-or-later
package org.getcobia.audio

internal class AudioStartRequest {
  private var last = 0L
  private var pending: Long? = null

  fun start(): Long = (++last).also { pending = it }

  fun cancel() { pending = null }

  fun action(id: Long): Action = when (pending) {
    null -> Action.STOP
    id -> Action.PLAY
    else -> Action.WAIT
  }

  enum class Action { PLAY, WAIT, STOP }
}
