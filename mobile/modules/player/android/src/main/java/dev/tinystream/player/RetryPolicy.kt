// SPDX-License-Identifier: AGPL-3.0-or-later

package dev.tinystream.player

import androidx.media3.common.PlaybackException

/** Waits between attempts to pick a broken stream up again, then it's given up on. */
private val RETRY_MS = longArrayOf(1_000, 2_000, 4_000, 8_000, 16_000, 30_000)

/** What went wrong, cause by cause, for the debug log. */
private fun describe(error: PlaybackException): String {
  val parts = mutableListOf(error.errorCodeName)
  var cause = error.cause
  while (cause != null && parts.size < 6) {
    parts += "${cause.javaClass.simpleName}: ${cause.message}"
    cause = cause.cause
  }
  return parts.joinToString(" ← ")
}

internal class RetryPolicy {
  private var attempt = 0

  fun reset() {
    attempt = 0
  }

  data class Decision(val message: String, val detail: String, val waitMs: Long?)

  fun failure(error: PlaybackException): Decision {
    var cause: Throwable? = error
    while (cause != null && cause !is ServerError) cause = cause.cause
    val network = cause == null && error.errorCode in PlaybackException.ERROR_CODE_IO_UNSPECIFIED until PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED
    val wait = if (network && attempt < RETRY_MS.size) RETRY_MS[attempt++] else null
    val message = (cause as? ServerError)?.message ?: if (network) "the connection to the server was lost" else "this device could not play this stream"
    return Decision(message, describe(error), wait)
  }
}
