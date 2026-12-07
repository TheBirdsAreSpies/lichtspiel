import 'dart:async';
import 'dart:io';
import 'dart:math' show max;
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:http/http.dart' as http;
import 'package:path_provider/path_provider.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:url_launcher/url_launcher.dart';
import 'api.dart';
import 'i18n.dart';
import 'screens/detail.dart' show fmtSize;

/// A newer app than this one: on Android the APK the server hands out at /app.apk, elsewhere the newest
/// GitHub release (its page).
@immutable
class AppRelease {
  final String version;
  final int? size; // the APK's bytes, when the server has it
  final String? page; // the release page, for the systems the server has no file for
  const AppRelease(this.version, {this.size, this.page});
  @override
  bool operator ==(Object other) => other is AppRelease && other.version == version && other.size == size && other.page == page;
  @override
  int get hashCode => Object.hash(version, size, page);
}

/// Updating the app. The server keeps the APK of the newest release (src/connect/app_release.rs) and says
/// which at /api/app; the app compares that with its own version (from the build: --dart-define
/// LICHTSPIEL_VERSION=X.Y.Z, set by the release workflows). On Android (also a Fire TV) it loads the APK
/// from the server and hands it to the system's installer (MainActivity.kt, channel "lichtspiel/update");
/// Windows, macOS and iOS get the release page. A build without a version (one's own) is never asked at start.
class AppUpdate {
  static String get version => debugVersion ?? _built;
  static const _built = String.fromEnvironment('LICHTSPIEL_VERSION');

  /// A test's stand-in for the version the app was built with.
  @visibleForTesting
  static String? debugVersion;
  static const _ch = MethodChannel('lichtspiel/update');

  /// The newer release found by the last [check] (null: none, or not looked yet).
  static final available = ValueNotifier<AppRelease?>(null);

  static bool get android => debugAndroid ?? (!kIsWeb && Platform.isAndroid);

  /// A test's stand-ins: Android or not, and the folder [download] puts the APK into.
  @visibleForTesting
  static bool? debugAndroid;
  @visibleForTesting
  static Future<Directory> Function() cacheDir = getTemporaryDirectory;

  /// Like the server's order: 0.10.0 after 0.9.2, and 0.4.0 after 0.4.0-rc.1.
  static int compare(String a, String b) {
    List<int> nums(String v) => [for (final p in v.split('-').first.split('.')) int.tryParse(p) ?? 0];
    final x = nums(a), y = nums(b);
    for (var i = 0; i < max(x.length, y.length); i++) {
      final d = (i < x.length ? x[i] : 0) - (i < y.length ? y[i] : 0);
      if (d != 0) return d.sign;
    }
    final pa = a.contains('-'), pb = b.contains('-');
    return pa == pb ? 0 : (pa ? -1 : 1);
  }

  /// What /api/app's answer offers an app of version [have] (empty: a build without one, so anything is newer).
  static AppRelease? offer(Object? info, String have, {required bool android}) {
    if (info is! Map) return null;
    bool newer(Object? v) => v is String && v.isNotEmpty && (have.isEmpty || compare(v, have) > 0);
    if (android) {
      final v = info['version'];
      return info['ready'] == true && newer(v) ? AppRelease('$v', size: info['size'] is int ? info['size'] as int : null) : null;
    }
    final v = info['latest'] ?? info['version'];
    final repo = info['repo'] is String && '${info['repo']}'.contains('/') ? info['repo'] : 'TheBirdsAreSpies/lichtspiel';
    return newer(v) ? AppRelease('$v', page: 'https://github.com/$repo/releases/tag/v$v') : null;
  }

