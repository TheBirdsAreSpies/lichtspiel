import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;
import 'package:path_provider/path_provider.dart';
import 'api.dart';
import 'i18n.dart';
import 'screens/downloads.dart' show fileNameFrom;

/// "Für unterwegs": the next unwatched episodes of chosen shows, kept on this device to watch without a
/// connection. Each sync deletes what was watched (here or elsewhere), and over Wi-Fi loads what is missing:
/// the server makes them a download in the chosen quality (converting it first when needed), the app fetches
/// the file and removes the download from the server again. Progress made offline is sent when the server
/// answers again. One store per server, in the app's own folder.
class Offline extends ChangeNotifier {
  Offline._(this.api);
  final Api api;

  static final _all = <String, Offline>{};
  static Offline of(Api api) => _all.putIfAbsent(api.base, () => Offline._(api));

  /// Switched on by the owner (Settings → Server) and the person may download (set by the shell from /api/me).
  bool enabled = false;

  /// The app's folder for the stores; a test puts a folder of its own here.
  @visibleForTesting
  static Future<Directory> Function() baseDir = getApplicationSupportDirectory;

  /// Whether files may be loaded now: over Wi-Fi or a cable (or anything on a computer); [mobile] allows mobile data.
  @visibleForTesting
  static Future<bool> Function(bool mobile) mayLoad = (mobile) async {
    if (mobile || !(Platform.isAndroid || Platform.isIOS)) return true;
    final c = await Connectivity().checkConnectivity();
    return c.contains(ConnectivityResult.wifi) || c.contains(ConnectivityResult.ethernet);
  };

  Directory? _dir;
  Map<String, dynamic> _data = {'shows': <String, dynamic>{}, 'items': <String, dynamic>{}, 'pending': <String, dynamic>{}, 'mobile': false};
  Future<void>? _loading;

  /// What a sync does or did last (shown on the page).
  String status = '';
  bool syncing = false;
  Timer? _timer;
  Timer? _again;

  Map<String, dynamic> get shows => Map<String, dynamic>.from(_data['shows'] as Map);
  Map<String, dynamic> get _items => _data['items'] as Map<String, dynamic>;
  Map<String, dynamic> get _pending => _data['pending'] as Map<String, dynamic>;
  bool get mobile => _data['mobile'] == true;
  bool get isEmpty => (_data['shows'] as Map).isEmpty && _items.isEmpty;

  Future<void> load() => _loading ??= _load();

  Future<void> _load() async {
    final host = api.base.replaceAll(RegExp(r'[^A-Za-z0-9]+'), '_');
    try {
      final d = Directory('${(await baseDir()).path}/offline/$host');
      await d.create(recursive: true);
      _dir = d;
    } catch (e) {
      debugPrint('offline: no folder: $e'); // (nothing is kept then; the player goes on without it)
      return;
    }
    final f = File('${_dir!.path}/offline.json');
    if (await f.exists()) {
      try {
        final d = jsonDecode(await f.readAsString());
        if (d is Map) {
          _data = {
            'shows': Map<String, dynamic>.from(d['shows'] as Map? ?? {}),
            'items': Map<String, dynamic>.from(d['items'] as Map? ?? {}),
            'pending': Map<String, dynamic>.from(d['pending'] as Map? ?? {}),
            'mobile': d['mobile'] == true,
          };
        }
      } catch (e) {
        debugPrint('offline: the list could not be read: $e');
      }
    }
    notifyListeners();
  }

  Future<void> _save() async {
    if (_dir == null) return;
    final f = File('${_dir!.path}/offline.json');
    await f.writeAsString(jsonEncode(_data));
    notifyListeners();
  }

  /// The episodes kept for a show, in order (season, episode).
  List<Map<String, dynamic>> episodes(String show) {
    final l = [
      for (final e in _items.entries)
        if ('${(e.value as Map)['show']}' == show) {...Map<String, dynamic>.from(e.value as Map), 'ratingKey': e.key, 'offline': true},
    ];
    l.sort((a, b) => _order(a).compareTo(_order(b)));
    return l;
  }

  static int _order(Map x) => ((x['parentIndex'] ?? 0) as num).toInt() * 10000 + ((x['index'] ?? 0) as num).toInt();

