// SPDX-License-Identifier: AGPL-3.0-or-later

package org.getcobia.player

private const val FORWARD_PROGRESS_MS = 1_000L

internal class EarlyEndRetry(private val delays: LongArray) {
  private var checkpointMs: Long? = null
  private var attempt = 0

  fun nextDelay(positionMs: Long): Long? {
    val checkpoint = checkpointMs
    if (checkpoint == null || positionMs - checkpoint >= FORWARD_PROGRESS_MS) {
      checkpointMs = positionMs
      attempt = 0
    }
    return if (attempt < delays.size) delays[attempt++] else null
  }

  fun reset() {
    checkpointMs = null
    attempt = 0
  }
}
