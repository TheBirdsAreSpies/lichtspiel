import 'dart:async';
import 'dart:io';
import 'dart:math';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'api.dart';
import 'i18n.dart';
import 'screens/player.dart';
import 'clock.dart';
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
          if (o is! Map) continue;
          if (o['action'] == 'play') {
            await _play(api, Map<String, dynamic>.from(o));
          } else {
            _target?.remoteCommand('${o['action']}', o['value'] is num ? o['value'] as num : null);
            Timer(const Duration(milliseconds: 400), report); // the phone sees the result at once
          }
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

  // ---------------------------------------------------------------- what the open player tells the remote control

  static RemoteTarget? _target;
  static Timer? _stateTimer;
  static bool _watched = false;
  static int _quiet = 0;

  /// The player in front: from now on its state is reported, and the remote control's orders go to it.
  static void attach(RemoteTarget t) {
    _target = t;
    _stateTimer?.cancel();
    _stateTimer = Timer.periodic(const Duration(seconds: 1), (_) {
      // Every second while a remote control looks, else every 15 seconds (so the list shows what plays).
      if (_watched || ++_quiet >= 15) report();
    });
    report();
  }

  /// The player closed: nothing plays here any more (unless another player took over already).
  static void detach(RemoteTarget t) {
    if (_target != t) return;
    _target = null;
    _stateTimer?.cancel();
    _stateTimer = null;
    _send(null);
  }

  static void report() {
    _quiet = 0;
    _send(_target?.remoteState());
  }

  static Future<void> _send(Map<String, dynamic>? state) async {
    final api = _api, me = _id;
    if (api == null || me == null) return;
    try {
      final r = await api.post('/api/players/state?${Api.query({'id': me})}', {'state': state});
      _watched = r is Map && r['watched'] == true;
    } catch (_) {
      _watched = false;
    }
  }
}

/// What the open player offers a remote control (the player screen).
abstract class RemoteTarget {
  /// {item, title, subtitle, position, duration, paused, volume, next, thumb} or null.
  Map<String, dynamic>? remoteState();
  /// pause, resume, toggle, seek (to [value] ms), skip (by [value] ms), next, previous, stop, volume (0–100).
  void remoteCommand(String action, num? value);
}

