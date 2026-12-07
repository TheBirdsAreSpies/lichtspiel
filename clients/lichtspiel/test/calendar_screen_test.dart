import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/i18n.dart';
import 'package:lichtspiel/screens/calendar.dart';
import 'package:lichtspiel/screens/detail.dart';

import 'support/server.dart';

/// "Coming soon" (screens/calendar.dart) as the start screen's row and as the calendar by day: the cards
/// with their pictures and the "+2" of a show, focus on a TV, a show opening its page, the calendar's days,
/// nothing coming, a list that fails and is tried again; the days in English.

final _api = Api('http://nas:8484', 't');

String _in(int days) {
  final d = DateTime.now().add(Duration(days: days));
  return '${d.year}-${'${d.month}'.padLeft(2, '0')}-${'${d.day}'.padLeft(2, '0')}';
}

final _entries = [
  {'kind': 'episode', 'show_id': 9, 'title': 'Die Simpsons', 'season': 36, 'episode': 4, 'name': 'Treehouse', 'date': _in(0), 'thumb': '/library/metadata/9/thumb'},
  {'kind': 'episode', 'show_id': 9, 'title': 'Die Simpsons', 'season': 36, 'episode': 5, 'date': _in(7)},
  {'kind': 'episode', 'show_id': 9, 'title': 'Die Simpsons', 'season': 36, 'episode': 6, 'date': _in(14)},
  {'kind': 'movie', 'title': 'Dune', 'year': 2026, 'note': 'digital release', 'date': _in(1), 'poster': 'https://image.tmdb.org/dune.jpg'},
  {'kind': 'movie', 'title': 'Ohne Bild', 'note': 'on disc', 'date': _in(1), 'poster': 'http://unsicher/bild.jpg'},
];

void main() {
  testWidgets('the row: one card a show with "+2", the day and what comes; a show opens its page, a movie not', (tester) async {
    bigWindow(tester);
    final server = FakeServer({});
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: ComingRow(api: _api, entries: _entries))));
      await settle(tester);
      expect(find.text('Demnächst'), findsOneWidget);
      expect(find.text('+2'), findsOneWidget);
      expect(find.text('Heute'), findsOneWidget);
      expect(find.text('Morgen'), findsNWidgets(2));
      expect(find.text('Die Simpsons · S36 E4 · Treehouse'), findsOneWidget);
      expect(find.text('Dune · 2026 · Digital erhältlich'), findsOneWidget);
      expect(find.text('Ohne Bild · Auf Disc'), findsOneWidget);
      expect(find.byIcon(Icons.event), findsOneWidget, reason: 'a poster that is not https is not loaded');
      await tester.tap(find.text('Dune · 2026 · Digital erhältlich'));
      await settle(tester);
      expect(find.byType(DetailScreen), findsNothing);
      await tester.tap(find.text('Die Simpsons · S36 E4 · Treehouse'));
      await settle(tester);
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '9');
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('a card in focus grows and gets a frame', (tester) async {
    bigWindow(tester);
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: ComingRow(api: _api, entries: _entries))));
    double scale() => tester.widget<AnimatedScale>(find.byType(AnimatedScale).first).scale;
    expect(scale(), 1);
    Focus.of(tester.element(find.text('Heute'))).requestFocus();
    await tester.pumpAndSettle();
    expect(scale(), 1.05);
  });

  testWidgets('the calendar by day; a show opens its page', (tester) async {
    bigWindow(tester);
    final server = FakeServer({'/api/upcoming': (_) => {'entries': _entries}});
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: ComingRow(api: _api, entries: _entries))));
      await tester.tap(find.text('Kalender ›'));
      await settle(tester);
      expect(server.asked, contains('GET /api/upcoming?days=90'));
      expect(find.textContaining('Heute · '), findsOneWidget);
      expect(find.textContaining('Morgen · '), findsOneWidget);
      expect(find.text('Die Simpsons'), findsNWidgets(3));
      expect(find.text('S36 E5'), findsOneWidget);
      expect(find.text('Dune'), findsOneWidget);
      await tester.tap(find.text('Dune'));
      await settle(tester);
      expect(find.byType(DetailScreen), findsNothing);
      await tester.tap(find.text('S36 E5'));
      await settle(tester);
      expect(find.byType(DetailScreen), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('nothing coming; a calendar that fails is tried again', (tester) async {
    bigWindow(tester);
    var fail = true;
    final server = FakeServer({'/api/upcoming': (_) => fail ? FakeServer.json({'error': 'weg'}, 500) : {'entries': []}});
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: CalendarScreen(api: _api)));
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      await settle(tester);
      expect(find.textContaining('weg'), findsOneWidget);
      fail = false;
      await tester.tap(find.text('Erneut versuchen'));
      await settle(tester);
      expect(find.text('In den nächsten 90 Tagen kommt nichts.'), findsOneWidget);
      // Pulled down: asked again.
      final before = server.asked.length;
      unawaited(tester.state<RefreshIndicatorState>(find.byType(RefreshIndicator)).show());
      await tester.pumpAndSettle();
      expect(server.asked.length, before + 1);
    });
  });

  test('the days in English', () {
    final today = DateTime(2026, 11, 21);
    I18n.lang.value = 'en';
    addTearDown(() => I18n.lang.value = 'de');
    expect(comingDay('2026-11-22', long: true, today: today), 'Tomorrow · Sunday, November 22');
    expect(comingDay('2026-12-06', today: today), 'Sun, 12/6');
  });
}
