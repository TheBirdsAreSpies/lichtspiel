import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// A poster with the mouse (a TV's remote is in poster_tv_test.dart): what it shows (watched, episodes left,
/// progress, a missing file), the buttons over it (play, a show's episode up next, edit, the menu), the menu's
/// choices (queue, link, watched with undo, off "Continue watching", pick, the owner's refresh, edit, match)
/// and what fails said.

Map<String, Object?> _mc(List<Object?> items) => {'MediaContainer': {'Metadata': items}};

void main() {
  final api = Api('http://nas:8484', 't');
  late List<String> clipboard;

  setUp(() {
    SharedPreferences.setMockInitialValues({});
    clipboard = [];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') clipboard.add('${(call.arguments as Map)['text']}');
      return null;
    });
    PlayerScreen.makePlayer = () => Player(platformPlayer: FakeMpv());
    PlayerScreen.debugNoVideo = true;
    PlayerScreen.userQueue.clear();
  });
  tearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null);
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
    PlayerScreen.userQueue.clear();
    Poster.admin = false;
  });

  final alien = {'ratingKey': '1', 'type': 'movie', 'title': 'Alien', 'year': 1979, 'duration': 6000000};

  FakeServer server([Map<String, Object? Function(http.Request)> more = const {}]) => FakeServer({
        '/library/metadata/1': (_) => _mc([{...alien, 'viewCount': 1}]),
        ...more,
      });

  /// A poster of [item] alone on a page; [tapped] and [picked] count what it calls.
  Future<void> show(WidgetTester tester, FakeServer s, Map<String, dynamic> item, {List<String>? calls, bool pick = false, bool selecting = false, bool removable = false}) async {
    bigWindow(tester, size: const Size(1000, 800));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Scaffold(
          body: Center(
            child: Poster(
              api: api,
              item: item,
              width: 200,
              onTap: () => calls?.add('tap'),
              onPick: pick ? () => calls?.add('pick') : null,
              selecting: selecting,
              onRemoved: removable ? () => calls?.add('removed') : null,
            ),
          ),
        ),
      ));
      await settle(tester, 4);
    });
  }

  /// The menu, as a right click opens it.
  Future<void> menu(WidgetTester tester, FakeServer s) => s.run(() async {
        await tester.tap(find.byType(Poster), buttons: kSecondaryButton);
        await settle(tester, 8);
      });

  Future<void> choose(WidgetTester tester, FakeServer s, String entry) => s.run(() async {
        tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
        await tester.tap(find.widgetWithText(PopupMenuItem<String>, entry));
        await settle(tester, 12);
      });

  /// The mouse over the poster: its buttons show.
  Future<void> hover(WidgetTester tester) async {
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    addTearDown(mouse.removePointer);
    await mouse.moveTo(tester.getCenter(find.byType(Poster)));
    await tester.pump();
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        await tester.tap(f);
        await settle(tester, 12);
      });

  testWidgets('what it shows: the title and year, watched, the episodes left, how far, a missing file', (tester) async {
    final s = server();
    await show(tester, s, {...alien, 'viewOffset': 3000000, 'editionTitle': "Director's Cut"});
    expect(find.text("1979 · Director's Cut"), findsOneWidget);
    expect(tester.widget<LinearProgressIndicator>(find.byType(LinearProgressIndicator)).value, .5);

    await show(tester, s, {...alien, 'viewCount': 2});
    expect(find.byIcon(Icons.check), findsOneWidget);
    await show(tester, s, {'ratingKey': '2', 'type': 'show', 'title': 'Dark', 'leafCount': 26, 'viewedLeafCount': 20});
    expect(find.text('6'), findsOneWidget);
    await show(tester, s, {...alien, 'type': 'show', 'leafCount': 10, 'viewedLeafCount': 4, 'missingLeafCount': 3});
    expect(find.textContaining('3', findRichText: true), findsOneWidget, reason: 'episodes whose files are gone');
    expect(find.text('6'), findsOneWidget);
    await show(tester, s, {...alien, 'missing': true});
    expect(find.byTooltip('Datei fehlt – im Papierkorb der Mediathek'), findsOneWidget);
  });

  testWidgets('in a row with more room it ends under its lines; a season in the chosen language', (tester) async {
    final s = server();
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Scaffold(body: Align(alignment: Alignment.topLeft, child: SizedBox(height: 400, child: Poster(api: api, item: const {'ratingKey': '3', 'type': 'season', 'title': 'Season 1'}, onTap: () {})))),
      ));
      await settle(tester, 8);
    });
    expect(find.text('Staffel 1'), findsWidgets);
    final ink = find.descendant(of: find.byType(Poster), matching: find.byType(InkWell)).first;
    expect(tester.getSize(ink).width, 140);
    // Under the mouse a frame around the picture, no box behind the whole card.
    expect(tester.widget<InkWell>(ink).hoverColor, Colors.transparent);
    final frame = find.byWidgetPredicate((w) => w is DecoratedBox && w.decoration is BoxDecoration && (w.decoration as BoxDecoration).border != null);
    expect(frame, findsNothing);
    await hover(tester);
    expect(frame, findsOneWidget);
    expect(tester.getSize(ink).height, inInclusiveRange(210, 262));
  });

  testWidgets('the menu: into the queue, the link copied, off "Continue watching"', (tester) async {
    final calls = <String>[];
    final s = server();
    await show(tester, s, alien, calls: calls, removable: true);
    await menu(tester, s);
    expect(find.text('Zuordnen …'), findsNothing, reason: 'only for the owner');
    await choose(tester, s, 'Zur Warteschlange hinzufügen');
    expect(PlayerScreen.userQueue.single['ratingKey'], '1');
    expect(find.text('Zur Warteschlange hinzugefügt – sie läuft nach dem aktuellen Video'), findsOneWidget);

    await menu(tester, s);
    await choose(tester, s, 'Link kopieren');
    expect(clipboard, ['http://nas:8484/#/item/1']);

    await menu(tester, s);
    await choose(tester, s, 'Aus „Weiterschauen“ entfernen');
    expect(s.sent, contains('POST /api/continue/remove {"ids":["1"]}'));
    expect(calls, ['removed']);
  });

  testWidgets('watched from the menu, with undo; the card shows what the server has then', (tester) async {
    final s = server();
    final item = Map<String, dynamic>.from(alien);
    await show(tester, s, item);
    await menu(tester, s);
    await choose(tester, s, 'Als gesehen markieren');
    expect(s.sent, contains('POST /:/scrobble?key=1'));
    expect(item['viewCount'], 1, reason: 'loaded again');
    await tap(tester, s, find.text('Rückgängig'));
    expect(s.sent.last, 'POST /:/unscrobble?key=1');

    await menu(tester, s);
    expect(find.text('Als nicht gesehen markieren'), findsOneWidget);
  });

  testWidgets('a choice that fails says why', (tester) async {
    final s = server({'POST /:/scrobble': (_) => FakeServer.json({'error': 'Nur lesen'}, 403)});
    await show(tester, s, Map<String, dynamic>.from(alien));
    await menu(tester, s);
    await choose(tester, s, 'Als gesehen markieren');
    expect(find.textContaining('Nur lesen'), findsOneWidget);
  });

  testWidgets('choosing several: "Pick" in the menu; on a phone a long press opens it (with "Play"), while choosing it picks', (tester) async {
    final calls = <String>[];
    final s = server();
    await show(tester, s, alien, calls: calls, pick: true);
    await menu(tester, s);
    await choose(tester, s, 'Auswählen');
    await tap(tester, s, find.byType(Poster));
    expect(calls, ['pick', 'tap']);

    await s.run(() async {
      await tester.longPress(find.byType(Poster));
      await settle(tester, 8);
    });
    expect(find.widgetWithText(PopupMenuItem<String>, 'Abspielen'), findsOneWidget);
    await choose(tester, s, 'Auswählen');

    calls.clear();
    await show(tester, s, alien, calls: calls, pick: true, selecting: true);
    await tap(tester, s, find.byType(Poster));
    await s.run(() async {
      await tester.longPress(find.byType(Poster));
      await settle(tester, 4);
    });
    expect(calls, ['pick', 'pick']);
  });

  testWidgets('the owner: refresh, edit details and match from the menu', (tester) async {
    Poster.admin = true;
    final s = server({
      'POST /library/metadata/1/refresh': (_) => {'message': 'Läuft im Hintergrund'},
      '/library/metadata/1/markers': (_) => {},
      '/library/metadata/1/matches': (_) => {
            'matches': [
              {'source': 'tmdb', 'id': 348, 'title': 'Alien', 'year': 1979, 'score': .97, 'summary': 'Im Weltall'},
              {'source': 'tmdb', 'id': 8077, 'title': 'Alien³', 'score': .4},
            ],
          },
      'PUT /library/metadata/1/match': (_) => {'message': 'Zugeordnet'},
    });
    await show(tester, s, {...alien});
    await menu(tester, s);
    await choose(tester, s, 'Metadaten aktualisieren');
    expect(s.sent, contains('POST /library/metadata/1/refresh'));
    expect(find.text('Details werden geladen …'), findsOneWidget);

    await menu(tester, s);
    await choose(tester, s, 'Details bearbeiten');
    expect(find.text('Details bearbeiten · Alien'), findsOneWidget);
    await tap(tester, s, find.text('Abbrechen'));

    await menu(tester, s);
    await choose(tester, s, 'Zuordnen …');
    expect(find.text('Zuordnen'), findsOneWidget);
    expect(s.asked, contains('GET /library/metadata/1/matches?title=Alien&year=1979'));
    expect(find.text('tmdb · Treffer 97 %\nIm Weltall'), findsOneWidget);
    expect(find.text('Alien³'), findsOneWidget, reason: 'no year: none said');
    await tap(tester, s, find.text('Alien (1979)'));
    expect(s.sent, contains('PUT /library/metadata/1/match {"source":"tmdb","id":348}'));
    expect(find.text('Zuordnen'), findsNothing);
    expect(find.text('Zugeordnet'), findsOneWidget);
  });

  testWidgets('matching: searched again by another name; nothing found or a failure is said', (tester) async {
    Poster.admin = true;
    final s = server({
      '/library/metadata/1': (_) => _mc([{...alien, 'extra': {'metadata_source': 'tmdb', 'file_title': 'alien.1979'}}]),
      '/library/metadata/1/matches': (r) => r.url.queryParameters['title'] == 'kaputt' ? FakeServer.json({'error': 'TMDB antwortet nicht'}, 502) : {'matches': []},
      'PUT /library/metadata/1/match': (_) => FakeServer.json({'error': 'Schon vergeben'}, 409),
    });
    await show(tester, s, {...alien, 'extra': {'metadata_source': 'tmdb'}});
    await menu(tester, s);
    await choose(tester, s, 'Zuordnung korrigieren …');
    expect(find.text('Zuordnung korrigieren'), findsOneWidget);
    expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Titel')).controller!.text, 'alien.1979', reason: "the file's name");
    expect(find.text('Nichts gefunden. Versuche eine andere Schreibweise oder lass das Jahr leer.'), findsOneWidget);
    await tester.enterText(find.widgetWithText(TextField, 'Titel'), 'kaputt');
    await tap(tester, s, find.text('Suchen'));
    expect(find.textContaining('TMDB antwortet nicht'), findsOneWidget);
    await tap(tester, s, find.text('Schließen'));
    expect(find.text('Zuordnung korrigieren'), findsNothing);
  });

  testWidgets('a pick the server refuses says why and the list stays', (tester) async {
    Poster.admin = true;
    final s = server({
      '/library/metadata/1/matches': (_) => {'matches': [{'source': 'tmdb', 'id': 348, 'title': 'Alien', 'thumb': 'https://t/a.jpg'}]},
      'PUT /library/metadata/1/match': (_) => FakeServer.json({'error': 'Schon vergeben'}, 409),
    });
    await show(tester, s, {...alien});
    await menu(tester, s);
    await choose(tester, s, 'Zuordnen …');
    await tap(tester, s, find.text('Alien').last);
    expect(find.textContaining('Schon vergeben'), findsOneWidget);
    expect(find.text('Zuordnen'), findsOneWidget);
  });

  testWidgets('the mouse over it: play, edit and the menu as buttons', (tester) async {
    Poster.admin = true;
    final s = server({'/library/metadata/1/markers': (_) => {}});
    await show(tester, s, {...alien});
    expect(find.byTooltip('Abspielen'), findsNothing);
    await hover(tester);
    await tap(tester, s, find.byTooltip('Mehr'));
    expect(find.text('Verlauf'), findsOneWidget);
    await s.run(() async {
      await tester.tapAt(const Offset(5, 5));
      await settle(tester, 8);
    });
    await tap(tester, s, find.byTooltip('Details bearbeiten'));
    expect(find.text('Details bearbeiten · Alien'), findsOneWidget);
    await tap(tester, s, find.text('Abbrechen'));
    await tap(tester, s, find.byTooltip('Abspielen'));
    expect(tester.widget<PlayerScreen>(find.byType(PlayerScreen)).item['ratingKey'], '1');
    await s.run(() async {
      await tester.pumpWidget(const SizedBox());
      await settle(tester, 2);
    });
  });

  testWidgets("a show's ▶ plays its episode up next, the specials after the rest; one without episodes plays nothing", (tester) async {
    var leaves = <Map<String, Object?>>[
      {'ratingKey': '30', 'type': 'episode', 'parentIndex': 0, 'index': 1},
      {'ratingKey': '31', 'type': 'episode', 'parentIndex': 1, 'index': 1, 'viewCount': 1},
      {'ratingKey': '32', 'type': 'episode', 'parentIndex': 1, 'index': 2},
    ];
    final s = server({'/library/metadata/3/allLeaves': (_) => _mc(leaves)});
    await show(tester, s, {'ratingKey': '3', 'type': 'show', 'title': 'Dark', 'leafCount': 3});
    await hover(tester);
    await tap(tester, s, find.byTooltip('Nächste Folge'));
    expect(tester.widget<PlayerScreen>(find.byType(PlayerScreen)).item['ratingKey'], '32');
    await s.run(() async {
      await tester.pumpWidget(const SizedBox());
      await settle(tester, 2);
    });

    expect(await s.run(() => nextEpisodeOf(api, '3')), containsPair('ratingKey', '32'));
    leaves = [leaves[1]];
    expect(await s.run(() => nextEpisodeOf(api, '3')), containsPair('ratingKey', '31'), reason: 'all watched: the first again');
    leaves = [];
    expect(await s.run(() => nextEpisodeOf(api, '3')), isNull);
  });
}
