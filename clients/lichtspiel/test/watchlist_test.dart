import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/watchlist.dart';

import 'support/server.dart';

/// The watchlist: what it asks for (kind, sort, title, years, filters), the filters on as chips, a title
/// opened and the list asked again after, empty or failing; a phone with its sort menu and the years in a sheet.

Map<String, Object?> _mc(List<Object?> items) => {'MediaContainer': {'Metadata': items}};

void main() {
  final api = Api('http://nas:8484', 't');

  /// A watchlist of [items] (or none, when [lists] asked with any filter: "nothing matches"); every list asked
  /// for lands in [lists] as its query.
  FakeServer server(List<Map<String, String>> lists, {List<Map<String, Object?>>? items, bool fail = false}) => FakeServer({
        '/api/watchlist': (r) {
          lists.add(r.url.queryParameters);
          if (fail) return FakeServer.json({'error': 'Datenbank gesperrt'}, 500);
          return _mc(items ?? [
            {'ratingKey': '1', 'type': 'movie', 'title': 'Alien', 'year': 1979},
            {'ratingKey': '2', 'type': 'show', 'title': 'Dark', 'year': 2017},
          ]);
        },
        '/api/watchlist/filters': (r) => r.url.queryParameters['filter'] == 'genre'
            ? {'MediaContainer': {'Filter': [{'filter': 'genre', 'values': [{'value': 'Drama', 'count': 1}, {'value': 'Horror', 'count': 1}]}]}}
            : {'MediaContainer': {'Filter': [{'filter': 'genre', 'type': 'string'}, {'filter': 'unwatched', 'type': 'boolean', 'count': 2}]}},
      });

  Future<void> open(WidgetTester tester, FakeServer s, {Size size = const Size(1280, 900)}) async {
    bigWindow(tester, size: size);
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: WatchlistScreen(api: api)));
      await settle(tester);
    });
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        await tester.tap(f);
        await settle(tester, 12);
      });

  Future<void> type(WidgetTester tester, FakeServer s, String hint, String text) => s.run(() async {
        await tester.enterText(find.widgetWithText(TextField, hint), text);
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await settle(tester);
      });

  testWidgets('a computer: the kind, the sort, the title and the years are asked for; the count beside them', (tester) async {
    final lists = <Map<String, String>>[];
    final s = server(lists);
    await open(tester, s);
    expect(find.text('2 Einträge'), findsOneWidget);
    expect(lists.single, isEmpty);

    await tap(tester, s, find.text('Filme'));
    expect(lists.last, {'type': 'movie'});
    await tap(tester, s, find.text('Zur Watchlist hinzugefügt (neueste)'));
    await tap(tester, s, find.widgetWithText(CheckedPopupMenuItem<String>, 'Titel'));
    expect(lists.last, {'type': 'movie', 'sort': 'title'});
    expect(find.text('Titel'), findsOneWidget, reason: 'the chip says the sort chosen');

    await type(tester, s, 'Nach Titel filtern', ' ali ');
    await type(tester, s, 'Jahr von', '1970');
    await type(tester, s, 'Jahr bis', '1990');
    expect(lists.last, {'type': 'movie', 'sort': 'title', 'q': 'ali', 'year>': '1970', 'year<': '1990'});
  });

  testWidgets('a title opens, and the list is asked again when it comes back', (tester) async {
    final lists = <Map<String, String>>[];
    final s = server(lists, items: [{'ratingKey': '1', 'type': 'movie', 'title': 'Alien'}]);
    await open(tester, s);
    expect(find.text('1 Eintrag'), findsOneWidget);
    await tap(tester, s, find.text('Alien').last);
    expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '1');
    await s.run(() async {
      Navigator.of(tester.element(find.byType(DetailScreen))).pop();
      await settle(tester, 12);
    });
    expect(lists, hasLength(2));
  });

  testWidgets('filters: chosen in the menu they show as chips; one taken off, or all at once', (tester) async {
    final lists = <Map<String, String>>[];
    final s = server(lists, items: []);
    await open(tester, s);
    expect(find.text('Deine Watchlist ist leer. Nutze „Zur Watchlist hinzufügen“ bei einem Film oder einer Serie.'), findsOneWidget);

    await tap(tester, s, find.text('Filter'));
    await tap(tester, s, find.text('Drama'));
    await tap(tester, s, find.text('Nicht gesehen').last);
    expect(lists.last, {'genre': 'Drama', 'unwatched': 'true'});
    expect(s.asked.where((a) => a.startsWith('GET /api/watchlist/filters')).first, contains('includeAdvanced=1'));
    await s.run(() async {
      Navigator.of(tester.element(find.text('Drama').last)).pop();
      await settle(tester, 12);
    });
    expect(find.text('Filter (2)'), findsOneWidget);
    expect(find.text('Genre: Drama'), findsOneWidget);
    expect(find.text('Nicht gesehen'), findsOneWidget, reason: 'a yes/no filter by its name alone');
    expect(find.text('Nichts auf der Watchlist passt zu diesen Filtern.'), findsOneWidget);

    await tap(tester, s, find.descendant(of: find.widgetWithText(InputChip, 'Genre: Drama'), matching: find.byIcon(Icons.clear)));
    expect(lists.last, {'unwatched': 'true'});
    expect(find.text('Filter zurücksetzen'), findsNothing, reason: 'only with two or more');

    await tap(tester, s, find.text('Serien'));
    expect(lists.last, {'type': 'show'}, reason: 'another kind has other filters: they go');
  });

  testWidgets('"Clear filters" takes them all off', (tester) async {
    final lists = <Map<String, String>>[];
    final s = server(lists);
    await open(tester, s);
    await tap(tester, s, find.text('Filter'));
    await tap(tester, s, find.text('Horror'));
    await tap(tester, s, find.text('Nicht gesehen').last);
    await s.run(() async {
      Navigator.of(tester.element(find.text('Horror').last)).pop();
      await settle(tester, 12);
    });
    await tap(tester, s, find.text('Filter zurücksetzen'));
    expect(lists.last, isEmpty);
    expect(find.byType(InputChip), findsNothing);
  });

  testWidgets('a list that fails says why, and "Try again" asks again', (tester) async {
    final lists = <Map<String, String>>[];
    final s = server(lists, fail: true);
    await open(tester, s);
    expect(find.textContaining('Datenbank gesperrt'), findsOneWidget);
    await tap(tester, s, find.text('Erneut versuchen'));
    expect(lists, hasLength(2));
  });

  testWidgets('a phone: the count under the title, sorting from a menu, the years in a sheet', (tester) async {
    final lists = <Map<String, String>>[];
    final s = server(lists);
    await open(tester, s, size: const Size(400, 900));
    expect(find.text('2 Einträge'), findsOneWidget);
    expect(find.widgetWithText(TextField, 'Jahr von'), findsNothing);

    await tap(tester, s, find.byTooltip('Sortieren: Zur Watchlist hinzugefügt (neueste)'));
    await tap(tester, s, find.widgetWithText(CheckedPopupMenuItem<String>, 'Zur Watchlist hinzugefügt (älteste)'));
    expect(lists.last, {'sort': 'oldest'});

    await tap(tester, s, find.byTooltip('Jahr'));
    await tester.enterText(find.widgetWithText(TextField, 'ab'), '2000');
    await tap(tester, s, find.text('Anwenden'));
    expect(lists.last, {'sort': 'oldest', 'year>': '2000'});
    expect(find.descendant(of: find.byType(Badge), matching: find.text('1')), findsOneWidget, reason: 'one year set');
  });
}
