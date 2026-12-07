import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/discovery.dart';

String gdm(String name, int port, String id, {String type = 'plex/media-server'}) =>
    'HTTP/1.0 200 OK\r\nContent-Type: $type\r\nName: $name\r\nPort: $port\r\nResource-Identifier: $id\r\n';

void main() {
  late RawDatagramSocket home;
  final asked = <String>[];
  final before = searchAt;

  /// A home network on the loopback: every search that comes in is answered with [replies].
  Future<void> network(List<String> replies) async {
    home = await RawDatagramSocket.bind(InternetAddress.loopbackIPv4, 0);
    home.listen((ev) async {
      if (ev != RawSocketEvent.read) return;
      final d = home.receive();
      if (d == null) return;
      asked.add(utf8.decode(d.data));
      for (final r in replies) {
        // Sent quickly one after the other, a packet can be refused (0 bytes sent): try it again.
        while (home.send(utf8.encode(r), d.address, d.port) == 0) {
          await Future<void>.delayed(const Duration(milliseconds: 1));
        }
      }
    });
    searchAt = [(InternetAddress.loopbackIPv4, home.port)];
  }

  setUp(asked.clear);
  tearDown(() {
    home.close();
    searchAt = before;
  });

  test('the servers that answer and speak Lichtspiel are listed once each, by name', () async {
    await network([
      gdm('Wohnzimmer', 8001, 'w1'),
      gdm('Wohnzimmer', 8001, 'w1'), // the same answer twice
      gdm('Wohnzimmer (WLAN)', 8002, 'w2'), // the same server on a second address: one machine
      gdm('Plex', 8003, 'p'), // a Plex server: no /api/status
      gdm('Keller', 8004, 'k'), // only https answers, and gives no name of its own
      gdm('Alt', 8005, 'a'), // answers, but no machine id
      gdm('Fernseher', 8006, 't', type: 'plex/media-player'),
      'nonsense',
    ]);
    final status = <String>[];
    final client = MockClient((r) async {
      status.add('${r.url.scheme}:${r.url.port}${r.url.path}');
      return switch ((r.url.scheme, r.url.port)) {
        ('http', 8001 || 8002) => http.Response(jsonEncode({'machine_id': 'm1', 'name': 'Wohnzimmer'}), 200),
        ('http', 8003) => http.Response('not found', 404),
        ('http', 8004) => throw const SocketException('refused'),
        ('https', 8004) => http.Response(jsonEncode({'machine_id': 'm2'}), 200),
        ('http' || 'https', 8005) => http.Response('{}', 200),
        _ => throw const SocketException('refused'),
      };
    });
    final found = await http.runWithClient(() => discoverServers(wait: const Duration(milliseconds: 300)), () => client);

    expect(asked, ['M-SEARCH * HTTP/1.1\r\n\r\n']);
    expect([for (final s in found) (s.name, s.id)], [('Keller', 'm2'), ('Wohnzimmer', 'm1')]);
    expect(found[0].address, 'https://127.0.0.1:8004');
    expect(found[1].address, anyOf('http://127.0.0.1:8001', 'http://127.0.0.1:8002'));
    // Each announced server once (not the player, not the nonsense); https only where http gave nothing.
    expect(status..sort(), [
      'http:8001/api/status',
      'http:8002/api/status',
      'http:8003/api/status',
      'http:8004/api/status',
      'http:8005/api/status',
      'https:8003/api/status',
      'https:8004/api/status',
      'https:8005/api/status',
    ]);
  });

  test('nobody answering gives an empty list', () async {
    await network([]);
    final found = await discoverServers(wait: const Duration(milliseconds: 100));
    expect(asked, hasLength(1));
    expect(found, isEmpty);
  });
}
