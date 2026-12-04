import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'remote.dart';

/// The player's media session on Android (MainActivity.kt, channel "lichtspiel/media"): through it a Fire TV
/// hands Alexa's "pause", "play", "rewind 30 minutes", "start over", "next" … to the app, and Android's own
/// media controls show what plays. The commands reach the player as those of a remote control
/// ([RemoteTarget.remoteCommand]); its state ([RemoteTarget.remoteState]) goes to the session.
class MediaSession {
  static const _ch = MethodChannel('lichtspiel/media');
  static RemoteTarget? _target;
  static Timer? _timer;

  static bool get _android => !kIsWeb && defaultTargetPlatform == TargetPlatform.android;

  static void attach(RemoteTarget t) {
    if (!_android) return;
    _target = t;
    _ch.setMethodCallHandler((call) async {
      if (call.method != 'command') return;
      final a = call.arguments as Map;
      _target?.remoteCommand('${a['action']}', a['value'] as num?);
      // The new place or state at once, so a following "rewind 5 minutes" counts from there.
      Timer(const Duration(milliseconds: 300), update);
    });
    _timer?.cancel();
    // (Android moves the position on by itself while it plays; this corrects it now and then.)
    _timer = Timer.periodic(const Duration(seconds: 5), (_) => update());
    update();
  }

  /// The player closed (unless another one took over already).
  static void detach(RemoteTarget t) {
    if (_target != t) return;
    _target = null;
    _timer?.cancel();
    _timer = null;
    _ch.invokeMethod('stop').catchError((_) {});
  }

  /// Tells the session what plays now (call it when the player starts, pauses or jumps).
  static void update() {
    final s = _target?.remoteState();
    if (s == null) return;
    _ch.invokeMethod('state', {
      'title': s['title'],
      'subtitle': s['subtitle'],
      'position': s['position'],
      'duration': s['duration'],
      'paused': s['paused'],
    }).catchError((_) {});
  }
}
