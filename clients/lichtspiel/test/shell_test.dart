import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/downloads.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:lichtspiel/screens/shell.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// The frame around the main screens (screens/shell.dart): the rail on a computer in the person's order with
/// what is unpinned under "Mehr" and editing that order, the bar on a phone with all libraries in one list,
/// "Mehr" with what only some may see, signing out, and back going to the start page first.

final _api = Api('http://nas:8484', 't');
const _computer = Size(1280, 900), _phone = Size(400, 860);

FakeServer _server({Map<String, dynamic> me = const {'admin': false}, List<Map<String, dynamic>>? sections, List<Map<String, dynamic>> panels = const [], Object? Function(dynamic)? sectionsAnswer}) =>
    FakeServer({
      '/api/me': (_) => me,
      '/library/sections': (_) => {
            'MediaContainer': {
              'Directory': sections ??
                  [
                    {'key': '1', 'type': 'movie', 'title': 'Filme', 'count': 120},
                    {'key': '2', 'type': 'show', 'title': 'Serien', 'count': 30},
                    {'key': '3', 'type': 'artist', 'title': 'Musik', 'count': 7},
                    {'key': '4', 'type': 'photo', 'title': 'Fotos'},
                  ],
            },
          },
      '/api/plugins/panels': (_) => {'panels': panels},
    });

Future<void> _shell(WidgetTester tester, FakeServer server, Size size, {VoidCallback? onSignOut}) async {
  bigWindow(tester, size: size);
  await server.run(() async {
    await tester.pumpWidget(MaterialApp(home: AppShell(api: _api, onSignOut: onSignOut ?? () {})));
    await settle(tester);
  });
  // (Gone again at the end: its waits for "Play on …" and invitations stop with it.)
  addTearDown(() => server.run(() => tester.pumpWidget(const SizedBox())));
}

Finder _rail(String s) => find.descendant(of: find.byType(NavigationRail), matching: find.text(s));

Future<void> _tap(WidgetTester tester, FakeServer server, Finder f, [int frames = 6]) => server.run(() async {
      await tester.tap(f);
      await settle(tester, frames);
    });

