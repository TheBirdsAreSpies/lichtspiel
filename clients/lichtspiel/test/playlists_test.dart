import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/playlists.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// Playlists: the list with what each one is, kept choices, a playlist's titles a page at a time, moving and
/// removing only in a regular one that is yours (and only after asking), the menu's changes, "Add to a
/// playlist" (also into a collection for the owner), the shuffle and a library's collections and categories.

Map<String, Object?> _mc(List<Object?> items, {int? total}) => {'MediaContainer': {'Metadata': items, 'totalSize': ?total}};

Map<String, Object?> _episode(int id, {String show = 'Dark', int? showKey}) =>
    {'id': id, 'ratingKey': '$id', 'type': 'episode', 'title': 'Folge $id', 'grandparentTitle': show, 'grandparentRatingKey': '${showKey ?? show.hashCode}', 'parentIndex': 1, 'index': id, 'duration': 3000000};

/// The texts come in reading order: line by line, left to right.
bool _inOrder(WidgetTester tester, List<String> texts) {
  final at = [for (final t in texts) tester.getTopLeft(find.text(t))];
  for (var i = 1; i < at.length; i++) {
    final a = at[i - 1], b = at[i];
    if (b.dy < a.dy || (b.dy == a.dy && b.dx <= a.dx)) return false;
  }
  return true;
}

