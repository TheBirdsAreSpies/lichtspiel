import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/cast.dart';

/// More of lib/cast.dart: messages with other kinds of fields or cut off; a TV that cannot start the receiver,
/// that asks whether the app is still there, that hangs up, that starts the receiver anew, that refuses a video
/// or fails to play it; the volume and the sound off; a session that is closed loads nothing. (The search for
/// Chromecasts, CastFinder, needs the device's mDNS: its platform channel never answers in a test.)

const _receiver = 'urn:x-cast:com.google.cast.receiver';
const _media = 'urn:x-cast:com.google.cast.media';

/// A TV that answers each message with [answer] (from, namespace, body), and keeps what came.
class _Tv {
  late final ServerSocket server;
  Socket? conn;
  final got = <CastMessage>[];
  final _reader = CastReader();
  final _seen = StreamController<CastMessage>.broadcast();
  final void Function(_Tv tv, CastMessage m) answer;
  _Tv(this.answer);

  Future<void> start() async {
    server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((c) {
      conn = c;
      c.listen((data) {
        for (final m in _reader.add(data)) {
          got.add(m);
          _seen.add(m);
          answer(this, m);
        }
      }, onError: (_) {});
    });
  }

  void send(String from, String ns, Map<String, dynamic> body) => conn!.add(CastMessage(from, 'sender-0', ns, jsonEncode(body)).encode());

  void launched({String session = 'S1', int rid = 0}) => send('receiver-0', _receiver, {
        'type': 'RECEIVER_STATUS',
        'requestId': rid,
        'status': {
          'applications': [
            {'appId': 'CC1AD845', 'transportId': 'web-1', 'sessionId': session},
          ],
        },
      });

  Future<CastMessage> next(bool Function(CastMessage m) test) => _seen.stream.firstWhere(test);

  Future<CastSession> connect() async => CastSession.over(const CastDevice(id: 'tv', name: 'TV', host: '127.0.0.1'), await Socket.connect(InternetAddress.loopbackIPv4, server.port));

  Future<void> close() async {
    await conn?.close();
    await server.close();
  }
}

/// A TV that starts the receiver and answers a load with [onLoad].
_Tv _tv({void Function(_Tv tv, Map<String, dynamic> load)? onLoad}) => _Tv((tv, m) {
      final j = m.json;
      if (j['type'] == 'LAUNCH') tv.launched(rid: j['requestId'] as int);
      if (j['type'] == 'LOAD') onLoad?.call(tv, j);
    });

Uint8List _proto(void Function(void Function(int) byte, void Function(int field, int wire) key) body) {
  final out = <int>[];
  body(out.add, (f, w) => out.add(f << 3 | w));
  return Uint8List.fromList(out);
}

