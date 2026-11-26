import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/cast.dart';

/// A pretend Chromecast: answers the launch with the Default Media Receiver, a load with "playing",
/// and keeps what the app sent.
class FakeTv {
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

void main() {
  test('a message goes over the wire and comes back the same, also cut into pieces', () {
    final m = CastMessage('sender-0', 'receiver-0', 'urn:x-cast:com.google.cast.receiver', '{"type":"LAUNCH","appId":"CC1AD845","note":"äöü ${'x' * 300}"}');
    final bytes = m.encode();
    expect(ByteData.sublistView(bytes, 0, 4).getUint32(0), bytes.length - 4);
    final r = CastReader();
    final out = <CastMessage>[];
    // Two messages, delivered in odd pieces.
    final both = [...bytes, ...bytes];
    for (var i = 0; i < both.length; i += 7) {
      out.addAll(r.add(both.sublist(i, i + 7 > both.length ? both.length : i + 7)));
    }
    expect(out.length, 2);
    for (final x in out) {
      expect(x.source, 'sender-0');
      expect(x.destination, 'receiver-0');
      expect(x.namespace, 'urn:x-cast:com.google.cast.receiver');
      expect(x.json['appId'], 'CC1AD845');
      expect(x.json['note'], startsWith('äöü x'));
    }
  });

  test('the app starts the receiver, loads a video with its subtitle, steers it and hears its end', () async {
    final tv = FakeTv();
    await tv.start();
    const dev = CastDevice(id: 'tv1', name: 'Wohnzimmer', host: '127.0.0.1');
    final s = await CastSession.over(dev, await Socket.connect(InternetAddress.loopbackIPv4, tv.server.port));
    expect(tv.got.first.json['type'], 'CONNECT');
    expect(tv.got.where((m) => m.json['type'] == 'LAUNCH').single.json['appId'], 'CC1AD845');
    expect(s.state.value.volume, .4);

    final ok = await s.load(
      url: 'http://nas:8484/library/parts/5/file?ticket=t',
      contentType: 'video/mp4',
      title: 'Film',
      startS: 90,
      sub: const CastSubtitle(url: 'http://nas:8484/sub.vtt?ticket=t', name: 'Deutsch', language: 'ger'),
    );
    expect(ok, isTrue);
    // The app connected to the receiver before loading, and sent where to start and the subtitle.
    expect(tv.got.where((m) => m.destination == 'web-1' && m.json['type'] == 'CONNECT'), hasLength(1));
    final load = tv.got.where((m) => m.json['type'] == 'LOAD').single.json;
    expect(load['sessionId'], 'S1');
    expect(load['currentTime'], 90);
    expect(load['media']['contentId'], 'http://nas:8484/library/parts/5/file?ticket=t');
    expect(load['media']['tracks'][0]['trackContentType'], 'text/vtt');
    expect(load['activeTrackIds'], [1]);
    expect(s.state.value.playing, isTrue);
    expect(s.state.value.position, greaterThanOrEqualTo(90));

    final paused = tv.next('PAUSE');
    s.pause();
    expect((await paused).json['mediaSessionId'], 7);
    await Future.delayed(const Duration(milliseconds: 50));
    expect(s.state.value.player, 'PAUSED');
    expect(s.state.value.position, 12);

    final seek = tv.next('SEEK');
    s.seek(300);
    expect((await seek).json['currentTime'], 300);

    final done = Completer<void>();
    s.onFinished = done.complete;
    tv.mediaStatus('IDLE', idle: 'FINISHED');
    await done.future.timeout(const Duration(seconds: 2));

    final stop = tv.next('STOP');
    s.stop();
    expect((await stop).json['sessionId'], 'S1');
    expect(s.closed, isTrue);
    await tv.close();
  });

  test('the TV going away is told, so the title can go on in the app', () async {
    final tv = FakeTv();
    await tv.start();
    final s = await CastSession.over(const CastDevice(id: 'tv1', name: 'TV', host: '127.0.0.1'), await Socket.connect(InternetAddress.loopbackIPv4, tv.server.port));
    final gone = Completer<void>();
    s.onClosed = gone.complete;
    // Another phone starts its own app on the TV: ours is no longer running.
    tv.send('receiver-0', 'urn:x-cast:com.google.cast.receiver', {
      'type': 'RECEIVER_STATUS',
      'requestId': 0,
      'status': {
        'applications': [
          {'appId': 'OTHER', 'transportId': 'web-2', 'sessionId': 'S2'},
        ],
      },
    });
    await gone.future.timeout(const Duration(seconds: 2));
    expect(s.closed, isTrue);
    await tv.close();
  });
}
