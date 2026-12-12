// SPDX-License-Identifier: AGPL-3.0-or-later

package dev.tinystream.player

import android.app.PendingIntent
import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.SurfaceView
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceBitmapLoader
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSession
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.viewevent.EventDispatcher
import expo.modules.kotlin.views.ExpoView
import java.util.concurrent.TimeUnit
import kotlin.math.max
import kotlin.math.min
import okhttp3.OkHttpClient

/** As web's engine.ts: read ahead at most this far, and keep this much behind. */
private const val BUFFER_AHEAD_MS = 60_000
private const val KEEP_BEHIND_MS = 30_000

/** How often the position goes to JS. */
private const val PROGRESS_MS = 200L

private const val TAG = "TinystreamPlayer"

/** What `load` is given: the stream, and what it is for the system's media controls. */
class Load(
  val url: String,
  val headers: Map<String, String>,
  val plan: StreamPlan,
  val startAt: Double,
  val duration: Double,
  val paused: Boolean,
  val title: String?,
  val subtitle: String?,
  val artwork: String?,
  val hasPrevious: Boolean,
  val hasNext: Boolean,
)

/** The app's network security config (plain HTTP, the user's CAs) applies to it as to everything else. */
private val client: OkHttpClient by lazy {
  OkHttpClient.Builder()
    .connectTimeout(15, TimeUnit.SECONDS)
    .readTimeout(30, TimeUnit.SECONDS)
    .build()
}

/**
 * A video playing tinystream's stream: ExoPlayer on a SurfaceView, scaled
 * to fit or fill, with the system's media controls and picture-in-picture
 * while it plays. Times are seconds in the file, whatever request the
 * picture came from.
 */
@UnstableApi
class VideoView(context: Context, appContext: AppContext) : ExpoView(context, appContext) {
  private val onProgress by EventDispatcher()
  private val onStatus by EventDispatcher()
  private val onPlaybackError by EventDispatcher()
  private val onVideoSize by EventDispatcher()
  private val onPip by EventDispatcher()
  private val onRemote by EventDispatcher()

