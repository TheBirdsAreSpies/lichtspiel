import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/remote.dart';
import 'package:lichtspiel/screens/downloads.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/tv_field.dart' show onTv;
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// More of a library's page (screens/library.dart): the titles picked played in order or shuffled (a show with
/// its episodes), downloaded, one edited by the owner; the letters' bar dragged with the big letter over the
/// posters; a TV's grid and its letters for the remote; a phone's row with the kinds and the sorting; the dice;
/// "Something short"; a page that fails to come; a filter menu with no kinds.

final _api = Api('http://nas:8484', 't');
const _movies = {'key': '1', 'type': 'movie', 'title': 'Filme'};

Map<String, dynamic> _mc(List<Map<String, dynamic>> l, {int? total}) => {'MediaContainer': {'totalSize': total ?? l.length, 'Metadata': l}};

Map<String, dynamic> _title(int i, {String type = 'movie'}) => {'ratingKey': '$i', 'id': i, 'type': type, 'title': 'Titel $i', 'Media': [{'Part': [{'key': '/p/$i'}]}]};

/// A library of [size] titles, A to Z in equal runs; [fail] says which pages fail.
FakeServer _server({int size = 4, bool Function(int start)? fail, String type = 'movie', Map<String, Object? Function(http.Request r)> more = const {}}) => FakeServer({
      '/library/sections/1/all': (r) {
        final start = int.parse(r.url.queryParameters['start'] ?? '0'), n = int.parse(r.url.queryParameters['size'] ?? '60');
        if (fail?.call(start) == true) return FakeServer.json({'error': 'Seite fehlt'}, 500);
        return _mc([for (var i = start; i < size && i < start + n; i++) _title(i + 1, type: type)], total: size);
      },
      '/library/sections/1/firstCharacter': (_) => {
            'MediaContainer': {'Directory': size < 26 ? [] : [for (var c = 0; c < 26; c++) {'key': String.fromCharCode(65 + c), 'title': String.fromCharCode(65 + c), 'size': size ~/ 26}]},
          },
      '/library/sections/1/filters': (_) => {'MediaContainer': {'Filter': []}},
      for (var i = 1; i <= 4; i++) '/library/metadata/$i': (_) => _mc([_title(i, type: type)]),
      ...more,
    });

Future<void> _open(WidgetTester tester, FakeServer s, {Map<String, dynamic> section = _movies, Size size = const Size(1280, 900)}) async {
  bigWindow(tester, size: size);
  await s.run(() async {
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: _api, section: section)));
    await settle(tester);
  });
}

Future<void> _tap(WidgetTester tester, FakeServer s, Finder f, [int frames = 8]) => s.run(() async {
      await tester.ensureVisible(f);
      await tester.pump();
      await tester.tap(f);
      await settle(tester, frames);
    });

Future<void> _pick(WidgetTester tester, FakeServer s, List<String> titles) async {
  await s.run(() async {
    await tester.longPress(find.text(titles.first).first);
    await settle(tester, 4);
    await tester.tap(find.text('Auswählen'));
    await settle(tester, 4);
    for (final t in titles.skip(1)) {
      await tester.tap(find.text(t).first);
      await settle(tester, 4);
    }
  });
}

