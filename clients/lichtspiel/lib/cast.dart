import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'package:bonsoir/bonsoir.dart';
import 'package:flutter/foundation.dart';

// Sending a video to a Chromecast, as the web app does: it plays on Google's Default Media Receiver,
// the TV fetches the addresses itself (the file as it is, or the converted MP4 stream from the seek
// point on, each with the item's ticket), and the app becomes its remote control.
//
// Google's Cast SDK only exists for Android and iOS, so the app speaks the Cast protocol itself, the
// same on every platform: the devices are found with Bonjour / mDNS (`_googlecast._tcp`), and the
// app talks to one over TLS on port 8009 with small protobuf messages carrying JSON.

/// A Chromecast (or a TV with Chromecast built in) on the home network.
class CastDevice {
  final String id, name, host;
  final int port;
  const CastDevice({required this.id, required this.name, required this.host, this.port = 8009});
}

/// The Chromecasts found on the home network, while [CastFinder.start] runs.
class CastFinder {
  static final devices = ValueNotifier<List<CastDevice>>(const []);
  static BonsoirDiscovery? _discovery;
  static StreamSubscription? _sub;
  static int _users = 0;

  /// Starts looking (the player does while it is open). Never throws: no permission or no
  /// network gives an empty list.
  static Future<void> start() async {
    if (_users++ > 0) return;
    try {
      final d = BonsoirDiscovery(type: '_googlecast._tcp', printLogs: false);
      _discovery = d;
      await d.initialize();
      _sub = d.eventStream?.listen((e) {
        switch (e) {
          case BonsoirDiscoveryServiceFoundEvent():
            d.serviceResolver.resolveService(e.service);
          case BonsoirDiscoveryServiceResolvedEvent() || BonsoirDiscoveryServiceUpdatedEvent():
            final dev = castDeviceOf(e.service!);
            if (dev != null) devices.value = [...devices.value.where((x) => x.id != dev.id), dev]..sort((a, b) => a.name.compareTo(b.name));
          case BonsoirDiscoveryServiceLostEvent():
            final s = e.service;
            devices.value = devices.value.where((x) => x.id != (s.attributes['id'] ?? s.name)).toList();
          default:
        }
      });
      await d.start();
    } catch (e) {
      debugPrint('cast: no search for Chromecasts: $e');
    }
  }

  static Future<void> stop() async {
    if (_users == 0 || --_users > 0) return;
    final d = _discovery;
    _discovery = null;
    await _sub?.cancel();
    _sub = null;
    try {
      await d?.stop();
    } catch (_) {}
  }
}

/// A found service as a device: its name from the TXT record ("fn"), its first IPv4 address.
CastDevice? castDeviceOf(BonsoirService s) {
  final addrs = s.hostAddresses;
  final host = addrs.where((a) => !a.contains(':')).firstOrNull ?? addrs.firstOrNull;
  if (host == null) return null;
  return CastDevice(id: s.attributes['id'] ?? s.name, name: s.attributes['fn'] ?? s.name, host: host, port: s.port == 0 ? 8009 : s.port);
}

// ---------------------------------------------------------------- the protocol's messages

/// A Cast message: protobuf `CastMessage` with a JSON (string) payload.
class CastMessage {
  final String source, destination, namespace, payload;
  const CastMessage(this.source, this.destination, this.namespace, this.payload);

  Map<String, dynamic> get json {
    try {
      final v = jsonDecode(payload);
      return v is Map<String, dynamic> ? v : const {};
    } catch (_) {
      return const {};
    }
  }

  /// The message with its 4-byte length in front, as it goes over the wire.
  Uint8List encode() {
    final b = BytesBuilder();
    void varint(int v) {
      while (v >= 0x80) {
        b.addByte((v & 0x7f) | 0x80);
        v >>= 7;
      }
      b.addByte(v);
    }

    void str(int field, String s) {
      final bytes = utf8.encode(s);
      varint(field << 3 | 2);
      varint(bytes.length);
      b.add(bytes);
    }

    varint(1 << 3); // protocol_version: CASTV2_1_0
    varint(0);
    str(2, source);
    str(3, destination);
    str(4, namespace);
    varint(5 << 3); // payload_type: STRING
    varint(0);
    str(6, payload);
    final body = b.takeBytes();
    return Uint8List(4 + body.length)
      ..buffer.asByteData().setUint32(0, body.length)
      ..setRange(4, 4 + body.length, body);
  }