void main() {
  setUp(() => SharedPreferences.setMockInitialValues({}));
  tearDown(() {
    DownloadRights.allowed = false;
    DownloadRights.convert = false;
  });

  testWidgets('a computer: the rail in the person\'s order, a plugin\'s page in it, what is unpinned under "Mehr"', (tester) async {
    final server = _server(
      me: {
        'admin': false,
        'sidebar': {'order': ['stats', 's2', 's1'], 'hidden': ['s3', 'playlists']},
      },
      panels: [
        {'id': 'wrapped', 'name': 'Jahresrückblick', 'sidebar': true},
        {'id': 'other', 'name': 'Nur ein Panel'},
      ],
    );
    await _shell(tester, server, _computer);
    expect(_rail('Musik'), findsNothing);
    expect(_rail('Wiedergabelisten'), findsNothing);
    expect(_rail('Jahresrückblick'), findsOneWidget);
    expect(_rail('Nur ein Panel'), findsNothing, reason: 'only a plugin placed in the menu');
    double top(String s) => tester.getTopLeft(_rail(s)).dy;
    // Start and Watchlist first, then the person's order, the rest after it.
    expect(top('Startseite') < top('Watchlist'), isTrue);
    expect(top('Watchlist') < top('Statistik'), isTrue);
    expect(top('Statistik') < top('Serien'), isTrue);
    expect(top('Serien') < top('Filme'), isTrue);
    expect(top('Filme') < top('Fotos'), isTrue);
    // "Mehr": the unpinned ones, and a way to edit the menu; a library there opens as a page.
    await _tap(tester, server, _rail('Mehr'));
    expect(find.text('Musik'), findsOneWidget);
    expect(find.text('Wiedergabelisten'), findsOneWidget);
    expect(find.text('Menüband bearbeiten'), findsOneWidget);
    expect(find.text('Statistik'), findsOneWidget, reason: 'in the rail, not again under "Mehr"');
    await _tap(tester, server, find.text('Musik'));
    expect(find.byType(LibraryScreen), findsOneWidget);
  });

  testWidgets('a library chosen in the rail opens in the frame; back from there goes to the start page first', (tester) async {
    final server = _server();
    await _shell(tester, server, _computer);
    await _tap(tester, server, _rail('Serien'));
    final lib = tester.widget<LibraryScreen>(find.byType(LibraryScreen));
    expect(lib.section['title'], 'Serien');
    await server.run(() async {
      await tester.binding.handlePopRoute();
      await settle(tester);
    });
    expect(tester.widget<NavigationRail>(find.byType(NavigationRail)).selectedIndex, 0);
    expect(find.byType(AppShell), findsOneWidget, reason: 'still in the app');
  });

  testWidgets('editing the menu: unpinning, pinning all again, each change kept on the server', (tester) async {
    final server = _server();
    await _shell(tester, server, _computer);
    await _tap(tester, server, _rail('Mehr'));
    await _tap(tester, server, find.text('Menüband bearbeiten'));
    expect(find.text('NICHT ANGEHEFTET'), findsNothing);
    await _tap(tester, server, find.descendant(of: find.widgetWithText(ListTile, 'Serien'), matching: find.byTooltip('Ablösen')));
    expect(server.sent.last, 'PUT /api/me/sidebar {"order":["s1","s3","s4","playlists","stats","s2"],"hidden":["s2"]}');
    expect(find.text('NICHT ANGEHEFTET'), findsOneWidget);
    await _tap(tester, server, find.byTooltip('Anheften'));
    expect(server.sent.last, 'PUT /api/me/sidebar {"order":["s1","s3","s4","playlists","stats","s2"],"hidden":[]}');
    await _tap(tester, server, find.descendant(of: find.widgetWithText(ListTile, 'Filme'), matching: find.byTooltip('Ablösen')));
    await _tap(tester, server, find.descendant(of: find.widgetWithText(ListTile, 'Musik'), matching: find.byTooltip('Ablösen')));
    await _tap(tester, server, find.text('Alle anheften'));
    expect(server.sent.last, 'PUT /api/me/sidebar {"order":["s4","playlists","stats","s2","s1","s3"],"hidden":[]}');
    expect(find.text('Alle anheften'), findsNothing);
    // Back in the frame: the rail in the new order.
    await server.run(() async {
      await tester.pageBack();
      await settle(tester);
    });
    expect(tester.getTopLeft(_rail('Fotos')).dy < tester.getTopLeft(_rail('Filme')).dy, isTrue);
  });

  testWidgets('a menu the server does not keep: said', (tester) async {
    final server = _server();
    server.routes['PUT /api/me/sidebar'] = (_) => FakeServer.json({'error': 'Nur lesen'}, 403);
    await _shell(tester, server, _computer);
    await _tap(tester, server, _rail('Mehr'));
    await _tap(tester, server, find.text('Menüband bearbeiten'));
    await _tap(tester, server, find.descendant(of: find.widgetWithText(ListTile, 'Serien'), matching: find.byTooltip('Ablösen')));
    expect(find.textContaining('Nur lesen'), findsOneWidget);
  });

  testWidgets('a phone: the bar, all libraries in one list with their counts and a plugin\'s page', (tester) async {
    final server = _server(panels: [
      {'id': 'wrapped', 'name': 'Jahresrückblick', 'sidebar': true, 'description': 'Dein Jahr in Zahlen'},
    ]);
    await _shell(tester, server, _phone);
    expect(find.byType(NavigationBar), findsOneWidget);
    await _tap(tester, server, find.text('Bibliotheken'));
    expect(find.text('120 Filme'), findsOneWidget);
    expect(find.text('30 Serien'), findsOneWidget);
    expect(find.text('7 Künstler'), findsOneWidget);
    expect(find.text('Jahresrückblick'), findsOneWidget);
    expect(find.text('Dein Jahr in Zahlen'), findsOneWidget);
    await _tap(tester, server, find.text('Filme'));
    expect(find.byType(LibraryScreen), findsOneWidget);
  });

  testWidgets('a phone: no library yet, or the list failing and tried again', (tester) async {
    var fail = true;
    final server = _server(sections: const []);
    await _shell(tester, server, _phone);
    await _tap(tester, server, find.text('Bibliotheken'));
    expect(find.text('Noch keine Bibliothek, die du sehen darfst.'), findsOneWidget);

    final failing = FakeServer({
      '/api/me': (_) => {'admin': false},
      '/library/sections': (_) => fail ? FakeServer.json({'error': 'weg'}, 500) : {'MediaContainer': {'Directory': [{'key': '1', 'type': 'movie', 'title': 'Filme'}]}},
    });
    await failing.run(() => tester.pumpWidget(const SizedBox()));
    await _shell(tester, failing, _phone);
    await _tap(tester, failing, find.text('Bibliotheken'));
    fail = false;
    await _tap(tester, failing, find.text('Erneut versuchen'), 10);
    expect(find.text('Filme'), findsOneWidget);
  });

  testWidgets('"Mehr" on a phone: the statistics there; downloads and the dashboard only for who may', (tester) async {
    var server = _server();
    await _shell(tester, server, _phone);
    await _tap(tester, server, find.text('Mehr'));
    expect(find.text('Statistik'), findsOneWidget);
    expect(find.text('Downloads'), findsNothing);
    expect(find.text('Dashboard'), findsNothing);
    expect(find.text('Menüband bearbeiten'), findsNothing, reason: 'the bar of a phone is fixed');

    server = _server(me: {'admin': true, 'can_download': true});
    await server.run(() => tester.pumpWidget(const SizedBox()));
    await _shell(tester, server, _phone);
    expect(DownloadRights.allowed, isTrue);
    expect(DownloadRights.convert, isTrue);
    await _tap(tester, server, find.text('Mehr'));
    expect(find.text('Downloads'), findsOneWidget);
    expect(find.text('Dashboard'), findsOneWidget);
  });

  testWidgets('signing out asks first; only "Abmelden" signs out', (tester) async {
    var out = 0;
    final server = _server();
    await _shell(tester, server, _phone, onSignOut: () => out++);
    await _tap(tester, server, find.text('Mehr'));
    await _tap(tester, server, find.text('Abmelden'));
    expect(find.text('Abmelden?'), findsOneWidget);
    expect(find.text('Du meldest dich auf diesem Gerät von nas ab.'), findsOneWidget);
    await _tap(tester, server, find.text('Abbrechen'));
    expect(out, 0);
    await _tap(tester, server, find.text('Abmelden'));
    await _tap(tester, server, find.widgetWithText(FilledButton, 'Abmelden'));
    expect(out, 1);
  });

  test('each kind of library has its icon', () {
    expect(sectionIcon('show'), Icons.tv);
    expect(sectionIcon('movie'), Icons.movie_outlined);
    expect(sectionIcon('music'), Icons.library_music_outlined);
    expect(sectionIcon('artist'), Icons.library_music_outlined);
    expect(sectionIcon('photo'), Icons.photo_library_outlined);
    expect(sectionIcon(null), Icons.video_library_outlined);
  });
}
