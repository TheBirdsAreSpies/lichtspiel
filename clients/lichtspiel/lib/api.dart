import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'package:flutter/foundation.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:http/http.dart' as http;
import 'package:http/io_client.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'i18n.dart';

class ApiError implements Exception {
  final int status;
  final String message;
  final bool needsCode;
  final Object? cause; // for status 0: the network error behind it
  ApiError(this.status, this.message, {this.needsCode = false, this.cause});
  @override
  String toString() => message;
}

/// Talks to a Lichtspiel server: token login, JSON requests, stream/picture URLs, progress reports.
class Api {
  String base; // e.g. https://nas:8484
  String? token;
  Api(this.base, [this.token]);

  /// Called when the server no longer accepts the token (signed out elsewhere, device removed, backup restored).
  static void Function(Api)? onUnauthorized;

  /// The token lives in the system's keychain (Keychain on Apple devices, Keystore on Android,
  /// Credential Manager on Windows); the server address stays in the plain settings.
  /// On the Mac the classic login keychain is used: the newer one needs the Keychain Sharing
  /// entitlement and a provisioning profile, so a self-signed build would only run on the Mac that built it.
  static const _secure = FlutterSecureStorage(mOptions: MacOsOptions(usesDataProtectionKeychain: false));

  static Future<Api?> restore() async {
    final p = await SharedPreferences.getInstance();
    final b = p.getString('server');
    final t = await _readToken(p);
    if (b == null || t == null) return null;
    return Api(b, t);
  }

  /// Older versions kept the token in the plain settings: move it to the keychain once.
  /// If the keychain can't be used (e.g. an unsigned Mac build), the plain setting keeps working.
  /// A token in the plain settings is always the newer one (save() only writes it there when the keychain refused).
  static Future<String?> _readToken(SharedPreferences p) async {
    String? t;
    try {
      t = await _secure.read(key: 'token');
    } catch (_) {}
    final old = p.getString('token');
    if (old == null) return t;
    if (t != old) {
      try {
        await _secure.write(key: 'token', value: old);
        t = old;
      } catch (_) {
        return old;
      }
    }
    await p.remove('token');
    return t;
  }

  Future<void> save() async {
    final p = await SharedPreferences.getInstance();
    await p.setString('server', base);
    if (token == null) return;
    try {
      await _secure.write(key: 'token', value: token!);
      await p.remove('token');
    } catch (_) {
      await p.setString('token', token!);
    }
  }

  Future<void> forget() async {
    final p = await SharedPreferences.getInstance();
    try {
      await _secure.delete(key: 'token');
    } catch (_) {}
    await p.remove('token');
    token = null;
  }

  /// "nas" -> "http://nas:8484"; keeps an explicit scheme and port ("[fd00::5]" for IPv6). An https:// address
  /// without a port stays on 443, as in a browser: that is a reverse proxy ([reach] also tries 8484).
  /// An IPv6 address typed without brackets ("fd00::5") gets them; it can't carry a port then.
  static String normalize(String s) {
    s = s.trim().replaceAll(RegExp(r'/+$'), '');
    if (!s.startsWith('http://') && !s.startsWith('https://')) s = 'http://$s';
    final m = RegExp(r'^(https?://)([^/\[\]]*)(.*)$').firstMatch(s);
    if (m != null && ':'.allMatches(m[2]!).length >= 2) s = '${m[1]}[${m[2]}]${m[3]}';
    final u = Uri.tryParse(s);
    if (u != null && u.host.isNotEmpty && !_typedPort(s) && u.scheme == 'http') s = u.replace(port: 8484).toString();
    return s;
  }

  /// Whether [address] names its port. Not Uri.hasPort: that is false for a typed :80 or :443 (the scheme's own).
  static bool _typedPort(String address) =>
      RegExp(r':\d+$').hasMatch(RegExp(r'^https?://([^/]*)').firstMatch(address)?[1] ?? '');