  /// The file of a title kept here, or null.
  File? fileFor(String id) {
    final x = _items[id];
    if (x is! Map || _dir == null) return null;
    final f = File('${_dir!.path}/${x['file']}');
    return f.existsSync() ? f : null;
  }

  /// What is known about a title kept here (for the player when the server does not answer).
  Map<String, dynamic>? itemFor(String id) {
    final x = _items[id];
    return x is Map && fileFor(id) != null ? {...Map<String, dynamic>.from(x), 'ratingKey': id, 'offline': true} : null;
  }

  /// The poster kept for a title, or null.
  File? thumbFor(String id) {
    final x = _items[id];
    if (x is! Map || x['thumbFile'] == null || _dir == null) return null;
    final f = File('${_dir!.path}/${x['thumbFile']}');
    return f.existsSync() ? f : null;
  }

  int get size => _items.values.fold(0, (s, x) => s + (((x as Map)['size'] ?? 0) as num).toInt());

  /// Keeps the next [count] unwatched episodes of [show] (its id, title and poster) in [quality].
  Future<void> keep(Map<String, dynamic> show, int count, String quality) async {
    await load();
    final id = '${show['ratingKey'] ?? show['id']}';
    (_data['shows'] as Map)[id] = {'title': show['title'], 'thumb': show['thumb'], 'count': count, 'quality': quality};
    // Another quality: what is there in the old one goes.
    for (final e in episodes(id)) {
      if (e['quality'] != quality) await _drop('${e['ratingKey']}');
    }
    await _save();
    unawaited(sync());
  }

  /// No longer keeps [show]: its files are deleted.
  Future<void> forget(String show) async {
    await load();
    (_data['shows'] as Map).remove(show);
    for (final e in episodes(show)) {
      await _drop('${e['ratingKey']}');
    }
    await _save();
  }

  Future<void> setMobile(bool on) async {
    await load();
    _data['mobile'] = on;
    await _save();
    if (on) unawaited(sync());
  }

  /// The position reached while playing a title kept here; sent with the next sync when the server did not
  /// take it now ([sent]).
  Future<void> progress(String id, int ms, String state, {required bool sent}) async {
    if (!_items.containsKey(id)) return;
    if (sent) {
      if (_pending.remove(id) != null) await _save();
      return;
    }
    _pending[id] = {'ms': ms, 'state': state};
    await _save();
  }

  Future<void> _drop(String id) async {
    final x = _items.remove(id);
    _pending.remove(id);
    if (x is! Map || _dir == null) return;
    for (final k in ['file', 'thumbFile']) {
      if (x[k] == null) continue;
      try {
        final f = File('${_dir!.path}/${x[k]}');
        if (await f.exists()) await f.delete();
      } catch (_) {}
    }
  }

  /// Syncs now, then every quarter of an hour while the app runs.
  void start() {
    _timer?.cancel();
    _timer = Timer.periodic(const Duration(minutes: 15), (_) => sync());
    unawaited(load().then((_) => sync()));
  }

  void stop() {
    _timer?.cancel();
    _again?.cancel();
  }

  void _say(String s) {
    status = s;
    notifyListeners();
  }

  /// Sends what was watched offline, deletes what was watched, and loads what is missing (over Wi-Fi).
  /// (A sync asked for while one runs waits for that one.)
  Future<void> sync() => _running ??= _sync().whenComplete(() => _running = null);
  Future<void>? _running;