void main() {
  test('fields of other kinds are passed over; a message cut off or of an unknown kind is left out', () {
    final s = utf8.encode('quelle');
    final skipped = _proto((byte, key) {
      key(7, 5);
      for (var i = 0; i < 4; i++) {
        byte(0);
      }
      key(8, 1);
      for (var i = 0; i < 8; i++) {
        byte(0);
      }
      key(2, 2);
      byte(s.length);
      s.forEach(byte);
    });
    expect(CastMessage.decode(skipped)!.source, 'quelle');
    expect(CastMessage.decode(_proto((byte, key) => key(2, 3))), isNull, reason: 'a group');
    expect(CastMessage.decode(_proto((byte, key) {
      key(2, 2);
      byte(50);
    })), isNull, reason: 'longer than what came');
    expect(CastMessage.decode(Uint8List.fromList([0x80])), isNull, reason: 'a number cut off');
    expect(const CastMessage('a', 'b', 'c', 'kein json').json, isEmpty);
  });

  test('a TV that cannot start the receiver: the connection fails and is closed', () async {
    final tv = _Tv((tv, m) {
      if (m.json['type'] == 'LAUNCH') tv.send('receiver-0', _receiver, {'type': 'LAUNCH_ERROR', 'reason': 'NOT_ALLOWED', 'requestId': m.json['requestId']});
    });
    await tv.start();
    await expectLater(tv.connect(), throwsA(isA<StateError>().having((e) => e.message, 'message', 'NOT_ALLOWED')));
    await tv.close();
  });

  test('the TV asks whether the app is still there: it answers; the volume and the sound off are sent', () async {
    final tv = _tv();
    await tv.start();
    final s = await tv.connect();
    final pong = tv.next((m) => m.json['type'] == 'PONG');
    tv.send('receiver-0', 'urn:x-cast:com.google.cast.tp.heartbeat', {'type': 'PING'});
    expect((await pong.timeout(const Duration(seconds: 2))).destination, 'receiver-0');

    final vol = tv.next((m) => m.json['type'] == 'SET_VOLUME');
    s.setVolume(1.5);
    expect((await vol).json['volume'], {'level': 1.0});
    expect(s.state.value.volume, 1.5);
    final mute = tv.next((m) => m.json['type'] == 'SET_VOLUME');
    s.setMuted(true);
    expect((await mute).json['volume'], {'muted': true});
    // Nothing loaded: play and pause send nothing.
    s.play();
    s.pause();
    await Future.delayed(const Duration(milliseconds: 50));
    expect(tv.got.where((m) => m.json['type'] == 'PLAY' || m.json['type'] == 'PAUSE'), isEmpty);
    s.stop();
    s.stop();
    await tv.close();
  });

  test('the TV hangs up, or starts the receiver anew for someone else: the session is closed and says so', () async {
    for (final hangUp in [true, false]) {
      final tv = _tv();
      await tv.start();
      final s = await tv.connect();
      final gone = Completer<void>();
      s.onClosed = gone.complete;
      if (hangUp) {
        tv.send('web-1', 'urn:x-cast:com.google.cast.tp.connection', {'type': 'CLOSE'});
      } else {
        tv.launched(session: 'S2');
      }
      await gone.future.timeout(const Duration(seconds: 2));
      expect(s.closed, isTrue);
      expect(await s.load(url: 'u', contentType: 'video/mp4', title: 'Film'), isFalse, reason: 'closed: nothing loads');
      await tv.close();
    }
  });

  test('a video the TV refuses, or fails to play: false, or told', () async {
    final tv = _tv(onLoad: (tv, j) {
      if (j['media']['metadata']['title'] == 'Kaputt') {
        tv.send('web-1', _media, {'type': 'LOAD_FAILED', 'requestId': j['requestId']});
      } else {
        tv.send('web-1', _media, {'type': 'MEDIA_STATUS', 'requestId': j['requestId'], 'status': [{'mediaSessionId': 3, 'playerState': 'PLAYING', 'volume': {'level': .5, 'muted': true}}]});
      }
    });
    await tv.start();
    final s = await tv.connect();
    expect(await s.load(url: 'u', contentType: 'video/mp4', title: 'Kaputt'), isFalse);
    expect(s.state.value.player, 'IDLE');

    expect(await s.load(url: 'u', contentType: 'video/mp4', title: 'Film', subtitle: 'S1 E1', image: 'http://nas/thumb.jpg'), isTrue);
    final load = tv.got.lastWhere((m) => m.json['type'] == 'LOAD').json;
    expect(load['media']['metadata']['images'], [{'url': 'http://nas/thumb.jpg'}]);
    expect(s.state.value.muted, isTrue);
    expect(s.state.value.volume, .5);

    final failed = Completer<void>();
    s.onFailed = failed.complete;
    tv.send('web-1', _media, {'type': 'MEDIA_STATUS', 'requestId': 0, 'status': [{'mediaSessionId': 3, 'playerState': 'IDLE', 'idleReason': 'ERROR'}]});
    await failed.future.timeout(const Duration(seconds: 2));
    // A status of another video (another phone's) is not ours.
    tv.send('web-1', _media, {'type': 'MEDIA_STATUS', 'requestId': 0, 'status': [{'mediaSessionId': 99, 'playerState': 'PLAYING'}]});
    await Future.delayed(const Duration(milliseconds: 50));
    s.stop();
    await tv.close();
  });
}
