import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:lichtspiel/widgets/pick.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// The dice of a library (what was picked, with its facts, to play, open or throw again; a show plays its
/// episode up next) and "Etwas Kurzes" from a playlist or a library (its filters said, a time of one's own).

Map<String, Object?> _mc(List<Object?> items) => {'MediaContainer': {'Metadata': items}};

/// The query a request was asked with ("GET /path?a=1" → {a: 1}).
Map<String, String> _query(String asked) => Uri.parse('http://x${asked.split(' ')[1]}').queryParameters;

void main() {
  final api = Api('http://nas:8484', 't');

  setUp(() {
    SharedPreferences.setMockInitialValues({});
    PlayerScreen.makePlayer = () => Player(platformPlayer: FakeMpv());
    PlayerScreen.debugNoVideo = true;
  });
  tearDown(() {
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
  });

  /// A page with a button that runs [action]; the dialog it opens is shown.
  Future<void> start(WidgetTester tester, FakeServer s, Future<void> Function(BuildContext c) action, {Size size = const Size(1280, 900)}) async {
    bigWindow(tester, size: size);
    await s.run(() async {
      await tester.pumpWidget(launcher(action));
      await tester.tap(find.text('los'));
      await settle(tester);
    });
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        await tester.tap(f);
        await settle(tester, 12);
      });

  /// Takes the page away inside [s] (a player open says where it stopped).
  Future<void> end(WidgetTester tester, FakeServer s) => s.run(() async {
        await tester.pumpWidget(const SizedBox());
        await settle(tester, 2);
      });

  group('the dice', () {
    final heat = {
      'ratingKey': '5', 'type': 'movie', 'title': 'Heat', 'year': 1995, 'duration': 6000000, 'viewOffset': 60000,
      'genres': ['Krimi', 'Drama', 'Thriller', 'Western'], 'summary': 'Ein Überfall.',
    };

    testWidgets('a movie: its facts and plot; begun, it goes on ("Resume")', (tester) async {
      final s = FakeServer({'/library/metadata/5': (_) => _mc([heat])});
      await start(tester, s, (c) => randomDialog(c, api, heat, () {}));
      expect(find.text('Zufällig ausgewählt'), findsOneWidget);
      expect(find.text('Heat'), findsWidgets);
      expect(find.text('1995 · 1 h 40 min · Krimi · Drama · Thriller'), findsOneWidget, reason: 'three genres at most');
      expect(find.text('Ein Überfall.'), findsOneWidget);
      await tap(tester, s, find.text('Fortsetzen'));
      expect(tester.widget<PlayerScreen>(find.byType(PlayerScreen)).item['ratingKey'], '5');
      await end(tester, s);
    });

    testWidgets('"Once more" throws again, "More info" opens the title, "Close" closes', (tester) async {
      var again = 0;
      final s = FakeServer({});
      final film = {...heat, 'viewOffset': 0};
      await start(tester, s, (c) => randomDialog(c, api, film, () => again++));
      expect(find.text('Abspielen'), findsOneWidget, reason: 'not begun');
      await tap(tester, s, find.text('🎲 Noch einmal'));
      expect(again, 1);
      expect(find.text('Zufällig ausgewählt'), findsNothing);

      await s.run(() async {
        await tester.tap(find.text('los'));
        await settle(tester);
      });
      await tap(tester, s, find.text('Mehr Infos'));
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '5');
      await end(tester, s);

      await start(tester, s, (c) => randomDialog(c, api, film, () {}));
      await tap(tester, s, find.text('Schließen'));
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets('a show plays its next episode: the one begun, else the first not watched', (tester) async {
      final s = FakeServer({
        '/library/metadata/100/allLeaves': (_) => _mc([
              {'ratingKey': '101', 'type': 'episode', 'viewCount': 1},
              {'ratingKey': '102', 'type': 'episode'},
              {'ratingKey': '103', 'type': 'episode', 'viewOffset': 5000},
            ]),
      });
      final show = {'ratingKey': '100', 'type': 'show', 'title': 'Dark', 'year': 2017, 'leafCount': 3};
      await start(tester, s, (c) => randomDialog(c, api, show, () {}));
      expect(find.text('2017 · 3 Folgen'), findsOneWidget);
      await tap(tester, s, find.text('Nächste Folge'));
      expect(tester.widget<PlayerScreen>(find.byType(PlayerScreen)).item['ratingKey'], '103');
      await end(tester, s);
    });

    testWidgets('a show not begun starts at its first unwatched; one whose episodes fail to load says why', (tester) async {
      final ok = FakeServer({
        '/library/metadata/100/allLeaves': (_) => _mc([
              {'ratingKey': '101', 'type': 'episode', 'viewCount': 1},
              {'ratingKey': '102', 'type': 'episode'},
            ]),
      });
      await start(tester, ok, (c) => playNext(c, api, {'ratingKey': '100', 'type': 'show'}));
      expect(tester.widget<PlayerScreen>(find.byType(PlayerScreen)).item['ratingKey'], '102');
      await end(tester, ok);

      final broken = FakeServer({'/library/metadata/100/allLeaves': (_) => FakeServer.json({'error': 'Platte voll'}, 500)});
      await start(tester, broken, (c) => playNext(c, api, {'ratingKey': '100', 'type': 'season'}));
      expect(find.textContaining('Platte voll'), findsOneWidget);
      expect(find.byType(PlayerScreen), findsNothing);
    });

    testWidgets('a season and an episode are named with their show; nothing to play has no play button; a phone stacks it', (tester) async {
      final s = FakeServer({});
      await start(tester, s, (c) => randomDialog(c, api, {'ratingKey': '7', 'type': 'season', 'title': 'Staffel 1', 'parentTitle': 'Dark', 'leafCount': 0}, () {}), size: const Size(400, 900));
      expect(find.text('Dark · Staffel 1'), findsOneWidget);
      expect(find.byIcon(Icons.play_arrow), findsNothing);
      final poster = tester.getTopLeft(find.byType(Poster)), name = tester.getTopLeft(find.text('Dark · Staffel 1'));
      expect(name.dy, greaterThan(poster.dy), reason: 'the name under the poster');
      await tap(tester, s, find.text('Schließen'));

      await start(tester, s, (c) => randomDialog(c, api, {'ratingKey': '8', 'type': 'episode', 'title': 'Folge 1', 'grandparentTitle': 'Dark', 'missing': true}, () {}));
      expect(find.text('Dark · Folge 1'), findsOneWidget);
      expect(find.text('Abspielen'), findsNothing, reason: 'its file is missing');
    });
  });

  group('"Something short"', () {
    testWidgets("from a playlist: what fits of it, not watched, in random order; a time of one's own is kept", (tester) async {
      SharedPreferences.setMockInitialValues({'shortMinutes': 30});
      final s = FakeServer({'/playlists/7/items': (_) => _mc([])});
      await start(tester, s, (c) => shortDialog(c, api, playlist: (id: '7', name: 'Favoriten')));
      expect(find.textContaining('kommt aus „Favoriten“, noch nicht gesehen'), findsOneWidget);
      expect(find.text('Nichts Ungesehenes aus „Favoriten“ passt in 30 Minuten.'), findsOneWidget);
      expect(_query(s.asked.single), {'watched': 'false', 'duration>': '1', 'duration<': '30', 'sort': 'random', 'start': '0', 'size': '30'});

      await tester.enterText(find.byType(TextField), '75');
      await s.run(() async {
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await settle(tester);
      });
      expect(_query(s.asked.last)['duration<'], '75');
      expect((await SharedPreferences.getInstance()).getInt('shortMinutes'), 75);
      await tap(tester, s, find.text('20 min'));
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '', reason: 'a time offered empties the own one');
    });

    testWidgets("from a show library within its filters: its episodes; a title that fits opens; a time of one's own stays in its box", (tester) async {
      SharedPreferences.setMockInitialValues({'shortMinutes': 40});
      final s = FakeServer({
        '/library/sections/2/all': (r) => _mc(r.url.queryParameters['duration<'] == '40'
            ? [{'ratingKey': '9', 'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Dark', 'parentIndex': 1, 'index': 1, 'duration': 1500000}]
            : []),
      });
      await start(tester, s, (c) => shortDialog(c, api, library: (id: '2', name: 'Serien', type: 'show'), where: {'genre': 'Drama', 'type': '2'}));
      expect(tester.widget<TextField>(find.byType(TextField)).controller!.text, '40');
      expect(find.textContaining('mit den dort eingestellten Filtern'), findsOneWidget);
      final q = _query(s.asked.single);
      expect([q['genre'], q['unwatched'], q['type'], q['sort']], ['Drama', 'true', 'episode', 'random:asc']);
      expect(find.text('S1E1 · 25 min'), findsOneWidget);

      await tap(tester, s, find.text('Dark').last);
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '9');
      expect(find.text('Etwas Kurzes'), findsNothing);
    });

    testWidgets('within filters nothing fits says so; a list that fails says why', (tester) async {
      var fail = false;
      final s = FakeServer({'/library/sections/1/all': (_) => fail ? FakeServer.json({'error': 'Zeitüberschreitung'}, 500) : _mc([])});
      await start(tester, s, (c) => shortDialog(c, api, library: (id: '1', name: 'Filme', type: 'movie'), where: {'genre': 'Drama'}));
      expect(find.text('Nichts Ungesehenes aus „Filme“ passt zu diesen Filtern und in 30 Minuten.'), findsOneWidget);
      expect(_query(s.asked.single).containsKey('type'), isFalse, reason: 'a movie library asks for its movies');
      fail = true;
      await tap(tester, s, find.text('60 min'));
      expect(find.textContaining('Zeitüberschreitung'), findsOneWidget);
    });
  });
}