  /// How long connecting (including the TLS handshake) and a normal request may take.
  static Duration timeout = const Duration(seconds: 10);

  /// Changes can make the server work for a while (online matching, backups, plugins, uploaded pictures).
  static const slowTimeout = Duration(minutes: 2);

  /// What went wrong on the way to the server, in words for the user. [https]: the address used https.
  static String describe(Object e, {bool https = false}) {
    final s = '$e';
    if (e is HandshakeException && RegExp('CERTIFICATE|certificate').hasMatch(s)) return tr("The server's certificate is invalid or not trusted");
    final timedOut = e is TimeoutException || e is http.RequestAbortedException || s.contains('timed out');
    if (timedOut) return tr('The server does not answer (timed out)');
    if (https && e is TlsException) return tr('The server does not speak HTTPS – use http://'); // HandshakeException is one too
    if (s.contains('Failed host lookup')) return tr('Address not found');
    // 61 macOS, 111 Linux, 10061 Winsock, 1225 what dart:io reports on Windows (ERROR_CONNECTION_REFUSED)
    final code = e is SocketException ? e.osError?.errorCode : null;
    if (s.contains('Connection refused') || const {61, 111, 1225, 10061}.contains(code)) return tr('Connection refused – is the server running?');
    return tr('Server not reachable');
  }

  /// Whether [host] is in the home network: private or link-local IPv4, loopback, IPv6 ULA or link-local,
  /// a name without a dot, or *.local (the same rule as the iOS ATS exception).
  static bool homeNetwork(String host) {
    final ip = InternetAddress.tryParse(host);
    if (ip == null) return !host.contains('.') || host.endsWith('.local');
    if (ip.isLoopback || ip.isLinkLocal) return true;
    final b = ip.rawAddress;
    return ip.type == InternetAddressType.IPv4 ? b[0] == 10 || (b[0] == 172 && b[1] & 0xf0 == 16) || (b[0] == 192 && b[1] == 168) : b[0] & 0xfe == 0xfc;
  }

  /// Checks that [address] answers. An https address in the home network whose server only speaks plain http
  /// is tried once with http (as the network search does). Elsewhere that could be an attacker dropping the
  /// handshake to read the password, so the user has to type http:// themselves; http is never switched to https.
  static Future<Api> reach(String address) async {
    var api = Api(normalize(address));
    try {
      await api.status();
      return api;
    } on ApiError catch (e) {
      if (e.status != 0) rethrow;
      var tls = e; // what the https port said: decides the fallback to http below
      // https:// without a port went to 443 (a reverse proxy); Lichtspiel's own HTTPS is on 8484.
      final u = Uri.parse(api.base);
      if (u.scheme == 'https' && !_typedPort(api.base)) {
        api = Api(u.replace(port: 8484).toString());
        try {
          await api.status();
          return api;
        } on ApiError catch (e2) {
          if (e2.status != 0) rethrow;
          tls = e2;
        }
      }
      // A failure is told as it happened on the address typed (443), not as the guess at 8484.
      if (tls.message != tr('The server does not speak HTTPS – use http://') || !homeNetwork(u.host)) rethrow;
      final plain = Api(api.base.replaceFirst('https://', 'http://'));
      try {
        await plain.status();
      } catch (_) {
        throw e;
      }
      return plain;
    }
  }

  static final _io = HttpClient(); // created on first use
  static final _shared = IOClient(_io);

  /// One client for the whole app, so connections are kept open and reused (no new TLS handshake per call).
  /// Its connecting gives up after [timeout]; a test's client (http.runWithClient) is used as it is.
  /// shortcut: a TLS handshake that never finishes is given up but its socket stays open (dart:io only cancels the
  /// TCP connect); harmless while it is one socket per failed try, revisit if dart:io gains a handshake timeout.
  static http.Client _client() {
    final c = http.Client();
    if (c is! IOClient) return c;
    c.close();
    _io.connectionTimeout = timeout;
    return _shared;
  }

