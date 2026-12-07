import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/remote.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// More of lib/remote.dart: an order to play opens the player over whatever was open (where it was left off,
/// said by whom), a title that cannot be found is left; the app in the background stops waiting and back in front
/// starts again; a connection that breaks is tried again; "Play on …" refused, or the remote control beside a device
/// that plays; the remote control's picture, its two sliders, and an order refused.

final _api = Api('http://nas:8484', 't');

Map<String, Object?> _mc(List<Object?> items) => {'MediaContainer': {'Metadata': items}};

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    PlayerScreen.makePlayer = () => Player(platformPlayer: FakeMpv());
    PlayerScreen.debugNoVideo = true;
  });
  tearDown(() {
    RemotePlayer.stop();
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
  });

  /// The app's screen with a page open over it, waiting for orders; [orders] answers each wait in turn (then 404).
  Future<FakeServer> waiting(WidgetTester tester, List<Object> orders, {Map<String, Object? Function(http.Request)> extra = const {}}) async {
    var n = 0;
    final server = FakeServer({
      '/api/players/wait': (_) => n < orders.length ? {'orders': orders[n++]} : FakeServer.json({}, 404),
      '/library/metadata/5': (_) => _mc([{'ratingKey': '5', 'type': 'movie', 'title': 'Heat', 'Media': [{'Part': [{'key': '/p/5'}]}]}]),
      '/library/metadata/5/decision': (_) => {'direct': '/library/parts/5/file.mkv', 'allowed': true},
      '/library/metadata/6': (_) => FakeServer.json({'error': 'weg'}, 404),
      ...extra,
    });
    bigWindow(tester, size: const Size(1280, 800));
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Scaffold(
          body: Builder(builder: (c) {
            return TextButton(
              onPressed: () {
                RemotePlayer.start(c, _api);
                Navigator.push(c, MaterialPageRoute(builder: (_) => const Scaffold(body: Text('Eine Seite'))));
              },
              child: const Text('los'),
            );
          }),
        ),
      ));
      await tester.tap(find.text('los'));
      await settle(tester, 10);
    });
    return server;
  }

  testWidgets('an order to play: the player opens over the start screen, where it was left off, and says by whom', (tester) async {
    final server = await waiting(tester, [
      [
        {'action': 'play', 'item': 6, 'by': 'lizzie', 'title': 'Weg'},
        {'action': 'play', 'item': 5, 'offset': 90000, 'by': 'lizzie', 'title': 'Heat'},
      ],
    ]);
    final p = tester.widget<PlayerScreen>(find.byType(PlayerScreen));
    expect(p.item['ratingKey'], '5');
    expect(p.item['viewOffset'], 90000);
    expect(find.text('lizzie hat „Heat“ gestartet.'), findsOneWidget);
    expect(find.text('lizzie hat „Weg“ gestartet.'), findsNothing, reason: 'a title not found is left');
    expect(find.text('Eine Seite'), findsNothing, reason: 'the page that was open is left');
    await server.run(() async {
      Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
      await settle(tester, 20);
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('in the background it stops waiting; back in front it waits again', (tester) async {
    final server = await waiting(tester, [[], [], [], []]);
    int waits() => server.asked.where((a) => a.startsWith('GET /api/players/wait')).length;
    expect(waits(), 1);
    await server.run(() async {
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.pump();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
      await tester.pump(const Duration(seconds: 6));
      expect(waits(), 1, reason: 'not asked again while hidden');
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.pump(const Duration(milliseconds: 100));
      expect(waits(), 2);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pump(const Duration(milliseconds: 100));
      expect(waits(), 2, reason: 'still in front: no second loop');
      RemotePlayer.stop();
      await tester.pump(const Duration(seconds: 6));
    });
  });

  testWidgets('a connection that breaks is tried again after ten seconds', (tester) async {
    var n = 0;
    await http.runWithClient(() async {
      await tester.pumpWidget(launcher((c) async => RemotePlayer.start(c, _api)));
      await tester.tap(find.text('los'));
      await tester.pump(const Duration(milliseconds: 100));
      expect(n, 1);
      await tester.pump(const Duration(seconds: 11));
      expect(n, 2);
      RemotePlayer.stop();
      await tester.pump(const Duration(seconds: 11));
    }, () => MockClient((_) async {
          n++;
          throw http.ClientException('Netz weg');
        }));
  });

  group('"Play on …"', () {
    final players = [
      {'id': 'tv', 'name': 'Wohnzimmer', 'product': 'Fire TV', 'mine': true, 'playing': 'Heat'},
    ];

    testWidgets('refused by the device: said', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/api/players': (_) => {'players': players}, 'POST /api/players/tv/play': (_) => FakeServer.json({'error': 'Gerät antwortet nicht'}, 504)});
      await server.run(() async {
        await tester.pumpWidget(launcher((c) => playOnDialog(c, _api, {'ratingKey': '5'})));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
        await tester.tap(find.text('Wohnzimmer'));
        await settle(tester, 6);
      });
      expect(find.text('Gerät antwortet nicht'), findsOneWidget);
      expect(find.byType(RemoteControlScreen), findsNothing);
    });

    testWidgets('the remote control beside a device that plays opens it, without playing anything', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/api/players': (_) => {'players': players}, '/api/players/tv': (_) => {'online': true}});
      await server.run(() async {
        await tester.pumpWidget(launcher((c) => playOnDialog(c, _api, {'ratingKey': '5'})));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
        await tester.tap(find.byTooltip('Fernbedienung'));
        await settle(tester, 6);
      });
      expect(find.widgetWithText(AppBar, 'Wohnzimmer'), findsOneWidget);
      expect(server.sent, isEmpty);
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('the remote control: its picture, the position and the volume dragged, an order refused', (tester) async {
    bigWindow(tester);
    final server = FakeServer({
      'GET /api/players/tv': (_) => {
            'online': true,
            'state': {'title': 'Dark', 'thumb': '/library/metadata/9/thumb', 'position': 0, 'duration': 3600000, 'paused': true, 'volume': 100},
          },
      'POST /api/players/tv/command': (r) => r.body.contains('stop') ? FakeServer.json({'error': 'Gerät schläft'}, 504) : {},
    });
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: RemoteControlScreen(api: _api, id: 'tv', name: 'Wohnzimmer')));
      await settle(tester, 3);
      expect(find.byType(Image), findsOneWidget);
      final sliders = find.byType(Slider);
      // The position: dragged to the middle, sent when let go.
      final pos = tester.getRect(sliders.first);
      await tester.dragFrom(pos.centerLeft + const Offset(24, 0), Offset(pos.width / 2 - 24, 0));
      await settle(tester, 2);
      // The volume: dragged to the far left.
      final vol = tester.getRect(sliders.last);
      await tester.dragFrom(vol.center, Offset(-vol.width, 0));
      await settle(tester, 2);
      await tester.tap(find.text('Beenden'));
      await settle(tester, 2);
    });
    final sent = server.sent.where((s) => s.startsWith('POST')).toList();
    expect(sent[0], matches(RegExp(r'"action":"seek","value":1[78]\d{5}')));
    expect(sent[1], 'POST /api/players/tv/command {"action":"volume","value":0}');
    expect(find.text('Gerät schläft'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });
}
