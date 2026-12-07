import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/settings.dart';
import 'package:lichtspiel/widgets/item_activity.dart';

void main() {
  final api = Api('http://nas:8484', 't');

  /// A server that answers GET /api/items/{id}/activity from [byId] (anything else: an empty object), and
  /// keeps what was asked in [asked].
  MockClient server(Map<String, Object?> byId, {List<String>? asked, int status = 200}) => MockClient((r) async {
        asked?.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
        final m = RegExp(r'^/api/items/(\w+)/activity$').firstMatch(r.url.path);
        final body = m == null ? <String, Object?>{} : byId[m.group(1)];
        return http.Response(jsonEncode(body ?? {'entries': [], 'people': []}), status, headers: {'content-type': 'application/json'});
      });

  Future<void> show(WidgetTester tester, MockClient client, String id) => http.runWithClient(() async {
        await tester.pumpWidget(MaterialApp(home: Scaffold(body: ItemActivity(api: api, id: id))));
        await tester.pump();
        await tester.pump();
      }, () => client);

  final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
  final full = {
    'entries': [
      {'user': 1, 'kind': 'watching', 'at': now - 60, 'progress': 40, 'item': {'id': 23, 'type': 'episode', 'title': 'Pilot', 'index': 3, 'parentIndex': 2}},
      {'user': 2, 'kind': 'rated', 'at': 0, 'rating': 8, 'item': null},
      {'user': 3, 'kind': 'watched', 'at': now - 7200, 'item': null},
      {'user': 4, 'kind': 'watchlist', 'at': now - 3 * 86400, 'item': null},
    ],
    'people': [
      {'id': 1, 'name': 'Fabian', 'me': true},
      {'id': 2, 'name': 'Lizzie', 'me': false},
      {'id': 3, 'name': 'Bo', 'me': false},
      {'id': 4, 'name': 'Kim', 'me': false},
    ],
  };

  testWidgets('the line names you first, then the others with "und" before the last', (tester) async {
    await show(tester, server({'20': full}), '20');
    expect(find.text('Aktivität von dir und Lizzie, Bo und Kim'), findsOneWidget);
    // One round badge per person, with the first letter.
    for (final l in ['F', 'L', 'B', 'K']) {
      expect(find.text(l), findsOneWidget);
    }
  });

  testWidgets('only others, only you, one other: the line fits each', (tester) async {
    Map<String, Object?> only(List<Map<String, Object?>> people) => {
          'entries': [for (final p in people) {'user': p['id'], 'kind': 'watched', 'at': now}],
          'people': people,
        };
    await show(
        tester,
        server({
          '1': only([{'id': 2, 'name': 'Lizzie', 'me': false}]),
          '2': only([{'id': 1, 'name': 'Fabian', 'me': true}]),
          '3': only([{'id': 2, 'name': 'Lizzie', 'me': false}, {'id': 3, 'name': 'Bo', 'me': false}]),
        }),
        '1');
    expect(find.text('Aktivität von Lizzie'), findsOneWidget);
    await show(tester, server({'2': only([{'id': 1, 'name': 'Fabian', 'me': true}])}), '2');
    expect(find.text('Aktivität von dir'), findsOneWidget);
    await show(
        tester,
        server({
          '3': only([{'id': 2, 'name': 'Lizzie', 'me': false}, {'id': 3, 'name': 'Bo', 'me': false}])
        }),
        '3');
    expect(find.text('Aktivität von Lizzie und Bo'), findsOneWidget);
  });

  testWidgets('nothing to show, or a server that fails: no line at all', (tester) async {
    await show(tester, server({}), '20');
    expect(find.byType(InkWell), findsNothing);
    await show(tester, server({'21': full}, status: 500), '21');
    expect(find.byType(InkWell), findsNothing);
    expect(find.textContaining('Aktivität'), findsNothing);
  });

  testWidgets('a tap lists it all: who did what, the episode, the stars and when', (tester) async {
    await show(tester, server({'20': full}), '20');
    await tester.tap(find.text('Aktivität von dir und Lizzie, Bo und Kim'));
    await tester.pumpAndSettle();
    expect(find.text('Aktivität'), findsOneWidget);
    expect(find.text('Du schaust es gerade (40 %)'), findsOneWidget);
    expect(find.text('S2 E3 · Pilot'), findsOneWidget);
    expect(find.text('Bo hat es gesehen'), findsOneWidget);
    expect(find.text('Kim hat es auf die Merkliste gesetzt'), findsOneWidget);
    // 8 of 10 is four stars of five; a rating from before its time was kept says "some time ago".
    expect(find.text('Lizzie hat es bewertet  ★★★★★', findRichText: true), findsOneWidget);
    expect(find.text('vor einiger Zeit'), findsOneWidget);
    expect(find.text('gerade eben'), findsOneWidget);
    await tester.tap(find.text('Schließen'));
    await tester.pumpAndSettle();
    expect(find.text('Bo hat es gesehen'), findsNothing);
  });

  testWidgets('another title loads its own activity', (tester) async {
    final asked = <String>[];
    final client = server({
      '20': full,
      '30': {
        'entries': [{'user': 2, 'kind': 'watched', 'at': now}],
        'people': [{'id': 2, 'name': 'Lizzie', 'me': false}],
      },
    }, asked: asked);
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: ItemActivity(api: api, id: '20'))));
      await tester.pump();
      await tester.pump();
      expect(find.text('Aktivität von dir und Lizzie, Bo und Kim'), findsOneWidget);
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: ItemActivity(api: api, id: '30'))));
      await tester.pump();
      await tester.pump();
    }, () => client);
    expect(find.text('Aktivität von Lizzie'), findsOneWidget);
    expect(asked, ['GET /api/items/20/activity', 'GET /api/items/30/activity']);
  });

  testWidgets('Settings: "Show others what I watch" shows the pref and saves a change', (tester) async {
    tester.view.physicalSize = const Size(1200, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final asked = <String>[];
    final client = MockClient((r) async {
      asked.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
      final body = r.url.path == '/api/me'
          ? {'username': 'fabian', 'full_name': 'Fabian', 'prefs': {'shareActivity': '0'}}
          : <String, Object?>{};
      return http.Response(jsonEncode(body), 200, headers: {'content-type': 'application/json'});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: SettingsScreen(api: api, admin: false)));
      await tester.pump();
      await tester.pump();
      final tile = find.widgetWithText(SwitchListTile, 'Anderen zeigen, was ich schaue');
      expect(tile, findsOneWidget);
      expect(tester.widget<SwitchListTile>(tile).value, isFalse);
      await tester.tap(tile);
      await tester.pump();
      await tester.pump();
      expect(tester.widget<SwitchListTile>(tile).value, isTrue);
    }, () => client);
    expect(asked, contains('POST /api/me/prefs {"shareActivity":"1"}'));
  });
}
