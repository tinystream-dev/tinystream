// SPDX-License-Identifier: AGPL-3.0-or-later

package org.getcobia.player

internal class PipReactLifecycle {
  private var keptDrawing = false

  fun keepDrawing(resumeHost: () -> Unit) {
    if (keptDrawing) return
    keptDrawing = true
    resumeHost()
  }

  fun onActivityResumed() {
    keptDrawing = false
  }

  fun release(pauseHost: () -> Unit) {
    if (!keptDrawing) return
    keptDrawing = false
    pauseHost()
  }
}