  /// Sends one request; when the answer does not start in time it is aborted, which closes its connection.
  /// The body then has no overall limit, so a big list over a slow line may take longer than [timeout];
  /// only a body that stops coming (no bytes for as long) is aborted the same way.
  /// [slow]: a GET that waits for the server's online lookups gets [slowTimeout] like a change.
  /// Network failures become an [ApiError] with status 0 and a German message.
  Future<dynamic> _send(String method, String path, Object? body, {bool slow = false, Duration? wait}) async {
    if (method != 'GET') _asked.clear();
    final url = Uri.parse('$base$path');
    final stop = Completer<void>();
    final limit = wait ?? (method == 'GET' && !slow ? timeout : slowTimeout);
    void abort() { if (!stop.isCompleted) stop.complete(); }
    final timer = Timer(limit, abort);
    Timer? idle;
    final req = http.AbortableRequest(method, url, abortTrigger: stop.future)..headers.addAll(_headers);
    if (body != null) req.body = jsonEncode(body);
    final http.Response r;
    try {
      final s = await _client().send(req);
      timer.cancel();
      // From here each piece of the body restarts the clock; the abort ends the stream with an error.
      idle = Timer(limit, abort);
      final watched = s.stream.map((piece) {
        idle?.cancel();
        idle = Timer(limit, abort);
        return piece;
      });
      r = await http.Response.fromStream(http.StreamedResponse(watched, s.statusCode,
          contentLength: s.contentLength, request: s.request, headers: s.headers, isRedirect: s.isRedirect,
          persistentConnection: s.persistentConnection, reasonPhrase: s.reasonPhrase));
    } catch (e) {
      throw ApiError(0, describe(e, https: url.isScheme('https')), cause: e);
    } finally {
      timer.cancel();
      idle?.cancel();
    }
    return _decode(r);
  }

  Map<String, String> get _headers => {
        'Content-Type': 'application/json',
        'X-Token': ?token,
      };

  dynamic _decode(http.Response r) {
    dynamic body;
    try {
      body = r.body.isEmpty ? null : jsonDecode(utf8.decode(r.bodyBytes));
    } catch (_) {}
    if (r.statusCode >= 400) {
      if (r.statusCode == 401 && token != null) onUnauthorized?.call(this);
      // The server's texts are English; the language packs have the known ones.
      final msg = body is Map && body['error'] != null ? tr('${body['error']}') : tr('Error {statusCode}', {'statusCode': r.statusCode});
      throw ApiError(r.statusCode, msg, needsCode: body is Map && body['needs_code'] == true);
    }
    return body;
  }

  /// [wait]: how long the answer may take instead of the usual (a long wait for an order: [RemotePlayer]).
  Future<dynamic> get(String path, {bool slow = false, Duration? wait}) => _send('GET', path, null, slow: slow, wait: wait);

  Future<dynamic> post(String path, [Object? body]) => _send('POST', path, body);

  Future<dynamic> put(String path, [Object? body]) => _send('PUT', path, body);

  /// Any other method (PATCH, ...) with a JSON body.
  Future<dynamic> request(String method, String path, [Object? body]) => _send(method, path, body);

  Future<Map<String, dynamic>> status() async => Map<String, dynamic>.from(await get('/api/status'));

  /// Signs in and keeps the token. Throws [ApiError] with needsCode when two-step sign-in wants a code.
  Future<void> login(String user, String pass, {String? code}) async {
    final r = await post('/api/login', {
      'username': user,
      'password': pass,
      'device': 'Lichtspiel App',
      'code': ?code,
    });
    token = r['token'];
    await save();
  }

