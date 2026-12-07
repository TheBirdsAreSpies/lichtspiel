import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/remote.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:lichtspiel/screens/playlists.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// More of screens/playlists.dart: a new playlist from the list, a list's picture and its page; a playlist
/// as posters (kept on the device), seen or not, a word of the title, a page that does not load, the next page or
/// a move or a removal refused, the menu's copy and deleting, playing all, shuffled or one title with the rest
/// after it; adding refused; a library's collections opened and asked for again, categories, a home page refused.

final _api = Api('http://nas:8484', 't');

Map<String, Object?> _mc(List<Object?> items, {int? total}) => {'MediaContainer': {'Metadata': items, 'totalSize': ?total}};

Map<String, Object?> _movie(int id, {int views = 0}) =>
    {'id': id, 'ratingKey': '$id', 'type': 'movie', 'title': 'Film $id', 'year': 2000 + id, 'duration': 6000000, 'viewCount': views, 'thumb': '/library/metadata/$id/thumb'};

final _mine = {'id': 1, 'title': 'Abend', 'kind': 'manual', 'editable': true, 'leafCount': 3, 'duration': 9000000, 'summary': 'Für lange Abende.'};

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    PlayerScreen.makePlayer = () => Player(platformPlayer: FakeMpv());
    PlayerScreen.debugNoVideo = true;
  });
  tearDown(() {
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
    RemotePlayer.stop();
  });

  /// The playlist 1 with [items]; [extra] answers more.
  FakeServer server(List<Map<String, Object?>> items, {Map<String, Object?> pl = const {}, Map<String, Object? Function(http.Request)> extra = const {}}) => FakeServer({
        '/playlists/1': (_) => _mc([{..._mine, ...pl}]),
        'GET /playlists/1/items': (r) {
          final q = r.url.queryParameters;
          final start = int.parse(q['start'] ?? '0'), size = int.parse(q['size'] ?? '100');
          var l = items.where((i) => q['watched'] == null || ((i['viewCount'] as int) > 0) == (q['watched'] == 'true'));
          if (q['q'] != null) l = l.where((i) => '${i['title']}'.contains(q['q']!));
          return _mc(l.skip(start).take(size).toList(), total: l.length);
        },
        '/playlists/1/filters': (_) => {'filters': []},
        ...extra,
      });

  Future<void> open(WidgetTester tester, FakeServer s) async {
    bigWindow(tester);
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: PlaylistScreen(api: _api, id: '1')));
      await settle(tester);
    });
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f, [int frames = 8]) => s.run(() async {
        await tester.tap(f);
        await settle(tester, frames);
      });

  Future<void> menu(WidgetTester tester, FakeServer s, String entry) async {
    await tap(tester, s, find.byType(PopupMenuButton<String>));
    await tap(tester, s, find.text(entry));
  }

  group('the list of playlists', () {
    testWidgets('a new playlist is made and opened; afterwards the list is asked for again', (tester) async {
      bigWindow(tester);
      final s = server([], extra: {
        'GET /playlists': (_) => _mc([
              {'id': 1, 'title': 'Abend', 'kind': 'manual', 'leafCount': 0, 'thumbs': ['/library/metadata/5/thumb']},
            ]),
        'POST /playlists': (_) => _mc([{'id': 1, 'title': 'Abend'}]),
      });
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: _api)));
        await settle(tester);
      });
      expect(find.byType(Image), findsOneWidget, reason: 'the first title\'s picture');
      await tap(tester, s, find.text('Neue Wiedergabeliste'));
      await tap(tester, s, find.text('Abbrechen'));
      expect(s.sent, isEmpty);
      await tap(tester, s, find.text('Neue Wiedergabeliste'));
      await s.run(() => tester.enterText(find.byType(TextField).last, 'Abend'));
      await tap(tester, s, find.text('OK'));
      expect(s.sent, ['POST /playlists {"title":"Abend","kind":"manual"}']);
      expect(find.byType(PlaylistScreen), findsOneWidget);
      final asked = s.asked.where((a) => a.startsWith('GET /playlists?')).length;
      await s.run(() async {
        await tester.pageBack();
        await settle(tester);
      });
      expect(s.asked.where((a) => a.startsWith('GET /playlists?')).length, asked + 1);
      // A tap on one opens it, and back asks again too.
      await tap(tester, s, find.text('Abend'));
      expect(find.byType(PlaylistScreen), findsOneWidget);
    });

    testWidgets('a new playlist the server refuses is said', (tester) async {
      bigWindow(tester);
      final s = FakeServer({'GET /playlists': (_) => _mc([]), 'POST /playlists': (_) => FakeServer.json({'error': 'Name schon vergeben'}, 409)});
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: _api)));
        await settle(tester);
      });
      await tap(tester, s, find.text('Neue Wiedergabeliste'));
      await s.run(() => tester.enterText(find.byType(TextField).last, 'Abend'));
      await tap(tester, s, find.text('OK'));
      expect(find.text('Name schon vergeben'), findsOneWidget);
      expect(find.byType(PlaylistScreen), findsNothing);
    });
  });

  group('a playlist', () {
    testWidgets('as posters, kept on the device; a poster opens its title', (tester) async {
      final s = server([_movie(1), _movie(2)]);
      await open(tester, s);
      expect(find.text('Für lange Abende.'), findsOneWidget);
      await tap(tester, s, find.byTooltip('Als Poster zeigen'));
      expect(find.byType(GridView), findsOneWidget);
      expect((await SharedPreferences.getInstance()).getString('playlistView'), 'grid');
      await s.run(() => tester.pumpWidget(const SizedBox()));
      await open(tester, s);
      expect(find.byType(GridView), findsOneWidget, reason: 'kept');
      await tap(tester, s, find.text('Film 2').last);
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '2');
      await s.run(() async {
        await tester.pageBack();
        await settle(tester);
      });
      await tap(tester, s, find.byTooltip('Als Liste zeigen'));
      expect(find.byType(GridView), findsNothing);
      expect((await SharedPreferences.getInstance()).getString('playlistView'), 'list');
    });

    testWidgets('seen or not, and a word of the title, are asked of the server; nothing left says so', (tester) async {
      final s = server([_movie(1, views: 1), _movie(2)]);
      await open(tester, s);
      await tap(tester, s, find.text('Nicht gesehen'));
      expect(s.asked.last, contains('watched=false'));
      expect(find.text('Film 1'), findsNothing);
      expect(find.text('Film 2'), findsOneWidget);
      expect(find.byTooltip('Nach oben'), findsNothing, reason: 'not reordered while filtered');
      await s.run(() async {
        await tester.enterText(find.byType(TextField), 'xyz');
        await tester.pump(const Duration(milliseconds: 300));
        await settle(tester);
      });
      expect(s.asked.last, contains('q=xyz'));
      expect(find.text('Aktuell passt nichts zu diesen Regeln.'), findsOneWidget);
    });

    testWidgets('a playlist that does not load says why', (tester) async {
      final s = server([], extra: {'/playlists/1': (_) => FakeServer.json({'error': 'Gibt es nicht mehr'}, 404)});
      await open(tester, s);
      expect(find.text('Gibt es nicht mehr'), findsOneWidget);
    });

    testWidgets('the next page, a move or a removal the server refuses is said', (tester) async {
      var page2 = false;
      final items = [for (var i = 1; i <= 120; i++) _movie(i)];
      final s = server(items, extra: {
        'GET /playlists/1/items': (r) {
          final start = int.parse(r.url.queryParameters['start'] ?? '0');
          if (start > 0) {
            page2 = true;
            return FakeServer.json({'error': 'Zeitüberschreitung'}, 504);
          }
          return _mc(items.take(100).toList(), total: 120);
        },
        'PUT /playlists/1/items/1/move': (_) => FakeServer.json({'error': 'Gesperrt'}, 423),
        'DELETE /playlists/1/items/1': (_) => FakeServer.json({'error': 'Nicht erlaubt'}, 403),
      });
      bigWindow(tester, size: const Size(1280, 9000));
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistScreen(api: _api, id: '1')));
        await settle(tester);
      });
      expect(page2, isTrue);
      expect(find.text('Zeitüberschreitung'), findsOneWidget);
      ScaffoldMessenger.of(tester.element(find.text('Film 1'))).clearSnackBars();
      await tap(tester, s, find.byTooltip('Nach unten').first);
      expect(find.text('Gesperrt'), findsOneWidget);
      ScaffoldMessenger.of(tester.element(find.text('Film 1'))).clearSnackBars();
      await tap(tester, s, find.byTooltip('Entfernen').first);
      await tap(tester, s, find.text('Ja'));
      expect(find.text('Nicht erlaubt'), findsOneWidget);
    });

    testWidgets('the menu: a smart one copied opens the copy; deleting closes the page; a change refused is said', (tester) async {
      final s = server([_movie(1)], pl: {'kind': 'smart', 'smart': true, 'editable': false}, extra: {
        'POST /playlists/1/copy': (_) => {'id': 2},
        '/playlists/2': (_) => _mc([{..._mine, 'id': 2, 'title': 'Abend (Kopie)'}]),
        'GET /playlists/2/items': (_) => _mc([], total: 0),
      });
      await open(tester, s);
      await menu(tester, s, 'Als normale Wiedergabeliste speichern');
      expect(find.text('Abend (Kopie)'), findsOneWidget);
      await s.run(() => tester.pumpWidget(const SizedBox()));

      final d = server([_movie(1)], extra: {
        'DELETE /playlists/1': (_) => {},
        'PUT /playlists/1': (_) => FakeServer.json({'error': 'Nur lesen'}, 403),
      });
      bigWindow(tester);
      await d.run(() async {
        await tester.pumpWidget(MaterialApp(home: Builder(builder: (c) => TextButton(onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => PlaylistScreen(api: _api, id: '1'))), child: const Text('los')))));
        await tester.tap(find.text('los'));
        await settle(tester);
      });
      await menu(tester, d, 'Auf der Startseite zeigen');
      expect(find.text('Nur lesen'), findsOneWidget);
      await menu(tester, d, 'Löschen');
      await tap(tester, d, find.text('Ja'), 20);
      expect(d.sent.last, 'DELETE /playlists/1');
      expect(find.byType(PlaylistScreen), findsNothing);
    });

    testWidgets('play all, shuffled, or one title with the rest after it', (tester) async {
      final s = server([_movie(1), _movie(2), _movie(3)]);
      await open(tester, s);
      await tap(tester, s, find.text('Alle abspielen'));
      var p = tester.widget<PlayerScreen>(find.byType(PlayerScreen));
      expect(p.item['ratingKey'], '1');
      expect(p.queue.map((e) => e['ratingKey']), ['2', '3']);
      await s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 20);
      });
      await tap(tester, s, find.text('Zufällig'));
      p = tester.widget<PlayerScreen>(find.byType(PlayerScreen));
      expect([p.item, ...p.queue].map((e) => e['ratingKey']).toSet(), {'1', '2', '3'});
      await s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 20);
      });
      await tap(tester, s, find.byTooltip('Abspielen').at(1));
      p = tester.widget<PlayerScreen>(find.byType(PlayerScreen));
      expect(p.item['ratingKey'], '2');
      expect(p.queue.map((e) => e['ratingKey']), ['3']);
      await s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 20);
        await tester.pumpWidget(const SizedBox());
      });
    });

    testWidgets('a title in the list opens its page; "Something short" asks how long', (tester) async {
      final s = server([_movie(1)]);
      await open(tester, s);
      await tap(tester, s, find.text('Etwas Kurzes'));
      expect(find.byType(Dialog), findsOneWidget);
      await s.run(() async {
        Navigator.of(tester.element(find.byType(Dialog))).pop();
        await settle(tester);
      });
      await tap(tester, s, find.text('Film 1'));
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '1');
    });
  });

  testWidgets('adding to a playlist the server refuses is said', (tester) async {
    final s = FakeServer({
      '/playlists': (_) => _mc([{'id': 2, 'title': 'Krimis', 'kind': 'manual'}]),
      'POST /playlists/2/items': (_) => FakeServer.json({'error': 'Voll'}, 400),
    });
    await s.run(() async {
      await tester.pumpWidget(launcher((c) => addToPlaylistDialog(c, _api, '5')));
      await tester.tap(find.text('los'));
      await settle(tester, 3);
      await tester.tap(find.text('Krimis'));
      await settle(tester, 3);
    });
    expect(find.text('Voll'), findsOneWidget);
  });

  group('a library\'s collections and categories', () {
    final section = {'key': '3', 'title': 'Filme', 'type': 'movie'};

    testWidgets('a collection opens the library filtered by it; back, the tiles are asked for again', (tester) async {
      bigWindow(tester);
      final s = FakeServer({'/library/sections/3/collections': (_) => _mc([{'title': 'Alien', 'childCount': 4, 'thumb': '/c/1'}]), '/api/me': (_) => {'prefs': {}}});
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: _api, section: section, kind: 'collections')));
        await settle(tester);
      });
      await tap(tester, s, find.text('Alien'));
      expect(tester.widget<LibraryScreen>(find.byType(LibraryScreen)).collection, 'Alien');
      final before = s.asked.where((a) => a == 'GET /library/sections/3/collections').length;
      await s.run(() async {
        await tester.pageBack();
        await settle(tester);
      });
      expect(s.asked.where((a) => a == 'GET /library/sections/3/collections'), hasLength(before + 1));
    });

    testWidgets('a category opens the library by its genre; each counts its titles', (tester) async {
      bigWindow(tester);
      final s = FakeServer({'/library/sections/3/categories': (_) => _mc([{'title': 'Krimi', 'childCount': 1}, {'title': 'Drama', 'childCount': 7, 'art': '/a/7'}])});
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: _api, section: section, kind: 'categories')));
        await settle(tester);
      });
      expect(find.text('1 Eintrag'), findsOneWidget);
      expect(find.text('7 Einträge'), findsOneWidget);
      await tap(tester, s, find.text('Krimi'));
      expect(tester.widget<LibraryScreen>(find.byType(LibraryScreen)).initialFilters, {'genre': 'Krimi'});
      await s.run(() async {
        await tester.pageBack();
        await settle(tester);
      });
      expect(s.asked.where((a) => a == 'GET /library/sections/3/categories'), hasLength(1));
    });

    testWidgets('putting one on the home page refused is said', (tester) async {
      bigWindow(tester);
      final s = FakeServer({
        '/library/sections/3/collections': (_) => _mc([{'title': 'Bond', 'childCount': 25}]),
        '/api/me': (_) => {'prefs': {}},
        'PUT /library/sections/3/collections/home': (_) => FakeServer.json({'error': 'Nur für den Besitzer'}, 403),
      });
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: _api, section: section, kind: 'collections')));
        await settle(tester);
        await tester.longPress(find.text('Bond'));
        await settle(tester, 3);
        await tester.tap(find.text('Auf der Startseite zeigen'));
        await settle(tester, 3);
      });
      expect(find.text('Nur für den Besitzer'), findsOneWidget);
    });
  });
}
