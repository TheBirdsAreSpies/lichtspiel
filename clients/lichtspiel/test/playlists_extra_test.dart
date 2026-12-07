import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/playlists.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// The rest of screens/playlists.dart: a new smart playlist made from the list and opened, the list asked again
/// after it and after a playlist opened from it; a smart one's rules edited from its menu; a playlist's filter
/// menu, its filters as chips (one taken off, or all), and a menu that cannot be loaded.

final _api = Api('http://nas:8484', 't');

Map<String, Object?> _mc(List<Object?> items, {int? total}) => {'MediaContainer': {'Metadata': items, 'totalSize': ?total}};

final _kinds = [
  {'filter': 'unwatched', 'type': 'boolean', 'count': 2},
  {'filter': 'video_resolution', 'type': 'string', 'values': [{'value': '1080', 'count': 2}]},
];

/// The smart editor's questions, and a list 1 (smart, [smart]) with two titles; [lists] gets each list's query.
FakeServer _server({bool smart = false, List<Map<String, String>>? lists, bool filtersFail = false}) => FakeServer({
      '/api/filters': (_) => {'fields': [{'field': 'kind', 'type': 'text'}]},
      '/library/sections': (_) => {'MediaContainer': {'Directory': [{'key': '1', 'type': 'movie', 'title': 'Filme'}]}},
      'POST /playlists/preview': (_) => _mc([], total: 0),
      'POST /playlists': (_) => _mc([{'id': 1}]),
      'GET /playlists': (_) => _mc([{'id': 1, 'title': 'Abend', 'kind': smart ? 'smart' : 'manual', 'leafCount': 2}]),
      '/playlists/1': (_) => _mc([{'id': 1, 'title': 'Abend', 'kind': smart ? 'smart' : 'manual', 'smart': smart, 'editable': true, 'leafCount': 2, 'query': {'rules': []}}]),
      'GET /playlists/1/items': (r) {
        lists?.add(r.url.queryParameters);
        return _mc([{'id': 5, 'ratingKey': '5', 'type': 'movie', 'title': 'Heat'}], total: 1);
      },
      '/playlists/1/filters': (r) => filtersFail ? FakeServer.json({'error': 'Filter weg'}, 500) : {'MediaContainer': {'Filter': _kinds}},
      'PUT /playlists/1': (_) => _mc([{'id': 1}]),
    });

void main() {
  setUp(() => SharedPreferences.setMockInitialValues({}));

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f, [int frames = 10]) => s.run(() async {
        await tester.ensureVisible(f);
        await tester.pump();
        await tester.tap(f);
        await settle(tester, frames);
      });

  Future<void> back(WidgetTester tester, FakeServer s) => s.run(() async {
        await tester.pageBack();
        await settle(tester, 20);
      });

  int listsAsked(FakeServer s) => s.asked.where((a) => a.startsWith('GET /playlists?')).length;

  testWidgets('a new smart playlist is made and opened; back, or back from one opened, the list is asked again', (tester) async {
    bigWindow(tester);
    final s = _server(smart: true);
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: _api)));
      await settle(tester);
    });
    // Called off: nothing opens.
    await tap(tester, s, find.text('Neue intelligente Wiedergabeliste'));
    await tap(tester, s, find.text('Abbrechen'));
    expect(find.byType(PlaylistScreen), findsNothing);
    await tap(tester, s, find.text('Neue intelligente Wiedergabeliste'));
    await s.run(() => tester.enterText(find.widgetWithText(TextField, 'Name'), 'Neunziger'));
    await tap(tester, s, find.text('Speichern'));
    expect(s.sent.where((x) => x.startsWith('POST /playlists ')), hasLength(1));
    expect(find.byType(PlaylistScreen), findsOneWidget);
    var n = listsAsked(s);
    await back(tester, s);
    expect(listsAsked(s), n + 1);
    await tap(tester, s, find.text('Abend'));
    expect(find.byType(PlaylistScreen), findsOneWidget);
    n = listsAsked(s);
    await back(tester, s);
    expect(listsAsked(s), n + 1);
  });

  Future<void> open(WidgetTester tester, FakeServer s) async {
    bigWindow(tester, size: const Size(1280, 900));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: PlaylistScreen(api: _api, id: '1')));
      await settle(tester);
    });
  }

  testWidgets("a smart one's rules are edited from its menu", (tester) async {
    final s = _server(smart: true);
    await open(tester, s);
    await tap(tester, s, find.byType(PopupMenuButton<String>));
    await tap(tester, s, find.text('Regeln bearbeiten'));
    expect(find.text('Regel hinzufügen'), findsOneWidget);
    await tap(tester, s, find.text('Speichern'));
    expect(s.sent.where((x) => x.startsWith('PUT /playlists/1')), isNotEmpty);
    expect(find.text('Regel hinzufügen'), findsNothing);
  });

  testWidgets('the filter menu: a choice is a chip; one taken off, or all at once, asks again without', (tester) async {
    final lists = <Map<String, String>>[];
    final s = _server(lists: lists);
    await open(tester, s);
    await tap(tester, s, find.widgetWithText(OutlinedButton, 'Filter'));
    expect(find.byType(Dialog), findsOneWidget);
    await tap(tester, s, find.descendant(of: find.byType(Dialog), matching: find.text('Nicht gesehen')));
    expect(lists.last['unwatched'], 'true');
    await tap(tester, s, find.descendant(of: find.byType(Dialog), matching: find.text('Auflösung')));
    await tap(tester, s, find.text('1080p'));
    expect(lists.last['video_resolution'], '1080');
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop();
      await settle(tester, 10);
    });
    expect(find.text('Filter (2)'), findsOneWidget);
    expect(find.byType(InputChip), findsNWidgets(2));
    // One taken off by its ✕.
    await tap(tester, s, find.descendant(of: find.byType(InputChip).first, matching: find.byIcon(Icons.clear)));
    expect(find.byType(InputChip), findsOneWidget);
    expect(lists.last.containsKey('unwatched'), isFalse);
    // Two again, then all at once.
    await tap(tester, s, find.widgetWithText(OutlinedButton, 'Filter (1)'));
    await tap(tester, s, find.descendant(of: find.byType(Dialog), matching: find.text('Nicht gesehen')));
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop();
      await settle(tester, 10);
    });
    await tap(tester, s, find.text('Filter zurücksetzen'));
    expect(find.byType(InputChip), findsNothing);
    expect(lists.last.keys.where((k) => k == 'unwatched' || k == 'video_resolution'), isEmpty);
  });

  testWidgets('a filter menu that cannot be loaded is said', (tester) async {
    final s = _server(filtersFail: true);
    await open(tester, s);
    await tap(tester, s, find.widgetWithText(OutlinedButton, 'Filter'));
    expect(find.byType(Dialog), findsNothing);
    expect(find.text('Filter weg'), findsOneWidget);
  });
}
