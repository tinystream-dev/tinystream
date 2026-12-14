// SPDX-License-Identifier: AGPL-3.0-or-later

package org.getcobia.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class EarlyEndRetryTest {
  private val retry = EarlyEndRetry(longArrayOf(1000, 2000, 4000))

  @Test
  fun `repeated EOF at the same position backs off and eventually gives up`() {
    assertEquals(listOf(1000L, 2000L, 4000L, null, null), List(5) { retry.nextDelay(20_000) })
  }

  @Test
  fun `forward playback renews the retry budget but position jitter does not`() {
    assertEquals(1000L, retry.nextDelay(20_000))
    assertEquals(2000L, retry.nextDelay(20_050))
    assertEquals(4000L, retry.nextDelay(19_999))
    assertNull(retry.nextDelay(20_050))
    assertEquals(1000L, retry.nextDelay(21_000))
  }

  @Test
  fun `a different load or explicit seek can retry from a lower position`() {
    repeat(4) { retry.nextDelay(20_000) }
    retry.reset()
    assertEquals(1000L, retry.nextDelay(5000))
  }
}
