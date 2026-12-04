package de.lichtspiel.lichtspiel

import android.app.PictureInPictureParams
import android.app.UiModeManager
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.net.Uri
import android.provider.Settings
import android.util.Rational
import androidx.core.content.FileProvider
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File

class MainActivity : FlutterActivity() {
    private var pip: MethodChannel? = null
    private var pipAuto = false // the player plays: leaving the app (home button) goes to picture in picture
    private var pipRatio = Rational(16, 9)
    private var media: MethodChannel? = null
    private var session: MediaSession? = null

    /// "lichtspiel/device": the device's name as set in its settings ("Fabians Fire TV") and what it is,
    /// for the list of players under "Play on …" (lib/remote.dart).
    /// "lichtspiel/pip": picture in picture for the player (lib/pip.dart).
    /// "lichtspiel/update": installing a newer APK the app loaded from its server (lib/update.dart).
    /// "lichtspiel/media": the player's media session, for Alexa on a Fire TV (lib/media_session.dart).
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "lichtspiel/device").setMethodCallHandler { call, result ->
            if (call.method != "info") return@setMethodCallHandler result.notImplemented()
            val name = try { Settings.Global.getString(contentResolver, "device_name") } catch (e: Exception) { null }
            val fireTv = packageManager.hasSystemFeature("amazon.hardware.fire_tv")
            val tv = fireTv || (getSystemService(UI_MODE_SERVICE) as? UiModeManager)?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
            result.success(mapOf(
                "name" to (name?.takeIf { it.isNotBlank() } ?: Build.MODEL),
                "product" to if (fireTv) "Fire TV" else if (tv) "Android TV" else "Android",
            ))
        }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "lichtspiel/update").setMethodCallHandler { call, result ->
            when (call.method) {
                // Android 8 and newer asks per app whether it may install apps (before, one switch for all).
                "canInstall" -> result.success(Build.VERSION.SDK_INT < Build.VERSION_CODES.O || packageManager.canRequestPackageInstalls())
                // The system's page with that switch for this app (Fire TV: Install unknown apps → Lichtspiel).
                "allow" -> result.success(open(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:$packageName")))
                    || open(Intent(Settings.ACTION_SECURITY_SETTINGS)))
                // The system's installer for the APK, through a FileProvider (res/xml/update_paths.xml).
                "install" -> {
                    val path = call.argument<String>("path") ?: return@setMethodCallHandler result.error("path", "no file", null)
                    val uri = FileProvider.getUriForFile(this, "$packageName.updates", File(path))
                    result.success(open(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)))
                }
                else -> result.notImplemented()
            }
        }
        media = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "lichtspiel/media").apply {
            setMethodCallHandler { call, result ->
                when (call.method) {
                    "state" -> {
                        sessionState(call.argument<String>("title") ?: "", call.argument<String>("subtitle") ?: "",
                            call.argument<Number>("position")?.toLong() ?: 0, call.argument<Number>("duration")?.toLong() ?: 0,
                            call.argument<Boolean>("paused") == true)
                        result.success(null)
                    }
                    "stop" -> {
                        session?.run { isActive = false; release() }
                        session = null
                        result.success(null)
                    }
                    else -> result.notImplemented()
                }
            }
        }
        pip = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "lichtspiel/pip").apply {
            setMethodCallHandler { call, result ->
                when (call.method) {
                    "available" -> result.success(pipAvailable())
                    "enter" -> {
                        ratio(call.argument<Number>("w"), call.argument<Number>("h"))
                        result.success(pipAvailable() && try { enterPictureInPictureMode(params()) } catch (e: Exception) { false })
                    }
                    "auto" -> {
                        pipAuto = call.argument<Boolean>("on") == true
                        ratio(call.argument<Number>("w"), call.argument<Number>("h"))
                        if (pipAvailable()) try { setPictureInPictureParams(params()) } catch (e: Exception) {}
                        result.success(null)
                    }
                    else -> result.notImplemented()
                }
            }
        }
    }

    /// The player's media session: Fire OS hands Alexa's "pause", "play", "rewind 30 minutes", "start over" …
    /// to the app with the active one. Each call goes to the player as one of its remote control commands
    /// (pause, resume, seek, skip, next, stop; lib/remote.dart). What arrives is logged (adb logcat -s lichtspiel-media).
    @Suppress("DEPRECATION")
    private fun sessionState(title: String, subtitle: String, position: Long, duration: Long, paused: Boolean) {
        val s = session ?: MediaSession(this, "Lichtspiel").also {
            it.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS or MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS)
            it.setCallback(object : MediaSession.Callback() {
                override fun onPlay() = command("resume")
                override fun onPause() = command("pause")
                override fun onStop() = command("stop")
                override fun onSeekTo(pos: Long) = command("seek", pos)
                override fun onFastForward() = command("skip", 30_000)
                override fun onRewind() = command("skip", -10_000)
                override fun onSkipToNext() = command("next")
                // In the first seconds of an episode the one before, else back to the start (lib/screens/player.dart).
                override fun onSkipToPrevious() = command("previous")
            })
            it.isActive = true
            session = it
        }
        s.setMetadata(MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE, subtitle)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, duration)
            .build())
        s.setPlaybackState(PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_STOP or PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_FAST_FORWARD or
                PlaybackState.ACTION_REWIND or PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS)
            .setState(if (paused) PlaybackState.STATE_PAUSED else PlaybackState.STATE_PLAYING, position, if (paused) 0f else 1f, SystemClock.elapsedRealtime())
            .build())
    }

    private fun command(action: String, value: Long? = null) {
        Log.i("lichtspiel-media", if (value == null) action else "$action $value")
        media?.invokeMethod("command", mapOf("action" to action, "value" to value))
    }

    override fun onDestroy() {
        session?.release()
        session = null
        super.onDestroy()
    }

    private fun open(intent: Intent) = try { startActivity(intent); true } catch (e: Exception) { false }

    private fun pipAvailable() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)

    /// The video's shape, within what Android allows for the small window (between 1:2.39 and 2.39:1).
    private fun ratio(w: Number?, h: Number?) {
        val x = w?.toDouble() ?: 0.0
        val y = h?.toDouble() ?: 0.0
        if (x <= 0 || y <= 0) return
        val r = (x / y).coerceIn(1 / 2.39, 2.39)
        pipRatio = Rational((r * 1000).toInt(), 1000)
    }

    private fun params(): PictureInPictureParams {
        val b = PictureInPictureParams.Builder().setAspectRatio(pipRatio)
        // Android 12 and newer goes to the small window by itself when the app is left (smoothly).
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) b.setAutoEnterEnabled(pipAuto).setSeamlessResizeEnabled(true)
        return b.build()
    }

    /// Before Android 12: the home button while a video plays goes to the small window here.
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (pipAuto && pipAvailable() && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) try { enterPictureInPictureMode(params()) } catch (e: Exception) {}
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        pip?.invokeMethod("changed", isInPictureInPictureMode)
    }

    /// The small window was closed (its ✕, or swiped away): the player stops instead of playing on unseen.
    override fun onStop() {
        super.onStop()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && isInPictureInPictureMode) pip?.invokeMethod("closed", null)
    }
}
