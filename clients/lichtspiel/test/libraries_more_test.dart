import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/libraries.dart';

import 'support/server.dart';

/// More of Admin → Libraries (screens/libraries.dart): the time of the last scan, finding the credits and the
/// intros, the other buttons that start work in the background, each refused by the server; a language the
/// server does not keep; a new library in another language; the list that does not load.

final _api = Api('http://nas:8484', 't');

Map<String, Object?> _sec(String key, String type, String title) => {
      'key': key, 'type': type, 'title': title, 'paths': ['/v/$title'], 'scannedAt': DateTime(2026, 3, 4, 5, 6).millisecondsSinceEpoch / 1000,
      'count': 12, 'language': '', 'creditsDetection': true, 'introDetection': false,
    };

void main() {
  FakeServer server({Map<String, Object? Function(http.Request)> more = const {}}) => FakeServer({
        '/api/settings': (_) => {'settings': {'metadata_language': 'de-DE'}, 'languages': [{'code': 'de-DE', 'name': 'Deutsch'}, {'code': 'en-US', 'name': 'English'}]},
        'GET /library/sections': (_) => {'MediaContainer': {'Directory': [_sec('2', 'show', 'Serien')]}},
        ...more,
      });

  Future<void> open(WidgetTester tester, FakeServer s) async {
    bigWindow(tester, size: const Size(1600, 3000));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: LibrariesScreen(api: _api)));
      await settle(tester);
    });
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        await tester.tap(f);
        await settle(tester);
      });

  void clear(WidgetTester tester) => ScaffoldMessenger.of(tester.element(find.byType(ListView))).clearSnackBars();

  testWidgets('the last scan\'s time; credits and intros are looked for and say in how many videos', (tester) async {
    final s = server(more: {
      'POST /library/sections/2/credits': (_) => {'videos': 120},
      'POST /library/sections/2/intros': (_) => {'episodes': 80},
    });
    await open(tester, s);
    expect(find.textContaining('04.03.2026 05:06'), findsOneWidget);
    await tap(tester, s, find.text('Abspann erkennen').last);
    expect(find.text('Prüfe 120 Videos auf Abspann'), findsOneWidget);
    clear(tester);
    await tap(tester, s, find.text('Intros erkennen').last);
    expect(find.text('Höre in 80 Folgen nach Intros'), findsOneWidget);
    expect(s.sent, ['POST /library/sections/2/credits', 'POST /library/sections/2/intros']);
  });

  testWidgets('what the server refuses is said: a scan, credits, intros, a language', (tester) async {
    Object? no(http.Request _) => FakeServer.json({'error': 'Läuft schon'}, 409);
    final s = server(more: {
      'POST /library/sections/2/refresh': no,
      'POST /library/sections/2/credits': no,
      'POST /library/sections/2/intros': no,
      'PUT /library/sections/2': no,
    });
    await open(tester, s);
    for (final b in ['Jetzt durchsuchen', 'Abspann erkennen', 'Intros erkennen']) {
      await tap(tester, s, find.widgetWithText(OutlinedButton, b));
      expect(find.textContaining('Läuft schon'), findsOneWidget, reason: b);
      clear(tester);
      await s.run(() => settle(tester));
    }
    await tap(tester, s, find.text('Wie der Server (Deutsch)').last);
    await tap(tester, s, find.text('English').last);
    expect(find.textContaining('Läuft schon'), findsOneWidget);
  });

  testWidgets('a language kept says "Saved"; a new library in another language', (tester) async {
    final s = server(more: {'PUT /library/sections/2': (_) => {}, 'POST /library/sections': (_) => {'ok': true}});
    await open(tester, s);
    await tap(tester, s, find.text('Wie der Server (Deutsch)').last);
    await tap(tester, s, find.text('English').last);
    expect(find.text('Gespeichert'), findsOneWidget);

    await tap(tester, s, find.text('Bibliothek hinzufügen'));
    await s.run(() => tester.enterText(find.byType(TextField).first, 'Filme EN'));
    await tap(tester, s, find.text('Wie der Server (Deutsch)').last);
    await tap(tester, s, find.text('English').last);
    await s.run(() => tester.enterText(find.byType(TextField).last, '/v/en'));
    await tap(tester, s, find.widgetWithText(FilledButton, 'Hinzufügen'));
    expect(s.sent.last, contains('"language":"en-US"'));
  });

  testWidgets('a library\'s details sources are switched off, moved up and put back as usual', (tester) async {
    var own = false;
    final s = FakeServer({
      '/api/settings': (_) => {'settings': {'metadata_language': 'de-DE'}, 'languages': []},
      'GET /library/sections': (_) => {'MediaContainer': {'Directory': [{..._sec('2', 'show', 'Serien'), 'sourcesOwn': own,
        'sources': [{'id': 'tmdb', 'on': true}, {'id': 'tvmaze', 'on': true}, {'id': 'omdb', 'on': true}, {'id': 'plugins', 'on': true}]}]}},
      'PUT /library/sections/2': (_) { own = true; return {'ok': true, 'refetching': 3}; },
    });
    await open(tester, s);
    expect(find.text('Quellen für Details'), findsOneWidget);
    expect(find.text('Übliche Quellen'), findsNothing);
    // Plugins off: the others are sent in their order.
    await tap(tester, s, find.byType(Checkbox).last);
    expect(s.sent.last, contains('"sources":["tmdb","tvmaze","omdb"]'));
    expect(find.text('Details für 3 Titel werden neu geladen'), findsOneWidget);
    // TVmaze before TMDB (the list from the server again: all on).
    await tap(tester, s, find.byTooltip('Nach oben').at(1));
    expect(s.sent.last, contains('"sources":["tvmaze","tmdb","omdb","plugins"]'));
    await tap(tester, s, find.text('Übliche Quellen'));
    expect(s.sent.last, contains('"sources":null'));
  });

  testWidgets('a music library shows MusicBrainz by its name and switches it off', (tester) async {
    final s = FakeServer({
      '/api/settings': (_) => {'settings': {'metadata_language': 'de-DE'}, 'languages': []},
      'GET /library/sections': (_) => {'MediaContainer': {'Directory': [{..._sec('3', 'artist', 'Musik'), 'sourcesOwn': false,
        'sources': [{'id': 'musicbrainz', 'on': true}, {'id': 'plugins', 'on': true}]}]}},
      'PUT /library/sections/3': (_) => {'ok': true},
    });
    await open(tester, s);
    expect(find.text('MusicBrainz / Cover Art Archive'), findsOneWidget);
    expect(find.text('musicbrainz'), findsNothing);
    await tap(tester, s, find.descendant(of: find.widgetWithText(Row, 'MusicBrainz / Cover Art Archive'), matching: find.byType(Checkbox)));
    expect(s.sent.last, contains('"sources":["plugins"]'));
  });

  testWidgets('a list that does not load says why', (tester) async {
    final s = server(more: {'GET /library/sections': (_) => FakeServer.json({'error': 'Datenbank gesperrt'}, 500)});
    await open(tester, s);
    expect(find.textContaining('Datenbank gesperrt'), findsOneWidget);
  });
}
