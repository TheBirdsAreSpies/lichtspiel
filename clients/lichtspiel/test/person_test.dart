import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/person.dart';
import 'package:lichtspiel/widgets/poster.dart';

/// A person's page: what of theirs is in the libraries (with the role), then TMDB's details and the
/// filmography, the titles in the libraries first; one that is not offers TMDB, IMDb and Letterboxd.

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

Map<String, Object?> _it(String id, String title, [String? role]) => {'ratingKey': id, 'id': int.parse(id), 'type': 'movie', 'title': title, 'year': 1995, 'role': ?role};

final _details = {
  'birthday': '1943-08-17',
  'place_of_birth': 'New York',
  'biography': 'Ein Schauspieler.',
  'credits': [
    {'title': 'The Irishman', 'year': 2019, 'type': 'movie', 'tmdb_id': 398978, 'role': 'Frank'},
    {'title': 'Heat', 'year': 1995, 'type': 'movie', 'tmdb_id': 949, 'role': 'Neil', 'item': _it('1', 'Heat')},
    {'title': 'Taxi', 'year': 1978, 'type': 'show', 'tmdb_id': 1, 'role': 'Gast'},
  ],
};

void main() {
  final api = Api('http://nas:8484', 't');

  Future<List<String>> show(WidgetTester tester, Map<String, Object?> person, {Map<String, Object?>? details}) async {
    tester.view.physicalSize = const Size(1280, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final asked = <String>[];
    final client = MockClient((r) async {
      asked.add('${r.url.path}?${r.url.query}');
      if (r.url.path.endsWith('/details')) return _json(details ?? {});
      if (r.url.path.startsWith('/library/people/')) return _json({'MediaContainer': person});
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: PersonScreen(api: api, keyId: 'k 1', name: 'Robert De Niro')));
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
    }, () => client);
    return asked;
  }

  testWidgets('what is in the libraries, with the role; the person asked by key and name', (tester) async {
    final asked = await show(tester, {'name': 'Robert De Niro', 'size': 2, 'Metadata': [_it('1', 'Heat', 'Neil McCauley'), _it('2', 'Casino')]});
    expect(asked, contains('/library/people/k%201?name=Robert+De+Niro'));
    expect(find.text('In 2 Filmen und Serien deiner Bibliotheken'), findsOneWidget);
    expect(find.byType(Poster), findsNWidgets(2));
    expect(find.text('als Neil McCauley'), findsOneWidget);
    // No photo: the initials.
    expect(find.text('RD'), findsOneWidget);
  });

  testWidgets('one title, and none', (tester) async {
    await show(tester, {'name': 'Robert De Niro', 'Metadata': [_it('1', 'Heat')]});
    expect(find.text('In 1 Film oder Serie deiner Bibliotheken'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
    await show(tester, {'name': 'Robert De Niro', 'Metadata': []});
    expect(find.text('In 0 Filmen und Serien deiner Bibliotheken'), findsOneWidget);
    expect(find.text('Nichts in deinen Bibliotheken.'), findsOneWidget);
  });

  testWidgets('the details: born where and when, the biography, the filmography with the own titles first', (tester) async {
    await show(tester, {'name': 'Robert De Niro', 'Metadata': [_it('1', 'Heat')]}, details: _details);
    expect(find.text('Geboren am 17.8.1943 · New York'), findsOneWidget);
    expect(find.text('Ein Schauspieler.'), findsOneWidget);
    expect(find.text('Filmografie (1 von 3 in deinen Bibliotheken)'), findsOneWidget);
    // As a list: Heat (in a library) first, then the others in the order TMDB gave them.
    await tester.tap(find.byTooltip('Liste'));
    await tester.pump();
    final rows = tester.widgetList<ListTile>(find.byType(ListTile)).map((t) => (t.title as Text).data).toList();
    expect(rows, ['Heat', 'The Irishman', 'Taxi']);
    expect(find.text('1995 · Film · Neil'), findsOneWidget);
    expect(find.text('1978 · Serie · Gast'), findsOneWidget);
    expect(find.text('In deinen Bibliotheken'), findsOneWidget);
    expect(find.text('Nicht in deinen Bibliotheken'), findsNWidgets(2));
    await tester.tap(find.byTooltip('Raster'));
    await tester.pump();
  });

  testWidgets('a title not in the libraries offers TMDB, IMDb and Letterboxd; a show no Letterboxd', (tester) async {
    await show(tester, {'name': 'Robert De Niro', 'Metadata': []}, details: _details);
    await tester.tap(find.byTooltip('Liste'));
    await tester.pump();
    await tester.tap(find.text('The Irishman'));
    await tester.pumpAndSettle();
    expect(find.text('The Irishman · 2019'), findsOneWidget);
    for (final l in ['TMDB', 'IMDb', 'Letterboxd']) {
      expect(find.text(l), findsOneWidget);
    }
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Taxi'));
    await tester.pumpAndSettle();
    expect(find.text('TMDB'), findsOneWidget);
    expect(find.text('Letterboxd'), findsNothing);
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Raster'));
    await tester.pump();
  });

  testWidgets('"Reload details" asks TMDB anew', (tester) async {
    final asked = await show(tester, {'name': 'Robert De Niro', 'Metadata': []}, details: _details);
    expect(asked.where((a) => a.contains('/details')), hasLength(1));
    await http.runWithClient(() async {
      await tester.tap(find.text('Details neu laden'));
      await tester.pump();
      await tester.pump();
    }, () => MockClient((r) async {
          asked.add('${r.url.path}?${r.url.query}');
          return _json(_details);
        }));
    expect(asked.last, contains('/details?'));
    expect(asked.last, contains('refresh=1'));
  });
}
