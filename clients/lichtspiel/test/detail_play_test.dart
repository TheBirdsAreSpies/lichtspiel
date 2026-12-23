import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/remote.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/screens/person.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// A title's page (screens/detail.dart), what plays from it and what else opens from it: a chapter, an extra, the
/// version chosen, "Previously on", an artist's songs in order or shuffled, a show's next episode; the cast's size
/// kept, a person's page, an episode of a season, the related titles; the links out (also one that does not open),
/// the "…" menu, the owner's editing and credits, a collection whose library does not load, a file of unknown kind.

final _api = Api('http://nas:8484', 't');
const _urls = MethodChannel('plugins.flutter.io/url_launcher');

Map<String, dynamic> _mc(List<Map<String, dynamic>> l) => {'MediaContainer': {'Metadata': l}};

Map<String, dynamic> _movie({Map<String, dynamic> more = const {}}) => {
      'ratingKey': '1',
      'type': 'movie',
      'title': 'Heat',
      'year': 1995,
      'librarySectionID': 3,
      'extra': {
        'collections': ['Mann'],
        'metadata_source': 'tmdb',
        'ids': {'imdb': 'tt0113277'},
        'cast': [
          {'name': 'Al Pacino', 'role': 'Vincent Hanna', 'key': '10'},
        ],
      },
      'Extras': [
        {'ratingKey': '91', 'title': 'Hinter den Kulissen', 'extraType': 'behindTheScenes', 'duration': 600000, 'thumb': '/e/91'},
      ],
      'Media': [
        {'id': 1, 'height': 2160, 'Part': [{'key': '/p/1'}]},
        {'id': 2, 'height': 1080, 'Part': [{'key': '/p/2'}]},
      ],
      'catchUp': {'id': 7, 'from': 2400000, 'to': 2580000, 'parentIndex': 1, 'index': 3},
      ...more,
    };