  Future<void> _sync() async {
    await load();
    if (_dir == null) return;
    syncing = true;
    _again?.cancel();
    var waiting = false;
    try {
      _say(tr('Checking…'));
      for (final e in Map<String, dynamic>.from(_pending).entries) {
        final m = e.value as Map;
        if (await api.timeline(e.key, ((m['ms'] ?? 0) as num).toInt(), '${m['state'] ?? 'stopped'}') == null) {
          _say(tr('The server does not answer.'));
          return;
        }
        _pending.remove(e.key);
      }
      final canLoad = await mayLoad(mobile);
      var missing = 0;
      for (final s in shows.entries) {
        final conf = s.value as Map;
        final List<Map<String, dynamic>> all;
        try {
          all = await api.allLeaves(s.key);
        } on ApiError catch (e) {
          if (e.status == 404) {
            await forget(s.key); // the show is gone
            continue;
          }
          rethrow;
        }
        final next = [
          for (final x in all)
            if (((x['parentIndex'] ?? 1) as num) > 0 && ((x['viewCount'] ?? 0) as num) <= 0) x,
        ]..sort((a, b) => _order(a).compareTo(_order(b)));
        final want = next.take(((conf['count'] ?? 3) as num).toInt()).toList();
        final ids = {for (final x in want) '${x['ratingKey']}'};
        for (final e in episodes(s.key)) {
          if (!ids.contains('${e['ratingKey']}')) await _drop('${e['ratingKey']}');
        }
        for (final x in want) {
          final id = '${x['ratingKey']}';
          if (fileFor(id) != null) continue;
          if (!enabled) continue;
          if (!canLoad) {
            missing++;
            continue;
          }
          _say(tr('Loading “{title}”…', {'title': '${x['grandparentTitle'] ?? conf['title']} · S${x['parentIndex']}E${x['index']}'}));
          if (!await _fetch(s.key, x, '${conf['quality'] ?? 'original'}')) waiting = true;
        }
      }
      await _save();
      _say(missing > 0
          ? tr('{n} episodes wait for Wi-Fi.', {'n': missing})
          : waiting
              ? tr('The server converts episodes; they are loaded when they are ready.')
              : tr('Everything is here.'));
    } catch (e) {
      _say(tr('The server does not answer.'));
      debugPrint('offline: sync failed: $e');
    } finally {
      syncing = false;
      notifyListeners();
      // Converting takes a while: look again soon.
      if (waiting) _again = Timer(const Duration(minutes: 1), sync);
    }
  }

  /// Loads one episode; false while the server still converts it.
  Future<bool> _fetch(String show, Map<String, dynamic> x, String quality) async {
    final id = '${x['ratingKey']}';
    await api.post('/api/downloads', {'ids': [id], 'quality': quality});
    final r = await api.get('/api/downloads');
    final d = ((r['downloads'] as List?) ?? const []).cast<Map>().where((d) => '${(d['item'] as Map?)?['id']}' == id && d['quality'] == quality).firstOrNull;
    if (d == null) return true;
    if (d['state'] == 'failed') return true; // tried again with the next sync
    if (d['state'] != 'ready') return false;
    final client = http.Client();
    final part = File('${_dir!.path}/$id.part');
    try {
      final res = await client.send(http.Request('GET', Uri.parse(api.abs('${d['url']}')))..headers.addAll(api.auth ?? {}));
      if (res.statusCode >= 400) throw ApiError(res.statusCode, 'HTTP ${res.statusCode}');
      final given = fileNameFrom(res.headers['content-disposition']) ?? '';
      final name = given.contains('.') ? given.split('.').last : 'mp4';
      final sink = part.openWrite();
      var got = 0;
      try {
        await for (final c in res.stream) {
          sink.add(c);
          got += c.length;
        }
      } finally {
        await sink.close();
      }
      final total = res.contentLength ?? 0;
      if (total > 0 && got < total) throw tr('Connection lost');
      final file = '$id.$name';
      await part.rename('${_dir!.path}/$file');
      String? thumbFile;
      final thumb = x['grandparentThumb'] ?? x['thumb'];
      if (thumb != null) {
        try {
          final t = await client.get(Uri.parse(api.img('$thumb')), headers: api.auth);
          if (t.statusCode == 200) {
            thumbFile = '$id.jpg';
            await File('${_dir!.path}/$thumbFile').writeAsBytes(t.bodyBytes);
          }
        } catch (_) {}
      }
      _items[id] = {
        'show': show,
        'type': 'episode',
        'title': x['title'],
        'grandparentTitle': x['grandparentTitle'],
        'grandparentRatingKey': show,
        'parentIndex': x['parentIndex'],
        'index': x['index'],
        'summary': x['summary'],
        'duration': x['duration'],
        'viewOffset': x['viewOffset'],
        'quality': quality,
        'size': got,
        'file': file,
        'thumbFile': ?thumbFile,
      };
      await _save();
      // The copy on the server is not needed any more.
      try {
        await api.delete('/api/downloads/${d['id']}');
      } catch (_) {}
      return true;
    } catch (e) {
      debugPrint('offline: loading $id failed: $e');
      try {
        if (await part.exists()) await part.delete();
      } catch (_) {}
      return true;
    } finally {
      client.close();
    }
  }
}
