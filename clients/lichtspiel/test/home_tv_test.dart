import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/home.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/spotlight.dart';
import 'package:lichtspiel/widgets/tv_field.dart';
import 'package:lichtspiel/widgets/tv_hero.dart';

/// The start page on a TV, as Plex's: its top shows the title the remote is on (with what its own page
/// knows: cast, age rating), the posters have no lines under them, and the row with the remote lies right
/// under the top. With the banner it turns at the top while the remote is on it; switched off (Settings →
/// Home page) the start page is as on a phone.

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

Map<String, Object?> _it(String id, String title, {String type = 'movie'}) =>
    {'ratingKey': id, 'id': int.parse(id), 'type': type, 'title': title, 'year': 2000 + int.parse(id), 'thumb': '/t/$id', 'summary': 'Worum es in $title geht.'};

/// Without the banner ([banner] false in the account's "homeLayout").
Map<String, Object?> _me({bool banner = false}) => {
      'prefs': {'homeLayout': jsonEncode({'banner': banner})},
    };

void main() {
  final api = Api('http://nas:8484', 't');
  setUp(() => SharedPreferences.setMockInitialValues({}));

  testWidgets('the top shows the title in focus; its row comes up right under the top', (tester) async {
    onTv = true;
    addTearDown(() => onTv = false);
    tester.view.physicalSize = const Size(960, 540);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final episode = {
      ..._it('31', 'Aus der Vergangenheit', type: 'episode'),
      'grandparentTitle': 'Dexter',
      'grandparentRatingKey': '30',
      'parentIndex': 2,
      'index': 5,
      'originallyAvailableAt': '2026-11-29',
    };
    final client = MockClient((r) async => switch (r.url.path) {
          '/hubs' => _json({
              'MediaContainer': {
                'Hub': [
                  {'hubIdentifier': 'recentlyAddedMovies', 'title': 'Neue Filme', 'Metadata': [_it('1', 'Heat'), _it('2', 'Casino')]},
                  {'hubIdentifier': 'recentlyAddedEpisodes', 'title': 'Neue Folgen', 'Metadata': [episode]},
                  {'hubIdentifier': 'other', 'title': 'Noch mehr', 'Metadata': [_it('4', 'Ronin')]},
                ],
              },
            }),
          '/api/upcoming' => _json({'entries': []}),
          '/api/me' => _json(_me()),
          '/library/sections' => _json({'MediaContainer': {'Directory': []}}),
          '/library/metadata/2' => _json({
              'MediaContainer': {
                'Metadata': [
                  {
                    ..._it('2', 'Casino'),
                    'contentRating': '16',
                    'genres': ['Krimi', 'Drama'],
                    'extra': {
                      'cast': [
                        {'name': 'Robert De Niro'},
                        {'name': 'Sharon Stone'},
                      ],
                    },
                  },
                ],
              },
            }),
          '/library/metadata/30' => _json({'MediaContainer': {'Metadata': [{..._it('30', 'Dexter', type: 'show'), 'contentRating': '18'}]}}),
          _ => _json({'MediaContainer': {'Metadata': [{}]}}),
        });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: HomeScreen(api: api)));
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
      expect(find.byType(Spotlight), findsNothing);
      expect(find.byType(TvHome), findsOneWidget);
      // Before the remote is on a poster: the first row's first title, and no lines under the posters.
      expect(find.text('Worum es in Heat geht.'), findsOneWidget);
      expect(find.text('2001'), findsOneWidget);
      expect(find.text('Neue Filme'), findsOneWidget);

      Future<void> focus(String id) async {
        final poster = find.byWidgetPredicate((w) => w is Poster && '${w.item['ratingKey']}' == id);
        Focus.of(tester.element(find.descendant(of: poster, matching: find.byType(AspectRatio)))).requestFocus();
        for (var i = 0; i < 8; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
      }

      await focus('2');
      expect(find.text('Worum es in Casino geht.'), findsOneWidget);
      expect(find.text('Robert De Niro, Sharon Stone'), findsOneWidget);
      expect(find.text('Krimi, Drama'), findsOneWidget);
      expect(find.text('16'), findsOneWidget);

      // An episode: the show's name, the episode's title, season and number, its date; the show's age rating.
      await focus('31');
      // (Its name big at the top; a poster without its picture shows it too.)
      expect(find.byWidgetPredicate((w) => w is Text && w.data == 'Dexter' && w.style?.fontSize == 34), findsOneWidget);
      expect(find.text('Aus der Vergangenheit'), findsOneWidget);
      expect(find.text('S2 • E5'), findsOneWidget);
      expect(find.text('Nov 29, 2026'), findsOneWidget); // (the test runs without German dates: "29. Nov. 2026")
      expect(find.text('18'), findsOneWidget);
      // Its row right under the top (44 % of the screen), the one above out of sight.
      expect(tester.getTopLeft(find.text('Neue Folgen')).dy, moreOrLessEquals(540 * .44 + 6, epsilon: 2));
      // (Kept built above, for ▲.)
      expect(find.text('Neue Filme'), findsNothing);
      expect(tester.getTopLeft(find.text('Neue Filme', skipOffstage: false)).dy, lessThan(540 * .44));
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  });

  Future<void> tv(WidgetTester tester) async {
    onTv = true;
    addTearDown(() => onTv = false);
    tester.view.physicalSize = const Size(960, 540);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  final client = MockClient((r) async => switch (r.url.path) {
        '/hubs' => _json({
            'MediaContainer': {
              'Hub': [
                {'hubIdentifier': 'recentlyAddedMovies', 'title': 'Neue Filme', 'Metadata': [_it('1', 'Heat'), _it('2', 'Casino')]},
                {'hubIdentifier': 'other', 'title': 'Noch mehr', 'Metadata': [_it('4', 'Ronin')]},
              ],
            },
          }),
        '/api/upcoming' => _json({'entries': []}),
        '/api/me' => _json(_me(banner: true)),
        '/library/sections' => _json({'MediaContainer': {'Directory': []}}),
        _ => _json({'MediaContainer': {'Metadata': [{}]}}),
      });

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 8; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  testWidgets('with the banner: it turns at the top, the remote on it; down in the rows the title in focus takes its place', (tester) async {
    await tv(tester);
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: HomeScreen(api: api)));
      await settle(tester);
      expect(find.byType(TvHome), findsOneWidget);
      final banner = find.byType(Spotlight);
      expect(banner, findsOneWidget);
      // At the very top, and no title over it.
      expect(tester.getTopLeft(banner).dy, moreOrLessEquals(0, epsilon: 1));
      expect(find.byWidgetPredicate((w) => w is Text && w.data == 'Worum es in Heat geht.' && w.maxLines == 2 && w.style?.fontSize == 14), findsNothing);

      final poster = find.byWidgetPredicate((w) => w is Poster && '${w.item['ratingKey']}' == '2');
      Focus.of(tester.element(find.descendant(of: poster, matching: find.byType(AspectRatio)))).requestFocus();
      await settle(tester);
      // The title at the top, its row right under it; the banner out of sight above.
      expect(find.byWidgetPredicate((w) => w is Text && w.data == 'Worum es in Casino geht.' && w.style?.fontSize == 14), findsOneWidget);
      expect(tester.getTopLeft(find.text('Neue Filme')).dy, moreOrLessEquals(540 * .44 + 6, epsilon: 2));
      expect(find.byType(Spotlight), findsNothing);

      // ▲ back to the banner: it comes down to the top again.
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
      await settle(tester);
      expect(find.byType(Spotlight), findsOneWidget);
      expect(tester.getTopLeft(find.byType(Spotlight)).dy, moreOrLessEquals(0, epsilon: 1));
      expect(find.byWidgetPredicate((w) => w is Text && w.data == 'Worum es in Casino geht.' && w.style?.fontSize == 14), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  });

  testWidgets('switched off on this TV: the start page as on a phone', (tester) async {
    await tv(tester);
    SharedPreferences.setMockInitialValues({tvTopKey: false});
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: HomeScreen(api: api)));
      await settle(tester);
      expect(find.byType(TvHome), findsNothing);
      expect(find.byType(Spotlight), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  });
}
