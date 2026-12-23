import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/duplicates.dart';
import 'package:lichtspiel/screens/libraries.dart';

/// Admin → Libraries → "Clean up duplicates": the copies side by side, the best marked; keeping one deletes the
/// others after asking; "Keep them all"; the best everywhere at once.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, Object?> _copy(int id, [Map<String, Object?> more = const {}]) => {
      'id': id, 'versionOf': null, 'path': '/filme/Heat/$id.mkv', 'parts': 1, 'size': 8e9, 'bitrate': 6200, 'duration': 10200000, 'container': 'mkv',
      'videoCodec': 'h264', 'resolution': '1080', 'bitDepth': 8, 'hdr': '', 'audio': [{'language': 'deu', 'codec': 'ac3', 'channels': 6, 'atmos': false}],
      'subtitles': ['deu'], 'addedAt': 1700000000, 'probed': true, 'watchedBy': 0, 'playlists': 0, 'sharedFile': false, 'best': false, ...more,
    };

final _heat = {'id': 10, 'type': 'movie', 'title': 'Heat', 'year': 1995, 'sectionId': 1, 'thumb': '/library/metadata/10/thumb', 'best': 14, 'copies': [
  _copy(14, {'best': true, 'resolution': '4k', 'hdr': 'Dolby Vision', 'bitDepth': 10, 'videoCodec': 'hevc', 'size': 52e9, 'bitrate': 41000, 'subtitles': ['deu', 'eng']}),
  _copy(10, {'watchedBy': 2, 'playlists': 1}),
]};
final _lost = {'id': 32, 'type': 'episode', 'title': 'Lost', 'episodeTitle': 'Pilot', 'season': 1, 'episode': 1, 'sectionId': 1, 'thumb': '/library/metadata/30/thumb', 'best': 40, 'copies': [
  _copy(40, {'best': true}), _copy(32, {'versionOf': 40}),
]};

void main() {
  final api = Api('http://nas:8484', 't');

  Future<void> show(WidgetTester tester, List<String> sent, Future<void> Function() body, {Object Function(http.Request)? resolve, String? section}) async {
    tester.view.physicalSize = const Size(1600, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      sent.add('${r.method} ${r.url.path}${r.url.query.isEmpty ? '' : '?${r.url.query}'}${r.body.isEmpty ? '' : ' ${r.body}'}');
      if (r.url.path == '/api/duplicates') return _json({'size': 2, 'groups': [_heat, _lost]});
      if (r.url.path == '/api/duplicates/resolve' && resolve != null) {
        final a = resolve(r);
        return a is http.Response ? a : _json(a);
      }
      if (r.url.path.endsWith('/thumb')) return http.Response('', 404);
      return _json({'ok': true});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: DuplicatesScreen(api: api, section: section)));
      for (var i = 0; i < 4; i++) {
        await tester.pump();
      }
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  Finder card(String title) => find.ancestor(of: find.text(title), matching: find.byType(Card)).first;

  testWidgets('each title with its copies side by side, the best one marked', (tester) async {
    await show(tester, [], () async {
      expect(find.text('1995 · 2 Fassungen'), findsOneWidget);
      expect(find.text('S1E1 · Pilot · 2 Fassungen'), findsOneWidget);
      expect(find.descendant(of: card('Heat'), matching: find.text('Beste')), findsOneWidget);
      expect(find.text('4K · Dolby Vision · 10 Bit · HEVC'), findsOneWidget);
      expect(find.text('von 2 gesehen · in 1 Playlists'), findsOneWidget);
      expect(find.descendant(of: card('Heat'), matching: find.text('Deutsch, Englisch')), findsOneWidget);
      expect(find.descendant(of: card('Heat'), matching: find.text('/filme/Heat')), findsNWidgets(2));
      expect(find.descendant(of: card('Lost'), matching: find.textContaining('zusammengeführte Version')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  });

  testWidgets('keeping one asks first, with the files that go, then deletes them', (tester) async {
    final sent = <String>[];
    await show(tester, sent, resolve: (_) => {'ok': true, 'kept': 14, 'removed': 1}, () async {
      await tester.tap(find.descendant(of: card('Heat'), matching: find.text('Diese behalten')).first);
      await tester.pumpAndSettle();
      expect(find.text('/filme/Heat/10.mkv'), findsOneWidget);
      expect(sent.where((s) => s.startsWith('POST')), isEmpty);
      await tester.tap(find.text('1 löschen'));
      await tester.pumpAndSettle();
      expect(sent, contains('POST /api/duplicates/resolve {"keep":14,"remove":[10]}'));
      expect(find.text('Eine Fassung von „Heat“ behalten, 1 gelöscht'), findsOneWidget);
    });
  });

  testWidgets('"Keep them all" marks the copies as meant to be there', (tester) async {
    final sent = <String>[];
    await show(tester, sent, () async {
      await tester.tap(find.descendant(of: card('Lost'), matching: find.text('Alle behalten')));
      await tester.pumpAndSettle();
      expect(sent, contains('POST /api/duplicates/keep {"ids":[40,32]}'));
    });
  });

  testWidgets('the best everywhere at once, after asking; a failure is counted', (tester) async {
    final sent = <String>[];
    await show(tester, sent, section: '1', resolve: (r) => (jsonDecode(r.body) as Map)['keep'] == 40 ? _json({'error': 'Busy'}, 409) : {'ok': true}, () async {
      expect(sent.first, 'GET /api/duplicates?section=1');
      await tester.tap(find.text('Überall die beste behalten'));
      await tester.pumpAndSettle();
      expect(find.textContaining('Bei 2 Titeln wird die beste Fassung behalten und 2 Dateien'), findsOneWidget);
      await tester.tap(find.text('2 löschen'));
      await tester.pumpAndSettle();
      expect(sent.where((s) => s.startsWith('POST /api/duplicates/resolve')).toList(),
          ['POST /api/duplicates/resolve {"keep":14,"remove":[10]}', 'POST /api/duplicates/resolve {"keep":40,"remove":[32]}']);
      expect(find.text('1 aufgeräumt, 1 nicht möglich'), findsOneWidget);
    });
  });

  testWidgets('the libraries page leads there only with the switch on', (tester) async {
    for (final on in [true, false]) {
      tester.view.physicalSize = const Size(1600, 3000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final client = MockClient((r) async {
        if (r.url.path == '/api/settings') return _json({'settings': {'metadata_language': 'de-DE', 'duplicate_cleanup': on}, 'languages': []});
        if (r.url.path == '/library/sections') {
          return _json({'MediaContainer': {'Directory': [{'key': '1', 'id': 1, 'type': 'movie', 'title': 'Filme', 'paths': ['/v'], 'scannedAt': 0, 'count': 1, 'videoCount': 1}]}});
        }
        return _json({'size': 0, 'groups': []});
      });
      await http.runWithClient(() async {
        await tester.pumpWidget(MaterialApp(home: LibrariesScreen(api: api)));
        for (var i = 0; i < 4; i++) {
          await tester.pump();
        }
        expect(find.text('Duplikate aufräumen'), on ? findsOneWidget : findsNothing);
        if (on) {
          await tester.tap(find.text('Duplikate aufräumen'));
          await tester.pumpAndSettle();
          expect(find.text('Duplikate · Filme'), findsOneWidget);
          expect(find.text('Keine Duplikate.'), findsOneWidget);
        }
        await tester.pumpWidget(const SizedBox());
      }, () => client);
    }
  });
}