  private val handler = Handler(Looper.getMainLooper())
  private val surface = SurfaceView(context)
  private val player: ExoPlayer = ExoPlayer.Builder(context)
    .setLoadControl(
      DefaultLoadControl.Builder()
        .setBufferDurationsMs(BUFFER_AHEAD_MS - 10_000, BUFFER_AHEAD_MS, 1_000, 2_000)
        .setBackBuffer(KEEP_BEHIND_MS, /* retainBackBufferFromKeyframe= */ true)
        .build(),
    )
    .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), /* handleAudioFocus= */ true)
    .setHandleAudioBecomingNoisy(true)
    .setSeekBackIncrementMs(10_000)
    .setSeekForwardIncrementMs(10_000)
    .build()
  private val subtitles = SubtitleView(context, client) { player.currentPosition }

  private var load: Load? = null
  private var source: StreamSource? = null
  private var session: MediaSession? = null
  private var sessions = 0
  private val retry = RetryPolicy()
  private var retrying: Runnable? = null
  private var failed = false

  private val picture = FillLayout(::relayout)
  private val pip = PipController(this, appContext, handler, player, picture, ::seek, ::play) { active ->
    onPip(mapOf("active" to active))
  }

  init {
    clipChildren = true
    addView(surface)
    addView(subtitles)
    player.setVideoSurfaceView(surface)
    player.addListener(object : Player.Listener {
      override fun onPlaybackStateChanged(state: Int) {
        if (state == Player.STATE_READY) retry.reset()
        if (state == Player.STATE_ENDED && endedEarly()) restart()
        else status()
      }

      override fun onIsPlayingChanged(isPlaying: Boolean) {
        keepScreenOn = isPlaying
        status()
        progress()
        pip.update()
      }

      override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) = status()

      override fun onPlaybackParametersChanged(parameters: PlaybackParameters) = progress()

      override fun onPlayerError(error: PlaybackException) = failed(error)

      override fun onVideoSizeChanged(size: VideoSize) {
        if (size.width == 0 || size.height == 0) return
        picture.resize(size.width, size.height, size.pixelWidthHeightRatio)
        onVideoSize(mapOf("width" to picture.width, "height" to picture.height))
        relayout()
        pip.update()
      }
    })
  }

  private val tick = object : Runnable {
    override fun run() {
      progress()
      handler.postDelayed(this, PROGRESS_MS)
    }
  }

  fun load(next: Load) {
    cancelRetry()
    failed = false
    retry.reset()
    source?.release()
    load = next
    source = StreamSource(client, next.url, next.headers, next.plan, next.duration)
    start((next.startAt * 1000).toLong())
    player.playWhenReady = !next.paused
    val previous = session
    session = MediaSession.Builder(context, RemotePlayer(player, next.hasPrevious, next.hasNext))
      .setId("tinystream.video.${System.identityHashCode(this)}.${++sessions}")
      .setBitmapLoader(DataSourceBitmapLoader.Builder(context).setDataSourceFactory(DefaultHttpDataSource.Factory().setDefaultRequestProperties(next.headers)).build())
      .apply { openApp()?.let(::setSessionActivity) }
      .build()
      .also { VideoSessionService.show(context, it) }
    previous?.release()
    status()
    progress()
  }

  fun play() {
    if (player.playbackState == Player.STATE_ENDED) player.seekTo(0)
    if (failed) restart()
    player.play()
  }

  fun pause() = player.pause()

  fun seek(seconds: Double) {
    val duration = load?.duration?.takeIf { it > 0 } ?: Double.MAX_VALUE
    player.seekTo((seconds.coerceIn(0.0, duration) * 1000).toLong())
    if (failed) restart()
    progress()
  }

  fun setRate(rate: Double) = player.setPlaybackSpeed(rate.toFloat())

  /** Shows `source`'s subtitles over the picture, or none; `done` gets what went wrong, if anything did. */
  fun selectSubtitles(source: SubtitleSource?, done: (String?) -> Unit) = subtitles.select(source, done)

  fun setMuted(muted: Boolean) {
    player.volume = if (muted) 0f else 1f
  }

  fun setFill(on: Boolean) = picture.setFill(on)

  fun enterPip() = pip.enterPip()

  /** Where the media notification takes you: back to the app, and the video in it. */
  private fun openApp(): PendingIntent? {
    val intent = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return null
    return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
  }

  private fun endedEarly(): Boolean {
    val duration = load?.duration ?: return false
    return duration > 0 && player.currentPosition / 1000.0 < duration - 2
  }

  private fun failed(error: PlaybackException) {
    Log.e(TAG, "playback failed (${error.errorCodeName})", error)
    val decision = retry.failure(error)
    val wait = decision.waitMs
    if (wait != null) {
      onPlaybackError(mapOf("message" to decision.detail, "retrying" to true))
      retrying = Runnable { restart() }.also { handler.postDelayed(it, wait) }
    } else {
      failed = true
      onPlaybackError(mapOf("message" to decision.message, "retrying" to false, "detail" to decision.detail))
    }
    status()
  }

  /** (Re)starts the stream at `positionMs`, as a fresh piece of media. */
  private fun start(positionMs: Long) {
    val s = source ?: return
    val next = load ?: return
    s.startUs = positionMs * 1000
    val metadata = MediaMetadata.Builder()
      .setTitle(next.title)
      .setArtist(next.subtitle)
      .setDisplayTitle(next.title)
      .setArtworkUri(next.artwork?.let(Uri::parse))
      .build()
    player.setMediaSource(s.mediaSource(MediaItem.Builder().setMediaMetadata(metadata)), positionMs)
    player.prepare()
  }

  /** Starts the stream over from where playback is: after a failure, or when it ended before the file did. */
  private fun restart() {
    cancelRetry()
    failed = false
    start(player.currentPosition)
    status()
  }

  private fun cancelRetry() {
    retrying?.let(handler::removeCallbacks)
    retrying = null
  }

  private fun status() {
    val state = when {
      retrying != null -> "buffering"
      failed -> "error"
      else -> when (player.playbackState) {
        Player.STATE_BUFFERING -> "buffering"
        Player.STATE_READY -> "ready"
        Player.STATE_ENDED -> "ended"
        else -> if (load == null) "idle" else "buffering"
      }
    }
    onStatus(mapOf("state" to state, "playing" to player.isPlaying, "paused" to !player.playWhenReady))
  }

  private fun progress() {
    if (load == null) return
    val position = player.currentPosition / 1000.0
    val end = player.bufferedPosition / 1000.0
    // ExoPlayer keeps one stretch: from the stream's start (or as far back as it keeps) to how far it has read.
    val from = max(source?.loadingFromUs?.let { it / 1_000_000.0 } ?: position, position - KEEP_BEHIND_MS / 1000.0)
    onProgress(
      buildMap {
        put("position", position)
        if (end > from) put("buffered", listOf(min(from, position), end))
        put("rate", player.playbackParameters.speed.toDouble())
        put("playing", player.isPlaying)
      },
    )
  }

  // React Native lays this view out but not what's in it: that's done here, for the picture's own shape.
  override fun requestLayout() {
    super.requestLayout()
    post { relayout() }
  }

  override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) = relayout()

  private fun relayout() {
    val rect = picture.pictureRect(width, height)
    surface.measure(MeasureSpec.makeMeasureSpec(rect.width(), MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(rect.height(), MeasureSpec.EXACTLY))
    surface.layout(rect.left, rect.top, rect.right, rect.bottom)
    // Subtitles cover the whole view, so the dialogue of a cropped picture stays in sight.
    subtitles.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY))
    subtitles.layout(0, 0, width, height)
    subtitles.place(width, height, rect, picture.width, picture.height)
    pip.laidOut(rect)
  }

  override fun onAttachedToWindow() {
    super.onAttachedToWindow()
    handler.post(tick)
    pip.attach()
  }

  override fun onDetachedFromWindow() {
    super.onDetachedFromWindow()
    handler.removeCallbacks(tick)
    pip.detach()
  }

  fun release() {
    cancelRetry()
    handler.removeCallbacksAndMessages(null)
    picture.cancel()
    subtitles.release()
    session?.let {
      VideoSessionService.hide(context, it)
      it.release()
    }
    session = null
    player.release()
    source?.release()
    source = null
  }

  /**
   * The player as the system's media controls and headphone buttons see it:
   * previous and next episode go to JS, which knows what they are.
   */
  private inner class RemotePlayer(player: Player, private val hasPrevious: Boolean, private val hasNext: Boolean) : ForwardingPlayer(player) {
    override fun getAvailableCommands(): Player.Commands =
      super.getAvailableCommands().buildUpon()
        .addIf(Player.COMMAND_SEEK_TO_PREVIOUS, hasPrevious)
        .addIf(Player.COMMAND_SEEK_TO_NEXT, hasNext)
        .build()

    override fun isCommandAvailable(command: Int) = when (command) {
      Player.COMMAND_SEEK_TO_PREVIOUS -> hasPrevious
      Player.COMMAND_SEEK_TO_NEXT -> hasNext
      else -> super.isCommandAvailable(command)
    }

    // Headphones and the like can't start a video nobody can see.
    override fun play() {
      if (visible()) super.play()
    }

    override fun setPlayWhenReady(playWhenReady: Boolean) {
      if (!playWhenReady || visible()) super.setPlayWhenReady(playWhenReady)
    }

    private fun visible() = pip.visible()

    override fun seekToPrevious() {
      if (hasPrevious) onRemote(mapOf("action" to "previous"))
    }

    override fun seekToNext() {
      if (hasNext) onRemote(mapOf("action" to "next"))
    }
  }
}