void main() {
  final launched = <String>[];
  var opens = true;

  setUp(() {
    SharedPreferences.setMockInitialValues({'themeMusic': false});
    PlayerScreen.makePlayer = () => Player(platformPlayer: FakeMpv());
    PlayerScreen.debugNoVideo = true;
    launched.clear();
    opens = true;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(_urls, (c) async {
      launched.add('${(c.arguments as Map)['url']}');
      return opens;
    });
  });
  tearDown(() {
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
    RemotePlayer.stop();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(_urls, null);
  });

  FakeServer server(Map<String, dynamic> item, {Map<String, Object? Function(http.Request r)> more = const {}, bool admin = false}) => FakeServer({
        '/api/me': (_) => {'admin': admin},
        '/library/metadata/${item['ratingKey']}': (_) => _mc([item]),
        ...more,
      });

  Future<void> page(WidgetTester tester, FakeServer s, String id, {Size size = const Size(1280, 3000)}) async {
    bigWindow(tester, size: size);
    await s.run(() async {
      await tester.pumpWidget(const SizedBox());
      await tester.pumpWidget(MaterialApp(home: DetailScreen(api: _api, id: id)));
      await settle(tester);
    });
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f, [int frames = 10]) => s.run(() async {
        await tester.ensureVisible(f);
        await tester.tap(f);
        await settle(tester, frames);
      });

  /// The player that opened, closed again.
  Future<PlayerScreen> played(WidgetTester tester, FakeServer s) async {
    final p = tester.widget<PlayerScreen>(find.byType(PlayerScreen));
    await s.run(() async {
      Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
      await settle(tester, 20);
    });
    return p;
  }

  testWidgets('a chapter, an extra, the version chosen and "Previously on" each play', (tester) async {
    final s = server(_movie(), more: {
      '/library/metadata/1/chapters': (_) => {'MediaContainer': {'Chapter': [{'title': 'Chapter 2', 'start': 600000, 'thumb': '/c/2'}]}},
    });
    await page(tester, s, '1');
    expect(find.text('Kapitel 2'), findsOneWidget);
    expect(find.text('10:00'), findsOneWidget);
    await tap(tester, s, find.text('Kapitel 2'));
    var p = await played(tester, s);
    expect(p.item['viewOffset'], 600000);

    await tap(tester, s, find.text('Hinter den Kulissen'));
    p = await played(tester, s);
    expect(p.item['ratingKey'], '91');

    // The second version picked, then played.
    await tap(tester, s, find.byType(DropdownButton<int>));
    await tap(tester, s, find.text('1080p').last);
    await tap(tester, s, find.text('Abspielen'));
    p = await played(tester, s);
    expect(p.item['ratingKey'], '2', reason: 'the second version plays as its own id');

    await tap(tester, s, find.text('Was bisher geschah'));
    p = await played(tester, s);
    expect(p.item['ratingKey'], '7');
    expect(p.item['viewOffset'], 2400000);
    expect(p.catchUp?['until'], 2580000);
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('the cast\'s size is kept on the device; a person opens their page; the related titles show', (tester) async {
    SharedPreferences.setMockInitialValues({'castSize': 3.0, 'themeMusic': false});
    final s = server(_movie(), more: {
      '/library/metadata/1/related': (_) => {'MediaContainer': {'Hub': [{'title': 'Ähnliche Filme', 'Metadata': [{'ratingKey': '2', 'type': 'movie', 'title': 'Collateral'}]}]}},
    });
    await page(tester, s, '1');
    final slider = find.byType(Slider);
    expect(tester.widget<Slider>(slider).value, 1.6, reason: 'kept, within its bounds');
    // From the largest straight to the smallest: the cards shrink with their row at once (no overflow), then the middle.
    await s.run(() async {
      await tester.tapAt(tester.getRect(slider).centerLeft);
      await tester.pump();
      expect(tester.takeException(), isNull);
      await settle(tester, 2);
      expect(tester.widget<Slider>(slider).value, .7);
      await tester.tapAt(tester.getCenter(slider));
      await settle(tester, 2);
    });
    expect((await SharedPreferences.getInstance()).getDouble('castSize'), closeTo(1.15, .1));
    expect(find.text('Ähnliche Filme'), findsOneWidget);
    expect(find.text('Collateral'), findsWidgets);
    await tap(tester, s, find.text('Al Pacino'));
    final person = tester.widget<PersonScreen>(find.byType(PersonScreen));
    expect(person.keyId, '10');
    expect(person.name, 'Al Pacino');
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('the links out open in the browser; one that does not open is said; the mouse lights them', (tester) async {
    final s = server(_movie());
    await page(tester, s, '1');
    final imdb = find.text('IMDb').last;
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    addTearDown(mouse.removePointer);
    await mouse.moveTo(tester.getCenter(imdb));
    await tester.pump();
    expect(tester.widget<Text>(imdb).style?.color, isNotNull, reason: 'in the accent colour under the mouse');
    await tap(tester, s, imdb);
    expect(launched, ['https://www.imdb.com/title/tt0113277']);
    opens = false;
    await tap(tester, s, find.text('Letterboxd'));
    expect(find.text('Der Link ließ sich nicht öffnen'), findsOneWidget);
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('a show on TVmaze: its mark; the next episode plays; none, or a failing list, says why', (tester) async {
    var fail = false;
    final show = {'ratingKey': '20', 'type': 'show', 'title': 'Dark', 'leafCount': 3, 'viewedLeafCount': 1, 'extra': {'ids': {'tvmaze': 123}}};
    final s = server(show, more: {
      '/library/metadata/20/allLeaves': (_) => fail
          ? FakeServer.json({'error': 'Server startet neu'}, 503)
          : _mc([
              {'ratingKey': '21', 'type': 'episode', 'title': 'Geheimnisse', 'parentIndex': 1, 'index': 1, 'viewCount': 1},
              {'ratingKey': '22', 'type': 'episode', 'title': 'Lügen', 'parentIndex': 1, 'index': 2},
            ]),
      '/library/metadata/20/children': (_) => _mc([]),
    });
    await page(tester, s, '20');
    expect(find.text('TV'), findsOneWidget, reason: 'TVmaze\'s mark');
    await tap(tester, s, find.text('Nächste Folge'));
    expect((await played(tester, s)).item['ratingKey'], '22');
    fail = true;
    await tap(tester, s, find.text('Nächste Folge'));
    expect(find.text('Server startet neu'), findsOneWidget);
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('an artist: the songs in order, shuffled without the same artist twice in a row, or why not', (tester) async {
    var fail = false;
    final artist = {'ratingKey': '40', 'type': 'artist', 'title': 'Sampler', 'leafCount': 4};
    final s = server(artist, more: {
      '/library/metadata/40/allLeaves': (_) => fail
          ? FakeServer.json({'error': 'weg'}, 500)
          : _mc([
              for (final (i, a) in [(1, 'A'), (2, 'A'), (3, 'B'), (4, 'B')]) {'ratingKey': '4$i', 'type': 'track', 'title': 'Lied $i', 'grandparentTitle': a},
            ]),
      '/library/metadata/40/children': (_) => _mc([]),
    });
    await page(tester, s, '40');
    await tap(tester, s, find.widgetWithText(FilledButton, 'Abspielen'));
    var p = await played(tester, s);
    expect([p.item, ...p.queue].map((e) => e['ratingKey']), ['41', '42', '43', '44']);
    await tap(tester, s, find.text('Zufallswiedergabe'));
    p = await played(tester, s);
    final artists = [p.item, ...p.queue].map((e) => e['grandparentTitle']).toList();
    expect(artists, hasLength(4));
    for (var i = 1; i < 3; i++) {
      expect(artists[i], isNot(artists[i - 1]), reason: 'not the same artist twice while another is left');
    }
    fail = true;
    await tap(tester, s, find.widgetWithText(FilledButton, 'Abspielen'));
    expect(find.text('weg'), findsOneWidget);
    expect(find.byType(PlayerScreen), findsNothing);
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('a season\'s episode opens its page', (tester) async {
    final season = {'ratingKey': '30', 'type': 'season', 'title': 'Staffel 1', 'parentTitle': 'Dark', 'parentRatingKey': '20', 'leafCount': 1};
    final s = server(season, more: {
      '/library/metadata/30/children': (_) => _mc([{'ratingKey': '31', 'type': 'episode', 'title': 'Geheimnisse', 'index': 1, 'duration': 3000000}]),
    });
    await page(tester, s, '30');
    await tap(tester, s, find.text('1. Geheimnisse'));
    expect(tester.widgetList<DetailScreen>(find.byType(DetailScreen)).last.id, '31');
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('the "…" menu: history, a report, a playlist and another device', (tester) async {
    final s = server(_movie(), more: {
      '/api/history': (_) => {'history': []},
      '/library/metadata/1/history': (_) => {'history': []},
      '/playlists': (_) => _mc([]),
      '/api/players': (_) => {'players': []},
    });
    await page(tester, s, '1');
    for (final entry in ['Verlauf', 'Problem melden …', 'Zur Wiedergabeliste', 'Abspielen auf …']) {
      await tap(tester, s, find.byTooltip('Mehr'));
      await tap(tester, s, find.text(entry));
      expect(find.byType(Dialog), findsOneWidget, reason: entry);
      await s.run(() async {
        Navigator.of(tester.element(find.byType(Dialog))).pop();
        await settle(tester);
      });
    }
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('the owner: editing from the button and the menu, the credits; a collection whose library does not load', (tester) async {
    final s = server(_movie(more: {'Media': [{'id': 1, 'Part': [{'key': '/p/1'}]}]}), admin: true, more: {
      '/library/sections': (_) => FakeServer.json({'error': 'Bibliotheken weg'}, 500),
    });
    await page(tester, s, '1');
    expect(find.text('unbekannt'), findsOneWidget, reason: 'a video of unknown kind');
    await tap(tester, s, find.byTooltip('Details bearbeiten'));
    expect(find.byType(Dialog), findsOneWidget);
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop(false);
      await settle(tester);
    });
    await tap(tester, s, find.byTooltip('Verwalten'));
    await tap(tester, s, find.text('Details bearbeiten').last);
    expect(find.byType(Dialog), findsOneWidget);
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop(false);
      await settle(tester);
    });
    await tap(tester, s, find.byTooltip('Verwalten'));
    await tap(tester, s, find.text('Abspann …'));
    expect(find.byType(Dialog), findsOneWidget);
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop();
      await settle(tester);
    });
    await tap(tester, s, find.text('Mann'));
    expect(find.text('Bibliotheken weg'), findsOneWidget);
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });
}
