package de.lichtspiel.lichtspiel

import android.app.UiModeManager
import android.content.res.Configuration
import android.os.Build
import android.provider.Settings
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

class MainActivity : FlutterActivity() {
    /// "lichtspiel/device": the device's name as set in its settings ("Fabians Fire TV") and what it is,
    /// for the list of players under "Play on …" (lib/remote.dart).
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
    }
}
