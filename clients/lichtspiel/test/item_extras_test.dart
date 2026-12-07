import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/widgets/item_extras.dart';
import 'package:lichtspiel/widgets/poster.dart';

void main() {
  final api = Api('http://nas:8484', 't');
  final heat = {'ratingKey': '7', 'type': 'movie', 'title': 'Heat'};

  /// A server answering from [answers] by "METHOD path" (anything else: 404), keeping what was sent in [asked].
  MockClient server(Map<String, Object?> answers, List<String> asked) => MockClient((r) async {
        final key = '${r.method} ${r.url.path}';
        asked.add('$key${r.body.isEmpty ? '' : ' ${r.body}'}');
        if (!answers.containsKey(key)) return http.Response(jsonEncode({'error': 'Not found'}), 404, headers: {'content-type': 'application/json'});
        return http.Response(jsonEncode(answers[key]), 200, headers: {'content-type': 'application/json'});
      });

  /// A page with one button that opens [open]; tapped once.
  Future<void> open(WidgetTester tester, MockClient client, Future<void> Function(BuildContext) open) => http.runWithClient(() async {
        await tester.pumpWidget(MaterialApp(
          home: Scaffold(body: Builder(builder: (c) => TextButton(onPressed: () => open(c), child: const Text('open')))),
        ));
        await tester.tap(find.text('open'));
        await tester.pumpAndSettle();
      }, () => client);

  Future<void> tap(WidgetTester tester, MockClient client, Finder f) => http.runWithClient(() async {
        await tester.tap(f);
        await tester.pumpAndSettle();
      }, () => client);

  group('history', () {
    tearDown(() => Poster.admin = false);

    testWidgets('each time it was watched, with who for the admin, by hand marked as such', (tester) async {
      Poster.admin = true;
      final at = DateTime(2026, 3, 7, 20, 5).millisecondsSinceEpoch ~/ 1000;
      final client = server({
        'GET /library/metadata/7/history': {
          'history': [
            {'at': at, 'user': 'anna', 'manual': false},
            {'at': at * 1000, 'user': 'bob', 'manual': true},
          ],
        },
      }, []);
      await open(tester, client, (c) => historyDialog(c, api, heat));
      expect(find.text('Verlauf: Heat'), findsOneWidget);
      expect(find.text('07.03.2026 20:05 · anna'), findsOneWidget);
      // Milliseconds are read as such.
      expect(find.text('07.03.2026 20:05 · bob'), findsOneWidget);
      expect(find.text('gesehen'), findsOneWidget);
      expect(find.text('als gesehen markiert'), findsOneWidget);
    });

    testWidgets("a show's history names the episode; others don't see who", (tester) async {
      final client = server({
        'GET /library/metadata/30/history': {
          'history': [
            {'at': 0, 'user': 'anna', 'item': {'type': 'episode', 'parentIndex': 1, 'index': 2, 'title': 'Two'}},
          ],
        },
      }, []);
      await open(tester, client, (c) => historyDialog(c, api, {'id': 30, 'type': 'show', 'title': 'Lost'}));
      expect(find.text('S1E2 · Two · gesehen'), findsOneWidget);
      expect(find.textContaining('anna'), findsNothing);
    });

    testWidgets('nothing yet, and an error as a message', (tester) async {
      await open(tester, server({'GET /library/metadata/7/history': {'history': []}}, []), (c) => historyDialog(c, api, heat));
      expect(find.text('Noch nicht gesehen.'), findsOneWidget);
      await tap(tester, server({}, []), find.text('Schließen'));
      await tap(tester, server({}, []), find.text('open'));
      expect(find.byType(AlertDialog), findsNothing);
      expect(find.byType(SnackBar), findsOneWidget);
    });
  });

  group('report', () {
    testWidgets('the kind and the note go to the server, with thanks', (tester) async {
      final asked = <String>[];
      final client = server({'POST /library/metadata/7/report': {}}, asked);
      await open(tester, client, (c) => reportDialog(c, api, heat));
      expect(find.text('Problem melden'), findsOneWidget);
      await tap(tester, client, find.byType(DropdownButton<String>));
      await tap(tester, client, find.text('Problem mit dem Ton').last);
      await tester.enterText(find.byType(TextField), 'kein Ton ab Minute 5');
      await tap(tester, client, find.text('Senden'));
      expect(asked, ['POST /library/metadata/7/report {"kind":"audio","note":"kein Ton ab Minute 5"}']);
      expect(find.text('Danke – das Problem wurde gemeldet'), findsOneWidget);
    });

    testWidgets('cancelled, nothing is sent', (tester) async {
      final asked = <String>[];
      final client = server({}, asked);
      await open(tester, client, (c) => reportDialog(c, api, heat));
      await tap(tester, client, find.text('Abbrechen'));
      expect(asked, isEmpty);
      expect(find.byType(SnackBar), findsNothing);
    });
  });

  group('credits', () {
    final markers = {'credits': [6720000], 'source': 'manual', 'watchedAt': 6720000, 'duration': 7200000};

    testWidgets('shows where they start and saves a new time', (tester) async {
      final asked = <String>[];
      final client = server({'GET /library/metadata/7/markers': markers, 'PUT /library/metadata/7/markers': {}}, asked);
      await open(tester, client, (c) => creditsDialog(c, api, heat));
      expect(find.text('Abspann-Marke: von Hand gesetzt. Das Video gilt ab 1:52:00 von 2:00:00 als gesehen.'), findsOneWidget);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '1:52:00');
      // Something that is not a time is refused.
      await tester.enterText(find.byType(TextField), '1:5x');
      await tap(tester, client, find.text('Speichern'));
      expect(find.text('Gib eine Zeit wie 1:52:30 ein'), findsOneWidget);
      expect(asked.where((a) => a.startsWith('PUT')), isEmpty);
      await tester.enterText(find.byType(TextField), ' 1:50:30 ');
      await tap(tester, client, find.text('Speichern'));
      expect(asked.last, 'PUT /library/metadata/7/markers {"credits":[6630000]}');
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets("set by hand, the file's chapters can come back; detecting again", (tester) async {
      final asked = <String>[];
      final client = server({
        'GET /library/metadata/7/markers': markers,
        'PUT /library/metadata/7/markers': {},
        'POST /library/metadata/7/credits': {},
      }, asked);
      await open(tester, client, (c) => creditsDialog(c, api, heat));
      await tap(tester, client, find.text('Kapitel der Datei nutzen'));
      expect(asked.last, 'PUT /library/metadata/7/markers {"credits":null}');
      await tap(tester, client, find.text('open'));
      await tap(tester, client, find.text('Neu erkennen'));
      expect(asked.last, 'POST /library/metadata/7/credits');
      expect(find.text('Abspann wird gesucht …'), findsOneWidget);
    });

    testWidgets('found in the file, there is nothing to go back to', (tester) async {
      final client = server({'GET /library/metadata/7/markers': {'credits': [], 'source': 'none', 'watchedAt': 0, 'duration': 0}}, []);
      await open(tester, client, (c) => creditsDialog(c, api, heat));
      expect(find.text('Kapitel der Datei nutzen'), findsNothing);
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '');
    });
  });
}
