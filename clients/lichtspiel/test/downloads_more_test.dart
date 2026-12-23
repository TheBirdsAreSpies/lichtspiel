import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/downloads.dart';

import 'support/server.dart';

/// More of screens/downloads.dart: saving a file through the system browser (with a ticket, refused, or a
/// browser that does not open it); the app loading it itself into the Downloads folder with its progress,
/// without overwriting a file of the same name, a server that says no, a connection cut off and a download
/// cancelled (no half file left); a download's picture, and a change the server refuses.

final _api = Api('http://nas:8484', 't');
const _urls = MethodChannel('plugins.flutter.io/url_launcher');

void main() {
  final launched = <String>[];
  var opens = true;
  late Directory dir;
  final keep = downloadDir;

  setUp(() {
    launched.clear();
    opens = true;
    dir = Directory.systemTemp.createTempSync('lichtspiel-dl');
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(_urls, (c) async {
      if (c.method == 'launch') launched.add('${(c.arguments as Map)['url']}');
      return opens;
    });
    downloadDir = () async => dir;
  });
  tearDown(() {
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(_urls, null);
    downloadDir = keep;
    dir.deleteSync(recursive: true);
  });

  group('saving through the browser', () {
    Future<void> save(WidgetTester tester, FakeServer server) => server.run(() async {
          await tester.pumpWidget(launcher((c) => saveFile(c, _api, '/api/downloads/1/file?part=2')));
          await tester.tap(find.text('los'));
          await settle(tester);
        });

    testWidgets('the link carries a ticket, not the token', (tester) async {
      final server = FakeServer({'/api/ticket': (_) => {'ticket': 'a b'}});
      await save(tester, server);
      expect(server.asked.single, 'GET /api/ticket?path=%2Fapi%2Fdownloads%2F1%2Ffile');
      expect(launched.single, 'http://nas:8484/api/downloads/1/file?part=2&ticket=a+b');
      expect(find.byType(SnackBar), findsNothing);
    });

    testWidgets('a browser that does not open it, or no ticket: said', (tester) async {
      opens = false;
      await save(tester, FakeServer({'/api/ticket': (_) => {'ticket': 'x'}}));
      expect(find.text('Die Datei ließ sich nicht öffnen'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await save(tester, FakeServer({'/api/ticket': (_) => FakeServer.json({'error': 'Kein Zugriff'}, 403)}));
      expect(find.textContaining('Kein Zugriff'), findsOneWidget);
      expect(launched, hasLength(1));
    });
  });

  group('the app loading it itself', () {
    /// Starts the download against [client] and lets it run (the file is written for real).
    Future<void> load(WidgetTester tester, MockClient client, {Future<void> Function()? meanwhile}) async {
      await http.runWithClient(() async {
        await tester.pumpWidget(launcher((c) => downloadToFile(c, _api, '/api/downloads/1/file')));
        await tester.tap(find.text('los'));
        await tester.pump();
        if (meanwhile != null) await meanwhile();
        for (var i = 0; i < 6; i++) {
          await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 50)));
          await tester.pump(const Duration(milliseconds: 100));
        }
        await tester.pump(const Duration(milliseconds: 500));
      }, () => client);
    }

    List<String> files() => [for (final f in dir.listSync()) f.uri.pathSegments.last]..sort();

    testWidgets('into Downloads under the server\'s name, with the token; a second one does not overwrite it', (tester) async {
      final asked = <String>[];
      final client = MockClient((r) async {
        asked.add('${r.url} ${r.headers['X-Token']}');
        return http.Response.bytes(List.filled(1000, 7), 200, headers: {'content-disposition': 'attachment; filename="Heat (1995).mkv"'});
      });
      await load(tester, client);
      expect(files(), ['Heat (1995).mkv']);
      expect(File('${dir.path}/Heat (1995).mkv').lengthSync(), 1000);
      expect(find.text('Gespeichert in „Downloads“: Heat (1995).mkv'), findsOneWidget);
      expect(find.byType(AlertDialog), findsNothing);
      expect(asked.single, 'http://nas:8484/api/downloads/1/file t');
      await tester.pumpWidget(const SizedBox());
      await load(tester, client);
      expect(files(), ['Heat (1995) (2).mkv', 'Heat (1995).mkv']);
    });

    testWidgets('a name without an extension, and none at all', (tester) async {
      await load(tester, MockClient((_) async => http.Response('x', 200, headers: {'content-disposition': 'attachment; filename="README"'})));
      await tester.pumpWidget(const SizedBox());
      await load(tester, MockClient((_) async => http.Response('x', 200, headers: {'content-disposition': 'attachment; filename="README"'})));
      await tester.pumpWidget(const SizedBox());
      await load(tester, MockClient((_) async => http.Response('x', 200)));
      expect(files(), ['README', 'README (2)', 'lichtspiel-download']);
    });

    testWidgets('a server that says no: said, no file', (tester) async {
      await load(tester, MockClient((_) async => http.Response('weg', 404)));
      expect(find.text('Download fehlgeschlagen: Fehler 404'), findsOneWidget);
      expect(files(), isEmpty);
    });

    testWidgets('its progress while it comes; a connection cut off leaves no half file', (tester) async {
      final body = StreamController<List<int>>();
      final client = MockClient.streaming((r, _) async => http.StreamedResponse(body.stream, 200, contentLength: 400, headers: {'content-disposition': 'attachment; filename="a.mkv"'}));
      await load(tester, client, meanwhile: () async {
        await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 50)));
        body.add(List.filled(100, 1));
        await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 50)));
        await tester.pump();
        expect(find.text('Wird geladen …'), findsOneWidget);
        expect(find.text('25 %'), findsOneWidget);
        expect(files(), ['a.mkv.part']);
        await body.close();
      });
      expect(find.textContaining('Download fehlgeschlagen: Verbindung abgebrochen'), findsOneWidget);
      expect(files(), isEmpty);
    });

    testWidgets('cancelled: it stops, nothing is said and nothing left', (tester) async {
      final body = StreamController<List<int>>();
      final client = MockClient.streaming((r, _) async => http.StreamedResponse(body.stream, 200, contentLength: 400));
      await load(tester, client, meanwhile: () async {
        await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 50)));
        body.add(List.filled(100, 1));
        await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 50)));
        await tester.pump();
        await tester.tap(find.text('Abbrechen'));
        await tester.pump();
        await body.close();
      });
      expect(find.byType(AlertDialog), findsNothing);
      expect(find.byType(SnackBar), findsNothing);
      expect(files(), isEmpty);
    });
  });

  testWidgets('the page: a download\'s picture; a change the server refuses is said', (tester) async {
    bigWindow(tester);
    final server = FakeServer({
      'GET /api/downloads': (_) => {
            'allowed': true,
            'downloads': [
              {'id': 3, 'state': 'failed', 'quality': 'original', 'thumb': '/library/metadata/3/thumb', 'item': {'title': 'Heat'}},
            ],
            'failed': 1,
          },
      'POST /api/downloads/3/retry': (_) => FakeServer.json({'error': 'Zu viele auf einmal'}, 429),
    });
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: DownloadsScreen(api: _api)));
      await settle(tester, 3);
      expect(find.byType(Image), findsOneWidget);
      await tester.tap(find.text('Nochmal'));
      await settle(tester, 3);
    });
    expect(find.text('Zu viele auf einmal'), findsOneWidget);
  });
}
