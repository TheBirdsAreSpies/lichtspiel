import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/search.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/states.dart';

/// The search page: it waits for the typing to stop, groups what it finds by kind, drops a slow answer to an
/// older search, and says when nothing was found or the server failed.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, Object?> _found(List<Map<String, Object?>> items) => {'MediaContainer': {'Metadata': items}};

Map<String, Object?> _it(String id, String type, String title) => {'ratingKey': id, 'id': int.parse(id), 'type': type, 'title': title, 'year': 2000};

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the search page with [client] as the server, runs [body] in it, then takes the page away again
  /// (so no timer is left).
  Future<void> withSearch(WidgetTester tester, MockClient client, Future<void> Function() body, {String initial = ''}) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: SearchScreen(api: api, initial: initial)));
      await tester.pump();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  /// The queries the server was asked, from [asked].
  List<String> queries(List<Uri> asked) => [for (final u in asked) if (u.path == '/hubs/search') u.queryParameters['query']!];

  testWidgets('empty, it shows what can be searched and asks nothing', (tester) async {
    final asked = <Uri>[];
    await withSearch(tester, MockClient((r) async {
      asked.add(r.url);
      return _json({});
    }), () async {
      expect(find.textContaining('auch mit Tippfehler'), findsOneWidget);
      expect(find.byTooltip('Leeren'), findsNothing);
    });
    expect(queries(asked), isEmpty);
  });

  testWidgets('it searches once the typing stops, with what was typed last', (tester) async {
    final asked = <Uri>[];
    await withSearch(tester, MockClient((r) async {
      asked.add(r.url);
      return _json(_found([_it('1', 'movie', 'Heat')]));
    }), () async {
      for (final q in ['h', 'he', 'hea', 'heat ']) {
        await tester.enterText(find.byType(TextField), q);
        await tester.pump(const Duration(milliseconds: 200));
      }
      expect(queries(asked), isEmpty, reason: 'it searched while still typing');
      await tester.pump(const Duration(milliseconds: 400));
      await tester.pump();
      expect(queries(asked), ['heat'], reason: 'the words are sent without the space at the end');
      expect(find.byType(Poster), findsOneWidget);
      // Enter searches at once.
      await tester.enterText(find.byType(TextField), 'nolan');
      await tester.testTextInput.receiveAction(TextInputAction.search);
      await tester.pump();
      await tester.pump();
      expect(queries(asked), ['heat', 'nolan']);
      await tester.pump(const Duration(milliseconds: 400));
      expect(queries(asked), ['heat', 'nolan'], reason: 'the waiting search ran as well');
    });
  });

  testWidgets('an initial text is searched at once', (tester) async {
    final asked = <Uri>[];
    await withSearch(tester, MockClient((r) async {
      asked.add(r.url);
      return _json(_found([_it('1', 'movie', 'Heat')]));
    }), () async {
      await tester.pump();
      expect(queries(asked), ['h']);
      expect(find.byType(Poster), findsOneWidget);
    }, initial: 'h');
  });

  testWidgets('what is found is grouped by kind, in the order it came, each with its number', (tester) async {
    await withSearch(tester, MockClient((r) async => _json(_found([
          _it('1', 'show', 'Heat Wave'),
          _it('2', 'movie', 'Heat'),
          _it('3', 'show', 'Heated'),
          _it('4', 'mystery', 'Etwas'),
        ]))), () async {
      await tester.pump();
      expect(find.byType(Poster), findsNWidgets(4));
      final heads = tester.widgetList<Text>(find.byType(Text)).map((t) => t.textSpan?.toPlainText() ?? '').where((t) => RegExp(r'^\S+  \d+$').hasMatch(t)).toList();
      expect(heads, ['Serien  2', 'Filme  1', 'Sonstiges  1']);
    }, initial: 'heat');
  });

  testWidgets('one kind only: no heading over it', (tester) async {
    await withSearch(tester, MockClient((r) async => _json(_found([_it('1', 'movie', 'Heat'), _it('2', 'movie', 'Heat 2')]))), () async {
      await tester.pump();
      expect(find.byType(Poster), findsNWidgets(2));
      expect(find.textContaining('Filme', findRichText: true), findsNothing);
    }, initial: 'heat');
  });

  testWidgets('nothing found says so', (tester) async {
    await withSearch(tester, MockClient((r) async => _json(_found([]))), () async {
      await tester.pump();
      expect(find.text('Nichts gefunden.'), findsOneWidget);
    }, initial: 'xyz');
  });

  testWidgets('a slow answer to an older search does not replace the newer one', (tester) async {
    final slow = Completer<http.Response>();
    await withSearch(tester, MockClient((r) async {
      if (r.url.queryParameters['query'] == 'old') return slow.future;
      return _json(_found([_it('2', 'movie', 'Neu')]));
    }), () async {
      await tester.enterText(find.byType(TextField), 'old');
      await tester.testTextInput.receiveAction(TextInputAction.search);
      await tester.pump();
      await tester.enterText(find.byType(TextField), 'new');
      await tester.testTextInput.receiveAction(TextInputAction.search);
      await tester.pump();
      await tester.pump();
      slow.complete(_json(_found([_it('1', 'movie', 'Alt'), _it('3', 'movie', 'Alt 2')])));
      await tester.pump();
      await tester.pump();
      expect(find.byType(Poster), findsOneWidget);
      expect(tester.widget<Poster>(find.byType(Poster)).item['title'], 'Neu');
      expect(find.byType(CircularProgressIndicator), findsNothing, reason: 'the old answer left it spinning');
    });
  });

  testWidgets('a failing server shows the error with "Try again", which searches anew', (tester) async {
    var fail = true;
    var asked = 0;
    await withSearch(tester, MockClient((r) async {
      asked++;
      return fail ? _json({'error': 'kaputt'}, 500) : _json(_found([_it('1', 'movie', 'Heat')]));
    }), () async {
      await tester.pump();
      expect(find.byType(ErrorView), findsOneWidget);
      fail = false;
      await tester.tap(find.text('Erneut versuchen'));
      await tester.pump();
      await tester.pump();
      expect(asked, 2);
      expect(find.byType(ErrorView), findsNothing);
      expect(find.byType(Poster), findsOneWidget);
    }, initial: 'heat');
  });

  testWidgets('"Clear" empties the field and the results', (tester) async {
    await withSearch(tester, MockClient((r) async => _json(_found([_it('1', 'movie', 'Heat')]))), () async {
      await tester.pump();
      expect(find.byType(Poster), findsOneWidget);
      await tester.tap(find.byTooltip('Leeren'));
      await tester.pump();
      expect(find.byType(Poster), findsNothing);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '');
      expect(find.textContaining('auch mit Tippfehler'), findsOneWidget);
    }, initial: 'heat');
  });
}
