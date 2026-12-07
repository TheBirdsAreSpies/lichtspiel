import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/remote.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// "Play on …" and the remote control: this app's player id kept, the wait for orders (handed to the open
/// player, said once more after a pause, given up on a server without it), what the open player reports,
/// picking a device to play on, and the remote control's page with what plays and its buttons.

class _Target implements RemoteTarget {
  final got = <String>[];
  Map<String, dynamic>? state = {'item': '5', 'title': 'Heat', 'position': 1000, 'paused': false};
  @override
  Map<String, dynamic>? remoteState() => state;
  @override
  void remoteCommand(String action, num? value) => got.add('$action${value == null ? '' : ' $value'}');
}

void main() {
  final api = Api('http://nas:8484', 't');
  setUp(() => SharedPreferences.setMockInitialValues({}));
  tearDown(RemotePlayer.stop);

  testWidgets("this app's player id is made once and kept", (tester) async {
    final id = await RemotePlayer.id();
    expect(id, matches(RegExp(r'^[0-9a-f]{32}$')));
    expect((await SharedPreferences.getInstance()).getString('playerId'), id);
    expect(await RemotePlayer.id(), id);
  });

  testWidgets('waiting for orders: they go to the open player, an empty quick answer waits 5 s, a server without it is left alone', (tester) async {
    final target = _Target();
    var answers = 0;
    final server = FakeServer({
      '/api/players/wait': (_) => switch (++answers) {
            1 => {'orders': [{'action': 'toggle'}, {'action': 'seek', 'value': 60000}, 'nonsense']},
            2 => {'orders': []},
            _ => FakeServer.json({'error': 'Not found'}, 404),
          },
      'POST /api/players/state': (_) => {'watched': false},
    });
    await server.run(() async {
      await tester.pumpWidget(launcher((c) async => RemotePlayer.start(c, api)));
      RemotePlayer.attach(target);
      await tester.tap(find.text('los'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(target.got, ['toggle', 'seek 60000']);
      // The quick empty answer: asked again only after five seconds.
      expect(answers, 2);
      await tester.pump(const Duration(seconds: 4));
      expect(answers, 2);
      await tester.pump(const Duration(seconds: 2));
      expect(answers, 3);
      // 404: no more asking.
      await tester.pump(const Duration(seconds: 30));
      expect(answers, 3);
      RemotePlayer.detach(target);
      await tester.pump();
    });
    final wait = server.asked.firstWhere((a) => a.startsWith('GET /api/players/wait'));
    final q = Uri.parse(wait.substring(4)).queryParameters;
    expect(q['id'], await RemotePlayer.id());
    expect(q['product'], isNotEmpty);
    expect(q['name'], isNotEmpty);
    // What plays was reported when the player came, after the orders, and "nothing" when it closed.
    final states = server.sent.where((s) => s.startsWith('POST /api/players/state')).map((s) => jsonDecode(s.substring(s.indexOf(' {') + 1))['state']).toList();
    expect(states.first?['title'], 'Heat');
    expect(states.last, isNull);
    expect(states.length, greaterThanOrEqualTo(3));
  });

  testWidgets('an error while waiting is tried again after ten seconds', (tester) async {
    var answers = 0;
    final server = FakeServer({
      '/api/players/wait': (_) {
        answers++;
        return answers == 1 ? FakeServer.json({'error': 'Server startet neu'}, 503) : http.Response('{"orders":[]}', 200);
      },
    });
    await server.run(() async {
      await tester.pumpWidget(launcher((c) async => RemotePlayer.start(c, api)));
      await tester.tap(find.text('los'));
      await tester.pump(const Duration(milliseconds: 100));
      expect(answers, 1);
      await tester.pump(const Duration(seconds: 9));
      expect(answers, 1);
      await tester.pump(const Duration(seconds: 2));
      expect(answers, 2);
      RemotePlayer.stop();
      await tester.pump(const Duration(seconds: 10));
      expect(answers, 2, reason: 'stopped');
    });
  });

  testWidgets('a remote control that looks gets the state every second, otherwise every 15 seconds', (tester) async {
    var watched = false;
    final server = FakeServer({
      '/api/players/wait': (_) => FakeServer.json({}, 404),
      'POST /api/players/state': (_) => {'watched': watched},
    });
    final target = _Target();
    await server.run(() async {
      await tester.pumpWidget(launcher((c) async => RemotePlayer.start(c, api)));
      await tester.tap(find.text('los'));
      await tester.pump(const Duration(milliseconds: 100));
      RemotePlayer.attach(target);
      await tester.pump(const Duration(milliseconds: 100));
      int reports() => server.sent.where((s) => s.startsWith('POST /api/players/state')).length;
      final first = reports();
      await tester.pump(const Duration(seconds: 10));
      expect(reports(), first, reason: 'nobody looks');
      await tester.pump(const Duration(seconds: 5));
      expect(reports(), first + 1);
      watched = true;
      await tester.pump(const Duration(seconds: 15));
      final looked = reports();
      await tester.pump(const Duration(seconds: 3));
      expect(reports(), looked + 3);
      RemotePlayer.detach(target);
      await tester.pump();
    });
  });

  group('choosing a device', () {
    final players = [
      {'id': 'tv', 'name': 'Wohnzimmer', 'product': 'Fire TV', 'mine': true, 'playing': 'Heat'},
      {'id': 'pc', 'name': 'Arbeitszimmer', 'product': 'Windows', 'mine': false, 'user': 'lizzie'},
    ];

    testWidgets('"Play on …" lists the devices with what they play, and starts the title on the one picked', (tester) async {
      bigWindow(tester);
      final server = FakeServer({'/api/players': (_) => {'players': players}, '/api/players/pc': (_) => {'online': true}});
      await server.run(() async {
        await tester.pumpWidget(launcher((c) => playOnDialog(c, api, {'ratingKey': '5'})));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
        expect(find.text('Abspielen auf …'), findsOneWidget);
        expect(find.text('Fire TV\nspielt „Heat“'), findsOneWidget);
        expect(find.text('Windows · lizzie'), findsOneWidget);
        expect(find.byTooltip('Fernbedienung'), findsOneWidget, reason: 'only beside the one that plays something');
        await tester.tap(find.text('Arbeitszimmer'));
        await settle(tester, 6);
      });
      expect(server.asked.first, startsWith('GET /api/players?self='));
      expect(server.sent, ['POST /api/players/pc/play {"item":"5"}']);
      // Then the remote control for it.
      expect(find.widgetWithText(AppBar, 'Arbeitszimmer'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('no other device says how to get one listed; a refusal is said', (tester) async {
      await FakeServer({'/api/players': (_) => {'players': []}}).run(() async {
        await tester.pumpWidget(launcher((c) => remoteControlDialog(c, api)));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
      });
      expect(find.textContaining('Lichtspiel auf dem Fernseher'), findsOneWidget);
      await tester.tap(find.text('Abbrechen'));
      await settle(tester, 6);
      await FakeServer({'/api/players': (_) => FakeServer.json({'error': 'Server startet neu'}, 503)}).run(() async {
        await tester.tap(find.text('los'));
        await settle(tester, 6);
      });
      expect(find.text('Server startet neu'), findsOneWidget);
    });
  });

  group('the remote control', () {
    Future<FakeServer> open(WidgetTester tester, Object? Function(http.Request) answer) async {
      bigWindow(tester);
      final server = FakeServer({'GET /api/players/tv': answer});
      await server.run(() async {
        await tester.pumpWidget(MaterialApp(home: RemoteControlScreen(api: api, id: 'tv', name: 'Wohnzimmer')));
        await settle(tester, 3);
      });
      return server;
    }

    testWidgets('shows what plays, and its buttons send orders, shown at once', (tester) async {
      final server = await open(tester, (_) => {
            'online': true,
            'state': {'title': 'Dark', 'subtitle': 'S1 · E1', 'position': 65000, 'duration': 3600000, 'paused': false, 'volume': 80, 'next': 'S1 · E2'},
          });
      expect(find.text('Dark'), findsOneWidget);
      expect(find.text('S1 · E1'), findsOneWidget);
      expect(find.text('1:05'), findsOneWidget);
      expect(find.text('-58:55'), findsOneWidget);
      await server.run(() async {
        await tester.tap(find.byTooltip('+30 s'));
        await tester.pump();
        expect(find.text('1:35'), findsOneWidget, reason: 'shown before the server answers');
        await tester.tap(find.byTooltip('-10 s'));
        await tester.tap(find.byTooltip('Pause'));
        await tester.pump();
        expect(find.byTooltip('Abspielen'), findsOneWidget);
        await tester.tap(find.text('Weiter: S1 · E2'));
        await tester.tap(find.text('Beenden'));
        await settle(tester, 2);
      });
      expect(server.sent, [
        'POST /api/players/tv/command {"action":"skip","value":30000}',
        'POST /api/players/tv/command {"action":"skip","value":-10000}',
        'POST /api/players/tv/command {"action":"toggle"}',
        'POST /api/players/tv/command {"action":"next"}',
        'POST /api/players/tv/command {"action":"stop"}',
      ]);
      // It keeps asking every second.
      final before = server.asked.where((a) => a.startsWith('GET')).length;
      await server.run(() => tester.pump(const Duration(seconds: 3)));
      expect(server.asked.where((a) => a.startsWith('GET')).length, before + 3);
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('nothing playing, the device gone, or the server refusing is said', (tester) async {
      await open(tester, (_) => {'online': true, 'state': null});
      expect(find.text('Auf Wohnzimmer läuft gerade nichts.'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await open(tester, (_) => {'online': false});
      expect(find.text('Wohnzimmer ist nicht mehr erreichbar. Ist die App dort offen?'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await open(tester, (_) => FakeServer.json({'error': 'Server startet neu'}, 503));
      expect(find.text('Server startet neu'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    });
  });
}
