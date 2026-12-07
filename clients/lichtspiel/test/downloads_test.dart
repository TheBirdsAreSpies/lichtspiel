import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/downloads.dart';
import 'package:lichtspiel/widgets/poster.dart';

import 'support/server.dart';

/// Downloads: the file name from the server's header, "Download…" with its quality (only the original for
/// someone who may not convert), what the server says it did, and the page of downloads: each with its state,
/// asked for again while something is converted, saved, tried again or removed.

void main() {
  final api = Api('http://nas:8484', 't');
  setUp(() {
    DownloadRights.allowed = true;
    DownloadRights.convert = true;
  });
  tearDown(() => Poster.admin = false);

  testWidgets('a download that fails right away closes its dialog', (tester) async {
    await http.runWithClient(() async {
      await tester.pumpWidget(launcher((c) => downloadToFile(c, api, '/api/x')));
      await tester.tap(find.text('los'));
      await tester.pump();
      await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 500)));
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }, () => MockClient((_) async => throw http.ClientException('Verbindung abgelehnt')));
    expect(find.byType(AlertDialog), findsNothing);
    expect(find.textContaining('Download fehlgeschlagen'), findsOneWidget);
  });

  test("the file's name comes from the server's header, the UTF-8 one first", () {
    expect(fileNameFrom(null), isNull);
    expect(fileNameFrom('attachment'), isNull);
    expect(fileNameFrom('attachment; filename="Heat (1995).mkv"'), 'Heat (1995).mkv');
    expect(fileNameFrom("attachment; filename=\"Die Hard.mkv\"; filename*=UTF-8''Stirb%20langsam%20%E2%80%93%20%C3%84.mkv"), 'Stirb langsam – Ä.mkv');
    expect(fileNameFrom("attachment; FILENAME*=utf-8''a%20b.mp4"), 'a b.mp4');
    // A broken %-sequence falls back to the plain name.
    expect(fileNameFrom("attachment; filename*=UTF-8''kaputt%E2.mkv; filename=\"ok.mkv\""), 'ok.mkv');
  });

  group('"Download…"', () {
    Future<FakeServer> ask(WidgetTester tester, List<Map<String, dynamic>> items, {String? quality, Map<String, Object?> answer = const {'ready': 1}, bool go = true}) async {
      bigWindow(tester);
      final server = FakeServer({'POST /api/downloads': (_) => answer});
      await server.run(() async {
        await tester.pumpWidget(launcher((c) => downloadDialog(c, api, items)));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
        if (quality != null) {
          await tester.tap(find.byType(DropdownButton<String>));
          await settle(tester, 6);
          await tester.tap(find.text(quality).last);
          await settle(tester, 6);
        }
        await tester.tap(find.text(go ? 'Herunterladen' : 'Abbrechen'));
        await settle(tester, 6);
      });
      return server;
    }

    testWidgets('sends the titles and the quality and says what the server did with them', (tester) async {
      final server = await ask(tester, [{'ratingKey': '5', 'title': 'Heat'}, {'id': 6, 'title': 'Ronin'}], quality: '720p 4 Mbit/s', answer: {'ready': 1, 'queued': 2, 'already': 1, 'refused': 3});
      expect(server.sent, ['POST /api/downloads {"ids":["5","6"],"quality":"720p-4"}']);
      expect(find.text('Downloads: 1 bereit, 2 in Umwandlung, 1 schon vorhanden, 3 ausgelassen (du darfst nicht umwandeln)'), findsOneWidget);
      expect(find.text('Öffnen'), findsOneWidget);
    });

    testWidgets('names the one title, or how many', (tester) async {
      await ask(tester, [{'ratingKey': '5', 'title': 'Heat'}], go: false);
      await tester.pumpWidget(const SizedBox());
      bigWindow(tester);
      await tester.pumpWidget(launcher((c) => downloadDialog(c, api, [{'ratingKey': '5'}, {'ratingKey': '6'}])));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
      expect(find.text('„2 ausgewählt“ herunterladen'), findsOneWidget);
    });

    testWidgets('cancelled sends nothing', (tester) async {
      final server = await ask(tester, [{'ratingKey': '5', 'title': 'Heat'}], go: false);
      expect(server.sent, isEmpty);
    });

    testWidgets('someone who may not convert gets only the original quality, and is told why', (tester) async {
      DownloadRights.convert = false;
      bigWindow(tester);
      await tester.pumpWidget(launcher((c) => downloadDialog(c, api, [{'ratingKey': '5', 'title': 'Heat'}])));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
      expect(find.text('Du darfst keine Videos umwandeln lassen, deshalb geht nur die Originalqualität.'), findsOneWidget);
      await tester.tap(find.byType(DropdownButton<String>));
      await settle(tester, 6);
      final items = tester.widgetList<DropdownMenuItem<String>>(find.byType(DropdownMenuItem<String>));
      expect({for (final i in items) if (i.enabled) i.value}, {'original'});
    });

    testWidgets('someone who may not download is told so and gets no dialog', (tester) async {
      DownloadRights.allowed = false;
      await tester.pumpWidget(launcher((c) => downloadDialog(c, api, [{'ratingKey': '5'}])));
      await tester.tap(find.text('los'));
      await settle(tester, 3);
      expect(find.text('Downloads sind nicht erlaubt'), findsOneWidget);
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets('a refusal is said', (tester) async {
      bigWindow(tester);
      await FakeServer({'POST /api/downloads': (_) => FakeServer.json({'error': 'Server startet neu'}, 503)}).run(() async {
        await tester.pumpWidget(launcher((c) => downloadDialog(c, api, [{'ratingKey': '5', 'title': 'Heat'}])));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
        await tester.tap(find.text('Herunterladen'));
        await settle(tester, 6);
      });
      expect(find.text('Server startet neu'), findsOneWidget);
    });
  });

  group('the page of downloads', () {
    final rows = [
      {'id': 1, 'state': 'ready', 'quality': 'original', 'size': 2500000000, 'url': '/api/downloads/1/file', 'item': {'type': 'movie', 'title': 'Heat'}},
      {'id': 2, 'state': 'converting', 'quality': '720p-4', 'progress': 40, 'item': {'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Dark', 'parentIndex': 1, 'index': 1}},
      {'id': 3, 'state': 'failed', 'quality': '480p-1.5', 'error': 'ffmpeg ist abgestürzt', 'item': null},
      {'id': 4, 'state': 'ready', 'quality': '720p-3', 'original': true, 'parts': 2, 'size': 700000000, 'url': '/api/downloads/4/file', 'item': {'title': 'Langer Film'}},
    ];

    Future<FakeServer> open(WidgetTester tester, Object? Function(http.Request) answer) async {
      bigWindow(tester);
      final server = FakeServer({'GET /api/downloads': answer});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: DownloadsScreen(api: api)));
        await settle(tester, 3);
      });
      return server;
    }

    testWidgets('each says its title, quality, state and size, with what can be done with it', (tester) async {
      final server = await open(tester, (_) => {'allowed': true, 'keep_days': 7, 'downloads': rows, 'ready': 2, 'converting': 1, 'failed': 1});
      expect(find.text('Über „Herunterladen…“ bei einem Film, einer Folge, Staffel oder Serie. Umgewandelte Kopien bleiben 7 Tage auf dem Server.'), findsOneWidget);
      expect(find.text('1 werden umgewandelt · 2 fertig · 1 fehlgeschlagen'), findsOneWidget);
      expect(find.text('Originalqualität · Fertig · 2.5 GB'), findsOneWidget);
      expect(find.text('Dark · S1E1 Pilot'), findsOneWidget);
      expect(find.text('720p 4 Mbit/s · Wird umgewandelt · 40 %'), findsOneWidget);
      expect(find.text('(nicht mehr in der Mediathek)'), findsOneWidget);
      expect(find.text('ffmpeg ist abgestürzt'), findsOneWidget);
      expect(find.text('720p 3 Mbit/s · unverändert (passt schon) · Fertig · 700 MB'), findsOneWidget);
      expect(find.text('Speichern'), findsOneWidget);
      expect(find.text('Teil 1'), findsOneWidget);
      expect(find.text('Teil 2'), findsOneWidget);
      expect(find.byTooltip('Abbrechen und entfernen'), findsOneWidget);
      expect(find.text('Downloads von allen'), findsNothing, reason: 'only for the owner');

      // While something is converted, it asks again every two seconds; then no more.
      expect(server.asked.length, 1);
      await server.run(() async {
        await tester.pump(const Duration(seconds: 2));
        await settle(tester, 2);
      });
      expect(server.asked.length, 2);
    });

    testWidgets('trying again, removing one and removing the finished ones go to the server and ask anew', (tester) async {
      final server = await open(tester, (_) => {'allowed': true, 'downloads': rows, 'ready': 2, 'failed': 1});
      await server.run(() async {
        await tester.tap(find.text('Nochmal'));
        await settle(tester, 3);
        await tester.tap(find.byTooltip('Abbrechen und entfernen'));
        await settle(tester, 3);
        await tester.tap(find.text('Fertige entfernen'));
        await settle(tester, 3);
      });
      expect(server.sent, ['POST /api/downloads/3/retry', 'DELETE /api/downloads/2', 'DELETE /api/downloads?state=finished']);
      expect(server.asked.where((a) => a == 'GET /api/downloads').length, 4);
    });

    testWidgets("the owner can see everyone's, with whose each is", (tester) async {
      Poster.admin = true;
      final server = await open(tester, (r) => {
            'allowed': true,
            'downloads': [
              {...rows.first, if (r.url.queryParameters['all'] == '1') 'user': 'lizzie'},
            ],
            'ready': 1,
          });
      await server.run(() async {
        await tester.tap(find.text('Downloads von allen'));
        await settle(tester, 3);
      });
      expect(server.asked.last, 'GET /api/downloads?all=1');
      expect(find.text('Originalqualität · Fertig · 2.5 GB · lizzie'), findsOneWidget);
      await server.run(() async {
        await tester.tap(find.text('Fertige entfernen'));
        await settle(tester, 3);
      });
      expect(server.sent, ['DELETE /api/downloads?state=finished&all=1']);
    });

    testWidgets('switched off, empty, or refused is said', (tester) async {
      await open(tester, (_) => {'allowed': false, 'downloads': []});
      expect(find.text('Downloads sind für dein Konto abgeschaltet. Frag den Besitzer des Servers.'), findsOneWidget);
      expect(find.text('Noch nichts heruntergeladen.'), findsOneWidget);
      expect(find.text('Fertige entfernen'), findsNothing);
      await tester.pumpWidget(const SizedBox());
      await open(tester, (_) => FakeServer.json({'error': 'Server startet neu'}, 503));
      expect(find.text('Server startet neu'), findsOneWidget);
    });
  });
}