  /// One message's protobuf bytes (without the length); null when they can't be read.
  static CastMessage? decode(Uint8List bytes) {
    final f = <int, String>{};
    var i = 0;
    int varint() {
      var v = 0, shift = 0;
      while (true) {
        if (i >= bytes.length) throw const FormatException('short');
        final c = bytes[i++];
        v |= (c & 0x7f) << shift;
        if (c < 0x80) return v;
        shift += 7;
      }
    }

    try {
      while (i < bytes.length) {
        final key = varint(), field = key >> 3, wire = key & 7;
        if (wire == 0) {
          varint();
        } else if (wire == 2) {
          final n = varint();
          if (i + n > bytes.length) return null;
          if (field >= 2 && field <= 6) f[field] = utf8.decode(bytes.sublist(i, i + n), allowMalformed: true);
          i += n;
        } else if (wire == 5) {
          i += 4;
        } else if (wire == 1) {
          i += 8;
        } else {
          return null;
        }
      }
    } on FormatException {
      return null;
    }
    return CastMessage(f[2] ?? '', f[3] ?? '', f[4] ?? '', f[6] ?? '');
  }
}

/// Cuts the bytes coming in into messages (each with a 4-byte length in front).
class CastReader {
  final _buf = BytesBuilder();
  List<CastMessage> add(List<int> data) {
    _buf.add(data);
    var all = _buf.takeBytes();
    final out = <CastMessage>[];
    var at = 0;
    while (all.length - at >= 4) {
      final n = ByteData.sublistView(all, at, at + 4).getUint32(0);
      if (all.length - at - 4 < n) break;
      final m = CastMessage.decode(Uint8List.sublistView(all, at + 4, at + 4 + n));
      if (m != null) out.add(m);
      at += 4 + n;
    }
    if (at < all.length) _buf.add(Uint8List.sublistView(all, at));
    return out;
  }
}

// ---------------------------------------------------------------- a session with one TV

const _nsConnection = 'urn:x-cast:com.google.cast.tp.connection';
const _nsHeartbeat = 'urn:x-cast:com.google.cast.tp.heartbeat';
const _nsReceiver = 'urn:x-cast:com.google.cast.receiver';
const _nsMedia = 'urn:x-cast:com.google.cast.media';
const _defaultMediaReceiver = 'CC1AD845';
const _sender = 'sender-0';

/// What the TV says it is doing.
class CastState {
  final String player; // PLAYING, PAUSED, BUFFERING, IDLE ('' before a video is loaded)
  final double time; // s, in the address the TV plays
  final DateTime at; // when [time] was true
  final double volume; // 0..1
  final bool muted;
  const CastState({this.player = '', this.time = 0, required this.at, this.volume = 1, this.muted = false});

  CastState copyWith({String? player, double? time, DateTime? at, double? volume, bool? muted}) =>
      CastState(player: player ?? this.player, time: time ?? this.time, at: at ?? this.at, volume: volume ?? this.volume, muted: muted ?? this.muted);

  bool get playing => player == 'PLAYING';
  bool get buffering => player == 'BUFFERING' || player == 'LOADING';

  /// The position now: while it plays, the time since the TV last said where it was counts too.
  double get position => playing ? time + DateTime.now().difference(at).inMilliseconds / 1000 : time;
}

/// The subtitle sent along with a video (a WebVTT address).
class CastSubtitle {
  final String url, name, language;
  final double scale;
  const CastSubtitle({required this.url, required this.name, required this.language, this.scale = 1});
}

/// A connection to one TV with the Default Media Receiver running on it.
class CastSession {
  final CastDevice device;
  final Socket _socket;
  final _reader = CastReader();
  final state = ValueNotifier<CastState>(CastState(at: DateTime.now()));
  String _transport = '', _sessionId = '';
  int? _mediaSession;
  int _requestId = 0;
  bool _loading = false;
  bool closed = false;
  Timer? _beat, _poll;
  DateTime _heard = DateTime.now();
  final _waiting = <int, Completer<Map<String, dynamic>>>{};
  Completer<void>? _launched;

  /// The video came to its end; the TV could not play it; the connection is gone (also when
  /// another phone took the TV over).
  VoidCallback? onFinished, onFailed, onClosed;

  CastSession._(this.device, this._socket);