/// The players the signed-in person can start [item] on; choosing one starts it there (where it was left off)
/// and opens the remote control for it.
Future<void> playOnDialog(BuildContext context, Api api, Map<String, dynamic> item) async {
  final key = '${item['ratingKey'] ?? item['id']}';
  await _choosePlayer(context, api, tr('Play on …'), remoteButton: true, onPick: (p) async {
    try {
      await api.post('/api/players/${p['id']}/play', {'item': key});
      if (context.mounted) openRemote(context, api, p);
    } catch (e) {
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  });
}

/// "Remote control" in the More menu: pick a device, then control what it plays.
Future<void> remoteControlDialog(BuildContext context, Api api) =>
    _choosePlayer(context, api, tr('Remote control'), onPick: (p) async => openRemote(context, api, p));

void openRemote(BuildContext context, Api api, Map<String, dynamic> p) =>
    Navigator.push(context, MaterialPageRoute(builder: (_) => RemoteControlScreen(api: api, id: '${p['id']}', name: '${p['name']}')));

/// Lets the person pick one of their devices with the app open; [onPick] gets it. [remoteButton]: a remote
/// control button beside the ones that play something.
Future<void> _choosePlayer(BuildContext context, Api api, String title, {required Future<void> Function(Map<String, dynamic> p) onPick, bool remoteButton = false}) async {
  final me = await RemotePlayer.id();
  if (!context.mounted) return;
  await showDialog(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(title),
      contentPadding: const EdgeInsets.fromLTRB(8, 16, 8, 0),
      content: SizedBox(
        width: 380,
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
                  subtitle: Text([
                    p['mine'] == true ? '${p['product']}' : '${p['product']} · ${p['user']}',
                    if (p['playing'] != null) tr('plays “{title}”', {'title': p['playing']}),
                  ].join('\n')),
                  isThreeLine: p['playing'] != null,
                  trailing: remoteButton && p['playing'] != null
                      ? IconButton(
                          tooltip: tr('Remote control'),
                          icon: const Icon(Icons.settings_remote_outlined),
                          onPressed: () {
                            Navigator.pop(ctx);
                            openRemote(context, api, p);
                          },
                        )
                      : null,
                  onTap: () {
                    Navigator.pop(ctx);
                    onPick(p);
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

/// The phone as the remote control of another device: what it plays, the seek bar, play / pause, ±10 / 30 s,
/// the next episode, the volume and stop. Asks the server every second (GET /api/players/{id}).
class RemoteControlScreen extends StatefulWidget {
  final Api api;
  final String id, name;
  const RemoteControlScreen({super.key, required this.api, required this.id, required this.name});
  @override
  State<RemoteControlScreen> createState() => _RemoteControlScreenState();
}

class _RemoteControlScreenState extends State<RemoteControlScreen> {
  Map<String, dynamic>? state;
  bool online = true, loaded = false, _asking = false;
  Object? error;
  Timer? timer;
  double? dragPos, dragVol; // while a slider is held, the answers don't move it

  @override
  void initState() {
    super.initState();
    poll();
    timer = Timer.periodic(const Duration(seconds: 1), (_) => poll());
  }

  @override
  void dispose() {
    timer?.cancel();
    super.dispose();
  }

  Future<void> poll() async {
    if (_asking) return;
    _asking = true;
    try {
      final r = await widget.api.get('/api/players/${Uri.encodeComponent(widget.id)}');
      if (!mounted) return;
      setState(() {
        loaded = true;
        error = null;
        online = r['online'] == true;
        state = r['state'] is Map ? Map<String, dynamic>.from(r['state']) : null;
      });
    } catch (e) {
      if (mounted) setState(() => error = e);
    } finally {
      _asking = false;
    }
  }

  Future<void> send(String action, [num? value]) async {
    final s = state;
    // Shown at once; the next answer says how it really is.
    if (s != null) {
      setState(() {
        if (action == 'toggle') s['paused'] = s['paused'] != true;
        if (action == 'seek') s['position'] = value;
        if (action == 'skip') s['position'] = max(0, ((s['position'] ?? 0) as num) + (value ?? 0));
        if (action == 'volume') s['volume'] = value;
      });
    }
    try {
      await widget.api.post('/api/players/${Uri.encodeComponent(widget.id)}/command', {'action': action, 'value': ?value});
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(widget.name)),
      body: SafeArea(child: Center(child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 520), child: Padding(padding: const EdgeInsets.all(20), child: body())))),
    );
  }

  Widget message(IconData icon, String text) => Column(mainAxisSize: MainAxisSize.min, children: [
        Icon(icon, size: 64, color: context.faint),
        const SizedBox(height: 12),
        Text(text, textAlign: TextAlign.center, style: TextStyle(color: context.dim)),
      ]);

  Widget body() {
    if (!loaded && error == null) return const CircularProgressIndicator();
    if (!loaded) return message(Icons.error_outline, errorText(error!));
    if (!online) return message(Icons.tv_off_outlined, tr('{device} is not reachable any more. Is the app open on it?', {'device': widget.name}));
    final s = state;
    if (s == null) return message(Icons.tv, tr('Nothing is playing on {device}.', {'device': widget.name}));
    final dur = ((s['duration'] ?? 0) as num).toDouble();
    final pos = (dragPos ?? ((s['position'] ?? 0) as num).toDouble()).clamp(0.0, dur > 0 ? dur : 0.0);
    final paused = s['paused'] == true;
    final vol = (dragVol ?? ((s['volume'] ?? 100) as num).toDouble()).clamp(0.0, 100.0);
    final img = widget.api.img('${s['thumb'] ?? ''}');
    return SingleChildScrollView(
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        if (img.isNotEmpty)
          ClipRRect(
            borderRadius: BorderRadius.circular(8),
            child: Image.network(img, headers: widget.api.headersFor(img), height: 220, fit: BoxFit.contain, errorBuilder: (_, _, _) => const SizedBox.shrink()),
          ),
        const SizedBox(height: 16),
        Text('${s['title'] ?? ''}', textAlign: TextAlign.center, style: Theme.of(context).textTheme.titleLarge),
        if ('${s['subtitle'] ?? ''}'.isNotEmpty) Text('${s['subtitle']}', textAlign: TextAlign.center, style: TextStyle(color: context.dim)),
        const SizedBox(height: 16),
        if (dur > 0) ...[
          Slider(
            value: pos,
            max: dur,
            onChanged: (v) => setState(() => dragPos = v),
            onChangeEnd: (v) {
              dragPos = null;
              send('seek', v.round());
            },
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 24),
            child: Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [Text(fmtClock(pos)), Text('-${fmtClock(dur - pos)}')]),
          ),
        ],
        const SizedBox(height: 8),
        Row(mainAxisAlignment: MainAxisAlignment.center, children: [
          IconButton(tooltip: '-10 s', iconSize: 40, icon: const Icon(Icons.replay_10), onPressed: () => send('skip', -10000)),
          const SizedBox(width: 12),
          IconButton.filled(tooltip: paused ? tr('Play') : tr('Pause'), iconSize: 56, icon: Icon(paused ? Icons.play_arrow : Icons.pause), onPressed: () => send('toggle')),
          const SizedBox(width: 12),
          IconButton(tooltip: '+30 s', iconSize: 40, icon: const Icon(Icons.forward_30), onPressed: () => send('skip', 30000)),
        ]),
        const SizedBox(height: 8),
        Row(children: [
          const Icon(Icons.volume_down),
          Expanded(
            child: Slider(
              value: vol,
              max: 100,
              onChanged: (v) => setState(() => dragVol = v),
              onChangeEnd: (v) {
                dragVol = null;
                send('volume', v.round());
              },
            ),
          ),
          const Icon(Icons.volume_up),
        ]),
        const SizedBox(height: 8),
        Wrap(spacing: 10, runSpacing: 10, alignment: WrapAlignment.center, children: [
          if (s['next'] != null) OutlinedButton.icon(icon: const Icon(Icons.skip_next), label: Text(tr('Next: {title}', {'title': s['next']})), onPressed: () => send('next')),
          OutlinedButton.icon(icon: const Icon(Icons.stop), label: Text(tr('Stop')), onPressed: () => send('stop')),
        ]),
      ]),
    );
  }
}
