import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:window_manager/window_manager.dart';

/// Picture in picture for the player, as the web apps' (there the browser's small window).
/// - Android: the system's small window in a corner, over other apps, with the video only. A button in the
///   player sends it there, and leaving the app (home button) while a video plays does so by itself. Closing
///   the small window pauses. (MainActivity.kt, channel "lichtspiel/pip".)
/// - Windows and macOS: mpv has no system small window, so the app's own window becomes small, without its
///   title bar, in the bottom right corner and on top of the others; it can be dragged, and double click (or
///   its button) brings the window back as it was.
/// iOS has none for this player.
class Pip {
  static const _ch = MethodChannel('lichtspiel/pip');

  /// The player shows only the video while this is on.
  static final active = ValueNotifier<bool>(false);

  /// Called when the small window is closed (Android).
  static VoidCallback? onClosed;

  /// Windows and macOS: the app's window is the small one.
  static bool get desktop => !kIsWeb && (defaultTargetPlatform == TargetPlatform.windows || defaultTargetPlatform == TargetPlatform.macOS);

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

  /// Whether this device has it (Windows, macOS; Android 8 and newer where the device allows it).
  static Future<bool> available() => _available ??= desktop
      ? Future.value(true)
      : kIsWeb || defaultTargetPlatform != TargetPlatform.android
          ? Future.value(false)
          : _ch.invokeMethod<bool>('available').then((v) {
              supported.value = v == true;
              return v == true;
            }).catchError((_) => false);

  /// Whether the player shows its button: at once on Windows and macOS, on Android once the device has
  /// answered (after the first [available]).
  static final supported = ValueNotifier<bool>(desktop);

  // Desktop: the window as it was before.
  static Rect? _bounds;
  static bool _wasMax = false;

  /// Into the small window, shaped as the video ([w] × [h], 16:9 when not known).
  static Future<bool> enter({int w = 16, int h = 9}) async {
    if (!await available()) return false;
    if (desktop) return _enterDesktop(w, h);
    _listen();
    try {
      return await _ch.invokeMethod<bool>('enter', {'w': w, 'h': h}) == true;
    } catch (_) {
      return false;
    }
  }

  static Window? get _window => WindowManager.instance.getCurrent() ?? WindowManager.instance.getAll().firstOrNull;

  static Future<bool> _enterDesktop(int w, int h) async {
    if (active.value) return true;
    final win = _window;
    if (win == null) return false;
    try {
      if (win.isFullScreen) win.isFullScreen = false;
      _wasMax = win.isMaximized;
      if (_wasMax) win.unmaximize();
      final was = win.bounds.toRect();
      _bounds = was;
      // In the bottom right corner of where the window was (of the screen when it filled it).
      final ratio = (w > 0 && h > 0 ? w / h : 16 / 9).clamp(.5, 2.6);
      final size = Size(480, 480 / ratio);
      active.value = true;
      win.titleBarStyle = TitleBarStyle.hidden;
      win.isWindowControlButtonsVisible = false;
      win.minimumSize = const Size(200, 112).toNative();
      win.bounds = Rect.fromLTWH(was.right - size.width - 24, was.bottom - size.height - 24, size.width, size.height).toNative();
      win.isAlwaysOnTop = true;
      return true;
    } catch (_) {
      await leave();
      return false;
    }
  }

  /// Back from the small window (desktop): the window as it was. (Android: the system's own button.)
  static Future<void> leave() async {
    if (!desktop || !active.value) return;
    active.value = false;
    final win = _window;
    if (win == null) return;
    try {
      win.isAlwaysOnTop = false;
      win.titleBarStyle = TitleBarStyle.normal;
      win.isWindowControlButtonsVisible = true;
      final b = _bounds;
      if (b != null) win.bounds = b.toNative();
      if (_wasMax) win.maximize();
      win.focus();
    } catch (_) {}
  }

  /// While a video plays: leaving the app goes to the small window (Android).
  static Future<void> auto(bool on, {int w = 16, int h = 9}) async {
    if (desktop || !await available()) return;
    _listen();
    try {
      await _ch.invokeMethod('auto', {'on': on, 'w': w, 'h': h});
    } catch (_) {}
  }
}