  /// Asks the server; sets [available]. With [look] (asked by hand) the server asks GitHub now. While it is
  /// fetching a newer app its answer waits for that (at most two minutes): its first answer named the APK it
  /// had, an older one, and the app said it was up to date, offering the newer one only when asked again.
  static Future<AppRelease?> check(Api api, {bool look = false}) async {
    var info = await api.get(look ? '/api/app?look=1' : '/api/app');
    for (var i = 0; i < 60 && info is Map && info['fetching'] == true; i++) {
      await Future<void>.delayed(const Duration(seconds: 2));
      info = await api.get('/api/app');
    }
    final r = offer(info, version, android: android);
    available.value = r;
    return r;
  }

  /// At the start: a newer version is offered once a session, unless it was skipped. A build without a version
  /// does not ask. The APK of an earlier update is removed.
  static Future<void> onStart(BuildContext context, Api api) async {
    if (version.isEmpty) return;
    if (android) {
      try {
        final old = Directory('${(await cacheDir()).path}/updates');
        if (await old.exists()) await old.delete(recursive: true);
      } catch (_) {}
    }
    final AppRelease? r;
    try {
      r = await check(api);
    } catch (_) {
      return;
    }
    if (r == null) return;
    final p = await SharedPreferences.getInstance();
    if (p.getString('updateSkipped') == r.version || !context.mounted) return;
    await show(context, api, r, offerSkip: true);
  }

  static Future<void> show(BuildContext context, Api api, AppRelease r, {bool offerSkip = false}) =>
      showDialog<void>(context: context, barrierDismissible: false, builder: (_) => UpdateDialog(api: api, release: r, offerSkip: offerSkip));

  /// The APK [r] from the server into the app's cache (res/xml/update_paths.xml lets the installer read it).
  static Future<File> download(Api api, AppRelease r, http.Client client, void Function(double?) progress, bool Function() cancelled) async {
    final dir = Directory('${(await cacheDir()).path}/updates');
    await dir.create(recursive: true);
    final f = File('${dir.path}/lichtspiel-${r.version}-android.apk');
    final res = await client.send(http.Request('GET', Uri.parse(api.abs('/app.apk'))));
    if (res.statusCode >= 400) throw tr('Error {statusCode}', {'statusCode': res.statusCode});
    final total = res.contentLength ?? r.size ?? 0;
    var got = 0;
    final sink = f.openWrite();
    try {
      await for (final chunk in res.stream) {
        if (cancelled()) break;
        sink.add(chunk);
        got += chunk.length;
        progress(total > 0 ? got / total : null);
      }
    } finally {
      await sink.close();
    }
    if (cancelled()) throw tr('Cancelled');
    if (total > 0 && got < total) throw tr('Connection lost ({fmtSize} of {fmtSize2})', {'fmtSize': fmtSize(got), 'fmtSize2': fmtSize(total)});
    return f;
  }
}

/// "Lichtspiel 0.4.0 is ready": update, later or skip. On Android it loads the APK with a progress bar, has
/// Android allow the app to install apps the first time (and goes on by itself once one comes back), then
/// opens the system's installer. Everything is reachable with a TV remote.
class UpdateDialog extends StatefulWidget {
  final Api api;
  final AppRelease release;
  final bool offerSkip;
  const UpdateDialog({super.key, required this.api, required this.release, this.offerSkip = false});
  @override
  State<UpdateDialog> createState() => _UpdateDialogState();
}

enum _Stage { ask, loading, allow, error }