  List<Map<String, dynamic>> metadata(dynamic r) =>
      ((r?['MediaContainer']?['Metadata'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();

  Future<List<Map<String, dynamic>>> sections() async =>
      ((await get('/library/sections'))['MediaContainer']?['Directory'] as List? ?? const [])
          .map((e) => Map<String, dynamic>.from(e))
          .toList();

  Future<List<Map<String, dynamic>>> hubs() async =>
      ((await get('/hubs'))['MediaContainer']?['Hub'] as List? ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();

  /// A library's Recommended rows.
  Future<List<Map<String, dynamic>>> sectionHubs(String sectionId) async =>
      ((await get('/hubs/sections/$sectionId'))['MediaContainer']?['Hub'] as List? ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();

  /// "Coming soon": next episodes and what Radarr / Sonarr expect, in date order (none on an older server).
  Future<List<Map<String, dynamic>>> upcoming({int days = 30}) async =>
      (((await get('/api/upcoming?days=$days')) as Map?)?['entries'] as List? ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();

  Future<List<Map<String, dynamic>>> items(String sectionId, {String sort = 'title', int offset = 0, int limit = 60}) async =>
      metadata(await get('/library/sections/$sectionId/all?sort=$sort&offset=$offset&limit=$limit'));

  static String query(Map<String, String> q) => q.entries.map((e) => '${Uri.encodeQueryComponent(e.key)}=${Uri.encodeQueryComponent(e.value)}').join('&');

  /// One page of a library with the web app's filters and sorting: [q] holds type, sort, year>, year<, q,
  /// container and the filters by name (genre=Drama, unwatched=true, ...). total is the size without paging.
  Future<({List<Map<String, dynamic>> items, int total})> list(String sectionId, Map<String, String> q, {int start = 0, int size = 60}) async {
    final r = await get('/library/sections/$sectionId/all?${query({...q, 'start': '$start', 'size': '$size'})}');
    final items = metadata(r);
    return (items: items, total: (r?['MediaContainer']?['totalSize'] ?? items.length) as int);
  }

  /// The first letters of the titles with how many each has (for the letter bar).
  /// A letter can come several times (Ä/Ö/Ü sort behind Z): each run with where it begins and ends in the A-Z list.
  Future<List<({String key, int size, int? start, int? end})>> firstCharacter(String sectionId, Map<String, String> q) async {
    final r = await get('/library/sections/$sectionId/firstCharacter?${query({...q}..remove('sort'))}');
    return ((r?['MediaContainer']?['Directory'] as List?) ?? const [])
        .map((e) => (key: '${e['key']}', size: (e['size'] ?? 0) as int, start: e['start'] as int?, end: e['end'] as int?))
        .toList();
  }

  /// The filters at an address such as /library/sections/1/filters?type=show (genre, year, unwatched, ...).
  Future<List<Map<String, dynamic>>> filterList(String url) async =>
      ((await get(url))['MediaContainer']?['Filter'] as List? ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();

  /// The filters of a library, of the watchlist or of a playlist, with the values counted on what the filters in
  /// [q] leave (the same as the list is asked for; a filter that is on keeps its other values).
  FilterSource libraryFilters(String sectionId, Map<String, String> q) => FilterSource(this, '/library/sections/$sectionId/filters?includeAdvanced=1&${query({...q}..remove('sort'))}');
  FilterSource watchlistFilters(Map<String, String> q) => FilterSource(this, '/api/watchlist/filters?includeAdvanced=1&${query({...q}..remove('sort'))}');
  FilterSource playlistFilters(String id, Map<String, String> q) => FilterSource(this, '/playlists/$id/filters?${query(q)}');

  /// An actor and everything they are in: name, photo, size and Metadata (with the role).
  Future<Map<String, dynamic>> person(String key, String name) async {
    final r = await get('/library/people/${Uri.encodeComponent(key)}?name=${Uri.encodeQueryComponent(name)}');
    return Map<String, dynamic>.from(r?['MediaContainer'] ?? r);
  }

  /// From TMDB: biography, birth, more photos and the filmography (each with `item` when it is in a library).
  Future<Map<String, dynamic>> personDetails(String key, String name, {bool refresh = false}) async {
    final r = await get('/library/people/${Uri.encodeComponent(key)}/details?name=${Uri.encodeQueryComponent(name)}${refresh ? '&refresh=1' : ''}', slow: true);
    return Map<String, dynamic>.from(r?['MediaContainer'] ?? r);
  }

  Future<Map<String, dynamic>> item(String id) async => metadata(await get('/library/metadata/$id')).first;
  Future<List<Map<String, dynamic>>> children(String id) async => metadata(await get('/library/metadata/$id/children'));

  // What a title's page asks for, asked for already when a finger comes down on its poster; each answer is used
  // once, for ten seconds at most, and not after a change.
  final _asked = <String, (DateTime, Future<List<Map<String, dynamic>>>)>{};
  void askAhead(Map<String, dynamic> it) {
    final path = '/library/metadata/${it['ratingKey'] ?? it['id']}';
    for (final p in [path, if (const {'show', 'season'}.contains(it['type'])) '$path/children']) {
      _asked[p] = (DateTime.now(), get(p).then(metadata)..ignore());
    }
  }

  Future<List<Map<String, dynamic>>> _ahead(String path) async {
    final a = _asked.remove(path);
    if (a != null && DateTime.now().difference(a.$1) < const Duration(seconds: 10)) {
      try {
        return await a.$2;
      } catch (_) {} // (asked again)
    }
    return metadata(await get(path));
  }

  /// [item] and [children], with the answer asked for ahead when there is one.
  Future<Map<String, dynamic>> itemAhead(String id) async => (await _ahead('/library/metadata/$id')).first;
  Future<List<Map<String, dynamic>>> childrenAhead(String id) => _ahead('/library/metadata/$id/children');

  Future<List<Map<String, dynamic>>> allLeaves(String id) async => metadata(await get('/library/metadata/$id/allLeaves'));

  Future<List<Map<String, dynamic>>> chapters(String id) async {
    try {
      return ((await get('/library/metadata/$id/chapters'))['MediaContainer']?['Chapter'] as List? ?? const [])
          .map((e) => Map<String, dynamic>.from(e))
          .toList();
    } catch (e) {
      debugPrint('Loading chapters from $base failed: $e');
      return const [];
    }
  }

  /// "Other editions", "More by the director", ... as hubs with a title and Metadata.
  Future<List<Map<String, dynamic>>> related(String id, {int count = 20}) async {
    try {
      return ((await get('/library/metadata/$id/related?count=$count'))['MediaContainer']?['Hub'] as List? ?? const [])
          .map((e) => Map<String, dynamic>.from(e))
          .toList();
    } catch (e) {
      debugPrint('Loading related items from $base failed: $e');
      return const [];
    }
  }

  Future<void> setWatchedAll(List<String> ids, bool watched) async => post('/:/${watched ? 'scrobble' : 'unscrobble'}?key=${ids.join(',')}');
  Future<void> setWatchlistAll(List<String> ids, bool on) async => post('/api/watchlist', {'ids': ids, 'watchlist': on});
  Future<void> setWatched(String id, bool watched) async => post('/:/${watched ? 'scrobble' : 'unscrobble'}?key=$id');
  Future<void> setFavorite(String id, bool on) async => put('/api/items/$id/favorite', {'favorite': on});
  Future<void> setWatchlist(String id, bool on) async => put('/api/items/$id/watchlist', {'watchlist': on});

  /// Your own rating on the server's 0-10 scale; -1 removes it.
  Future<void> rate(String id, int value) async => post('/:/rate?key=$id&rating=$value');

  Future<dynamic> delete(String path) => _send('DELETE', path, null);

  /// Your watchlist with the library's filters; [q] as in [list].
  Future<List<Map<String, dynamic>>> watchlist(Map<String, String> q) async => metadata(await get('/api/watchlist?${query(q)}'));

  /// "Etwas Kurzes": what fits into [minutes] (the time left counts), from what is being watched and the watchlist.
  Future<List<Map<String, dynamic>>> short(int minutes) async => metadata(await get('/api/short?minutes=$minutes'));

  Future<List<Map<String, dynamic>>> playlists({String owner = '', String kind = '', String sort = 'pinned:desc,title', String section = ''}) async =>
      metadata(await get('/playlists?${query({if (owner.isNotEmpty) 'owner': owner, if (kind.isNotEmpty) 'kind': kind, if (section.isNotEmpty) 'section': section, 'sort': sort})}'));

  Future<Map<String, dynamic>> playlist(String id) async => metadata(await get('/playlists/$id')).first;
  /// A playlist's titles; [q]: the library's filters by name (genre=Drama, unwatched=true, ...).
  /// All at once (to play them): a big playlist ("Unwatched Movies") may take the server a while.
  Future<List<Map<String, dynamic>>> playlistItems(String id, [Map<String, String> q = const {}]) async =>
      metadata(await get('/playlists/$id/items${q.isEmpty ? '' : '?${query(q)}'}', slow: true));
  /// One page of a playlist's titles and how many there are in all; [q] as for [playlistItems], also watched, q, sort.
  Future<({List<Map<String, dynamic>> items, int total})> playlistPage(String id, Map<String, String> q, {int start = 0, int size = 100}) async {
    final r = await get('/playlists/$id/items?${query({...q, 'start': '$start', 'size': '$size'})}');
    final items = metadata(r);
    return (items: items, total: (r?['MediaContainer']?['totalSize'] ?? items.length) as int);
  }
  Future<Map<String, dynamic>> createPlaylist(String title, {List<String> ids = const []}) async =>
      metadata(await post('/playlists', {'title': title, 'kind': 'manual', if (ids.isNotEmpty) 'ids': ids})).first;
  Future<bool> addToPlaylist(String id, String itemId, {List<String>? ids}) async {
    final r = await post('/playlists/$id/items', {'ids': ids ?? [itemId]});
    return r is Map ? (r['added'] ?? 1) != 0 : true;
  }
  Future<void> updatePlaylist(String id, Map<String, dynamic> patch) async => put('/playlists/$id', patch);
  Future<void> deletePlaylist(String id) async => delete('/playlists/$id');
  Future<void> removeFromPlaylist(String id, String entry) async => delete('/playlists/$id/items/$entry');
  Future<void> moveInPlaylist(String id, String entry, Object after) async => put('/playlists/$id/items/$entry/move?after=$after');

  /// Collections (film series, own ones) or categories (genres) of a library as tiles with title and childCount.
  Future<List<Map<String, dynamic>>> sectionGroups(String sectionId, String kind) async =>
      metadata(await get('/library/sections/$sectionId/$kind'));

  Future<List<Map<String, dynamic>>> search(String q) async =>
      metadata(await get('/hubs/search?query=${Uri.encodeQueryComponent(q)}'));

  /// The address of a picture. With [px] (how wide it is drawn, in real pixels) a poster comes scaled down by the
  /// server, in one of the web app's sizes (so both share the copies); a wider one comes as it is.
  String img(String? path, {int? px}) {
    if (path == null || path.isEmpty) return '';
    final w = px == null || !path.startsWith('/library/metadata/') || !path.contains('/thumb') ? null : const [240, 360, 600].where((s) => s >= px).firstOrNull;
    return abs(w == null ? path : '$path${path.contains('?') ? '&' : '?'}w=$w');
  }

  /// The full address of a picture or video. It never holds the sign-in token (it would end up in logs):
  /// pictures and the player send it as a header ([headersFor]), the play decision's addresses carry a ticket.
  String abs(String path) => path.startsWith('http') ? path : '$base$path';

  /// The sign-in header for Image.network / Media, only for addresses on this server.
  /// Compares scheme, host and port, so a lookalike such as nas:8484.evil.com never gets the token.
  Map<String, String>? headersFor(String url) {
    final u = Uri.tryParse(url), b = Uri.parse(base);
    return token != null && u != null && u.scheme == b.scheme && u.host == b.host && u.port == b.port ? {'X-Token': token!} : null;
  }
  Map<String, String>? get auth => headersFor(base);

  /// An address another program (the system browser) can open: with a short-lived ticket instead of the token.
  Future<String> ticketLink(String path) async {
    final r = await get('/api/ticket?path=${Uri.encodeQueryComponent(path.split('?').first)}');
    return '${abs(path)}${path.contains('?') ? '&' : '?'}ticket=${Uri.encodeQueryComponent('${r['ticket']}')}';
  }

  /// A short-lived ticket for one item's video, subtitles and stills. libmpv's subtitle tracks take no
  /// headers, so their addresses carry this instead of the token.
  Future<String> itemTicket(String id) async => '${(await get('/api/ticket?item=$id'))['ticket']}';

  /// The address of an item's subtitle file with [ticket] (from [itemTicket]); [extra] is added to the query.
  String subtitleUrl(String key, String ticket, {String extra = ''}) =>
      '${abs(key)}?${extra.isEmpty ? '' : '$extra&'}ticket=${Uri.encodeQueryComponent(ticket)}';

  /// The server's playback decision: direct file URL, HLS URL, resume position (ms).
  Future<Map<String, dynamic>> decision(String id, {String quality = 'original', int? audio}) async =>
      Map<String, dynamic>.from(await get('/library/metadata/$id/decision?native=1&quality=${Uri.encodeQueryComponent(quality)}${audio == null ? '' : '&audio=$audio'}'));

  /// Reports the position. The answer says `stopped: true` (and a `message`) when the owner ended the playback.
  /// [channel]: watching an own channel (no resume point, not marked watched).
  Future<Map<String, dynamic>?> timeline(String id, int ms, String state, {bool channel = false}) async {
    try {
      final r = await post('/:/timeline?ratingKey=$id&time=$ms&state=$state&client=app${channel ? '&channel=1' : ''}');
      return r is Map ? Map<String, dynamic>.from(r) : null;
    } catch (e) {
      debugPrint('Reporting the position to $base failed: $e');
      return null;
    }
  }

  Future<void> scrobble(String id) async {
    try {
      await post('/:/scrobble?key=$id');
    } catch (e) {
      debugPrint('Marking as watched at $base failed: $e');
    }
  }
}

/// The filters of one place (a library, the watchlist, a playlist), as Plex does it: first the kinds of filter
/// (?values=0, the yes/no ones counted), the values of one kind (every actor of a large library) only when it is
/// chosen (?filter=actor). Both are kept, and asked for again after an error.
class FilterSource {
  FilterSource(this.api, this.url);
  final Api api;
  final String url;
  Future<List<Map<String, dynamic>>>? _kinds;
  final Map<String, Future<List<Map>>> _values = {};

  String _with(String p) => url + (url.endsWith('?') || url.endsWith('&') ? '' : '&') + p;

  Future<List<Map<String, dynamic>>> kinds() => _kinds ??= api.filterList(_with('values=0'))..catchError((Object _) {
        _kinds = null;
        return const <Map<String, dynamic>>[];
      });

  Future<List<Map>> values(String filter) => _values[filter] ??= api.filterList(_with('filter=${Uri.encodeQueryComponent(filter)}')).then((l) {
        final f = l.where((x) => x['filter'] == filter).firstOrNull;
        return ((f?['values'] as List?) ?? const []).cast<Map>();
      })..catchError((Object _) {
        _values.remove(filter);
        return const <Map>[];
      });

  /// Asked for in the background, so the menu opens at once.
  void prefetch([String filter = 'genre']) {
    kinds().ignore();
    values(filter).ignore();
  }
}
