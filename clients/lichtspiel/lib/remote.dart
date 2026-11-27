import 'dart:async';
import 'dart:io';
import 'dart:math';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'api.dart';
import 'i18n.dart';
import 'screens/player.dart';
import 'theme.dart';
import 'widgets/states.dart';

/// "Play on …": while the app is in front it is a player the server lists, and another device of the same
/// person (a phone) can start a movie or an episode on it (GET /api/players/wait, POST /api/players/{id}/play).
class RemotePlayer {
  static String? _id;
  static String _name = '', _product = '';
  static Api? _api;
  static BuildContext? _context;
  static AppLifecycleListener? _life;
  static bool _front = true;

  /// Bumped on every start and stop, so a wait still running from before is ignored.
  static int _run = 0;

  /// This app's player id, made once and kept.
  static Future<String> id() async {
    if (_id != null) return _id!;
    final p = await SharedPreferences.getInstance();
    var id = p.getString('playerId');
    if (id == null) {
      final r = Random.secure();
      id = List.generate(16, (_) => r.nextInt(256).toRadixString(16).padLeft(2, '0')).join();
      await p.setString('playerId', id);
    }
    return _id = id;
  }

  static const _channel = MethodChannel('lichtspiel/device');

  /// The name shown to the others: the device's name from its settings on Android ("Fabians Fire TV"),
  /// the computer's name elsewhere.
  static Future<void> _info() async {
    if (_name.isNotEmpty) return;
    if (Platform.isAndroid) {
      try {
        final m = await _channel.invokeMapMethod<String, String>('info');
        _name = m?['name'] ?? '';
        _product = m?['product'] ?? 'Android';
      } catch (_) {
        _product = 'Android';
      }
    } else {
      _product = Platform.isWindows ? 'Windows' : Platform.isMacOS ? 'Mac' : Platform.isIOS ? 'iOS' : Platform.operatingSystem;
      try {
        final h = Platform.localHostname;
        if (h.isNotEmpty && h != 'localhost') _name = h.replaceAll(RegExp(r'\.local$'), '');
      } catch (_) {}
    }
    if (_name.isEmpty) _name = 'Lichtspiel ($_product)';
  }

  /// Starts listening; [context] is the main screen's, the player opens over it.
  static void start(BuildContext context, Api api) {
    _api = api;
    _context = context;
    _life ??= AppLifecycleListener(onStateChange: (s) {
      // Hidden or in the background it can't show anything; "inactive" is a desktop window without focus.
      final front = s == AppLifecycleState.resumed || s == AppLifecycleState.inactive;
      if (front == _front) return;
      _front = front;
      _run++;
      if (front) _loop(_run);
    });
    _run++;
    _loop(_run);
  }

  static void stop() {
    _run++;
    _sleep?.cancel();
    if (_woken?.isCompleted == false) _woken!.complete();
    _api = null;
    _context = null;
    _life?.dispose();
    _life = null;
    _front = true;
  }

  static Future<void> _loop(int run) async {
    await _info();
    final me = await id();
    while (run == _run && _front) {
      final api = _api;
      if (api == null) return;
      final took = Stopwatch()..start();
      try {
        final r = await api.get('/api/players/wait?${Api.query({'id': me, 'name': _name, 'product': _product})}', wait: const Duration(seconds: 40));
        if (run != _run) return;
        final orders = r is Map ? r['orders'] as List? ?? const [] : const [];
        for (final o in orders) {
          if (o is Map && o['action'] == 'play') await _play(api, Map<String, dynamic>.from(o));
        }
        // An empty answer that came at once (a proxy in between, an odd server): not asking again in a tight loop.
        if (orders.isEmpty && took.elapsed < const Duration(seconds: 5)) await _pause(const Duration(seconds: 5));
      } on ApiError catch (e) {
        // 404: a server without "Play on …"; then there is nothing to wait for.
        if (e.status == 404) return;
        await _pause(const Duration(seconds: 10));
      } catch (_) {
        await _pause(const Duration(seconds: 10));
      }
    }
  }

  static Timer? _sleep;
  static Completer<void>? _woken;

  /// Waits, but ends at once on [stop].
  static Future<void> _pause(Duration d) {
    final c = _woken = Completer<void>();
    _sleep = Timer(d, () { if (!c.isCompleted) c.complete(); });
    return c.future;
  }

  /// Opens the player with the ordered title; whatever was open (another video, a page) is left.
  static Future<void> _play(Api api, Map<String, dynamic> order) async {
    final context = _context;
    if (context == null || !context.mounted) return;
    Map<String, dynamic> item;
    try {
      item = await api.item('${order['item']}');
    } catch (_) {
      return;
    }
    if (order['offset'] is num) item['viewOffset'] = (order['offset'] as num).toInt();
    if (!context.mounted) return;
    final nav = Navigator.of(context);
    nav.popUntil((r) => r.isFirst);
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(tr('{by} started “{title}”.', {'by': order['by'], 'title': order['title']}))));
    nav.push(MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: item)));
  }
}

/// The players the signed-in person can start [item] on; choosing one starts it there (where it was left off).
Future<void> playOnDialog(BuildContext context, Api api, Map<String, dynamic> item) async {
  final key = '${item['ratingKey'] ?? item['id']}';
  final me = await RemotePlayer.id();
  if (!context.mounted) return;
  await showDialog(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(tr('Play on …')),
      contentPadding: const EdgeInsets.fromLTRB(8, 16, 8, 0),
      content: SizedBox(
        width: 360,
        child: FutureBuilder(
          future: api.get('/api/players?${Api.query({'self': me})}'),
          builder: (ctx, snap) {
            if (snap.hasError) return Padding(padding: const EdgeInsets.all(16), child: Text(errorText(snap.error!), style: TextStyle(color: Theme.of(ctx).colorScheme.error)));
            if (!snap.hasData) return const Padding(padding: EdgeInsets.all(16), child: LinearProgressIndicator());
            final list = [for (final p in (snap.data['players'] as List? ?? const [])) Map<String, dynamic>.from(p)];
            if (list.isEmpty) {
              return Padding(
                padding: const EdgeInsets.all(16),
                child: Text(tr('No other device found. Open Lichtspiel on the TV, signed in with your account; it is listed while the app is open.'), style: TextStyle(color: ctx.faint)),
              );
            }
            return ListView(shrinkWrap: true, children: [
              for (final p in list)
                ListTile(
                  leading: Icon(_icon('${p['product']}')),
                  title: Text('${p['name']}'),
                  subtitle: Text(p['mine'] == true ? '${p['product']}' : '${p['product']} · ${p['user']}'),
                  onTap: () async {
                    Navigator.pop(ctx);
                    final messenger = ScaffoldMessenger.of(context);
                    try {
                      await api.post('/api/players/${p['id']}/play', {'item': key});
                      messenger.showSnackBar(SnackBar(content: Text(tr('Playing on {device}', {'device': p['name']}))));
                    } catch (e) {
                      messenger.showSnackBar(SnackBar(content: Text(errorText(e))));
                    }
                  },
                ),
            ]);
          },
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('Cancel')))],
    ),
  );
}

IconData _icon(String product) => switch (product) {
      'Fire TV' || 'Android TV' => Icons.tv,
      'Android' || 'iOS' => Icons.smartphone,
      'Web' => Icons.public,
      _ => Icons.computer,
    };
