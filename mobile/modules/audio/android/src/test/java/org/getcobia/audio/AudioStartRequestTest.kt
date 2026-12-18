// SPDX-License-Identifier: AGPL-3.0-or-later
package org.getcobia.audio

import org.getcobia.audio.AudioStartRequest.Action
import org.junit.Assert.assertEquals
import org.junit.Test

class AudioStartRequestTest {
  @Test fun queuedStartAfterPauseOrStopShutsDown() {
    val request = AudioStartRequest()
    val queued = request.start()
    request.cancel()
    assertEquals(Action.STOP, request.action(queued))
  }

  @Test fun queuedStartCannotConsumeANewerPlayRequest() {
    val request = AudioStartRequest()
    val previous = request.start()
    request.cancel()
    val newer = request.start()
    assertEquals(Action.WAIT, request.action(previous))
    assertEquals(Action.PLAY, request.action(newer))
  }
}
