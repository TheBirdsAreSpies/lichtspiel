import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/smart.dart';

/// The smart playlist editor: its preview a moment after each change (with the query that will be saved:
/// a rule without a value left out), the values typed turned into numbers and lists, a field of yes/no,
/// the libraries, and saving a new list or the rules of one.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

const _fields = [
  {'field': 'kind', 'type': 'text'},
  {'field': 'genre', 'type': 'text'},
  {'field': 'year', 'type': 'number'},
  {'field': 'unwatched', 'type': 'bool'},
  {'field': 'added_at', 'type': 'date'},
  {'field': 'sort_by', 'type': 'sort'},
];

void main() {
  final api = Api('http://nas:8484', 't');

  /// Opens the editor (for [playlist], else a new one) and runs [body]; [sent] gets each preview's and
  /// save's body, [result] what the editor gave back.
  Future<void> open(
    WidgetTester tester,
    List<(String, Map<String, dynamic>)> sent,
    Future<void> Function() body, {
    Map<String, dynamic>? playlist,
    List<String?>? result,
    bool saveFails = false,
  }) async {
    tester.view.physicalSize = const Size(1400, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      if (r.method != 'GET') sent.add(('${r.method} ${r.url.path}', jsonDecode(r.body) as Map<String, dynamic>));
      switch (r.url.path) {
        case '/api/filters':
          return _json({'fields': _fields});
        case '/library/sections':
          return _json({
            'MediaContainer': {
              'Directory': [
                {'key': '1', 'type': 'movie', 'title': 'Filme'},
                {'key': '2', 'type': 'show', 'title': 'Serien'},
              ],
            },
          });
        case '/playlists/preview':
          return _json({
            'MediaContainer': {
              'totalSize': 8,
              'Metadata': [
                {'type': 'movie', 'title': 'Heat'},
                {'type': 'episode', 'grandparentTitle': 'Lost', 'parentIndex': 1, 'index': 2},
                {'type': 'track', 'grandparentTitle': 'Massive Attack', 'title': 'Teardrop'},
              ],
            },
          });
        case '/playlists':
          return saveFails
              ? _json({'error': 'Name schon vergeben'}, 409)
              : _json({
                  'MediaContainer': {
                    'Metadata': [
                      {'id': 77},
                    ],
                  },
                });
      }
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(
        MaterialApp(
          home: Builder(
            builder: (context) => TextButton(
              onPressed: () async {
                final id = await smartEditor(context, api, playlist: playlist);
                result?.add(id);
              },
              child: const Text('auf'),
            ),
          ),
        ),
      );
      await tester.tap(find.text('auf'));
      await tester.pumpAndSettle();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  /// Waits for the preview (it comes a moment after a change).
  Future<void> settle(WidgetTester tester) async {
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pumpAndSettle();
  }

  List<Map<String, dynamic>> previews(List<(String, Map<String, dynamic>)> sent) => [
    for (final s in sent)
      if (s.$1 == 'POST /playlists/preview') s.$2['query'] as Map<String, dynamic>,
  ];

  /// The value field of rule [i].
  Finder valueField(int i) => find.byType(TextFormField).at(i);

  testWidgets('a new list starts with "kind is movie" and shows what matches', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    await open(tester, sent, () async {
      await settle(tester);
      expect(find.text('Neue intelligente Wiedergabeliste'), findsOneWidget);
      expect(previews(sent).single['rules'], [
        {'field': 'kind', 'op': 'is', 'value': 'movie'},
      ]);
      expect(find.text('8 Titel passen: Heat, Lost S1E2, Massive Attack · Teardrop …'), findsOneWidget);
    });
  });

  testWidgets('a rule without a value is left out of the preview, as it is when saving', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    await open(tester, sent, () async {
      await settle(tester);
      await tester.tap(find.text('Regel hinzufügen'));
      await tester.pump();
      // A change elsewhere previews again: still only the rule with a value.
      await tester.enterText(find.widgetWithText(TextField, 'Höchstzahl (leer = alle)'), '10');
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {'field': 'kind', 'op': 'is', 'value': 'movie'},
      ]);
      expect(previews(sent).last['limit'], 10);
      // Given a value, it counts.
      await tester.enterText(valueField(1), 'Drama');
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {'field': 'kind', 'op': 'is', 'value': 'movie'},
        {'field': 'genre', 'op': 'is', 'value': 'Drama'},
      ]);
    });
  });

  testWidgets('numbers become numbers, "between" two of them, "is one of" a list', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    await open(tester, sent, () async {
      await settle(tester);
      // kind → year.
      await tester.tap(find.text('Art (movie, show, episode …)'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Jahr').last);
      await tester.pumpAndSettle();
      await tester.enterText(valueField(0), ' 1999 ');
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {'field': 'year', 'op': 'is', 'value': 1999},
      ]);
      await tester.tap(find.text('ist'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('zwischen (niedrig,hoch)').last);
      await tester.pumpAndSettle();
      await tester.enterText(valueField(0), '1990, 1999');
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {
          'field': 'year',
          'op': 'between',
          'value': [1990, 1999],
        },
      ]);
      await tester.tap(find.text('zwischen (niedrig,hoch)'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('ist eines von (Komma)').last);
      await tester.pumpAndSettle();
      await tester.enterText(valueField(0), '1994, ,1999');
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {
          'field': 'year',
          'op': 'in',
          'value': ['1994', '1999'],
        },
      ]);
    });
  });

  testWidgets('a field of yes and no takes true at first, and no gives false', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    await open(tester, sent, () async {
      await settle(tester);
      await tester.tap(find.text('Art (movie, show, episode …)'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Nicht gesehen').last);
      await tester.pumpAndSettle();
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {'field': 'unwatched', 'op': 'is', 'value': true},
      ]);
      await tester.tap(find.text('ja'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('nein').last);
      await settle(tester);
      expect(previews(sent).last['rules'], [
        {'field': 'unwatched', 'op': 'is', 'value': false},
      ]);
    });
  });

  testWidgets('the libraries chosen go as numbers; none chosen is all', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    await open(tester, sent, () async {
      await settle(tester);
      expect(previews(sent).last['sections'], isEmpty);
      await tester.tap(find.widgetWithText(FilterChip, 'Serien'));
      await settle(tester);
      expect(previews(sent).last['sections'], [2]);
      await tester.tap(find.widgetWithText(FilterChip, 'Serien'));
      await settle(tester);
      expect(previews(sent).last['sections'], isEmpty);
    });
  });

  testWidgets('saving needs a name; then it creates the list and gives back its id', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    final result = <String?>[];
    await open(tester, sent, () async {
      await settle(tester);
      await tester.tap(find.text('Regel hinzufügen'));
      await tester.pump();
      await tester.tap(find.text('Speichern'));
      await tester.pump();
      expect(find.text('Gib der Wiedergabeliste einen Namen'), findsOneWidget);
      expect(sent.where((s) => s.$1 == 'POST /playlists'), isEmpty);
      await tester.enterText(find.widgetWithText(TextField, 'Name'), '  Neunziger  ');
      await tester.tap(find.text('Mit allen teilen'));
      await tester.pump();
      await tester.tap(find.text('Speichern'));
      await tester.pumpAndSettle();
    }, result: result);
    final save = sent.where((s) => s.$1 == 'POST /playlists').single.$2;
    expect(save['title'], 'Neunziger');
    expect(save['kind'], 'smart');
    expect(save['shared'], true);
    expect(save['pinned'], false);
    expect(save['query']['rules'], [
      {'field': 'kind', 'op': 'is', 'value': 'movie'},
    ]);
    expect(result, ['77']);
  });

  testWidgets('a failed save keeps the dialog, its rules and the error', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    final result = <String?>[];
    await open(
      tester,
      sent,
      () async {
        await settle(tester);
        await tester.tap(find.text('Regel hinzufügen'));
        await tester.pump();
        await tester.enterText(find.widgetWithText(TextField, 'Name'), 'X');
        await tester.tap(find.text('Speichern'));
        await tester.pumpAndSettle();
        expect(find.textContaining('Name schon vergeben'), findsOneWidget);
        expect(find.byTooltip('Regel entfernen'), findsNWidgets(2), reason: 'the rule still being made was taken away');
      },
      result: result,
      saveFails: true,
    );
    expect(result, isEmpty);
  });

  testWidgets('editing a list shows its rules and sends them to it; the default list cannot be shared', (tester) async {
    final sent = <(String, Map<String, dynamic>)>[];
    final result = <String?>[];
    final playlist = {
      'id': 5,
      'title': 'Krimis',
      'shared': true,
      'pinned': true,
      'default': true,
      'query': {
        'match_all': false,
        'rules': [
          {'field': 'genre', 'op': 'contains', 'value': 'Krimi'},
        ],
        'sort': 'year:desc',
        'limit': 20,
        'sections': [1],
      },
    };
    await open(
      tester,
      sent,
      () async {
        await settle(tester);
        expect(find.text('Regeln bearbeiten'), findsOneWidget);
        expect(find.text('mindestens eine dieser Regeln erfüllen'), findsOneWidget);
        expect(tester.widget<FilterChip>(find.widgetWithText(FilterChip, 'Filme')).selected, isTrue);
        expect(find.text('Mit allen teilen'), findsNothing);
        await tester.tap(find.text('Speichern'));
        await tester.pumpAndSettle();
      },
      playlist: playlist,
      result: result,
    );
    final save = sent.where((s) => s.$1 == 'PUT /playlists/5').single.$2;
    expect(save['title'], 'Krimis');
    expect(save['query'], {
      'match_all': false,
      'rules': [
        {'field': 'genre', 'op': 'contains', 'value': 'Krimi'},
      ],
      'sort': 'year:desc',
      'limit': 20,
      'sections': [1],
    });
    expect(result, ['5']);
  });
}
