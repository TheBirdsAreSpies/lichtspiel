import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// A library's page beyond its paging (library_test.dart): picking several titles and what the bar under them
/// does with them, the filters on as chips, sorting and its line under each poster, a show library's kinds,
/// the empty and failed page, a collection and its place on the home page, the filter menu.

final _api = Api('http://nas:8484', 't');
const _movies = {'key': '1', 'type': 'movie', 'title': 'Filme'};

Map<String, dynamic> _mc(List<Map<String, dynamic>> l, {int? total}) => {
      'MediaContainer': {'totalSize': total ?? l.length, 'Metadata': l},
    };

/// The library's list: [titles] whatever is asked, and every question's query in [lists].
FakeServer _server(List<Map<String, dynamic>> titles, {Map<String, Object? Function(http.Request r)> more = const {}, List<Map<String, String>>? lists}) =>
    FakeServer({
      '/library/sections/1/all': (r) {
        lists?.add(r.url.queryParameters);
        return _mc(titles);
      },
      '/library/sections/1/firstCharacter': (_) => {'MediaContainer': {'Directory': []}},
      '/library/sections/1/filters': (_) => {'MediaContainer': {'Filter': []}},
      for (final t in titles) '/library/metadata/${t['ratingKey']}': (_) => _mc([t]),
      ...more,
    });

Map<String, dynamic> _movie(int id, String title, {Map<String, dynamic> extra = const {}}) =>
    {'ratingKey': '$id', 'id': id, 'type': 'movie', 'title': title, ...extra};

Future<void> _open(WidgetTester tester, FakeServer server, {Map<String, dynamic> section = _movies, String collection = '', Size size = const Size(1280, 900)}) async {
  bigWindow(tester, size: size);
  await server.run(() async {
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: _api, section: section, collection: collection)));
    await settle(tester);
  });
}

/// Picks the poster with [title]: the first by its menu (a long press on a touch screen), the others by a tap.
Future<void> _pick(WidgetTester tester, FakeServer server, String title, {bool first = false}) => server.run(() async {
      if (first) {
        await tester.longPress(find.text(title).first);
        await settle(tester, 4);
        await tester.tap(find.text('Auswählen'));
      } else {
        await tester.tap(find.text(title).first);
      }
      await settle(tester, 4);
    });

/// The "More" menu of the bar under the titles picked (each poster has a menu of its own).
final _more = find.descendant(of: find.byType(BottomAppBar), matching: find.byType(PopupMenuButton<String>));

