// SPDX-License-Identifier: AGPL-3.0-or-later

package dev.tinystream.player

import android.app.Activity
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Rect
import android.graphics.drawable.Icon
import android.os.Handler
import android.util.Rational
import android.view.View
import androidx.core.app.OnPictureInPictureModeChangedProvider
import androidx.core.app.PictureInPictureModeChangedInfo
import androidx.core.content.ContextCompat
import androidx.core.util.Consumer
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner
import androidx.media3.common.Player
import com.facebook.react.ReactApplication
import expo.modules.kotlin.AppContext
import kotlin.math.roundToInt

/** PiP windows can't be any narrower or wider than this. */
private const val PIP_MAX_RATIO = 2.39

private const val PIP_ACTION = "dev.tinystream.player.PIP"

internal class PipController(
  private val view: View,
  private val appContext: AppContext,
  private val handler: Handler,
  private val player: Player,
  private val layout: FillLayout,
  private val seek: (Double) -> Unit,
  private val play: () -> Unit,
  private val onPip: (Boolean) -> Unit,
) {
  private val context get() = view.context
  private var laidOut = Rect()
  private val pipUpdate = Runnable { update() }

  fun laidOut(rect: Rect) {
    if (rect != laidOut) {
      laidOut = rect
      handler.removeCallbacks(pipUpdate)
      handler.postDelayed(pipUpdate, 100)
    }
  }

  /** Into picture-in-picture now (the button); false when it isn't allowed. */
  fun enterPip(): Boolean {
    val activity = appContext.currentActivity ?: return false
    return runCatching { activity.enterPictureInPictureMode(pipParams()) }.getOrDefault(false)
  }

  private fun pipParams(): PictureInPictureParams {
    val builder = PictureInPictureParams.Builder()
      .setAutoEnterEnabled(player.isPlaying)
      .setSeamlessResizeEnabled(false)
      .setActions(pipActions())
    layout.ratio?.let { aspect ->
      val ratio = aspect.coerceIn(1 / PIP_MAX_RATIO, PIP_MAX_RATIO)
      builder.setAspectRatio(Rational((ratio * 10_000).roundToInt(), 10_000))
      val rect = layout.pictureRect(view.width, view.height)
      val visible = Rect()
      if (view.getGlobalVisibleRect(visible)) {
        rect.offset(visible.left - view.scrollX, visible.top - view.scrollY)
        if (rect.intersect(visible)) builder.setSourceRectHint(rect)
      }
    }
    return builder.build()
  }

  private fun pipActions(): List<RemoteAction> {
    fun action(id: String, icon: Int, title: String, code: Int) = RemoteAction(
      Icon.createWithResource(context, icon),
      title,
      title,
      PendingIntent.getBroadcast(
        context,
        code,
        Intent(PIP_ACTION).setPackage(context.packageName).putExtra("action", id),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
      ),
    )
    return listOf(
      action("back", R.drawable.tinystream_pip_back, "Back 10 seconds", 1),
      if (player.playWhenReady) action("pause", R.drawable.tinystream_pip_pause, "Pause", 2)
      else action("play", R.drawable.tinystream_pip_play, "Play", 3),
      action("forward", R.drawable.tinystream_pip_forward, "Forward 10 seconds", 4),
    )
  }

  fun update() {
    if (!view.isAttachedToWindow) return
    val activity = appContext.currentActivity ?: return
    runCatching { activity.setPictureInPictureParams(pipParams()) }
  }

  private val pipReceiver = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      when (intent.getStringExtra("action")) {
        "back" -> seek(player.currentPosition / 1000.0 - 10)
        "forward" -> seek(player.currentPosition / 1000.0 + 10)
        "play" -> play()
        "pause" -> player.pause()
      }
      update()
    }
  }

  private val pipListener = Consumer<PictureInPictureModeChangedInfo> { info ->
    onPip(info.isInPictureInPictureMode)
    keepReactDrawing()
  }

  /** Leaving the app (or closing the PiP window) pauses: there's no video playing out of sight. */
  private val lifecycle = LifecycleEventObserver { _, event ->
    when (event) {
      // After the activity's own onPause, which this comes before.
      Lifecycle.Event.ON_PAUSE -> handler.post { keepReactDrawing() }
      Lifecycle.Event.ON_STOP -> {
        player.pause()
        if (reactKeptDrawing) reactHost()?.onHostPause(activity)
        reactKeptDrawing = false
      }
      else -> {}
    }
  }

  /**
   * The activity is paused in PiP, and a paused React Native stops putting
   * what JS renders on screen: the controls would stay up, at full-screen
   * size, in the small window. So it's kept going until the window closes.
   */
  private fun keepReactDrawing() {
    val a = activity ?: return
    if (!a.isInPictureInPictureMode || a.lifecycle()?.currentState?.isAtLeast(Lifecycle.State.RESUMED) == true) return
    reactHost()?.onHostResume(a)
    reactKeptDrawing = true
  }

  private var reactKeptDrawing = false

  private fun reactHost() = (activity?.application as? ReactApplication)?.reactHost

  private fun Activity.lifecycle() = (this as? LifecycleOwner)?.lifecycle

  private var activity: Activity? = null

  fun visible() = (activity as? LifecycleOwner)?.lifecycle?.currentState?.isAtLeast(Lifecycle.State.STARTED) ?: false

  fun attach() {
    ContextCompat.registerReceiver(context, pipReceiver, IntentFilter(PIP_ACTION), ContextCompat.RECEIVER_NOT_EXPORTED)
    val a = appContext.currentActivity
    activity = a
    (a as? OnPictureInPictureModeChangedProvider)?.addOnPictureInPictureModeChangedListener(pipListener)
    (a as? LifecycleOwner)?.lifecycle?.addObserver(lifecycle)
    update()
  }

  fun detach() {
    runCatching { context.unregisterReceiver(pipReceiver) }
    val a = activity
    (a as? OnPictureInPictureModeChangedProvider)?.removeOnPictureInPictureModeChangedListener(pipListener)
    (a as? LifecycleOwner)?.lifecycle?.removeObserver(lifecycle)
    runCatching { a?.setPictureInPictureParams(PictureInPictureParams.Builder().setAutoEnterEnabled(false).setActions(emptyList()).build()) }
    activity = null
  }
}
