import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/libraries.dart';
import 'package:lichtspiel/screens/recommended.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/states.dart';

/// Admin → Libraries (what each shows, its settings sent at once, adding, folders, removing only with the
/// name typed, the trash, a scan watched until it ends) and a library's Recommended page.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, Object?> _sec(String key, String type, String title, {bool scanning = false, Object? interval, String language = ''}) => {
      'key': key, 'id': int.parse(key), 'type': type, 'title': title, 'paths': ['/v/$title', '/w/$title'], 'scannedAt': 0, 'count': 12, 'videoCount': 340,
      'scanning': scanning, 'scanIntervalMinutes': interval, 'language': language, 'creditsDetection': true, 'introDetection': false,
    };

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the libraries page; [sections] is asked anew each time, [sent] gets each change and [put]
  /// answers a PUT.
  Future<void> show(WidgetTester tester, List<Map<String, Object?>> Function() sections, List<String> sent, Future<void> Function() body,
      {Map<String, Object?> put = const {}}) async {
    tester.view.physicalSize = const Size(1600, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      if (r.method != 'GET') sent.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
      if (r.url.path == '/api/settings') {
        return _json({'settings': {'metadata_language': 'de-DE'}, 'languages': [{'code': 'de-DE', 'name': 'Deutsch'}, {'code': 'en-US', 'name': 'English'}]});
      }
      if (r.url.path == '/library/sections' && r.method == 'GET') {
        sent.add('GET sections');
        return _json({'MediaContainer': {'Directory': sections()}});
      }
      if (r.method == 'PUT') return _json(put);
      return _json({'ok': true});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LibrariesScreen(api: api)));
      for (var i = 0; i < 4; i++) {
        await tester.pump();
      }
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  Finder card(String title) => find.ancestor(of: find.text(title), matching: find.byType(Card)).first;
  List<String> changes(List<String> sent) => sent.where((s) => s != 'GET sections').toList();

  testWidgets('each library: its kind, how many, the last scan, its folders; intros only for shows', (tester) async {
    await show(tester, () => [_sec('1', 'movie', 'Filme'), _sec('2', 'show', 'Serien TV')], [], () async {
      expect(find.descendant(of: card('Filme'), matching: find.text('340 Videos · letzter Scan: nie')), findsOneWidget);
      expect(find.descendant(of: card('Serien TV'), matching: find.text('12 Serien, 340 Videos · letzter Scan: nie')), findsOneWidget);
      expect(find.descendant(of: card('Filme'), matching: find.text('/v/Filme · /w/Filme')), findsOneWidget);
      expect(find.descendant(of: card('Filme'), matching: find.widgetWithText(Chip, 'Filme')), findsOneWidget);
      expect(find.descendant(of: card('Filme'), matching: find.text('Intros erkennen')), findsNothing);
      expect(find.descendant(of: card('Serien TV'), matching: find.text('Intros erkennen')), findsNWidgets(2));
      // The server's language is named in "same as the server".
      expect(find.text('Wie der Server (Deutsch)'), findsNWidgets(2));
    });
  });

  testWidgets('no library yet says so', (tester) async {
    await show(tester, () => [], [], () async {
      expect(find.text('Noch keine Bibliothek. Füge oben eine hinzu.'), findsOneWidget);
    });
  });

  testWidgets('a scan is watched every two seconds until it ends, then no more', (tester) async {
    final sent = <String>[];
    var scans = 2;
    await show(tester, () => [_sec('1', 'movie', 'Filme', scanning: scans-- > 0)], sent, () async {
      expect(find.text('wird durchsucht …'), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();
      await tester.pump();
      expect(find.text('wird durchsucht …'), findsNothing);
      final n = sent.length;
      await tester.pump(const Duration(seconds: 10));
      expect(sent.length, n, reason: 'it kept asking after the scan ended');
      expect(sent.where((s) => s == 'GET sections'), hasLength(3));
    });
  });

  testWidgets('the scan interval and credits are sent at once; "same as the server" sends null', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_sec('1', 'movie', 'Filme', interval: 60)], sent, () async {
      expect(find.text('stündlich'), findsOneWidget);
      await tester.tap(find.text('stündlich'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Wie der Server').last);
      await tester.pumpAndSettle();
      await tester.tap(find.descendant(of: find.ancestor(of: find.text('Abspann erkennen').first, matching: find.byType(Row)).first, matching: find.byType(Checkbox)));
      await tester.pumpAndSettle();
    });
    expect(changes(sent), ['PUT /library/sections/1 {"scan_interval_minutes":null}', 'PUT /library/sections/1 {"credits_detection":false}']);
  });

  testWidgets('a new language for the details says how many titles are being reloaded', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_sec('1', 'movie', 'Filme')], sent, () async {
      await tester.tap(find.text('Wie der Server (Deutsch)').last);
      await tester.pumpAndSettle();
      await tester.tap(find.text('English').last);
      await tester.pumpAndSettle();
      expect(find.text('Details für 42 Titel werden neu geladen'), findsOneWidget);
    }, put: {'refetching': 42});
    expect(changes(sent), ['PUT /library/sections/1 {"language":"en-US"}']);
  });

  testWidgets('adding a library sends its name, kind, folders and language', (tester) async {
    final sent = <String>[];
    await show(tester, () => [], sent, () async {
      await tester.tap(find.text('Bibliothek hinzufügen'));
      await tester.pumpAndSettle();
      await tester.enterText(find.widgetWithText(TextField, 'Name'), 'Doku');
      await tester.tap(find.text('Filme').last);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Andere Videos').last);
      await tester.pumpAndSettle();
      await tester.enterText(find.widgetWithText(TextField, 'Ordner'), '/v/doku\n/w/doku');
      await tester.tap(find.text('Hinzufügen'));
      await tester.pumpAndSettle();
      expect(find.text('Bibliothek hinzugefügt, wird gescannt'), findsOneWidget);
    });
    expect(changes(sent), ['POST /library/sections {"name":"Doku","type":"other","paths":"/v/doku\\n/w/doku","language":""}']);
  });

  testWidgets('the folders: one per line, empty lines and spaces left out', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_sec('1', 'movie', 'Filme')], sent, () async {
      await tester.tap(find.widgetWithText(OutlinedButton, 'Ordner'));
      await tester.pumpAndSettle();
      expect(find.text('Ordner von Filme'), findsOneWidget);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '/v/Filme\n/w/Filme');
      await tester.enterText(find.byType(TextField), ' /v/Filme \n\n/x/neu\n ');
      await tester.tap(find.text('Speichern'));
      await tester.pumpAndSettle();
    });
    expect(changes(sent), ['PUT /library/sections/1 {"paths":["/v/Filme","/x/neu"]}']);
  });

  testWidgets('removing takes the name typed: a wrong one or cancel removes nothing', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_sec('1', 'movie', 'Filme')], sent, () async {
      Future<void> remove(String? typed) async {
        await tester.tap(find.descendant(of: card('Filme'), matching: find.text('Entfernen')));
        await tester.pumpAndSettle();
        expect(find.text('Bibliothek „Filme“ entfernen?'), findsOneWidget);
        if (typed == null) {
          await tester.tap(find.text('Abbrechen'));
        } else {
          await tester.enterText(find.byType(TextField), typed);
          await tester.tap(find.widgetWithText(FilledButton, 'Entfernen'));
        }
        await tester.pumpAndSettle();
      }

      await remove(null);
      await remove('filme');
      expect(changes(sent), isEmpty);
      await remove(' Filme ');
    });
    expect(changes(sent), ['DELETE /library/sections/1']);
  });

  testWidgets('the trash is emptied only after asking', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_sec('1', 'movie', 'Filme')], sent, () async {
      await tester.tap(find.widgetWithText(OutlinedButton, 'Papierkorb leeren'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle();
      expect(changes(sent), isEmpty);
      await tester.tap(find.widgetWithText(OutlinedButton, 'Papierkorb leeren'));
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(FilledButton, 'Papierkorb leeren'));
      await tester.pumpAndSettle();
      expect(find.text('Papierkorb geleert'), findsOneWidget);
    });
    expect(changes(sent), ['POST /library/sections/1/emptyTrash']);
  });

  group('Recommended', () {
    Future<void> rec(WidgetTester tester, http.Response Function() answer, Future<void> Function() body) async {
      tester.view.physicalSize = const Size(1280, 2000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await http.runWithClient(() async {
        await tester.pumpWidget(MaterialApp(home: RecommendedScreen(api: api, section: {'key': '1', 'title': 'Filme'})));
        await tester.pump();
        await tester.pump();
        await body();
      }, () => MockClient((r) async => answer()));
    }

    Map<String, Object?> hub(String title, int n) => {'title': title, 'Metadata': [for (var i = 0; i < n; i++) {'ratingKey': '$i', 'id': i, 'type': 'movie', 'title': 'T$i'}]};

    testWidgets('its rows with titles, an empty one left out', (tester) async {
      await rec(tester, () => _json({'MediaContainer': {'Hub': [hub('Weiterschauen', 2), hub('Leer', 0), hub('Neu hinzugefügt', 1)]}}), () async {
        expect(find.text('Filme · Empfohlen'), findsOneWidget);
        expect(find.text('Weiterschauen'), findsOneWidget);
        expect(find.text('Leer'), findsNothing);
        expect(find.byType(Poster), findsNWidgets(3));
      });
    });

    testWidgets('no rows says why; a failing server offers "Try again"', (tester) async {
      await rec(tester, () => _json({'MediaContainer': {'Hub': [hub('Leer', 0)]}}), () async {
        expect(find.textContaining('Noch nichts zu empfehlen'), findsOneWidget);
      });
      await tester.pumpWidget(const SizedBox());
      var fail = true;
      await rec(tester, () => fail ? _json({'error': 'kaputt'}, 500) : _json({'MediaContainer': {'Hub': [hub('Weiterschauen', 1)]}}), () async {
        expect(find.byType(ErrorView), findsOneWidget);
        fail = false;
        await tester.tap(find.text('Erneut versuchen'));
        await tester.pump();
        await tester.pump();
        expect(find.byType(Poster), findsOneWidget);
      });
    });
  });
}