  /// Connects and starts the Default Media Receiver on the TV.
  static Future<CastSession> connect(CastDevice d) async {
    // A Chromecast's certificate is its own, signed by Google's device CA: not one the system knows.
    final socket = await SecureSocket.connect(d.host, d.port, onBadCertificate: (_) => true, timeout: const Duration(seconds: 6));
    return over(d, socket);
  }

  /// The same over a connection already made (the tests use a plain one).
  @visibleForTesting
  static Future<CastSession> over(CastDevice d, Socket socket) async {
    final s = CastSession._(d, socket);
    try {
      await s._start();
    } catch (_) {
      s._close(notify: false);
      rethrow;
    }
    return s;
  }

  Future<void> _start() async {
    _socket.listen((data) {
      for (final m in _reader.add(data)) {
        _on(m);
      }
    }, onError: (_) => _close(), onDone: _close, cancelOnError: true);
    _send('receiver-0', _nsConnection, {'type': 'CONNECT'});
    _beat = Timer.periodic(const Duration(seconds: 5), (_) {
      if (DateTime.now().difference(_heard) > const Duration(seconds: 20)) return _close();
      _send('receiver-0', _nsHeartbeat, {'type': 'PING'});
    });
    _launched = Completer<void>();
    _send('receiver-0', _nsReceiver, {'type': 'LAUNCH', 'appId': _defaultMediaReceiver, 'requestId': ++_requestId});
    await _launched!.future.timeout(const Duration(seconds: 25));
    // Where it is in the video, now and then (the TV only says so by itself when something changes).
    _poll = Timer.periodic(const Duration(seconds: 5), (_) {
      if (_transport.isNotEmpty && _mediaSession != null) _send(_transport, _nsMedia, {'type': 'GET_STATUS', 'requestId': ++_requestId});
    });
  }

  void _send(String to, String ns, Map<String, dynamic> body) {
    if (closed) return;
    try {
      _socket.add(CastMessage(_sender, to, ns, jsonEncode(body)).encode());
    } catch (_) {
      _close();
    }
  }

  Future<Map<String, dynamic>> _ask(String to, String ns, Map<String, dynamic> body, {Duration wait = const Duration(seconds: 30)}) {
    final id = ++_requestId;
    final c = Completer<Map<String, dynamic>>();
    _waiting[id] = c;
    _send(to, ns, {...body, 'requestId': id});
    return c.future.timeout(wait, onTimeout: () {
      _waiting.remove(id);
      return const {'type': 'TIMEOUT'};
    });
  }

  void _on(CastMessage m) {
    _heard = DateTime.now();
    final j = m.json;
    final type = '${j['type'] ?? ''}';
    if (m.namespace == _nsHeartbeat) {
      if (type == 'PING') _send(m.source, _nsHeartbeat, {'type': 'PONG'});
      return;
    }
    if (m.namespace == _nsConnection && type == 'CLOSE') {
      if (m.source == _transport || m.source == 'receiver-0') _close();
      return;
    }
    final rid = j['requestId'];
    if (m.namespace == _nsReceiver && type == 'RECEIVER_STATUS') _receiverStatus(Map<String, dynamic>.from(j['status'] ?? const {}));
    if (m.namespace == _nsReceiver && type == 'LAUNCH_ERROR') _launched?.completeError(StateError('${j['reason'] ?? 'LAUNCH_ERROR'}'));
    if (m.namespace == _nsMedia && type == 'MEDIA_STATUS') _mediaStatus(j['status']);
    if (rid is int && rid != 0) _waiting.remove(rid)?.complete(j);
  }

  void _receiverStatus(Map<String, dynamic> s) {
    final v = s['volume'];
    if (v is Map) state.value = state.value.copyWith(volume: (v['level'] as num?)?.toDouble(), muted: v['muted'] as bool?);
    final app = ((s['applications'] as List?) ?? const []).whereType<Map>().where((a) => a['appId'] == _defaultMediaReceiver).firstOrNull;
    if (app == null) {
      // Our receiver is no longer running: closed on the TV, or another sender started its own app.
      if (_transport.isNotEmpty) _close();
      return;
    }
    if (_transport.isEmpty) {
      _transport = '${app['transportId']}';
      _sessionId = '${app['sessionId']}';
      _send(_transport, _nsConnection, {'type': 'CONNECT'});
      if (_launched?.isCompleted == false) _launched!.complete();
    } else if ('${app['sessionId']}' != _sessionId) {
      _close();
    }
  }