void main() {
  final api = Api('http://nas:8484', 't');
  setUp(() => SharedPreferences.setMockInitialValues({}));

  // A server that refuses everything, e.g. while it restarts.
  MockClient refusing() => MockClient((_) async => http.Response('{"error":"Server startet neu"}', 503));

  Future<void> tapAndSee(WidgetTester tester, Future<void> Function(BuildContext) action) async {
    await http.runWithClient(() async {
      await tester.pumpWidget(launcher(action));
      await tester.tap(find.text('los'));
      await tester.pump();
      await tester.pump();
    }, refusing);
    expect(find.text('Server startet neu'), findsOneWidget);
  }

  testWidgets('playing a playlist the server refuses says why', (tester) => tapAndSee(tester, (c) => playPlaylist(c, api, '1')));

  testWidgets('"add to playlist" says why when the list cannot be loaded', (tester) => tapAndSee(tester, (c) => addToPlaylistDialog(c, api, '5')));

  testWidgets('playing an empty playlist says it is empty and opens no player', (tester) async {
    final server = FakeServer({'/playlists/1/items': (_) => _mc([])});
    await server.run(() async {
      await tester.pumpWidget(launcher((c) => playPlaylist(c, api, '1')));
      await tester.tap(find.text('los'));
      await settle(tester, 3);
    });
    expect(find.text('Diese Wiedergabeliste ist leer'), findsOneWidget);
    expect(find.text('los'), findsOneWidget);
  });

  test('the shuffle keeps one show from coming twice in a row while others are left', () {
    for (var round = 0; round < 50; round++) {
      final items = [for (var i = 0; i < 4; i++) _episode(i, show: 'A'), for (var i = 4; i < 7; i++) _episode(i, show: 'B'), _episode(7, show: 'C')];
      final out = smartShuffle(items);
      expect(out.map((e) => e['id']).toSet(), {for (var i = 0; i < 8; i++) i}, reason: 'every title once');
      // A, B, C: 4 + 3 + 1, so at most the last two can be the same show.
      for (var i = 1; i < out.length - 1; i++) {
        final left = out.sublist(i).map((e) => e['grandparentTitle']).toSet();
        if (left.length > 1) expect(out[i]['grandparentTitle'], isNot(out[i - 1]['grandparentTitle']), reason: '$round: ${out.map((e) => e['grandparentTitle'])}');
      }
    }
    expect(smartShuffle([]), isEmpty);
  });

  group('the list of playlists', () {
    final lists = [
      {'id': 1, 'title': 'Abend', 'kind': 'manual', 'leafCount': 3, 'duration': 5400000, 'shared': true, 'pinned': true},
      {'id': 2, 'title': 'Ungesehen', 'kind': 'smart', 'leafCount': 0, 'duration': 0},
      {'id': 3, 'title': 'Watchlist', 'kind': 'default', 'leafCount': 1, 'duration': 600000, 'shared': true},
    ];

    testWidgets('each says what it is, how long, shared and on the home page; only a full one has a play button', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/playlists': (_) => _mc(lists)});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: api)));
        await settle(tester);
      });
      expect(find.text('normal · 3 Einträge · 1 Std. 30 Min. · geteilt · auf der Startseite'), findsOneWidget);
      expect(find.text('intelligent · 0 Einträge'), findsOneWidget);
      // The default list is everyone's own: "shared" says nothing there.
      expect(find.text('Standard · 1 Einträge · 10 Min.'), findsOneWidget);
      expect(find.byTooltip('Abspielen'), findsNWidgets(2));
      expect(server.asked.first, 'GET /playlists?sort=pinned%3Adesc%2Ctitle');
    });

    testWidgets('a kind picked is asked for and kept on the device; a library asks only for its own', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/playlists': (_) => _mc(lists)});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: api, section: '4')));
        await settle(tester);
        await tester.tap(find.text('Alle Arten'));
        await settle(tester, 12);
        await tester.tap(find.widgetWithText(CheckedPopupMenuItem<String>, 'Intelligent'));
        await settle(tester);
      });
      expect(server.asked.last, 'GET /playlists?kind=smart&section=4&sort=pinned%3Adesc%2Ctitle');
      final kept = (await SharedPreferences.getInstance()).getStringList('playlists:4');
      expect(kept, ['smart', '', 'pinned:desc,title']);

      // Opened again, the choice is back (and a choice the app no longer knows is left out).
      SharedPreferences.setMockInitialValues({'playlists:4': ['manual', 'nobody', 'title:desc']});
      server.asked.clear();
      await server.run(() async {
        await tester.pumpWidget(const SizedBox());
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: api, section: '4')));
        await settle(tester);
      });
      expect(server.asked.first, 'GET /playlists?kind=manual&section=4&sort=title%3Adesc');
    });

    testWidgets('none left by the choice, or the server refusing, is said', (tester) async {
      bigWindow(tester);
      await FakeServer({'/playlists': (_) => _mc([])}).run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: api)));
        await settle(tester);
      });
      expect(find.text('Keine passenden Wiedergabelisten.'), findsOneWidget);
      await FakeServer({'/playlists': (_) => FakeServer.json({'error': 'Server startet neu'}, 503)}).run(() async {
        await tester.pumpWidget(const SizedBox());
        await tester.pumpWidget(MaterialApp(home: PlaylistsScreen(api: api)));
        await settle(tester);
      });
      expect(find.text('Server startet neu'), findsOneWidget);
    });
  });

  group('a playlist', () {
    Map<String, Object? Function(http.Request)> playlist(Map<String, Object?> pl, List<Map<String, Object?>> items) => {
          '/playlists/1': (_) => _mc([pl]),
          'GET /playlists/1/items': (r) {
            final start = int.parse(r.url.queryParameters['start'] ?? '0'), size = int.parse(r.url.queryParameters['size'] ?? '100');
            return _mc(items.skip(start).take(size).toList(), total: items.length);
          },
          '/playlists/1/filters': (_) => {'filters': []},
        };
    final mine = {'id': 1, 'title': 'Abend', 'kind': 'manual', 'editable': true, 'leafCount': 3, 'duration': 9000000};

    Future<FakeServer> open(WidgetTester tester, Map<String, Object?> pl, List<Map<String, Object?>> items) async {
      bigWindow(tester);
      final server = FakeServer(playlist(pl, items));
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: PlaylistScreen(api: api, id: '1')));
        await settle(tester);
      });
      return server;
    }

    testWidgets('its titles are named by show, season and episode, a watched one says so', (tester) async {
      await open(tester, mine, [
        _episode(11)..['viewCount'] = 2,
        {'id': 12, 'ratingKey': '12', 'type': 'movie', 'title': 'Heat', 'year': 1995, 'duration': 10200000},
        {'id': 13, 'ratingKey': '13', 'type': 'track', 'title': 'Song', 'grandparentTitle': 'Band'},
      ]);
      expect(find.text('Dark · S1E11 Folge 11'), findsOneWidget);
      expect(find.text('50 Min. · ✓ gesehen'), findsOneWidget);
      expect(find.text('Heat'), findsOneWidget);
      expect(find.text('1995 · 2 Std. 50 Min.'), findsOneWidget);
      expect(find.text('Band · Song'), findsOneWidget);
      expect(find.text('3 von 3 Einträgen · 2 Std. 30 Min.'), findsOneWidget);
    });

    testWidgets('moving a title up puts it after the one before its neighbour (0: first)', (tester) async {
      final server = await open(tester, mine, [_episode(11), _episode(12), _episode(13)]);
      await server.run(() async {
        await tester.tap(find.byTooltip('Nach oben').at(2));
        await settle(tester, 3);
        await tester.tap(find.byTooltip('Nach oben').at(1));
        await settle(tester, 3);
        await tester.tap(find.byTooltip('Nach unten').at(0));
        await settle(tester, 3);
        // The first one up and the last one down go nowhere.
        await tester.tap(find.byTooltip('Nach oben').at(0));
        await tester.tap(find.byTooltip('Nach unten').at(2));
        await settle(tester, 3);
      });
      expect(server.sent, ['PUT /playlists/1/items/13/move?after=11', 'PUT /playlists/1/items/12/move?after=0', 'PUT /playlists/1/items/11/move?after=12']);
    });

    testWidgets('removing a title asks first; "Cancel" keeps it', (tester) async {
      final server = await open(tester, mine, [_episode(11), _episode(12)]);
      await server.run(() async {
        await tester.tap(find.byTooltip('Entfernen').first);
        await settle(tester, 3);
        expect(find.text('„Folge 11“ aus dieser Wiedergabeliste entfernen?'), findsOneWidget);
        await tester.tap(find.text('Abbrechen'));
        await settle(tester, 3);
        expect(server.sent, isEmpty);
        await tester.tap(find.byTooltip('Entfernen').last);
        await settle(tester, 3);
        await tester.tap(find.text('Ja'));
        await settle(tester, 3);
      });
      expect(server.sent, ['DELETE /playlists/1/items/12']);
    });

    testWidgets("someone else's, a smart one, or a filtered one cannot be reordered", (tester) async {
      await open(tester, {...mine, 'editable': false}, [_episode(11), _episode(12)]);
      expect(find.byTooltip('Nach oben'), findsNothing);
      expect(find.byTooltip('Entfernen'), findsNothing);
      await tester.pumpWidget(const SizedBox());
      await open(tester, {...mine, 'kind': 'smart', 'smart': true}, [_episode(11), _episode(12)]);
      expect(find.byTooltip('Nach oben'), findsNothing);
      expect(find.byTooltip('Entfernen'), findsNothing);
      await tester.pumpWidget(const SizedBox());

      final server = await open(tester, mine, [_episode(11), _episode(12)]);
      await server.run(() async {
        await tester.tap(find.text('Nicht gesehen'));
        await settle(tester);
      });
      expect(server.asked.last, 'GET /playlists/1/items?watched=false&start=0&size=100');
      expect(find.byTooltip('Nach oben'), findsNothing, reason: 'moving among some of the titles would put them anywhere');
      expect(find.byTooltip('Entfernen'), findsNWidgets(2));
    });

    testWidgets('an empty one says how to fill it; a smart one that something filters out says that', (tester) async {
      await open(tester, mine, []);
      expect(find.text('Leer. Öffne einen Film oder eine Folge und wähle „Zur Wiedergabeliste“.'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await open(tester, {...mine, 'kind': 'smart', 'smart': true}, []);
      expect(find.text('Aktuell passt nichts zu diesen Regeln.'), findsOneWidget);
    });

    testWidgets('a long one comes a page at a time as it is scrolled', (tester) async {
      final server = await open(tester, mine, [for (var i = 1; i <= 150; i++) _episode(i)]);
      expect(server.asked.where((a) => a.startsWith('GET /playlists/1/items')), ['GET /playlists/1/items?start=0&size=100']);
      await server.run(() async {
        await tester.drag(find.byType(ListView), const Offset(0, -6000));
        await settle(tester);
      });
      expect(server.asked.where((a) => a.startsWith('GET /playlists/1/items')).last, 'GET /playlists/1/items?start=100&size=100');
      await server.run(() async {
        await tester.drag(find.byType(ListView), const Offset(0, -6000));
        await settle(tester);
      });
      expect(find.text('Dark · S1E150 Folge 150'), findsOneWidget);
      expect(server.asked.where((a) => a.contains('start=')).length, 2, reason: 'no third page: all 150 are there');
    });

    testWidgets('the menu renames, pins and shares; deleting asks and closes the page', (tester) async {
      final server = await open(tester, mine, [_episode(11)]);
      Future<void> pick(String entry) async {
        await tester.tap(find.byType(PopupMenuButton<String>));
        await settle(tester, 8);
        await tester.tap(find.text(entry));
        await settle(tester, 8);
      }

      await server.run(() async {
        await pick('Umbenennen');
        await tester.enterText(find.byType(TextField).last, ' Spätabend ');
        await tester.tap(find.text('OK'));
        await settle(tester, 3);
        await pick('Auf der Startseite zeigen');
        await pick('Mit allen teilen');
        await pick('Löschen');
        expect(find.text('Die Wiedergabeliste „Abend“ löschen?'), findsOneWidget);
        await tester.tap(find.text('Abbrechen'));
        await settle(tester, 3);
      });
      expect(server.sent, ['PUT /playlists/1 {"title":"Spätabend"}', 'PUT /playlists/1 {"pinned":true}', 'PUT /playlists/1 {"shared":true}']);
    });

    testWidgets("a smart one can be kept as a regular one, the default one can be neither shared nor deleted", (tester) async {
      await open(tester, {...mine, 'kind': 'smart', 'smart': true, 'editable': false}, [_episode(11)]);
      await tester.tap(find.byType(PopupMenuButton<String>));
      await settle(tester, 3);
      expect(find.text('Als normale Wiedergabeliste speichern'), findsOneWidget);
      expect(find.text('Regeln bearbeiten'), findsNothing);
      expect(find.text('Umbenennen'), findsNothing);
      await tester.pumpWidget(const SizedBox());

      await open(tester, {...mine, 'kind': 'default', 'default': true, 'pinned': true}, [_episode(11)]);
      await tester.tap(find.byType(PopupMenuButton<String>));
      await settle(tester, 3);
      expect(find.text('Von der Startseite entfernen'), findsOneWidget);
      expect(find.text('Mit allen teilen'), findsNothing);
      expect(find.text('Löschen'), findsNothing);
    });
  });

  group('"Add to a playlist"', () {
    final lists = [
      {'id': 1, 'title': 'Abend', 'kind': 'manual'},
      {'id': 2, 'title': 'Krimis', 'kind': 'manual'},
    ];

    Future<FakeServer> pick(WidgetTester tester, String entry, {int added = 1, Map<String, dynamic>? item, String? name}) async {
      final server = FakeServer({
        '/playlists': (_) => _mc(lists),
        'POST /playlists/2/items': (_) => {'added': added},
        'POST /playlists': (_) => _mc([{'id': 9, 'title': name}]),
        '/library/metadata/5': (_) => _mc([{'ratingKey': '5', 'extra': {'collections': ['Mann']}}]),
        '/library/sections/3/collections': (_) => _mc([{'title': 'Mann'}, {'title': 'Neo-Noir'}]),
      });
      await server.run(() async {
        await tester.pumpWidget(launcher((c) => addToPlaylistDialog(c, api, '5', item: item)));
        await tester.tap(find.text('los'));
        await settle(tester, 3);
        await tester.tap(find.text(entry));
        await settle(tester, 3);
        if (name != null) {
          await tester.enterText(find.byType(TextField), name);
          await tester.tap(find.text('OK'));
          await settle(tester, 3);
        }
      });
      return server;
    }

    testWidgets('a playlist picked gets the title, and says so (or that it is in there already)', (tester) async {
      var server = await pick(tester, 'Krimis');
      expect(server.sent, ['POST /playlists/2/items {"ids":["5"]}']);
      expect(find.text('Zu „Krimis“ hinzugefügt'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      server = await pick(tester, 'Krimis', added: 0);
      expect(find.text('Schon in dieser Wiedergabeliste'), findsOneWidget);
    });

    testWidgets('a new playlist is made with the title in it', (tester) async {
      final server = await pick(tester, 'Neue Wiedergabeliste …', name: 'Neu');
      expect(server.sent, ['POST /playlists {"title":"Neu","kind":"manual","ids":["5"]}']);
      expect(find.text('Zu „Neu“ hinzugefügt'), findsOneWidget);
    });

    testWidgets('the owner can put a movie into a collection of its library, not into one it is in already', (tester) async {
      Poster.admin = true;
      addTearDown(() => Poster.admin = false);
      final movie = {'ratingKey': '5', 'type': 'movie', 'librarySectionID': 3};
      var server = await pick(tester, 'Sammlung: Neo-Noir', item: movie);
      expect(find.text('Sammlung: Mann'), findsNothing);
      expect(server.sent, ['PUT /library/metadata/5 {"collections":["Mann","Neo-Noir"]}']);
      expect(find.text('Zu „Neo-Noir“ hinzugefügt'), findsOneWidget);

      await tester.pumpWidget(const SizedBox());
      server = await pick(tester, 'Neue Sammlung …', item: movie, name: 'Heist');
      expect(server.sent, ['PUT /library/metadata/5 {"collections":["Mann","Heist"]}']);
    });

    testWidgets('someone else sees no collections', (tester) async {
      await FakeServer({'/playlists': (_) => _mc(lists)}).run(() async {
        await tester.pumpWidget(launcher((c) => addToPlaylistDialog(c, api, '5', item: {'type': 'movie', 'librarySectionID': 3})));
        await tester.tap(find.text('los'));
        await settle(tester, 3);
      });
      expect(find.text('Krimis'), findsOneWidget);
      expect(find.text('Neue Sammlung …'), findsNothing);
    });
  });

  group("a library's collections and categories", () {
    final section = {'key': '3', 'title': 'Filme', 'type': 'movie'};
    final cols = [
      {'title': 'Alien', 'childCount': 4, 'viewedLeafCount': 4},
      {'title': 'Mann', 'childCount': 5, 'viewedLeafCount': 2, 'onHome': true},
      {'title': 'Bond', 'childCount': 25},
      {'title': 'IMDb Top 250', 'childCount': 250, 'viewedLeafCount': 1, 'smart': true},
    ];

    testWidgets('each says how much of it was seen; the ones from lists come first under their own heading', (tester) async {
      bigWindow(tester);
      await FakeServer({'/library/sections/3/collections': (_) => _mc(cols), '/api/me': (_) => {'prefs': {}}}).run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: api, section: section, kind: 'collections')));
        await settle(tester);
      });
      expect(find.text('Alle gesehen'), findsOneWidget);
      expect(find.text('2 von 5 gesehen'), findsOneWidget);
      expect(find.text('25 Einträge'), findsOneWidget);
      expect(find.text('Aus Listen'), findsOneWidget);
      expect(find.text('Filmreihen und eigene'), findsOneWidget);
      expect(tester.getTopLeft(find.text('IMDb Top 250')).dy, lessThan(tester.getTopLeft(find.text('Alien')).dy));
      expect(find.byTooltip('auf der Startseite'), findsOneWidget);
    });

    testWidgets('"Hide watched" counts what is left, puts the seen ones last and is kept with the account', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/library/sections/3/collections': (_) => _mc(cols.where((c) => c['smart'] != true).toList()), '/api/me': (_) => {'prefs': {}}});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: api, section: section, kind: 'collections')));
        await settle(tester);
        await tester.tap(find.text('Gesehene ausblenden'));
        await settle(tester, 3);
      });
      expect(server.sent, ['POST /api/me/prefs {"colHideWatched":"1"}']);
      expect(find.text('3 von 5 nicht gesehen'), findsOneWidget);
      expect(_inOrder(tester, ['Mann', 'Bond', 'Alien']), isTrue, reason: 'all of it seen goes last');

      // Kept: the next time it is on from the start.
      await FakeServer({'/library/sections/3/collections': (_) => _mc(cols), '/api/me': (_) => {'prefs': {'colHideWatched': '1'}}}).run(() async {
        await tester.pumpWidget(const SizedBox());
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: api, section: section, kind: 'collections')));
        await settle(tester);
      });
      expect(find.text('3 von 5 nicht gesehen'), findsOneWidget);
    });

    testWidgets('a long press puts a collection on the home page or takes it off', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/library/sections/3/collections': (_) => _mc(cols), '/api/me': (_) => {'prefs': {}}});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: api, section: section, kind: 'collections')));
        await settle(tester);
        await tester.longPress(find.text('Mann'));
        await settle(tester, 3);
        await tester.tap(find.text('Von der Startseite entfernen'));
        await settle(tester, 3);
        await tester.longPress(find.text('Bond'));
        await settle(tester, 3);
        await tester.tap(find.text('Auf der Startseite zeigen'));
        await settle(tester, 3);
      });
      expect(server.sent, [
        'PUT /library/sections/3/collections/home {"title":"Mann","on":false}',
        'PUT /library/sections/3/collections/home {"title":"Bond","on":true}',
      ]);
      expect(find.byTooltip('auf der Startseite'), findsOneWidget, reason: 'now Bond, no longer Mann');
    });

    testWidgets('none yet says where they come from', (tester) async {
      await FakeServer({'/library/sections/3/categories': (_) => _mc([])}).run(() async {
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: api, section: section, kind: 'categories')));
        await settle(tester);
      });
      expect(find.text('Kategorien'), findsOneWidget);
      expect(find.text('Noch keine Kategorien. Sie stammen aus den Genres.'), findsOneWidget);
      await FakeServer({'/library/sections/3/collections': (_) => _mc([])}).run(() async {
        await tester.pumpWidget(const SizedBox());
        await tester.pumpWidget(MaterialApp(home: GroupsScreen(api: api, section: section, kind: 'collections')));
        await settle(tester);
      });
      expect(find.textContaining('Noch keine Sammlungen.'), findsOneWidget);
    });
  });
}
