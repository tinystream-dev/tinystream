// SPDX-License-Identifier: AGPL-3.0-or-later

package dev.tinystream.player

import android.animation.ValueAnimator
import android.graphics.Rect
import android.view.animation.PathInterpolator
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

internal class FillLayout(private val relayout: () -> Unit) {
  private var videoWidth = 0
  private var videoHeight = 0
  private var pixelRatio = 1f

  /** 0 fits the whole picture in, 1 fills the view with it (cropping); in between while changing. */
  private var fill = 0f
  private var fillTo = 0f
  private var fillAnimation: ValueAnimator? = null

  val width get() = (videoWidth * pixelRatio).roundToInt()
  val height get() = videoHeight
  val ratio get() = if (videoHeight > 0) (videoWidth * pixelRatio / videoHeight).toDouble() else null

  fun resize(width: Int, height: Int, ratio: Float) {
    videoWidth = width
    videoHeight = height
    pixelRatio = ratio
  }

  fun setFill(on: Boolean) {
    val to = if (on) 1f else 0f
    if (to == fillTo) return
    fillTo = to
    fillAnimation?.cancel()
    fillAnimation = ValueAnimator.ofFloat(fill, to).apply {
      duration = 260
      interpolator = PathInterpolator(0.2f, 0.8f, 0.2f, 1f)
      addUpdateListener {
        fill = it.animatedValue as Float
        relayout()
      }
      start()
    }
  }

  fun cancel() {
    fillAnimation?.cancel()
  }

  /** Where the picture is in this view: centred, fitted or filling it (or in between). */
  fun pictureRect(w: Int, h: Int): Rect {
    if (videoWidth == 0 || w == 0 || h == 0) return Rect(0, 0, w, h)
    val vw = videoWidth * pixelRatio
    val vh = videoHeight.toFloat()
    val fit = min(w / vw, h / vh)
    val cover = max(w / vw, h / vh)
    val scale = fit + (cover - fit) * fill
    val pw = (vw * scale).roundToInt()
    val ph = (vh * scale).roundToInt()
    val x = (w - pw) / 2
    val y = (h - ph) / 2
    return Rect(x, y, x + pw, y + ph)
  }
}
