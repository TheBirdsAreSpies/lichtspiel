import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/plugins.dart';

import 'support/server.dart';

/// More of screens/plugins.dart: the admin page when it fails (loading, switching, "Reload"); the panels under
/// Settings; a panel's search field, link, upload note, entries with pictures, links, states and buttons, a
/// button of another plugin, a button while it runs; a device login that asks again until it is done.

final _api = Api('http://nas:8484', 't');

http.Response _fail(String e, [int status = 500]) => FakeServer.json({'error': e}, status);

void main() {
  final launched = <String>[];

  setUp(() {
    launched.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), (c) async {
      if (c.method == 'launch') launched.add('${(c.arguments as Map)['url']}');
      return true;
    });
  });
  tearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), null));

  group('the admin page', () {
    Map<String, Object?> plugin(String id, {bool on = true}) =>
        {'id': id, 'name': id, 'enabled': on, 'hooks': [], 'settings': {'url': 'https://x'}};

    testWidgets('a list that does not load says why', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/api/plugins': (_) => _fail('Kein Zugriff', 403)});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: PluginsScreen(api: _api)));
        expect(find.byType(CircularProgressIndicator), findsOneWidget);
        await settle(tester);
      });
      expect(find.textContaining('Kein Zugriff'), findsOneWidget);
    });

    testWidgets('switching on, saving and "Reload" that fail say why; the page stays', (tester) async {
      bigWindow(tester);
      final server = FakeServer({
        '/api/plugins': (_) => {'folder': '/data/plugins', 'plugins': [plugin('aus', on: false)], 'events': []},
        '/api/plugins/log': (_) => {
              'log': [
                {'plugin': 'aus', 'event': 'item.added', 'ok': false, 'at': 1764000000, 'detail': 'Zeitüberschreitung'},
              ],
            },
        'POST /api/plugins/aus/enable': (_) => _fail('Fehlt: requests'),
        'POST /api/plugins/reload': (_) => _fail('Ordner fehlt'),
      });
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: PluginsScreen(api: _api)));
        await settle(tester);
        expect(find.byIcon(Icons.error_outline), findsOneWidget);
        expect(find.textContaining('Zeitüberschreitung'), findsOneWidget);
        await tester.tap(find.text('Einschalten'));
        await settle(tester);
        expect(find.textContaining('Fehlt: requests'), findsOneWidget);
        ScaffoldMessenger.of(tester.element(find.byType(ListView))).clearSnackBars();
        await tester.tap(find.text('Neu laden'));
        await settle(tester);
        expect(find.textContaining('Ordner fehlt'), findsOneWidget);
        expect(find.text('Ausgeschaltet · 1'), findsOneWidget);
        await tester.pumpWidget(const SizedBox());
      });
    });
  });

  testWidgets('the panels under Settings: only those placed there; none when they do not load', (tester) async {
    final server = FakeServer({
      '/api/plugins/panels': (_) => {
            'panels': [
              {'id': 'trakt', 'name': 'Trakt'},
              {'id': 'wrapped', 'name': 'Jahresrückblick', 'settings': false},
            ],
          },
      'POST /api/plugins/trakt/call/panel': (_) => {'title': 'Trakt', 'text': 'Nicht verbunden'},
    });
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: PluginPanels(api: _api))));
      expect(find.text('Wird geladen …'), findsNothing);
      await settle(tester);
      expect(find.text('Nicht verbunden'), findsOneWidget);
      expect(server.asked.where((a) => a.contains('wrapped')), isEmpty);
    });
    final failing = FakeServer({'/api/plugins/panels': (_) => _fail('weg')});
    await failing.run(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: PluginPanels(key: UniqueKey(), api: _api))));
      await settle(tester);
    });
    expect(find.byType(Card), findsNothing);
  });

  group('a plugin\'s panel', () {
    /// Shows the panel of "trakt" against [server]; requests whose path ends with [held] wait for [gate].
    Future<void> panel(WidgetTester tester, FakeServer server, Future<void> Function() body, {Set<String> on = const {}, String? held, Completer<void>? gate}) async {
      bigWindow(tester, size: const Size(1000, 1600));
      final inner = server.client;
      await http.runWithClient(() async {
        await tester.pumpWidget(MaterialApp(home: PluginPageScreen(api: _api, id: 'trakt', name: 'Trakt', on: on)));
        expect(find.text('Wird geladen …'), findsOneWidget);
        await settle(tester);
        await body();
        await tester.pumpWidget(const SizedBox());
      }, () => MockClient((r) async {
            if (held != null && gate != null && r.url.path.endsWith(held)) await gate.future;
            final copy = http.Request(r.method, r.url)
              ..headers.addAll(r.headers)
              ..bodyBytes = r.bodyBytes;
            return http.Response.fromStream(await inner.send(copy));
          }));
    }

    testWidgets('connected, its link, the note on uploads, a search field filled in and a password', (tester) async {
      final server = FakeServer({
        'POST /api/plugins/trakt/call/panel': (_) => {
              'title': 'Trakt',
              'status': 'on',
              'link': 'https://trakt.tv/settings',
              'upload': {'action': 'import'},
              'input': {'action': 'find', 'placeholder': 'Titel', 'label': 'Finden', 'value': 'Dune', 'args': {'kind': 'movie'}},
            },
        'POST /api/plugins/trakt/call/find': (_) => {
              'panel': {
                'title': 'Treffer',
                'input': {'action': 'login', 'placeholder': 'Passwort', 'secret': true},
              },
            },
        'POST /api/plugins/trakt/call/login': (_) => _fail('Falsches Passwort', 401),
      });
      await panel(tester, server, () async {
        expect(find.text('verbunden'), findsOneWidget);
        expect(find.textContaining('Web-Oberfläche hoch'), findsOneWidget);
        await tester.tap(find.text('https://trakt.tv/settings'));
        await settle(tester);
        expect(launched, ['https://trakt.tv/settings']);
        expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, 'Dune');
        await tester.tap(find.text('Finden'));
        await settle(tester);
        expect(server.sent.last, 'POST /api/plugins/trakt/call/find {"lang":"de","query":"Dune","args":{"kind":"movie"}}');
        expect(find.text('Treffer'), findsOneWidget);
        final field = tester.widget<TextField>(find.byType(TextField));
        expect(field.obscureText, isTrue);
        expect(field.autocorrect, isFalse);
        expect(field.controller!.text, '', reason: 'the new panel\'s field starts empty');
        // Nothing typed: nothing asked.
        final before = server.sent.length;
        await tester.tap(find.text('Suchen'));
        await settle(tester);
        expect(server.sent.length, before);
        await tester.enterText(find.byType(TextField), 'geheim');
        await tester.testTextInput.receiveAction(TextInputAction.search);
        await settle(tester);
        expect(server.sent.last, 'POST /api/plugins/trakt/call/login {"lang":"de","query":"geheim"}');
        expect(find.textContaining('Falsches Passwort'), findsOneWidget);
      });
    });

    testWidgets('the search runs: its button turns, a second search waits', (tester) async {
      final gate = Completer<void>();
      final server = FakeServer({
        'POST /api/plugins/trakt/call/panel': (_) => {'title': 'Trakt', 'input': {'action': 'find'}},
        'POST /api/plugins/trakt/call/find': (_) => {'message': 'Nichts gefunden.'},
      });
      await panel(tester, server, () async {
        await tester.enterText(find.byType(TextField), 'Dune');
        await tester.tap(find.text('Suchen'));
        await tester.pump();
        expect(find.text('Suchen'), findsNothing);
        expect(find.byType(CircularProgressIndicator), findsOneWidget);
        await tester.testTextInput.receiveAction(TextInputAction.search);
        gate.complete();
        await settle(tester);
        expect(find.text('Nichts gefunden.'), findsOneWidget);
        expect(server.sent.where((s) => s.contains('/find')), hasLength(1));
      }, held: '/find', gate: gate);
    });

    testWidgets('entries: pictures of the server, of the web or none; a link to a title, to a web page or to nothing', (tester) async {
      final server = FakeServer({
        'POST /api/plugins/trakt/call/panel': (_) => {
              'title': 'Trakt',
              'items': [
                {'title': 'Dune', 'subtitle': '2021', 'href': '#/item/42', 'image': '/library/metadata/42/thumb', 'status': 'gesehen', 'status_kind': 'default'},
                {'title': 'Andor', 'href': 'https://trakt.tv/shows/andor', 'image': 'https://img.trakt.tv/andor.jpg', 'status': 'neu'},
                {'title': 'Kaputt', 'href': 'javascript:alert(1)', 'image': 'ftp://x'},
                {'title': 'Ohne', 'buttons': [
                  {'label': 'Merken', 'action': 'keep', 'primary': true},
                  {'label': 'Fremd', 'action': 'x', 'plugin': 'aus'},
                ]},
              ],
            },
      });
      await panel(tester, server, () async {
        final pics = tester.widgetList<Image>(find.byType(Image)).toList();
        expect(pics, hasLength(2));
        expect((pics[0].image as ResizeImage).imageProvider, isA<NetworkImage>().having((n) => n.url, 'url', contains('/library/metadata/42/thumb?w=120')));
        expect((pics[1].image as ResizeImage).imageProvider, isA<NetworkImage>().having((n) => n.url, 'url', 'https://img.trakt.tv/andor.jpg'));
        expect(find.text('gesehen'), findsOneWidget);
        expect(find.text('2021'), findsOneWidget);
        expect(find.widgetWithText(OutlinedButton, 'Merken'), findsOneWidget, reason: 'an entry\'s buttons are small');
        expect(find.text('Fremd'), findsNothing);
        await tester.tap(find.text('Kaputt'));
        await settle(tester);
        expect(launched, isEmpty);
        await tester.tap(find.text('Andor'));
        await settle(tester);
        expect(launched, ['https://trakt.tv/shows/andor']);
        await tester.tap(find.text('Dune'));
        await settle(tester);
        expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '42');
      });
    });

    testWidgets('a button while it runs says so and the others wait; what came of it is told', (tester) async {
      final gate = Completer<void>();
      final server = FakeServer({
        'POST /api/plugins/trakt/call/panel': (_) => {
              'title': 'Trakt',
              'buttons': [
                {'label': 'Abgleichen', 'action': 'sync', 'working': 'Gleicht ab…', 'args': {'full': true}},
                {'label': 'Liste', 'action': 'list'},
                {'label': 'Kaputt', 'action': 'broken'},
              ],
            },
        'POST /api/plugins/trakt/call/sync': (_) => {'watchlisted': 4, 'playlist_items': 9},
        'POST /api/plugins/trakt/call/broken': (_) => {'error': 'Trakt antwortet nicht'},
      });
      await panel(tester, server, () async {
        await tester.tap(find.text('Abgleichen'));
        await tester.pump();
        expect(find.text('Gleicht ab…'), findsOneWidget);
        expect(tester.widget<OutlinedButton>(find.widgetWithText(OutlinedButton, 'Liste')).onPressed, isNull);
        gate.complete();
        await settle(tester);
        expect(server.sent.firstWhere((s) => s.contains('/sync')), 'POST /api/plugins/trakt/call/sync {"lang":"de","args":{"full":true}}');
        expect(find.text(' 4 auf deine Watchlist gesetzt. Wiedergabeliste mit 9 Titeln gespeichert.'), findsOneWidget);
        ScaffoldMessenger.of(tester.element(find.text('Liste'))).clearSnackBars();
        await settle(tester);
        await tester.tap(find.text('Kaputt'));
        await settle(tester);
        expect(find.text('Trakt antwortet nicht'), findsOneWidget);
      }, held: '/sync', gate: gate);
    });

    testWidgets('a button of another plugin calls that one and only tells its message', (tester) async {
      var answer = <String, Object?>{'message': '12 Filme geholt'};
      final server = FakeServer({
        'POST /api/plugins/trakt/call/panel': (_) => {
              'title': 'Trakt',
              'buttons': [
                {'label': 'Letterboxd holen', 'action': 'import', 'plugin': 'letterboxd', 'args': {'all': 1}},
                {'label': 'Andere', 'action': 'x', 'plugin': 'weg'},
              ],
            },
        'POST /api/plugins/letterboxd/call/import': (_) => answer,
        'POST /api/plugins/weg/call/x': (_) => _fail('Plugin aus'),
      });
      await panel(tester, server, () async {
        await tester.tap(find.text('Letterboxd holen'));
        await settle(tester);
        expect(server.sent.last, 'POST /api/plugins/letterboxd/call/import {"lang":"de","args":{"all":1}}');
        expect(find.text('12 Filme geholt'), findsOneWidget);
        answer = {'done': true};
        ScaffoldMessenger.of(tester.element(find.text('Andere'))).clearSnackBars();
        await settle(tester);
        await tester.tap(find.text('Letterboxd holen'));
        await settle(tester);
        expect(find.byType(SnackBar), findsNothing);
        await tester.tap(find.text('Andere'));
        await settle(tester);
        expect(find.textContaining('Plugin aus'), findsOneWidget);
        expect(server.sent.where((s) => s.contains('/panel')), hasLength(1), reason: 'the panel is not asked again');
      }, on: {'letterboxd', 'weg'});
    });

    group('a device login', () {
      Map<String, Object?> start(Map<String, Object?> poll) => {
            'title': 'Trakt',
            'buttons': [
              {'label': 'Verbinden', 'action': 'connect'},
            ],
            'connect': poll,
          };

      FakeServer server(List<Object> checks) {
        var i = 0;
        return FakeServer({
          'POST /api/plugins/trakt/call/panel': (_) => start({}),
          'POST /api/plugins/trakt/call/connect': (_) => {
                'poll': {'action': 'check', 'seconds': 2},
                'message': 'Gib diesen Code ein:',
                'code': 'AB12CD',
                'link': 'https://trakt.tv/activate',
              },
          'POST /api/plugins/trakt/call/check': (_) => checks[i++],
        });
      }

      testWidgets('the code and where to type it; asked again until it is done, then told', (tester) async {
        final s = server([
          {'poll': {'action': 'check', 'seconds': 1}, 'wait': 'Noch 9 Minuten'},
          {'message': 'Verbunden als lizzie.'},
        ]);
        await panel(tester, s, () async {
          await tester.tap(find.text('Verbinden'));
          await settle(tester);
          expect(find.text('AB12CD'), findsOneWidget);
          expect(find.text('Gib diesen Code ein:'), findsOneWidget);
          expect(find.text('Wartet, bis der Code eingegeben wurde …'), findsOneWidget);
          expect(find.descendant(of: find.byType(AlertDialog), matching: find.text('Verbinden')), findsOneWidget, reason: 'the button\'s label as title');
          await tester.tap(find.text('https://trakt.tv/activate'));
          await settle(tester);
          expect(launched, ['https://trakt.tv/activate']);
          await tester.pump(const Duration(seconds: 2));
          await settle(tester);
          expect(find.text('Noch 9 Minuten'), findsOneWidget);
          await tester.pump(const Duration(seconds: 2));
          await settle(tester);
          expect(find.byType(AlertDialog), findsNothing);
          expect(find.text('Verbunden als lizzie.'), findsOneWidget);
          expect(s.sent.where((x) => x.contains('/check')), hasLength(2));
          expect(s.sent.where((x) => x.contains('/panel')), hasLength(2), reason: 'the panel afterwards');
        });
      });

      testWidgets('a login that fails or runs out is told', (tester) async {
        final s = server([
          {'error': 'Code abgelaufen'},
          _fail('Trakt weg'),
        ]);
        await panel(tester, s, () async {
          await tester.tap(find.text('Verbinden'));
          await settle(tester);
          await tester.pump(const Duration(seconds: 2));
          await settle(tester);
          expect(find.byType(AlertDialog), findsNothing);
          expect(find.text('Code abgelaufen'), findsOneWidget);
          ScaffoldMessenger.of(tester.element(find.text('Verbinden'))).clearSnackBars();
          await settle(tester);
          await tester.tap(find.text('Verbinden'));
          await settle(tester);
          await tester.pump(const Duration(seconds: 2));
          await settle(tester);
          expect(find.byType(AlertDialog), findsNothing);
          expect(find.textContaining('Trakt weg'), findsOneWidget);
        });
      });

      testWidgets('cancelled: not asked again', (tester) async {
        final s = server([]);
        await panel(tester, s, () async {
          await tester.tap(find.text('Verbinden'));
          await settle(tester);
          await tester.tap(find.text('Abbrechen'));
          await settle(tester);
          await tester.pump(const Duration(seconds: 10));
          expect(s.sent.where((x) => x.contains('/check')), isEmpty);
        });
      });
    });
  });
}
