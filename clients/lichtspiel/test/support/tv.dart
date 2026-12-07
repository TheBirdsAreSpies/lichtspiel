import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:lichtspiel/cast.dart';

/// A pretend Chromecast: answers the launch with the Default Media Receiver, a load with "playing",
/// and keeps what the app sent.
class FakeTv {
  /// When set, a video to load is refused (LOAD_FAILED).
  bool refuse = false;
  late final ServerSocket server;
  Socket? conn;
  final got = <CastMessage>[];
  final _reader = CastReader();
  final _seen = StreamController<CastMessage>.broadcast();

  Future<void> start() async {
    server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((c) {
      conn = c;
      c.listen((data) {
        for (final m in _reader.add(data)) {
          got.add(m);
          _seen.add(m);
          _answer(m);
        }
      });
    });
  }

  void send(String from, String ns, Map<String, dynamic> body) => conn!.add(CastMessage(from, 'sender-0', ns, jsonEncode(body)).encode());

  void mediaStatus(String state, {double time = 0, String? idle, int rid = 0}) => send('web-1', 'urn:x-cast:com.google.cast.media', {
        'type': 'MEDIA_STATUS',
        'requestId': rid,
        'status': [
          {'mediaSessionId': 7, 'playerState': state, 'currentTime': time, 'idleReason': ?idle},
        ],
      });

  void _answer(CastMessage m) {
    final j = m.json;
    switch (j['type']) {
      case 'LAUNCH':
        send('receiver-0', 'urn:x-cast:com.google.cast.receiver', {
          'type': 'RECEIVER_STATUS',
          'requestId': j['requestId'],
          'status': {
            'applications': [
              {'appId': 'CC1AD845', 'transportId': 'web-1', 'sessionId': 'S1'},
            ],
            'volume': {'level': .4, 'muted': false},
          },
        });
      case 'LOAD' when refuse:
        send('web-1', 'urn:x-cast:com.google.cast.media', {'type': 'LOAD_FAILED', 'requestId': j['requestId']});
      case 'LOAD':
        mediaStatus('PLAYING', time: (j['currentTime'] as num).toDouble(), rid: j['requestId'] as int);
      case 'PAUSE':
        mediaStatus('PAUSED', time: 12, rid: j['requestId'] as int);
    }
  }

  Future<CastMessage> next(String type) => _seen.stream.firstWhere((m) => m.json['type'] == type);

  Future<void> close() async {
    await conn?.close();
    await server.close();
  }
}