  void _mediaStatus(dynamic list) {
    final st = (list is List ? list : const []).whereType<Map>().firstOrNull;
    if (st == null) return;
    final ms = st['mediaSessionId'];
    if (_loading || (ms is int && _mediaSession != null && ms != _mediaSession)) return;
    final player = '${st['playerState'] ?? ''}';
    state.value = state.value.copyWith(player: player, time: (st['currentTime'] as num?)?.toDouble(), at: DateTime.now());
    final v = st['volume'];
    if (v is Map) state.value = state.value.copyWith(volume: (v['level'] as num?)?.toDouble(), muted: v['muted'] as bool?);
    if (player == 'IDLE' && _mediaSession != null) {
      final why = '${st['idleReason'] ?? ''}';
      if (why == 'FINISHED' || why == 'ERROR') {
        _mediaSession = null;
        (why == 'FINISHED' ? onFinished : onFailed)?.call();
      }
    }
  }

  /// Plays [url] on the TV from [startS] (s, in that address). False when the TV could not.
  Future<bool> load({required String url, required String contentType, required String title, String subtitle = '', String? image, double startS = 0, CastSubtitle? sub}) async {
    if (closed || _transport.isEmpty) return false;
    _loading = true;
    _mediaSession = null;
    state.value = state.value.copyWith(player: 'BUFFERING', time: startS, at: DateTime.now());
    final media = <String, dynamic>{
      'contentId': url,
      'contentType': contentType,
      'streamType': 'BUFFERED',
      'metadata': {
        'metadataType': 0,
        'title': title,
        'subtitle': subtitle,
        if (image != null && image.isNotEmpty) 'images': [{'url': image}],
      },
      if (sub != null) ...{
        'tracks': [
          {'trackId': 1, 'type': 'TEXT', 'trackContentId': sub.url, 'trackContentType': 'text/vtt', 'subtype': 'SUBTITLES', 'name': sub.name, 'language': sub.language},
        ],
        'textTrackStyle': {'fontScale': sub.scale, 'foregroundColor': '#FFFFFFFF', 'backgroundColor': '#0000008C'},
      },
    };
    final r = await _ask(_transport, _nsMedia, {'type': 'LOAD', 'sessionId': _sessionId, 'media': media, 'autoplay': true, 'currentTime': startS, if (sub != null) 'activeTrackIds': [1]});
    _loading = false;
    if (r['type'] != 'MEDIA_STATUS') {
      state.value = state.value.copyWith(player: 'IDLE');
      return false;
    }
    final st = ((r['status'] as List?) ?? const []).whereType<Map>().firstOrNull;
    _mediaSession = st?['mediaSessionId'] as int?;
    _mediaStatus(r['status']);
    return _mediaSession != null;
  }

  void _media(String type, [Map<String, dynamic> more = const {}]) {
    final ms = _mediaSession;
    if (ms == null || _transport.isEmpty) return;
    _send(_transport, _nsMedia, {'type': type, 'mediaSessionId': ms, 'requestId': ++_requestId, ...more});
  }

  void play() => _media('PLAY');
  void pause() => _media('PAUSE');

  /// Jumps to [s] seconds in the address the TV plays.
  void seek(double s) {
    _media('SEEK', {'currentTime': s});
    state.value = state.value.copyWith(time: s, at: DateTime.now());
  }

  void setVolume(double v) {
    _send('receiver-0', _nsReceiver, {'type': 'SET_VOLUME', 'volume': {'level': v.clamp(0.0, 1.0)}, 'requestId': ++_requestId});
    state.value = state.value.copyWith(volume: v, muted: false);
  }

  void setMuted(bool on) => _send('receiver-0', _nsReceiver, {'type': 'SET_VOLUME', 'volume': {'muted': on}, 'requestId': ++_requestId});

  /// Stops the video and the receiver on the TV, and hangs up.
  void stop() {
    if (closed) return;
    if (_sessionId.isNotEmpty) _send('receiver-0', _nsReceiver, {'type': 'STOP', 'sessionId': _sessionId, 'requestId': ++_requestId});
    _close(notify: false);
  }

  void _close({bool notify = true}) {
    if (closed) return;
    closed = true;
    _beat?.cancel();
    _poll?.cancel();
    for (final c in _waiting.values) {
      if (!c.isCompleted) c.complete(const {'type': 'CLOSED'});
    }
    _waiting.clear();
    if (_launched?.isCompleted == false) _launched!.completeError(StateError('closed'));
    try {
      _socket.destroy();
    } catch (_) {}
    if (notify) onClosed?.call();
  }
}
