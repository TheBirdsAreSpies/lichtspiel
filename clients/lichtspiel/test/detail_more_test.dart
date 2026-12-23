import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// A title's page beyond its line under the title (detail_test.dart): the facts, links and the file, the
/// buttons that mark it watched, a favourite or on the watchlist and the stars, the owner's menu, an episode's
/// steps to its neighbours, a show's seasons and a season's episodes, the background's three ways, a page that
/// fails to load.

final _api = Api('http://nas:8484', 't');

Map<String, dynamic> _mc(List<Map<String, dynamic>> l) => {'MediaContainer': {'Metadata': l}};

Map<String, dynamic> _heat({Map<String, dynamic> more = const {}}) => {
      'ratingKey': '1',
      'id': 1,
      'type': 'movie',
      'title': 'Heat',
      'year': 1995,
      'duration': 10200000,
      'viewOffset': 1500000,
      'librarySectionID': 3,
      'studio': 'Warner Bros.',
      'genres': ['Krimi', 'Thriller'],
      'tagline': 'A Los Angeles crime saga',
      'extra': {
        'directors': ['Michael Mann'],
        'writers': ['Michael Mann'],
        'collections': ['Mann'],
        'original_title': 'Heat (1995)',
        'originally_available': '1995-12-15T00:00:00',
        'metadata_source': 'tmdb',
        'ids': {'imdb': 'tt0113277', 'tmdb': 949, 'wikipedia': 'https://de.wikipedia.org/wiki/Heat_(1995)', 'wikidata': 'Q112015'},
        'ratings': {
          'imdb': {'score': '8.3/10', 'count': '700000'},
          'rotten_tomatoes': {'score': '88%', 'count': 90, 'count_label': 'reviews'},
          'metacritic': {'score': '76'},
          'tmdb': {'score': '7.9'},
        },
        'cast': [
          {'name': 'Al Pacino', 'role': 'Vincent Hanna', 'key': '10'},
          {'name': 'Robert De Niro', 'role': 'Neil McCauley'},
        ],
        'trailers': [{'key': 'abc123', 'name': 'Offizieller Trailer'}],
      },
      'Media': [
        {
          'id': 1, 'container': 'matroska', 'size': 12.1e9, 'videoCodec': 'hevc', 'width': 3840, 'height': 2160, 'bitDepth': 10,
          'bitrate': 25300, 'file': '/filme/Heat (1995)/Heat.mkv',
          'streams': [{'kind': 'audio', 'language': 'deu', 'codec': 'ac3', 'channels': 6}, {'kind': 'audio', 'language': 'eng', 'codec': 'dts', 'channels': 8, 'title': 'Director'}],
          'subtitles': [{'language': 'deu'}, {'language': 'eng'}, {'file': 'Heat.forced.srt'}],
          'Part': [{'part': 0}, {'part': 1}],
        },
        {'id': 2, 'height': 1080, 'size': 4.2e9},
      ],
      ...more,
    };

FakeServer _server(Map<String, dynamic> item, {Map<String, Object? Function(http.Request r)> more = const {}, bool admin = false}) => FakeServer({
      '/api/me': (_) => {'admin': admin},
      '/library/metadata/${item['ratingKey']}': (_) => _mc([item]),
      ...more,
    });

Future<void> _page(WidgetTester tester, FakeServer server, String id, {Size size = const Size(1280, 2400)}) async {
  bigWindow(tester, size: size);
  await server.run(() async {
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(MaterialApp(home: DetailScreen(api: _api, id: id)));
    await settle(tester);
  });
}

Future<void> _tap(WidgetTester tester, FakeServer server, Finder f, [int frames = 8]) => server.run(() async {
      await tester.ensureVisible(f);
      await tester.pump();
      await tester.tap(f);
      await settle(tester, frames);
    });

/// The next message in line (a message waits for the one shown before it).
Future<void> _later(WidgetTester tester, FakeServer server) => server.run(() async {
      await tester.pump(const Duration(seconds: 5));
      await settle(tester, 12);
    });

