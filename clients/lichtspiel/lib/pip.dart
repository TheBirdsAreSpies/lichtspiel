import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Picture in picture for the player, as the web apps' (there the browser's small window): on Android the
/// system's small window in a corner, over other apps, with the video only. A button in the player sends it
/// there, and leaving the app (home button) while a video plays does so by itself. Closing the small window
/// pauses. (MainActivity.kt, channel "lichtspiel/pip"; other systems have none for this player.)
class Pip {
  static const _ch = MethodChannel('lichtspiel/pip');

  /// The player shows only the video while this is on.
  static final active = ValueNotifier<bool>(false);

  /// Called when the small window is closed.
  static VoidCallback? onClosed;

  static Future<bool>? _available;
  static bool _listening = false;

  static void _listen() {
    if (_listening) return;
    _listening = true;
    _ch.setMethodCallHandler((call) async {
      if (call.method == 'changed') active.value = call.arguments == true;
      if (call.method == 'closed') {
        active.value = false;
        onClosed?.call();
      }
    });
  }

  /// Whether this device has it (Android 8 and newer, where the device allows it).
  static Future<bool> available() => _available ??= defaultTargetPlatform != TargetPlatform.android || kIsWeb
      ? Future.value(false)
      : _ch.invokeMethod<bool>('available').then((v) => v == true).catchError((_) => false);

  /// Into the small window, shaped as the video ([w] × [h], 16:9 when not known).
  static Future<bool> enter({int w = 16, int h = 9}) async {
    if (!await available()) return false;
    _listen();
    try {
      return await _ch.invokeMethod<bool>('enter', {'w': w, 'h': h}) == true;
    } catch (_) {
      return false;
    }
  }

  /// While a video plays: leaving the app goes to the small window.
  static Future<void> auto(bool on, {int w = 16, int h = 9}) async {
    if (!await available()) return;
    _listen();
    try {
      await _ch.invokeMethod('auto', {'on': on, 'w': w, 'h': h});
    } catch (_) {}
  }
}