Future<void> _tap(WidgetTester tester, FakeServer server, Finder f, [int frames = 6]) => server.run(() async {
      await tester.ensureVisible(f);
      await tester.pump();
      await tester.tap(f);
      await settle(tester, frames);
    });

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    Poster.admin = false;
  });
  tearDown(() => Poster.admin = false);

  group('picking several titles', () {
    testWidgets('the bar counts them and marks them watched; undoing gives each the state it had', (tester) async {
      final server = _server([
        _movie(1, 'Alien', extra: {'viewCount': 1}),
        _movie(2, 'Brazil'),
        _movie(3, 'Casino'),
      ]);
      await _open(tester, server);
      await _pick(tester, server, 'Alien', first: true);
      expect(find.text('1 ausgewählt'), findsOneWidget);
      await _pick(tester, server, 'Brazil');
      expect(find.text('2 ausgewählt'), findsOneWidget);
      server.sent.clear();
      await _tap(tester, server, find.text('Gesehen'));
      expect(server.sent, ['POST /:/scrobble?key=1,2']);
      expect(find.text('Als gesehen markiert'), findsOneWidget);
      expect(find.text('2 ausgewählt'), findsNothing, reason: 'done: the selection is cleared');
      server.sent.clear();
      await _tap(tester, server, find.text('Rückgängig'));
      // Alien was watched before, Brazil not: each gets its own back.
      expect(server.sent, ['POST /:/scrobble?key=1', 'POST /:/unscrobble?key=2']);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a show half watched cannot be put back as it was: no undo', (tester) async {
      final server = _server([
        {'ratingKey': '5', 'id': 5, 'type': 'show', 'title': 'Dark', 'leafCount': 10, 'viewedLeafCount': 4},
      ], more: {'/library/sections/1/all': (_) => _mc([{'ratingKey': '5', 'id': 5, 'type': 'show', 'title': 'Dark', 'leafCount': 10, 'viewedLeafCount': 4}])});
      await _open(tester, server, section: const {'key': '1', 'type': 'show', 'title': 'TV'});
      await _pick(tester, server, 'Dark', first: true);
      await _tap(tester, server, find.text('Nicht gesehen'));
      expect(server.sent.last, 'POST /:/unscrobble?key=5');
      expect(find.text('Als nicht gesehen markiert'), findsOneWidget);
      expect(find.text('Rückgängig'), findsNothing);
    });

    testWidgets('the watchlist takes them, and undoing takes off only those not on it before', (tester) async {
      final server = _server([
        _movie(1, 'Alien', extra: {'watchlist': true}),
        _movie(2, 'Brazil'),
      ]);
      await _open(tester, server);
      await _pick(tester, server, 'Alien', first: true);
      await _pick(tester, server, 'Brazil');
      server.sent.clear();
      await _tap(tester, server, find.text('+ Watchlist'));
      expect(server.sent, ['POST /api/watchlist {"ids":["1","2"],"watchlist":true}']);
      server.sent.clear();
      await _tap(tester, server, find.text('Rückgängig'));
      expect(server.sent, ['POST /api/watchlist {"ids":["2"],"watchlist":false}']);
    });

    testWidgets('"Alle auswählen" picks every title, "Auswahl aufheben" none', (tester) async {
      final server = _server([_movie(1, 'Alien'), _movie(2, 'Brazil'), _movie(3, 'Casino')]);
      await _open(tester, server);
      await _pick(tester, server, 'Alien', first: true);
      await _tap(tester, server, _more);
      await _tap(tester, server, find.text('Alle auswählen'));
      expect(find.text('3 ausgewählt'), findsOneWidget);
      // (Not the owner: none of the owner's entries in the menu.)
      await _tap(tester, server, _more);
      expect(find.text('Metadaten aktualisieren'), findsNothing);
      expect(find.text('Zu einem Titel zusammenführen …'), findsNothing);
      await tester.tapAt(const Offset(5, 5));
      await settle(tester, 4);
      await _tap(tester, server, find.text('Auswahl aufheben'));
      expect(find.textContaining('ausgewählt'), findsNothing);
    });

    testWidgets('the owner merges two movies into one, with the main version chosen', (tester) async {
      Poster.admin = true;
      final server = _server([_movie(1, 'Heat', extra: {'year': 1995}), _movie(2, 'Heat 4K', extra: {'year': 1995})]);
      await _open(tester, server);
      await _pick(tester, server, 'Heat', first: true);
      await _pick(tester, server, 'Heat 4K');
      await _tap(tester, server, _more);
      await _tap(tester, server, find.text('Zu einem Titel zusammenführen …'));
      expect(find.text('Hauptversion:'), findsOneWidget);
      await _tap(tester, server, find.text('Heat 4K (1995)'));
      server.sent.clear();
      await _tap(tester, server, find.text('Zusammenführen'));
      expect(server.sent, ['POST /api/merge {"ids":["2","1"]}']);
      expect(find.text('2 zu einem Titel zusammengeführt'), findsOneWidget);
      expect(find.textContaining('ausgewählt'), findsNothing);
    });

    testWidgets('a merge called off sends nothing; the owner refreshes and analyzes the ones picked', (tester) async {
      Poster.admin = true;
      final server = _server([_movie(1, 'Heat'), _movie(2, 'Ronin')]);
      await _open(tester, server);
      await _pick(tester, server, 'Heat', first: true);
      await _pick(tester, server, 'Ronin');
      await _tap(tester, server, _more);
      await _tap(tester, server, find.text('Zu einem Titel zusammenführen …'));
      server.sent.clear();
      await _tap(tester, server, find.text('Abbrechen'));
      expect(server.sent, isEmpty);
      await _tap(tester, server, _more);
      await _tap(tester, server, find.text('Metadaten aktualisieren'));
      expect(server.sent, ['POST /library/metadata/1/refresh', 'POST /library/metadata/2/refresh']);
      expect(find.text('Details werden geladen'), findsOneWidget);
      expect(find.text('2 ausgewählt'), findsOneWidget, reason: 'kept: more can be done with them');
      server.sent.clear();
      await _tap(tester, server, _more);
      await _tap(tester, server, find.text('Analysieren'));
      expect(server.sent, ['POST /library/metadata/1/analyze', 'POST /library/metadata/2/analyze']);
    });

    testWidgets('a show without episodes has nothing to play', (tester) async {
      final dark = {'ratingKey': '5', 'id': 5, 'type': 'show', 'title': 'Dark'};
      final server = _server([dark], more: {'/library/metadata/5/allLeaves': (_) => _mc([])});
      await _open(tester, server, section: const {'key': '1', 'type': 'show', 'title': 'TV'});
      await _pick(tester, server, 'Dark', first: true);
      await _tap(tester, server, find.text('Abspielen'));
      expect(server.asked, contains('GET /library/metadata/5/allLeaves'));
      expect(find.text('Nichts zum Abspielen'), findsOneWidget);
    });

    testWidgets('what the server refuses is said, and the selection stays', (tester) async {
      final server = _server([_movie(1, 'Alien')], more: {'POST /:/scrobble': (_) => FakeServer.json({'error': 'Keine Rechte'}, 403)});
      await _open(tester, server);
      await _pick(tester, server, 'Alien', first: true);
      await _tap(tester, server, find.text('Gesehen'));
      expect(find.text('Als gesehen markiert'), findsNothing);
      expect(find.text('1 ausgewählt'), findsOneWidget);
      expect(find.byType(SnackBar), findsOneWidget);
    });
  });

  group('filters, sorting and the page', () {
    testWidgets('the filters on are chips: one taken off, or all at once, asks again without them', (tester) async {
      SharedPreferences.setMockInitialValues({
        'library:1': jsonEncode({'filters': {'genre': 'Drama', 'unwatched': 'true', 'hdr': 'false'}}),
      });
      final lists = <Map<String, String>>[];
      final server = _server([_movie(1, 'Alien')], lists: lists);
      await _open(tester, server);
      expect(find.text('Genre: Drama'), findsOneWidget);
      expect(find.text('Nicht gesehen'), findsOneWidget);
      expect(find.text('HDR: nein'), findsOneWidget);
      expect(find.text('Filter (3)'), findsOneWidget);
      // The chip's ✕.
      await _tap(tester, server, find.descendant(of: find.widgetWithText(InputChip, 'Genre: Drama'), matching: find.byIcon(Icons.clear)));
      expect(lists.last.containsKey('genre'), isFalse);
      expect(lists.last['unwatched'], 'true');
      await _tap(tester, server, find.text('Filter zurücksetzen'));
      expect(lists.last.keys.toSet(), {'sort', 'start', 'size'});
      expect(find.byType(InputChip), findsNothing);
    });

    testWidgets('sorting by a field goes high to low first (the title A to Z), the arrow turns it', (tester) async {
      final lists = <Map<String, String>>[];
      final server = _server([_movie(1, 'Alien')], lists: lists);
      await _open(tester, server);
      expect(lists.last['sort'], 'title:asc');
      await _tap(tester, server, find.byTooltip('Sortieren'));
      await _tap(tester, server, find.text('Jahr').last);
      expect(lists.last['sort'], 'year:desc');
      await _tap(tester, server, find.byTooltip('Absteigend'));
      expect(lists.last['sort'], 'year:asc');
      await _tap(tester, server, find.byTooltip('Sortieren'));
      await _tap(tester, server, find.text('Altersfreigabe').last);
      expect(lists.last['sort'], 'content_rating:asc');
    });

    testWidgets('the year range and the file type go with the question', (tester) async {
      final lists = <Map<String, String>>[];
      final server = _server([_movie(1, 'Alien')], lists: lists);
      await _open(tester, server);
      await tester.enterText(find.widgetWithText(TextField, 'Jahr von'), '1980');
      await server.run(() async {
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await settle(tester);
      });
      expect(lists.last['year>'], '1980');
      await _tap(tester, server, find.byTooltip('Dateityp'));
      await _tap(tester, server, find.text('MKV').last);
      expect(lists.last['container'], 'mkv');
      expect(lists.last['year>'], '1980');
    });

    testWidgets('a phone: year and file type in a sheet of their own, applied when it closes', (tester) async {
      final lists = <Map<String, String>>[];
      final server = _server([_movie(1, 'Alien'), _movie(2, 'Brazil')], lists: lists);
      await _open(tester, server, size: const Size(400, 900));
      expect(find.text('Titel · 2 Einträge'), findsOneWidget, reason: 'the sorting and count under the name');
      await _tap(tester, server, find.byTooltip('Jahr und Dateityp'));
      await tester.enterText(find.widgetWithText(TextField, 'ab'), '1990');
      await tester.enterText(find.widgetWithText(TextField, 'bis'), '1999');
      await _tap(tester, server, find.text('MP4'));
      await _tap(tester, server, find.text('Anwenden'));
      expect(lists.last['year>'], '1990');
      expect(lists.last['year<'], '1999');
      expect(lists.last['container'], 'mp4');
      // Reset in the sheet clears all three.
      await _tap(tester, server, find.byTooltip('Jahr und Dateityp'));
      await _tap(tester, server, find.text('Zurücksetzen'));
      await _tap(tester, server, find.text('Anwenden'));
      expect(lists.last.keys.toSet(), {'sort', 'start', 'size'});
    });

    testWidgets('a show library lists its shows, seasons or episodes; episodes in the show\'s order', (tester) async {
      final lists = <Map<String, String>>[];
      final server = _server([{'ratingKey': '5', 'id': 5, 'type': 'show', 'title': 'Dark'}], lists: lists);
      await _open(tester, server, section: const {'key': '1', 'type': 'show', 'title': 'TV'});
      await _tap(tester, server, find.text('Episoden'));
      expect(lists.last['type'], 'episode');
      expect(lists.last['sort'], 'episode_order:asc');
      await _tap(tester, server, find.text('Serien').last);
      expect(lists.last.containsKey('type'), isFalse);
      expect(lists.last['sort'], 'title:asc');
    });

    testWidgets('empty: the library says so, or the filters', (tester) async {
      await _open(tester, _server([]));
      expect(find.text('Diese Bibliothek ist noch leer.'), findsOneWidget);
      SharedPreferences.setMockInitialValues({'library:1': jsonEncode({'filters': {'genre': 'Western'}})});
      await _open(tester, _server([]));
      expect(find.text('Nichts passt zu diesen Filtern.'), findsOneWidget);
    });

    testWidgets('a list that fails says so, and trying again loads it', (tester) async {
      var fail = true;
      final server = FakeServer({
        '/library/sections/1/all': (_) => fail ? FakeServer.json({'error': 'kaputt'}, 500) : _mc([_movie(1, 'Alien')]),
      });
      await _open(tester, server);
      expect(find.text('Alien'), findsNothing);
      expect(find.byType(FilledButton).evaluate().isNotEmpty || find.byType(TextButton).evaluate().isNotEmpty, isTrue);
      fail = false;
      await _tap(tester, server, find.text('Erneut versuchen'), 10);
      expect(find.text('Alien'), findsWidgets);
    });

    testWidgets('the line under each poster says what it is sorted by', (tester) async {
      final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      final titles = [
        _movie(1, 'Alien', extra: {
          'duration': 7020000, 'viewCount': 3, 'userRating': 8, 'viewOffset': 3510000, 'contentRating': 'FSK 16',
          'addedAt': now - 3 * 86400, 'lastViewedAt': now - 800 * 86400, 'originallyAvailableAt': '1979-05-25', 'rating': 7.24,
          'scores': {'imdb': '8.5/10', 'rotten_tomatoes': '93%'},
          'Media': [{'height': 2160, 'bitrate': 25300}],
        }),
      ];
      final expected = {
        'duration': '1 h 57 min',
        'view_count': '3× gesehen',
        'user_rating': '★★★★',
        'progress': '50 %',
        'content_rating': 'FSK 16',
        'added_at': 'vor 3 Tagen',
        'last_viewed_at': 'vor 2 Jahren',
        'release_date': '25.05.1979',
        'audience_rating': 'IMDb 8.5',
        'critic_rating': 'RT 93%',
        'resolution': '4K',
        'bitrate': '25,3 Mbit/s',
      };
      for (final e in expected.entries) {
        SharedPreferences.setMockInitialValues({'library:1': jsonEncode({'sort': e.key})});
        await _open(tester, _server(titles));
        expect(find.text(e.value), findsOneWidget, reason: e.key);
      }
      // No scores: the rating the server has.
      SharedPreferences.setMockInitialValues({'library:1': jsonEncode({'sort': 'audience_rating'})});
      await _open(tester, _server([_movie(1, 'Alien', extra: {'rating': 7.24, 'Media': [{'height': 720}]})]));
      expect(find.text('7,2'), findsOneWidget);
      SharedPreferences.setMockInitialValues({'library:1': jsonEncode({'sort': 'resolution'})});
      await _open(tester, _server([_movie(1, 'Alien', extra: {'Media': [{'height': 720}]})]));
      expect(find.text('720p'), findsOneWidget);
    });
  });

  group('a collection', () {
    testWidgets('its name under the library\'s, no kept filters, and a button for the home page', (tester) async {
      SharedPreferences.setMockInitialValues({'library:1': jsonEncode({'filters': {'genre': 'Drama'}})});
      final lists = <Map<String, String>>[];
      final server = _server([_movie(1, 'Dr. No'), _movie(2, 'Goldfinger')], lists: lists, more: {
        '/library/sections/1/collections': (_) => {'MediaContainer': {'Metadata': [{'title': 'Bond', 'onHome': false}]}},
      });
      await _open(tester, server, collection: 'Bond');
      expect(find.text('Filme · Sammlungen ›'), findsOneWidget);
      expect(find.text('Bond'), findsOneWidget);
      expect(lists.last['collection'], 'Bond');
      expect(lists.last.containsKey('genre'), isFalse);
      await _tap(tester, server, find.byTooltip('Auf der Startseite zeigen'));
      expect(server.sent.last, 'PUT /library/sections/1/collections/home {"title":"Bond","on":true}');
      expect(find.byTooltip('Von der Startseite entfernen'), findsOneWidget);
    });

    testWidgets('the home page refused: said, and the button stays as it was', (tester) async {
      final server = _server([_movie(1, 'Dr. No')], more: {
        '/library/sections/1/collections': (_) => {'MediaContainer': {'Metadata': [{'title': 'Bond', 'onHome': true}]}},
        'PUT /library/sections/1/collections/home': (_) => FakeServer.json({'error': 'nein'}, 403),
      });
      await _open(tester, server, collection: 'Bond');
      await _tap(tester, server, find.byTooltip('Von der Startseite entfernen'));
      expect(find.byTooltip('Von der Startseite entfernen'), findsOneWidget);
      expect(find.byType(SnackBar), findsOneWidget);
    });
  });

  group('the filter menu', () {
    final kinds = [
      {'filter': 'unwatched', 'type': 'boolean', 'count': 12},
      {'filter': 'genre', 'type': 'string'},
      {'filter': 'year', 'type': 'integer'},
      {'filter': 'video_resolution', 'type': 'string', 'values': [{'value': '4k', 'count': 3}, {'value': '1080', 'count': 9}]},
    ];
    FakeServer menuServer(List<Map<String, String>> lists, {bool genresFail = false}) => _server([_movie(1, 'Alien')], lists: lists, more: {
          '/library/sections/1/filters': (r) {
            final f = r.url.queryParameters['filter'];
            if (f == 'genre') {
              if (genresFail) return FakeServer.json({'error': 'Zeitüberschreitung'}, 500);
              return {'MediaContainer': {'Filter': [{'filter': 'genre', 'values': [{'value': 'Drama', 'count': 5}, {'value': 'Komödie', 'count': 2}]}]}};
            }
            if (f == 'year') return {'MediaContainer': {'Filter': [{'filter': 'year', 'values': []}]}};
            return {'MediaContainer': {'Filter': kinds}};
          },
        });

    testWidgets('a computer: kinds on the left, the first one\'s values on the right; a choice applies at once', (tester) async {
      final lists = <Map<String, String>>[];
      final server = menuServer(lists);
      await _open(tester, server);
      await _tap(tester, server, find.text('Filter'), 10);
      expect(find.byType(Dialog), findsOneWidget);
      expect(find.text('12'), findsOneWidget, reason: 'the yes/no ones counted');
      expect(find.text('Drama'), findsOneWidget, reason: 'the first list of values chosen at once');
      await _tap(tester, server, find.text('Drama'), 10);
      expect(lists.last['genre'], 'Drama');
      // Its search box narrows the values.
      await tester.enterText(find.widgetWithText(TextField, 'Genre suchen …'), 'kom');
      await tester.pump();
      final inMenu = find.byType(Dialog);
      // (Left only, as the value of "Genre" that is on.)
      expect(find.descendant(of: inMenu, matching: find.text('Drama')), findsOneWidget);
      expect(find.descendant(of: inMenu, matching: find.text('Komödie')), findsOneWidget);
      // The yes/no ones switch on and off.
      await _tap(tester, server, find.text('Nicht gesehen').last, 10);
      expect(lists.last['unwatched'], 'true');
      await _tap(tester, server, find.text('Nicht gesehen').last, 10);
      expect(lists.last.containsKey('unwatched'), isFalse);
      // Values given with the list, by their names.
      await _tap(tester, server, find.text('Auflösung'), 10);
      expect(find.text('4K'), findsOneWidget);
      await _tap(tester, server, find.text('1080p'), 10);
      expect(lists.last['video_resolution'], '1080');
      // A kind without values; the one chosen tapped again is taken off.
      await _tap(tester, server, find.text('Jahr'), 10);
      expect(find.text('Keine gefunden.'), findsOneWidget);
      await _tap(tester, server, find.text('Auflösung'), 10);
      await _tap(tester, server, find.text('1080p').last, 10);
      expect(lists.last.containsKey('video_resolution'), isFalse);
      expect(tester.takeException(), isNull);
    });

    testWidgets('values that fail to come say why', (tester) async {
      final server = menuServer([], genresFail: true);
      await _open(tester, server);
      await _tap(tester, server, find.text('Filter'), 10);
      expect(find.textContaining('Zeitüberschreitung'), findsOneWidget);
    });

    testWidgets('a phone: a sheet with the kinds, then the values of one; "Alle löschen" clears every filter', (tester) async {
      SharedPreferences.setMockInitialValues({'library:1': jsonEncode({'filters': {'unwatched': 'true'}})});
      final lists = <Map<String, String>>[];
      final server = menuServer(lists);
      await _open(tester, server, size: const Size(400, 900));
      await _tap(tester, server, find.byTooltip('Filter'), 10);
      expect(find.text('Drama'), findsNothing, reason: 'first only the kinds');
      await _tap(tester, server, find.text('Genre'), 10);
      expect(find.text('Drama'), findsOneWidget);
      await _tap(tester, server, find.byTooltip('Zurück'));
      await _tap(tester, server, find.text('Alle löschen'), 10);
      expect(lists.last.containsKey('unwatched'), isFalse);
      await _tap(tester, server, find.text('Fertig'));
      expect(find.byType(BottomSheet), findsNothing);
    });

    testWidgets('a menu that cannot be loaded says so and opens nothing', (tester) async {
      final server = _server([_movie(1, 'Alien')], more: {'/library/sections/1/filters': (_) => FakeServer.json({'error': 'weg'}, 500)});
      await _open(tester, server);
      await _tap(tester, server, find.text('Filter'), 10);
      expect(find.byType(Dialog), findsNothing);
    });
  });
}