void main() {
  // (No theme music: it needs a real player.)
  setUp(() => SharedPreferences.setMockInitialValues({'themeMusic': false}));

  group('a movie', () {
    testWidgets('its facts, links, scores, cast, file and the way it plays', (tester) async {
      await _page(tester, _server(_heat()), '1');
      for (final s in [
        'A Los Angeles crime saga', 'Krimi', 'Thriller', 'Regie', 'Drehbuch', 'Studio', 'Warner Bros.', 'Sammlungen', 'Mann',
        'Originaltitel', 'Heat (1995)', 'Erschienen', '1995-12-15', 'Mehr: ', 'IMDb', 'TMDB', 'Rotten Tomatoes', 'Letterboxd', 'Wikipedia', 'Wikidata',
        'Fortsetzen bei 25:00', '700000 Stimmen', '90 Kritiken', 'Besetzung', 'Al Pacino', 'Vincent Hanna',
        'MKV · 12.1 GB', 'HEVC · 3840×2160 · 10-bit', '25.3 Mbit/s', 'Pfad', '/filme/Heat (1995)/Heat.mkv',
        '2 Dateien, nacheinander abgespielt', 'Offizieller Trailer', 'Extras',
      ]) {
        expect(find.text(s), findsWidgets, reason: s);
      }
      expect(find.byTooltip('Von vorn'), findsOneWidget);
      // Several versions: the choice of which plays.
      expect(find.text('4K · 12.1 GB'), findsOneWidget);
      // The file's sound and subtitles by their languages' names.
      expect(find.textContaining('AC3 · 5.1'), findsWidgets);
      expect(find.textContaining('Heat.forced.srt'), findsOneWidget);
      // Not the owner: no menu of the owner's, no pencil.
      expect(find.byTooltip('Verwalten'), findsNothing);
      expect(find.byTooltip('Details bearbeiten'), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('seen already is said under the poster; a logo that does not load leaves the name', (tester) async {
      await _page(tester, _server(_heat()..remove('viewCount')), '1');
      expect(find.text('Gesehen'), findsNothing);
      await _page(tester, _server(_heat()..['viewCount'] = 1..['clearLogo'] = '/library/metadata/1/logo'), '1');
      expect(find.text('Gesehen'), findsOneWidget);
      expect(find.text('Heat'), findsWidgets);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a site whose score above links to it is not among the links again', (tester) async {
      final heat = _heat();
      (heat['extra'] as Map)['ratings'] = {
        'imdb': {'score': '8.3/10'},
        'rotten_tomatoes': {'score': '88%', 'url': 'https://www.rottentomatoes.com/m/heat'},
        'tmdb': {'score': '7.9/10', 'url': 'https://www.themoviedb.org/movie/949'},
      };
      await _page(tester, _server(heat), '1');
      // The links (each a _Link: the collection "Mann", then the sites after "More:").
      final links = tester.widgetList(find.byWidgetPredicate((w) => w.runtimeType.toString() == '_Link')).map((w) => (w as dynamic).text as String).toList();
      expect(links, ['Mann', 'IMDb', 'Letterboxd', 'Wikipedia', 'Wikidata']);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a collection it is in opens its library filtered to it', (tester) async {
      final server = _server(_heat(), more: {
        '/library/sections': (_) => {'MediaContainer': {'Directory': [{'key': '3', 'type': 'movie', 'title': 'Filme'}]}},
      });
      await _page(tester, server, '1');
      await _tap(tester, server, find.text('Mann').last);
      final lib = tester.widget<LibraryScreen>(find.byType(LibraryScreen));
      expect(lib.collection, 'Mann');
      expect(lib.section['title'], 'Filme');
    });

    testWidgets('watched with undo, a favourite and on the watchlist, each sent at once', (tester) async {
      final server = _server(_heat());
      await _page(tester, server, '1');
      await _tap(tester, server, find.byTooltip('Als gesehen markieren'));
      expect(server.sent.last, 'POST /:/scrobble?key=1');
      expect(find.text('Als gesehen markiert'), findsOneWidget);
      await _tap(tester, server, find.text('Rückgängig'));
      expect(server.sent.last, 'POST /:/unscrobble?key=1');
      await _tap(tester, server, find.byTooltip('Zu Favoriten'));
      expect(server.sent.last, 'PUT /api/items/1/favorite {"favorite":true}');
      await _tap(tester, server, find.byTooltip('Zur Watchlist hinzufügen'));
      expect(server.sent.last, 'PUT /api/items/1/watchlist {"watchlist":true}');
    });

    testWidgets('a change the server refuses is said', (tester) async {
      final server = _server(_heat(), more: {'PUT /api/items/1/favorite': (_) => FakeServer.json({'error': 'Keine Rechte'}, 403)});
      await _page(tester, server, '1');
      await _tap(tester, server, find.byTooltip('Zu Favoriten'));
      expect(find.textContaining('Keine Rechte'), findsOneWidget);
    });

    testWidgets('the stars: the left half of one is half a star, the right half the whole; "löschen" takes it off', (tester) async {
      final server = _server(_heat());
      await _page(tester, server, '1');
      final star4 = find.byIcon(Icons.star_border).at(3);
      await server.run(() async {
        await tester.tapAt(tester.getCenter(star4) + const Offset(8, 0));
        await settle(tester);
      });
      expect(server.sent.last, 'POST /:/rate?key=1&rating=8');
      await server.run(() async {
        // (Read again from the server, which has no stars yet.)
        await tester.tapAt(tester.getCenter(find.byIcon(Icons.star_border).at(4)) - const Offset(8, 0));
        await settle(tester);
      });
      expect(server.sent.last, 'POST /:/rate?key=1&rating=9');
    });

    testWidgets('stars the server refuses go back as they were', (tester) async {
      final server = _server(_heat(more: {'userRating': 6}), more: {'POST /:/rate': (_) => FakeServer.json({'error': 'nein'}, 500)});
      await _page(tester, server, '1');
      expect(find.byIcon(Icons.star), findsNWidgets(3));
      await _tap(tester, server, find.text('löschen'));
      expect(server.sent.last, 'POST /:/rate?key=1&rating=-1');
      expect(find.byIcon(Icons.star), findsNWidgets(3));
      expect(find.byType(SnackBar), findsOneWidget);
    });

    testWidgets('the background steps through whole page, at the top and colours only, kept on the device', (tester) async {
      final server = _server(_heat());
      await _page(tester, server, '1');
      await _tap(tester, server, find.byTooltip('Hintergrund: ganze Seite'));
      expect(find.byTooltip('Hintergrund: oben'), findsOneWidget);
      expect((await SharedPreferences.getInstance()).getString('artMode'), 'top');
      await _tap(tester, server, find.byTooltip('Hintergrund: oben'));
      expect(find.byTooltip('Hintergrund: nur Farben'), findsOneWidget);
      await _tap(tester, server, find.byTooltip('Hintergrund: nur Farben'));
      expect((await SharedPreferences.getInstance()).getString('artMode'), 'page');
      // An older app's switch: off.
      SharedPreferences.setMockInitialValues({'artBg': false, 'themeMusic': false});
      await _page(tester, server, '1');
      expect(find.byTooltip('Hintergrund: nur Farben'), findsOneWidget);
    });

    testWidgets('a long plot folds to six lines, "Mehr" opens it, "Weniger" folds it again', (tester) async {
      final server = _server(_heat(more: {'summary': List.filled(80, 'Ein Bankraub in Los Angeles geht schief.').join(' ')}));
      await _page(tester, server, '1', size: const Size(800, 2400));
      await _tap(tester, server, find.text('Mehr'));
      expect(find.text('Weniger'), findsOneWidget);
      // (Opened, the button lies under the bar at the top that the page scrolls beneath: pressed directly.)
      tester.widget<ButtonStyleButton>(find.ancestor(of: find.text('Weniger'), matching: find.byWidgetPredicate((w) => w is ButtonStyleButton))).onPressed!();
      await settle(tester);
      expect(find.text('Mehr'), findsOneWidget);
    });

    testWidgets('a file gone from disk: said, and nothing to play', (tester) async {
      await _page(tester, _server(_heat(more: {'missing': true})), '1');
      expect(find.text('Nicht verfügbar: die Datei fehlt auf der Festplatte.'), findsOneWidget);
      expect(find.textContaining('Fortsetzen bei'), findsNothing);
    });

    testWidgets('a page that fails to load says so, and tries again', (tester) async {
      var fail = true;
      final server = FakeServer({
        '/api/me': (_) => {'admin': false},
        '/library/metadata/1': (_) => fail ? FakeServer.json({'error': 'weg'}, 500) : _mc([_heat()]),
      });
      await _page(tester, server, '1');
      expect(find.text('Heat'), findsNothing);
      fail = false;
      await _tap(tester, server, find.text('Erneut versuchen'), 12);
      expect(find.text('Heat'), findsWidgets);
    });
  });

  group('the owner\'s menu', () {
    Future<void> pick(WidgetTester tester, FakeServer server, String entry) async {
      await _tap(tester, server, find.byTooltip('Verwalten'));
      await _tap(tester, server, find.text(entry).last);
    }

    testWidgets('refreshing says what the server says; analyzing; the versions split again', (tester) async {
      final server = _server(_heat(), admin: true, more: {'POST /library/metadata/1/refresh': (_) => {'message': 'Heat wird aktualisiert'}});
      await _page(tester, server, '1');
      await pick(tester, server, 'Metadaten aktualisieren');
      expect(server.sent, contains('POST /library/metadata/1/refresh'));
      expect(find.text('Details werden geladen …'), findsOneWidget);
      await _later(tester, server);
      expect(find.text('Heat wird aktualisiert'), findsOneWidget);
      await pick(tester, server, 'Analysieren');
      expect(server.sent.last, 'POST /library/metadata/1/analyze');
      await pick(tester, server, 'Zusammengeführte Versionen trennen');
      expect(server.sent.last, 'POST /library/metadata/1/split');
      await _later(tester, server);
      await _later(tester, server);
      expect(find.text('Die Versionen sind wieder eigene Titel'), findsOneWidget);
    });

    testWidgets('unmatching asks first', (tester) async {
      final server = _server(_heat(), admin: true);
      await _page(tester, server, '1');
      await pick(tester, server, 'Zuordnung aufheben');
      await _tap(tester, server, find.text('Abbrechen'));
      expect(server.sent.where((s) => s.startsWith('DELETE')), isEmpty);
      await pick(tester, server, 'Zuordnung aufheben');
      await _tap(tester, server, find.widgetWithText(FilledButton, 'Zuordnung aufheben'));
      expect(server.sent.last, 'DELETE /library/metadata/1/match');
    });

    testWidgets('a show\'s theme music is cut; a file in its folder is said to win', (tester) async {
      final show = {'ratingKey': '5', 'id': 5, 'type': 'show', 'title': 'Dark', 'leafCount': 26, 'viewedLeafCount': 10};
      final server = _server(show, admin: true, more: {
        'POST /library/metadata/5/theme': (_) => {'folder_theme': '/serien/Dark/theme.mp3'},
        '/library/metadata/5/children': (_) => _mc([]),
      });
      await _page(tester, server, '5');
      await pick(tester, server, 'Titelmusik aus dem Intro erstellen');
      expect(server.sent.last, 'POST /library/metadata/5/theme');
      await _later(tester, server);
      expect(find.textContaining('/serien/Dark/theme.mp3'), findsOneWidget);
    });

    testWidgets('what the server refuses is said', (tester) async {
      final server = _server(_heat(), admin: true, more: {'POST /library/metadata/1/analyze': (_) => FakeServer.json({'error': 'Kein ffmpeg'}, 500)});
      await _page(tester, server, '1');
      await pick(tester, server, 'Analysieren');
      expect(find.textContaining('Kein ffmpeg'), findsOneWidget);
    });
  });

  group('shows, seasons and episodes', () {
    testWidgets('a show: its seasons and how many episodes are watched', (tester) async {
      final show = {'ratingKey': '5', 'id': 5, 'type': 'show', 'title': 'Dark', 'leafCount': 26, 'viewedLeafCount': 10};
      final server = _server(show, more: {
        '/library/metadata/5/children': (_) => _mc([
              {'ratingKey': '6', 'id': 6, 'type': 'season', 'title': 'Staffel 1', 'index': 1},
              {'ratingKey': '7', 'id': 7, 'type': 'season', 'title': 'Staffel 2', 'index': 2},
            ]),
      });
      await _page(tester, server, '5');
      expect(find.text('Staffeln'), findsOneWidget);
      expect(find.text('Staffel 1'), findsWidgets);
      expect(find.textContaining('10/26 gesehen'), findsOneWidget);
      expect(find.text('Nächste Folge'), findsOneWidget);
    });

    testWidgets('a season: its episodes, what is left of one, a missing one; a long press marks one watched', (tester) async {
      final season = {'ratingKey': '6', 'id': 6, 'type': 'season', 'title': 'Staffel 1', 'parentTitle': 'Dark', 'parentRatingKey': '5', 'leafCount': 3};
      final server = _server(season, more: {
        '/library/metadata/5': (_) => _mc([{'ratingKey': '5', 'type': 'show', 'title': 'Dark', 'extra': {'cast': [{'name': 'Louis Hofmann'}]}}]),
        '/library/metadata/6/children': (_) => _mc([
              {'ratingKey': '11', 'id': 11, 'type': 'episode', 'index': 1, 'title': 'Geheimnisse', 'duration': 3000000, 'viewCount': 1},
              {'ratingKey': '12', 'id': 12, 'type': 'episode', 'index': 2, 'title': 'Lügen', 'duration': 3000000, 'viewOffset': 1200000, 'summary': 'Jonas sucht.'},
              {'ratingKey': '13', 'id': 13, 'type': 'episode', 'index': 3, 'title': 'Gestern und heute', 'missing': true},
            ]),
      });
      await _page(tester, server, '6');
      expect(find.text('Episoden'), findsOneWidget);
      expect(find.text('1. Geheimnisse'), findsOneWidget);
      expect(find.text('50 min · noch 30 min'), findsOneWidget);
      expect(find.text('Jonas sucht.'), findsOneWidget);
      expect(find.text('Datei fehlt'), findsOneWidget);
      expect(find.text('Louis Hofmann'), findsOneWidget, reason: 'the show\'s cast on a season\'s page');
      await server.run(() async {
        await tester.longPress(find.text('1. Geheimnisse'));
        await settle(tester);
      });
      expect(server.sent.last, 'POST /:/unscrobble?key=11');
    });

    testWidgets('an episode: its season, the steps to its neighbours and its season\'s list', (tester) async {
      Map<String, dynamic> ep(int n, String t, {int season = 1, Map<String, dynamic> more = const {}}) =>
          {'ratingKey': '${20 + n}', 'id': 20 + n, 'type': 'episode', 'index': n, 'parentIndex': season, 'title': t, ...more};
      final it = ep(2, 'Lügen', more: {
        'grandparentRatingKey': '5', 'parentRatingKey': '6', 'grandparentTitle': 'Dark', 'parentTitle': 'Staffel 1',
        'sharedFile': {'id': 9, 'first': 2, 'last': 3},
      });
      final all = [ep(0, 'Special', season: 0), ep(1, 'Geheimnisse'), it, ep(3, 'Gestern und heute', more: {'sharedFile': {'id': 9}}), ep(4, 'Doppelleben')];
      final server = _server(it, more: {
        '/library/metadata/5': (_) => _mc([{'ratingKey': '5', 'type': 'show', 'title': 'Dark'}]),
        '/library/metadata/5/allLeaves': (_) => _mc(all),
        '/library/metadata/6/children': (_) => _mc(all.sublist(1)),
        for (final e in all) '/library/metadata/${e['ratingKey']}': (_) => _mc([e]),
      });
      await _page(tester, server, '22');
      expect(find.text('Dark › Staffel 1'), findsOneWidget);
      expect(find.textContaining('Staffel 1'), findsWidgets);
      expect(find.textContaining('Folgen 2–3 in einer Datei'), findsOneWidget);
      expect(find.byTooltip('Vorherige Folge: S1 · E1 · Geheimnisse'), findsOneWidget);
      expect(find.byTooltip('Nächste Folge: S1 · E4 · Doppelleben'), findsOneWidget, reason: 'not E3 of the same file');
      await _tap(tester, server, find.byTooltip('Folgen dieser Staffel'));
      await _tap(tester, server, find.text('E1 — Geheimnisse'), 12);
      expect(find.text('1. Geheimnisse'), findsOneWidget);
    });
  });
}