class _UpdateDialogState extends State<UpdateDialog> with WidgetsBindingObserver {
  var stage = _Stage.ask;
  double? progress;
  String error = '';
  File? apk;
  http.Client? client;
  var cancelled = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    cancelled = true;
    client?.close();
    super.dispose();
  }

  /// Back from the system's settings: on as soon as installing is allowed.
  @override
  void didChangeAppLifecycleState(AppLifecycleState s) {
    if (s == AppLifecycleState.resumed && stage == _Stage.allow) go();
  }

  Future<void> go() async {
    final r = widget.release;
    if (!AppUpdate.android) {
      if (r.page != null) await launchUrl(Uri.parse(r.page!), mode: LaunchMode.externalApplication);
      if (mounted) Navigator.pop(context);
      return;
    }
    try {
      if (apk == null) {
        setState(() {
          stage = _Stage.loading;
          progress = null;
          cancelled = false;
        });
        final c = client = http.Client();
        try {
          apk = await AppUpdate.download(widget.api, r, c, (v) {
            if (mounted) setState(() => progress = v);
          }, () => cancelled || !mounted);
        } finally {
          c.close();
          client = null;
        }
      }
      if (!mounted) return;
      if (await AppUpdate._ch.invokeMethod<bool>('canInstall') != true) {
        setState(() => stage = _Stage.allow);
        await AppUpdate._ch.invokeMethod<bool>('allow');
        return;
      }
      if (await AppUpdate._ch.invokeMethod<bool>('install', {'path': apk!.path}) != true) throw tr('The installer could not be opened');
      // The system's installer takes over from here.
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (!mounted || cancelled) return;
      setState(() {
        stage = _Stage.error;
        error = e is PlatformException ? (e.message ?? e.code) : '$e';
      });
    }
  }

  Future<void> skip() async {
    final p = await SharedPreferences.getInstance();
    await p.setString('updateSkipped', widget.release.version);
    if (mounted) Navigator.pop(context);
  }

  void cancel() {
    cancelled = true;
    client?.close();
    Navigator.pop(context);
  }

  @override
  Widget build(BuildContext context) {
    final r = widget.release;
    final dim = TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant);
    final have = AppUpdate.version.isEmpty ? tr('a development build') : AppUpdate.version;
    final Widget body = switch (stage) {
      _Stage.ask => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(tr('Lichtspiel {v} is ready (this app: {have}).', {'v': r.version, 'have': have})),
          const SizedBox(height: 8),
          Text(
            AppUpdate.android
                ? (r.size != null
                    ? tr('The app loads it from your server ({size}) and Android asks to install it. Settings and downloads stay.', {'size': fmtSize(r.size!)})
                    : tr('The app loads it from your server and Android asks to install it. Settings and downloads stay.'))
                : tr('The release page has it for every system.'),
            style: dim,
          ),
        ]),
      _Stage.loading => Column(mainAxisSize: MainAxisSize.min, children: [
          LinearProgressIndicator(value: progress),
          if (progress != null) Padding(padding: const EdgeInsets.only(top: 8), child: Text('${(progress! * 100).toStringAsFixed(0)} %')),
        ]),
      _Stage.allow => Text(tr('Android has to allow Lichtspiel to install apps once: switch on “Lichtspiel” on the page that opened, then come back with Back.')),
      _Stage.error => Text(tr('The update failed: {e}', {'e': error})),
    };
    final List<Widget> actions = switch (stage) {
      _Stage.ask => [
          if (widget.offerSkip) TextButton(onPressed: skip, child: Text(tr('Skip this version'))),
          TextButton(onPressed: () => Navigator.pop(context), child: Text(tr('Later'))),
          FilledButton(autofocus: true, onPressed: go, child: Text(AppUpdate.android ? tr('Update') : tr('Open the release page'))),
        ],
      _Stage.loading => [TextButton(autofocus: true, onPressed: cancel, child: Text(tr('Cancel')))],
      _Stage.allow => [
          TextButton(onPressed: cancel, child: Text(tr('Cancel'))),
          FilledButton(autofocus: true, onPressed: go, child: Text(tr('Install'))),
        ],
      _Stage.error => [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(tr('Close'))),
          FilledButton(autofocus: true, onPressed: go, child: Text(tr('Try again'))),
        ],
    };
    return AlertDialog(
      title: Text(stage == _Stage.loading ? tr('Loading Lichtspiel {v} …', {'v': r.version}) : tr('A new version of the app')),
      content: SizedBox(width: 420, child: body),
      actions: actions,
    );
  }
}
