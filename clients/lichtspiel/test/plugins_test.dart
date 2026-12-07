import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/plugins.dart';

/// Admin → Plugins: the plugins on and off, switching them, their settings as fields or as JSON (each kind
/// of value sent back as it was: numbers, lists, ticks, nested JSON), what was typed kept while another
/// plugin changes, and a plugin's panel with its buttons.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, Object?> _plugin(String id, String name, {bool on = true, Map<String, Object?> settings = const {}}) =>
    {'id': id, 'name': name, 'version': '1.0', 'author': 'Lichtspiel', 'enabled': on, 'description': 'Was $name tut.', 'hooks': ['playback.started'], 'settings': settings};

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the page with [plugins] (asked anew each time); [sent] gets each change.
  Future<void> show(WidgetTester tester, List<Map<String, Object?>> Function() plugins, List<String> sent, Future<void> Function() body,
      {List<Map<String, Object?>> log = const [], Object Function(String path, String body)? answer}) async {
    tester.view.physicalSize = const Size(1280, 4000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      if (r.method != 'GET') sent.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
      if (r.url.path == '/api/plugins') return _json({'folder': '/data/plugins', 'plugins': plugins(), 'errors': ['kaputt/plugin.json: unlesbar'], 'events': ['playback.started', 'item.added']});
      if (r.url.path == '/api/plugins/log') return _json({'log': log});
      final a = answer?.call(r.url.path, r.body);
      if (a is int) return _json({'error': 'Fehler $a'}, a);
      return _json(a ?? {'ok': true});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: PluginsScreen(api: api)));
      await tester.pump();
      await tester.pump();
      await tester.pump();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  Future<void> tapAndWait(WidgetTester tester, Finder f) async {
    await tester.ensureVisible(f);
    await tester.tap(f);
    await tester.pump();
    await tester.pump();
    await tester.pump();
  }

  Finder card(String name) => find.ancestor(of: find.textContaining(name), matching: find.byType(Card)).first;
  Finder inCard(String name, Finder f) => find.descendant(of: card(name), matching: f);
  List<String> changes(List<String> sent) => sent;

  testWidgets('switched on first, then off; a broken one\'s error, the events and what they did lately', (tester) async {
    await show(tester, () => [_plugin('a', 'Aus-Plugin', on: false), _plugin('b', 'An-Plugin')], [], () async {
      expect(find.text('Eingeschaltet · 1'), findsOneWidget);
      expect(find.text('Ausgeschaltet · 1'), findsOneWidget);
      expect(tester.getTopLeft(find.textContaining('An-Plugin').first).dy, lessThan(tester.getTopLeft(find.textContaining('Aus-Plugin').first).dy));
      expect(find.text('An-Plugin  v1.0  von Lichtspiel'), findsOneWidget);
      expect(find.text('kaputt/plugin.json: unlesbar'), findsOneWidget);
      expect(find.widgetWithText(Chip, 'item.added'), findsOneWidget);
      expect(find.text('webhook · playback.started'), findsOneWidget);
      // A plugin switched off has its settings folded away until asked.
      expect(inCard('Aus-Plugin', find.text('Einstellungen speichern')), findsNothing);
      await tapAndWait(tester, inCard('Aus-Plugin', find.text('Einstellungen')));
      expect(inCard('Aus-Plugin', find.text('Einstellungen speichern')), findsOneWidget);
    }, log: [{'plugin': 'webhook', 'event': 'playback.started', 'ok': true, 'at': 1796000000}]);
  });

  testWidgets('switching on and off', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_plugin('a', 'Aus-Plugin', on: false), _plugin('b', 'An-Plugin')], sent, () async {
      await tapAndWait(tester, find.text('Einschalten'));
      await tapAndWait(tester, find.text('Ausschalten'));
    });
    expect(changes(sent), ['POST /api/plugins/a/enable', 'POST /api/plugins/b/disable']);
  });

  testWidgets('"Reload" says how many plugins it found', (tester) async {
    await show(tester, () => [], [], () async {
      expect(find.text('Noch keine Plugins installiert.'), findsOneWidget);
      await tapAndWait(tester, find.text('Neu laden'));
      expect(find.text('3 Plugin(s) gefunden'), findsOneWidget);
    }, answer: (path, _) => path == '/api/plugins/reload' ? {'count': 3} : {});
  });

  testWidgets('the settings as fields: each value goes back as the kind it was', (tester) async {
    final sent = <String>[];
    final settings = {'url': 'https://x', 'api_key': 'geheim', 'port': 8080, 'notify': true, 'users': ['anna', 'ben'], 'ids': [1, 2], 'rules': {'a': 1}};
    await show(tester, () => [_plugin('w', 'Webhook', settings: settings)], sent, () async {
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Api key')).obscureText, isTrue);
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Url')).obscureText, isFalse);
      await tester.enterText(find.widgetWithText(TextField, 'Port'), '9090,5');
      await tester.enterText(find.widgetWithText(TextField, 'Users'), 'anna\n\n carl \n{"name":"dora"}');
      await tester.enterText(find.widgetWithText(TextField, 'Ids'), '3\nvier');
      await tapAndWait(tester, find.text('Notify'));
      await tapAndWait(tester, find.text('Einstellungen speichern'));
      expect(find.text('Gespeichert'), findsOneWidget);
    });
    final put = sent.singleWhere((s) => s.startsWith('PUT'));
    expect(put.startsWith('PUT /api/plugins/w/settings '), isTrue);
    expect(jsonDecode(put.substring('PUT /api/plugins/w/settings '.length)), {
      'url': 'https://x', 'api_key': 'geheim', 'port': 9090.5, 'notify': false, 'users': ['anna', 'carl', {'name': 'dora'}], 'ids': [3, 'vier'], 'rules': {'a': 1},
    });
  });

  testWidgets('a number field with text, or broken nested JSON, is not sent and says why', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_plugin('w', 'Webhook', settings: {'port': 8080, 'rules': {'a': 1}})], sent, () async {
      await tester.enterText(find.widgetWithText(TextField, 'Port'), 'achtzig');
      await tapAndWait(tester, find.text('Einstellungen speichern'));
      expect(find.text('Port: bitte eine Zahl eingeben'), findsOneWidget);
      // (The next message waits for the one shown.)
      tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
      await tester.pump();
      await tester.enterText(find.widgetWithText(TextField, 'Port'), '80');
      await tester.enterText(find.widgetWithText(TextField, 'Rules'), '{kaputt');
      await tapAndWait(tester, find.text('Einstellungen speichern'));
      expect(find.textContaining('Rules: FormatException'), findsOneWidget);
    });
    expect(sent.where((s) => s.startsWith('PUT')), isEmpty);
  });

  testWidgets('as JSON and back, the values carry over; JSON that is not an object is refused', (tester) async {
    final sent = <String>[];
    await show(tester, () => [_plugin('w', 'Webhook', settings: {'url': 'https://x', 'port': 8080})], sent, () async {
      await tester.enterText(find.widgetWithText(TextField, 'Url'), 'https://y');
      await tapAndWait(tester, find.text('Als JSON bearbeiten'));
      final json = find.widgetWithText(TextField, 'Einstellungen (JSON)');
      expect(jsonDecode(tester.widget<TextField>(json).controller!.text), {'url': 'https://y', 'port': 8080});
      await tester.enterText(json, '[1, 2]');
      await tapAndWait(tester, find.text('Als Felder bearbeiten'));
      expect(find.text('Die Einstellungen müssen ein JSON-Objekt sein'), findsOneWidget);
      await tester.enterText(json, '{"url": "https://z", "port": 1}');
      await tapAndWait(tester, find.text('Als Felder bearbeiten'));
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Url')).controller!.text, 'https://z');
      await tapAndWait(tester, find.text('Einstellungen speichern'));
    });
    expect(sent.single, 'PUT /api/plugins/w/settings {"url":"https://z","port":1}');
  });

  testWidgets('a plugin without settings starts as JSON', (tester) async {
    await show(tester, () => [_plugin('w', 'Webhook')], [], () async {
      expect(find.widgetWithText(TextField, 'Einstellungen (JSON)'), findsOneWidget);
    });
  });

  testWidgets('what was typed and not saved stays while another plugin is switched on', (tester) async {
    final sent = <String>[];
    var bOn = false;
    await show(tester, () => [_plugin('a', 'Webhook', settings: {'url': 'https://x'}), _plugin('b', 'Zweites', on: bOn)], sent, () async {
      await tester.enterText(find.widgetWithText(TextField, 'Url'), 'https://noch-nicht-gespeichert');
      bOn = true;
      await tapAndWait(tester, find.text('Einschalten'));
      expect(find.text('Eingeschaltet · 2'), findsOneWidget);
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Url')).controller!.text, 'https://noch-nicht-gespeichert');
    });
  });

  group('a plugin\'s panel', () {
    /// Shows the panel of plugin "trakt"; the plugin answers each action from [answers].
    Future<void> panel(WidgetTester tester, Map<String, Object> answers, List<String> sent, Future<void> Function() body, {Set<String> on = const {}}) async {
      tester.view.physicalSize = const Size(1000, 1600);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await http.runWithClient(() async {
        await tester.pumpWidget(MaterialApp(home: PluginPageScreen(api: api, id: 'trakt', name: 'Trakt', on: on)));
        await tester.pump();
        await tester.pump();
        await body();
        await tester.pumpWidget(const SizedBox());
      }, () => MockClient((r) async {
            sent.add('${r.url.path} ${r.body}');
            final action = r.url.pathSegments.last;
            final a = answers['${r.url.pathSegments[2]}/$action'];
            if (a is int) return _json({'error': 'Fehler $a'}, a);
            return _json(a ?? {});
          }));
    }

    final first = {
      'title': 'Trakt',
      'text': 'Verbunden als lizzie',
      'buttons': [
        {'label': 'Abgleichen', 'action': 'sync', 'primary': true, 'working': 'Gleicht ab…'},
        {'label': 'Trennen', 'action': 'disconnect', 'confirm': 'Wirklich trennen?'},
        {'label': 'Letterboxd holen', 'action': 'import', 'plugin': 'letterboxd'},
      ],
    };

    testWidgets('its text and buttons; a button of another plugin only while that one is on', (tester) async {
      await panel(tester, {'trakt/panel': first}, [], () async {
        expect(find.text('Verbunden als lizzie'), findsOneWidget);
        expect(find.widgetWithText(FilledButton, 'Abgleichen'), findsOneWidget);
        expect(find.text('Letterboxd holen'), findsNothing);
      });
      await panel(tester, {'trakt/panel': first}, [], () async {
        expect(find.text('Letterboxd holen'), findsOneWidget);
      }, on: {'letterboxd'});
    });

    testWidgets('a button sends the language, says what came of it and shows the panel again', (tester) async {
      final sent = <String>[];
      await panel(tester, {
        'trakt/panel': first,
        'trakt/sync': {'message': 'Fertig.', 'matched': 10, 'marked': 3, 'rated': 2},
      }, sent, () async {
        await tester.tap(find.text('Abgleichen'));
        await tester.pump();
        await tester.pump();
        await tester.pump();
        expect(find.textContaining('Fertig.'), findsOneWidget);
        expect(find.textContaining(' 2 Bewertungen übernommen.'), findsOneWidget);
      });
      expect(sent.where((s) => s.startsWith('/api/plugins/trakt/call/sync')).single, '/api/plugins/trakt/call/sync {"lang":"de"}');
      expect(sent.where((s) => s.startsWith('/api/plugins/trakt/call/panel')), hasLength(2));
    });

    testWidgets('a button that asks first does nothing when cancelled', (tester) async {
      final sent = <String>[];
      await panel(tester, {'trakt/panel': first}, sent, () async {
        await tester.tap(find.text('Trennen'));
        await tester.pumpAndSettle();
        expect(find.text('Wirklich trennen?'), findsOneWidget);
        await tester.tap(find.text('Abbrechen'));
        await tester.pumpAndSettle();
      });
      expect(sent.where((s) => s.contains('disconnect')), isEmpty);
    });

    testWidgets('a button\'s new panel replaces the old one; an error is told', (tester) async {
      await panel(tester, {
        'trakt/panel': first,
        'trakt/sync': {'panel': {'title': 'Trakt', 'text': 'Code: 1234', 'buttons': []}},
        'trakt/disconnect': 500,
      }, [], () async {
        await tester.tap(find.text('Abgleichen'));
        await tester.pump();
        await tester.pump();
        await tester.pump();
        expect(find.text('Code: 1234'), findsOneWidget);
        expect(find.text('Abgleichen'), findsNothing);
      });
      await panel(tester, {'trakt/panel': first, 'trakt/disconnect': 500}, [], () async {
        await tester.tap(find.text('Trennen'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('OK'));
        await tester.pumpAndSettle();
        expect(find.textContaining('Fehler 500'), findsOneWidget);
        expect(find.text('Trennen'), findsOneWidget, reason: 'the button stayed busy');
      });
    });

    testWidgets('a panel that fails shows the error in its place', (tester) async {
      await panel(tester, {'trakt/panel': 500}, [], () async {
        expect(find.textContaining('Fehler 500'), findsOneWidget);
      });
    });
  });
}
