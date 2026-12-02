package de.lichtspiel.lichtspiel

import android.app.PictureInPictureParams
import android.app.UiModeManager
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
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

    /// "lichtspiel/device": the device's name as set in its settings ("Fabians Fire TV") and what it is,
    /// for the list of players under "Play on …" (lib/remote.dart).
    /// "lichtspiel/pip": picture in picture for the player (lib/pip.dart).
    /// "lichtspiel/update": installing a newer APK the app loaded from its server (lib/update.dart).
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