final _more = find.descendant(of: find.byType(BottomAppBar), matching: find.byType(PopupMenuButton<String>));

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    PlayerScreen.makePlayer = () => Player(platformPlayer: FakeMpv());
    PlayerScreen.debugNoVideo = true;
  });
  tearDown(() {
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
    Poster.admin = false;
    DownloadRights.allowed = false;
    RemotePlayer.stop();
  });

  Future<PlayerScreen> played(WidgetTester tester, FakeServer s) async {
    final p = tester.widget<PlayerScreen>(find.byType(PlayerScreen));
    await s.run(() async {
      Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
      await settle(tester, 20);
    });
    return p;
  }

  testWidgets('the titles picked play one after the other, a show with its episodes; shuffled too', (tester) async {
    final s = _server(more: {
      '/library/metadata/2/allLeaves': (_) => _mc([_title(21, type: 'episode'), _title(22, type: 'episode')]),
      '/library/metadata/2': (_) => _mc([{..._title(2), 'type': 'show'}]),
    });
    s.routes['/library/sections/1/all'] = (_) => _mc([_title(1), {..._title(2), 'type': 'show'}]);
    await _open(tester, s);
    await _pick(tester, s, ['Titel 1', 'Titel 2']);
    await _tap(tester, s, find.widgetWithText(FilledButton, 'Abspielen'));
    var p = await played(tester, s);
    expect([p.item, ...p.queue].map((e) => e['ratingKey']), ['1', '21', '22']);
    await _tap(tester, s, _more);
    await _tap(tester, s, find.text('Zufallswiedergabe'));
    p = await played(tester, s);
    expect([p.item, ...p.queue].map((e) => e['ratingKey']).toSet(), {'1', '21', '22'});
    await s.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('episodes that cannot be listed: said', (tester) async {
    final s = _server(type: 'show', more: {'/library/metadata/1/allLeaves': (_) => FakeServer.json({'error': 'Serie weg'}, 404)});
    await _open(tester, s, section: const {'key': '1', 'type': 'show', 'title': 'TV'});
    await _pick(tester, s, ['Titel 1']);
    await _tap(tester, s, find.widgetWithText(FilledButton, 'Abspielen'));
    expect(find.text('Serie weg'), findsOneWidget);
  });

  testWidgets('who may download gets it in the menu; the owner edits one title, or is told why not', (tester) async {
    DownloadRights.allowed = true;
    Poster.admin = true;
    final s = _server(more: {'/library/metadata/2': (_) => FakeServer.json({'error': 'Titel weg'}, 404)});
    await _open(tester, s);
    await _pick(tester, s, ['Titel 1']);
    await _tap(tester, s, _more);
    await _tap(tester, s, find.text('Herunterladen …'));
    expect(find.byType(AlertDialog), findsOneWidget);
    await _tap(tester, s, find.text('Abbrechen'));
    await _tap(tester, s, find.text('Bearbeiten'));
    expect(find.byType(Dialog), findsOneWidget);
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop(false);
      await settle(tester);
    });
    expect(find.text('Gespeichert'), findsOneWidget);
    await _tap(tester, s, find.text('Auswahl aufheben'));
    await _pick(tester, s, ['Titel 2']);
    await _tap(tester, s, find.text('Bearbeiten'));
    // (The message waits behind "Gespeichert".)
    expect(s.asked, contains('GET /library/metadata/2'));
    expect(find.byType(Dialog), findsNothing);
  });

  testWidgets('dragging along the letters: the big letter over the posters, gone when let go', (tester) async {
    final s = _server(size: 260);
    await _open(tester, s);
    final bar = tester.getRect(find.text('A').last).center;
    await s.run(() async {
      final g = await tester.startGesture(bar);
      await g.moveBy(const Offset(0, 30));
      await tester.pump();
      await g.moveBy(const Offset(0, 60));
      await settle(tester, 4);
      expect(find.byWidgetPredicate((w) => w is Text && (w.style?.fontSize ?? 0) == 52), findsOneWidget);
      await g.up();
      await settle(tester, 4);
    });
    expect(find.byWidgetPredicate((w) => w is Text && (w.style?.fontSize ?? 0) == 52), findsNothing);
  });

  group('a TV', () {
    setUp(() => onTv = true);
    tearDown(() => onTv = false);

    testWidgets('the grid lies in one list with the bar; a letter in focus stands in a circle and jumps there', (tester) async {
      final s = _server(size: 260);
      await _open(tester, s, size: const Size(960, 540));
      expect(tester.takeException(), isNull, reason: 'the tabs fit, or scroll');
      expect(find.byType(CustomScrollView), findsWidgets);
      final m = find.ancestor(of: find.text('M').last, matching: find.byType(InkWell)).first;
      await s.run(() async {
        Focus.of(tester.element(find.text('M').last)).requestFocus();
        await settle(tester, 4);
      });
      expect(find.descendant(of: m, matching: find.byWidgetPredicate((w) => w is Container && w.decoration is BoxDecoration && (w.decoration as BoxDecoration).shape == BoxShape.circle)), findsOneWidget);
      await _tap(tester, s, m, 20);
      expect(s.asked.where((a) => a.contains('/all?') && a.contains('start=120')), isNotEmpty);
    });

    testWidgets('with large text the tabs are wider than the screen: they scroll, and the last one comes in sight', (tester) async {
      final s = _server();
      bigWindow(tester, size: const Size(960, 540));
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(
          home: MediaQuery(
            data: const MediaQueryData(size: Size(960, 540), textScaler: TextScaler.linear(2)),
            child: LibraryScreen(api: _api, section: _movies),
          ),
        ));
        await settle(tester);
      });
      expect(tester.takeException(), isNull);
      final last = find.widgetWithText(TextButton, 'Wiedergabelisten');
      expect(tester.getRect(last).right, greaterThan(960), reason: 'off the screen at first');
      // The remote on the first tab, then ▶ along the row.
      await s.run(() async {
        Focus.of(tester.element(find.text('Empfohlen'))).requestFocus();
        await settle(tester, 4);
        for (var i = 0; i < 4; i++) {
          await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
          await settle(tester, 8);
        }
      });
      expect(Focus.of(tester.element(find.text('Wiedergabelisten'))).hasFocus, isTrue);
      expect(tester.getRect(last).right, lessThanOrEqualTo(960));
    });
  });

  testWidgets('a phone: the kinds of a show library and the sorting in the slim row; the count beside the name', (tester) async {
    final lists = <Map<String, String>>[];
    final s = _server(type: 'show');
    final all = s.routes['/library/sections/1/all']!;
    s.routes['/library/sections/1/all'] = (r) {
      lists.add(r.url.queryParameters);
      return all(r);
    };
    await _open(tester, s, section: const {'key': '1', 'type': 'show', 'title': 'TV'}, size: const Size(400, 900));
    expect(find.textContaining('4 Einträge'), findsWidgets);
    await _tap(tester, s, find.text('Staffeln'));
    expect(lists.last['type'], 'season');
    await _tap(tester, s, find.byIcon(Icons.sort));
    await _tap(tester, s, find.text('Jahr'));
    expect(lists.last['sort'], 'year:desc');
    await _tap(tester, s, find.byIcon(Icons.sort));
    await _tap(tester, s, find.text('Aufsteigend'));
    expect(lists.last['sort'], 'year:asc');
  });

  testWidgets('the dice shows one title; a dice that fails says why; "Something short" asks', (tester) async {
    var fail = false;
    final s = _server();
    final all = s.routes['/library/sections/1/all']!;
    s.routes['/library/sections/1/all'] = (r) => fail && r.url.queryParameters['size'] == '1' ? FakeServer.json({'error': 'Würfel weg'}, 500) : all(r);
    await _open(tester, s);
    await _tap(tester, s, find.byTooltip('Zufällig einen auswählen'));
    expect(find.byType(Dialog), findsOneWidget);
    await s.run(() async {
      Navigator.of(tester.element(find.byType(Dialog))).pop();
      await settle(tester);
    });
    fail = true;
    await _tap(tester, s, find.byTooltip('Zufällig einen auswählen'));
    expect(find.text('Würfel weg'), findsOneWidget);
    await _tap(tester, s, find.byTooltip('Etwas Kurzes'));
    expect(find.byType(Dialog), findsOneWidget);
  });

  testWidgets('a page further on that fails to come is said', (tester) async {
    final s = _server(size: 260, fail: (start) => start > 0);
    await _open(tester, s);
    await _tap(tester, s, find.text('Z').last, 20);
    expect(find.text('Seite fehlt'), findsOneWidget);
  });

  testWidgets('a filter menu without kinds says none were found', (tester) async {
    final s = _server(more: {'/library/sections/1/filters': (_) => {'MediaContainer': {'Filter': []}}});
    await _open(tester, s);
    await _tap(tester, s, find.text('Filter'), 10);
    expect(find.text('Keine gefunden.'), findsOneWidget);
  });
}
