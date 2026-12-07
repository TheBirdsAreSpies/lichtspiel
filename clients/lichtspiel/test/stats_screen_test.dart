import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/person.dart';
import 'package:lichtspiel/screens/stats.dart';

import 'support/server.dart';

/// The statistics page (screens/stats.dart) as a person uses it: the time span, plays or hours, one person
/// (the owner), a title, a person or the titles of a person opened, the rows that open their title; a quiet
/// time with nothing in it, a server without measurements, and a page that does not load.

final _api = Api('http://nas:8484', 't');

Map<String, Object?> _t(int id, String title, [Map<String, Object?> more = const {}]) => {'id': id, 'title': title, 'year': 2020, 'plays': 3, 'minutes': 300.0, ...more};

Map<String, Object?> _stats() {
  final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
  return {
    'from': now - 30 * 86400,
    'size': 2,
    'minutes': 200.0,
    'plays': [
      [now - 86400, 1, 'movie', 120.0],
      [now - 3600, 1, 'episode', 80.0],
    ],
    'shows': [_t(1, 'Dark')],
    'movies': [_t(2, 'Heat')],
    'cast': [
      {'name': 'Al Pacino', 'key': '10', 'plays': 2, 'minutes': 200.0, 'movies': 2, 'titles': [_t(2, 'Heat'), _t(5, 'Insider')]},
    ],
    'directors': [
      {'name': 'Michael Mann', 'key': '11', 'plays': 2, 'minutes': 200.0, 'movies': 1},
    ],
    'rewatched': [_t(3, 'Pilot', {'show': 'Dark', 'season': 1, 'episode': 1})],
    'progress': {'done': 1, 'going': 1, 'dropped': 0, 'shows': [_t(1, 'Dark', {'watched': 3, 'total': 26})]},
    'library': {'movies': 10, 'movies_seen': 2, 'episodes': 26, 'episodes_seen': 3, 'shows': 1, 'shows_done': 0, 'never': [_t(4, 'Ran', {'added_at': now - 900 * 86400})]},
  };
}

void main() {
  FakeServer server({Object? stats, List<Object> samples = const []}) => FakeServer({
        '/api/stats/plays': (_) => stats ?? _stats(),
        '/api/users': (_) => {'users': [{'id': 2, 'username': 'ben', 'display_name': 'Ben'}]},
        '/api/dashboard/stats': (_) => {'samples': samples},
      });

  Future<void> open(WidgetTester tester, FakeServer s, {bool admin = false}) async {
    bigWindow(tester, size: const Size(1280, 6000));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: StatsScreen(api: _api, admin: admin)));
      await settle(tester);
    });
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        await tester.tap(f);
        await settle(tester);
      });

  Future<void> back(WidgetTester tester, FakeServer s) => s.run(() async {
        await tester.pageBack();
        await settle(tester, 20);
      });

  testWidgets('the time span, plays or hours, and one person: each asked of the server', (tester) async {
    final s = server();
    await open(tester, s, admin: true);
    expect(s.asked.first, 'GET /api/stats/plays?days=365');
    await tap(tester, s, find.text('90 T'));
    expect(s.asked.last, 'GET /api/stats/plays?days=90');
    expect(find.text('3×'), findsWidgets);
    await tap(tester, s, find.text('Stunden'));
    expect(find.text('3×'), findsOneWidget, reason: 'hours instead of plays, but "watched more than once" counts plays');
    await tap(tester, s, find.text('Alle'));
    await tap(tester, s, find.text('Ben').last);
    expect(s.asked.last, 'GET /api/stats/plays?days=90&user=2');
  });

  testWidgets('a title, a person, the titles of a person and the rows each open what they show', (tester) async {
    final s = server();
    await open(tester, s);
    await tap(tester, s, find.text('Al Pacino'));
    expect(tester.widget<PersonScreen>(find.byType(PersonScreen)).keyId, '10');
    await back(tester, s);
    await tap(tester, s, find.text('Michael Mann'));
    expect(tester.widget<PersonScreen>(find.byType(PersonScreen)).keyId, '11');
    await back(tester, s);
    // The movies of a person, from below.
    await tap(tester, s, find.text('2 Filme ▾'));
    expect(find.text('Al Pacino · 2 Filme'), findsOneWidget);
    await tap(tester, s, find.text('Insider'));
    expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '5');
    await back(tester, s);
    await s.run(() async {
      Navigator.of(tester.element(find.text('Insider'))).pop();
      await settle(tester);
    });
    for (final (title, id) in [('Pilot', '3'), ('Ran', '4')]) {
      await tap(tester, s, find.text(title));
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, id, reason: title);
      await back(tester, s);
    }
    await tap(tester, s, find.text('Dark').last);
    expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '1');
  });

  testWidgets('a quiet time: nothing in the lists, no show going, nothing measured', (tester) async {
    final s = server(stats: {'size': 0, 'minutes': 0, 'plays': [], 'progress': {'done': 0, 'going': 0, 'dropped': 0, 'shows': []}});
    await open(tester, s, admin: true);
    expect(find.text('Keine Wiedergaben in dieser Zeit.'), findsWidgets);
    expect(find.text('Gerade läuft keine Serie.'), findsOneWidget);
    expect(find.text('Noch nichts gemessen.'), findsOneWidget);
  });

  testWidgets('a page that does not load says why', (tester) async {
    final s = server(stats: FakeServer.json({'error': 'Statistik aus'}, 500));
    await open(tester, s);
    expect(find.textContaining('Statistik aus'), findsOneWidget);
  });
}
