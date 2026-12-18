// SPDX-License-Identifier: AGPL-3.0-or-later

package org.getcobia.player

import org.junit.Assert.assertEquals
import org.junit.Test

class PipReactLifecycleTest {
  private val lifecycle = PipReactLifecycle()
  private val events = mutableListOf<String>()

  @Test
  fun `returning to fullscreen clears the PiP host override`() {
    lifecycle.keepDrawing { events += "resume" }
    lifecycle.onActivityResumed()
    lifecycle.release { events += "pause" }
    assertEquals(listOf("resume"), events)
  }

  @Test
  fun `detaching while paused in PiP releases the host once`() {
    lifecycle.keepDrawing { events += "resume" }
    lifecycle.keepDrawing { events += "resume" }
    lifecycle.release { events += "pause" }
    lifecycle.release { events += "pause" }
    assertEquals(listOf("resume", "pause"), events)
  }
}
