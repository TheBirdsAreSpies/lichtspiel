import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/settings.dart';
import 'package:lichtspiel/theme.dart';
import 'package:lichtspiel/update.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// Your own settings: the account (name, sharing what you watch, the banner on home, the look, two-step
/// sign-in, the password, looking for an update), playback (the account's choices win, old names put right),
/// the devices signed in (sorted, signed out only after asking, the token renewed) and the watchlist feed.

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    FlutterSecureStorage.setMockInitialValues({});
    AppUpdate.available.value = null;
  });
  tearDown(() async {
    await AppTheme.set(theme: 'system', accentName: 'rose', dim: true, gray: false);
  });

  Map<String, Object?> me({bool twoFactor = false, Map<String, Object?> prefs = const {}}) =>
      {'id': 1, 'username': 'fabian', 'full_name': 'Fabian', 'two_factor': twoFactor, 'prefs': {...prefs}};

  Future<FakeServer> open(WidgetTester tester, Map<String, Object? Function(http.Request)> routes, {String tab = 'Konto', Api? api}) async {
    bigWindow(tester, size: const Size(1280, 2600));
    final server = FakeServer({'/api/plugins/panels': (_) => {'panels': []}, ...routes});
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: SettingsScreen(api: api ?? Api('http://nas:8484', 't'), admin: false)));
      await settle(tester, 4);
      if (tab != 'Konto') {
        await tester.tap(find.text(tab));
        await settle(tester, 10);
      }
    });
    return server;
  }

  Future<void> answer(WidgetTester tester, String text) async {
    await tester.enterText(find.byType(TextField).last, text);
    await tester.tap(find.text('OK'));
    await settle(tester, 6);
  }

  group('the account', () {
    testWidgets('the name is saved, sharing what you watch switched, the banner chosen as the web app keeps it', (tester) async {
      final server = await open(tester, {'/api/me': (_) => me(prefs: {'homeLayout': '{"rows":["continue"],"banner":true}'})});
      expect(find.text('Benutzername: fabian'), findsOneWidget);
      await server.run(() async {
        await tester.enterText(find.widgetWithText(TextField, 'Voller Name'), 'Fabian B.');
        await tester.tap(find.text('Speichern'));
        await settle(tester, 4);
        expect(find.text('Gespeichert'), findsOneWidget);
        await tester.tap(find.text('Anderen zeigen, was ich schaue'));
        await settle(tester, 4);
        await tester.tap(find.byType(DropdownButton<String>).first);
        await settle(tester, 6);
        await tester.tap(find.text('Nur Neues').last);
        await settle(tester, 6);
        await tester.tap(find.text('Banner oben'));
        await settle(tester, 4);
      });
      expect(find.text('Der Banner zeigt'), findsNothing, reason: 'no banner, nothing to choose');
      expect(server.sent.take(2), ['POST /api/me/profile {"full_name":"Fabian B."}', 'POST /api/me/prefs {"shareActivity":"0"}']);
      final layouts = [for (final s in server.sent.skip(2)) jsonDecode(jsonDecode(s.substring(s.indexOf('{')))['homeLayout'])];
      // The rows' order the web app set stays.
      expect(layouts, [
        {'rows': ['continue'], 'banner': true, 'bannerFrom': 'new'},
        {'rows': ['continue'], 'banner': false, 'bannerFrom': 'new'},
      ]);
    });

    testWidgets('the look is kept with the account', (tester) async {
      final server = await open(tester, {'/api/me': (_) => me()});
      await server.run(() async {
        await tester.tap(find.text('Dunkel'));
        await settle(tester, 4);
        await tester.tap(find.bySemanticsLabel('violet').first);
        await settle(tester, 4);
        await tester.tap(find.text('Gesehene Poster abdunkeln'));
        await settle(tester, 4);
      });
      expect(server.sent, ['POST /api/me/prefs {"theme":"dark"}', 'POST /api/me/prefs {"accent":"violet"}', 'POST /api/me/prefs {"watchedDim":"0"}']);
      expect(AppTheme.choice.value, 'dark');
      expect(AppTheme.accent.value, 'violet');
    });

    testWidgets('the password is changed with the old one and a new one; cancelled sends nothing', (tester) async {
      final server = await open(tester, {'/api/me': (_) => me()});
      await server.run(() async {
        await tester.tap(find.text('Passwort ändern'));
        await settle(tester, 6);
        expect(find.text('Aktuelles Passwort'), findsOneWidget);
        await tester.tap(find.text('Abbrechen'));
        await settle(tester, 6);
        expect(find.text('Neues Passwort (mindestens 6 Zeichen)'), findsNothing);

        await tester.tap(find.text('Passwort ändern'));
        await settle(tester, 6);
        await answer(tester, 'alt');
        await answer(tester, 'neues-geheim');
      });
      expect(server.sent, ['POST /api/me/password {"old":"alt","new":"neues-geheim"}']);
      expect(find.text('Passwort geändert'), findsOneWidget);
    });

    testWidgets('two-step sign-in: set up with the key and a code (a wrong one said), switched off with password and code', (tester) async {
      var on = false;
      final server = await open(tester, {
        '/api/me': (_) => me(twoFactor: on),
        'POST /api/me/2fa/setup': (_) => {'secret': 'JBSWY3DPEHPK3PXP', 'uri': 'otpauth://totp/Lichtspiel:fabian?secret=JBSWY3DPEHPK3PXP'},
        'POST /api/me/2fa/enable': (r) {
          if (!r.body.contains('123456')) return FakeServer.json({'error': 'Wrong code'}, 400);
          on = true;
          return {'ok': true};
        },
        'POST /api/me/2fa/disable': (_) {
          on = false;
          return {'ok': true};
        },
      });
      await server.run(() async {
        await tester.tap(find.text('Einrichten'));
        await settle(tester, 6);
        expect(find.text('Zweistufige Anmeldung einrichten'), findsOneWidget);
        expect(find.text('JBSWY3DPEHPK3PXP'), findsOneWidget);
        await tester.enterText(find.byType(TextField).last, '000000');
        await tester.tap(find.text('Einschalten'));
        await settle(tester, 6);
        expect(find.byType(AlertDialog), findsOneWidget, reason: 'a wrong code keeps the dialog open');
        await tester.enterText(find.byType(TextField).last, ' 123456 ');
        await tester.tap(find.text('Einschalten'));
        await settle(tester, 10);
        expect(find.text('Die Zwei-Faktor-Anmeldung ist eingeschaltet.'), findsOneWidget);

        await tester.tap(find.text('Ausschalten'));
        await settle(tester, 6);
        expect(find.text('Dein Passwort'), findsOneWidget);
        await answer(tester, 'geheim');
        await answer(tester, '654321');
      });
      expect(server.sent, [
        'POST /api/me/2fa/setup',
        'POST /api/me/2fa/enable {"code":"000000"}',
        'POST /api/me/2fa/enable {"code":"123456"}',
        'POST /api/me/2fa/disable {"password":"geheim","code":"654321"}',
      ]);
      expect(find.text('Ausgeschaltet'), findsOneWidget);
      expect(find.text('Einrichten'), findsOneWidget);
    });

    testWidgets('looking for an update says the app is up to date, or offers the newer one', (tester) async {
      var latest = '0.0.0';
      final server = await open(tester, {'/api/me': (_) => me(), '/api/app': (_) => {'ready': false, 'latest': latest}});
      expect(find.text('Diese App: ein eigener Build'), findsOneWidget);
      latest = '';
      await server.run(() async {
        await tester.tap(find.text('Nach Updates suchen'));
        await settle(tester, 6);
      });
      expect(server.asked, contains('GET /api/app?look=1'));
      expect(find.text('Die App ist aktuell'), findsOneWidget);
      latest = '9.0.0';
      await server.run(() async {
        await tester.tap(find.text('Nach Updates suchen'));
        await settle(tester, 6);
      });
      expect(find.text('Eine neue Version der App'), findsOneWidget);
      await tester.tap(find.text('Später'));
      await settle(tester, 10);
      expect(find.text('Version 9.0.0 ist da.'), findsOneWidget);
      expect(find.text('Aktualisieren'), findsOneWidget);
    });
  });

  group('playback', () {
    testWidgets("the account's choices win, and names older versions saved are put right on both", (tester) async {
      SharedPreferences.setMockInitialValues({'quality': '1080', 'subSize': 150, 'audioLang': 'en'});
      final server = await open(tester, {'/api/me': (_) => me(prefs: {'audioLang': 'de', 'autoNext': '0'})}, tab: 'Wiedergabe');
      final p = await SharedPreferences.getInstance();
      expect(p.getString('quality'), '1080p-20');
      // 150 % is as near to 130 as to 170: the smaller one.
      expect(p.getInt('subSize'), 130);
      expect(p.getString('audioLang'), 'de');
      expect(p.getBool('autoNext'), isFalse);
      expect(server.sent, ['POST /api/me/prefs {"quality":"1080p-20"}', 'POST /api/me/prefs {"subSize":"130"}']);
      expect(find.text('Deutsch'), findsOneWidget);
      expect(find.text('1080p 20 Mbit/s'), findsOneWidget);
    });

    testWidgets('a choice is kept on the device and with the account', (tester) async {
      final server = await open(tester, {'/api/me': (_) => me()}, tab: 'Wiedergabe');
      await server.run(() async {
        await tester.tap(find.byType(Switch).first);
        await settle(tester, 4);
        await tester.tap(find.text('Originalqualität'));
        await settle(tester, 6);
        await tester.tap(find.text('720p 4 Mbit/s').last);
        await settle(tester, 6);
      });
      expect(server.sent, ['POST /api/me/prefs {"autoNext":"0"}', 'POST /api/me/prefs {"quality":"720p-4"}']);
      final p = await SharedPreferences.getInstance();
      expect(p.getBool('autoNext'), isFalse);
      expect(p.getString('quality'), '720p-4');
    });
  });

  group('the devices', () {
    final tokens = [
      {'id': 1, 'device': 'Firefox', 'created_at': 1700000000, 'last_used': 1700000100},
      {'id': 2, 'device': 'Lichtspiel App', 'last_device': 'Pixel 8', 'current': true, 'created_at': 1700000000, 'last_used': 1800000000, 'last_ip': '192.168.1.5'},
      {'id': 3, 'created_at': 1750000000},
    ];

    testWidgets('newest first, this one marked, the name it signed in with when it calls itself otherwise now', (tester) async {
      await open(tester, {'/api/tokens': (_) => {'tokens': tokens}}, tab: 'Geräte');
      expect(find.text('dieses Gerät'), findsOneWidget);
      expect(find.text('Lichtspiel App'), findsOneWidget);
      expect(find.textContaining('192.168.1.5'), findsOneWidget);
      expect(_inOrder(tester, ['Pixel 8', 'Web-App', 'Firefox']), isTrue);
      expect(find.text('Abmelden'), findsNWidgets(2), reason: 'not for this device');
    });

    testWidgets('signing one out asks first', (tester) async {
      final server = await open(tester, {'/api/tokens': (_) => {'tokens': tokens}}, tab: 'Geräte');
      await server.run(() async {
        await tester.tap(find.text('Abmelden').first);
        await settle(tester, 6);
        expect(find.text('Dieses Gerät abmelden? Es muss sich neu anmelden.'), findsOneWidget);
        await tester.tap(find.text('Abbrechen'));
        await settle(tester, 6);
        expect(server.sent, isEmpty);
        await tester.tap(find.text('Abmelden').last);
        await settle(tester, 6);
        await tester.tap(find.widgetWithText(FilledButton, 'Abmelden'));
        await settle(tester, 6);
      });
      expect(server.sent, ['DELETE /api/tokens/1']);
    });

    testWidgets('renewing the token takes the new one into use and keeps it', (tester) async {
      final api = Api('http://nas:8484', 'old');
      final server = await open(tester, {'/api/tokens': (_) => {'tokens': tokens}, 'POST /api/tokens/rotate': (_) => {'token': 'new', 'revoked': 3}}, tab: 'Geräte', api: api);
      await server.run(() async {
        await tester.tap(find.text('Token erneuern'));
        await settle(tester, 6);
        expect(find.text('Ein neues Token erzeugen? Skripte mit dem alten Token funktionieren danach nicht mehr.'), findsOneWidget);
        await tester.tap(find.text('Ja'));
        await settle(tester, 6);
        expect(find.text('Neues Token; das alte gilt nicht mehr'), findsOneWidget);
        await tester.tap(find.text('Erneuern und überall sonst abmelden'));
        await settle(tester, 6);
        await tester.tap(find.text('Ja'));
        await settle(tester, 6);
      });
      expect(server.sent, ['POST /api/tokens/rotate {"all":false}', 'POST /api/tokens/rotate {"all":true}']);
      expect(api.token, 'new');
      expect(server.asked.last, 'GET /api/tokens', reason: 'listed anew');
      await tester.pump(const Duration(seconds: 5));
      await settle(tester, 10);
      expect(find.text('Neues Token; 2 andere Anmeldung(en) beendet'), findsOneWidget);
      expect((await Api.restore())?.token, 'new');
    });

    testWidgets('none, or a refusal, is said', (tester) async {
      await open(tester, {'/api/tokens': (_) => {'tokens': []}}, tab: 'Geräte');
      expect(find.text('Keine Geräte.'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await open(tester, {'/api/tokens': (_) => FakeServer.json({'error': 'Server startet neu'}, 503)}, tab: 'Geräte');
      expect(find.text('Server startet neu'), findsOneWidget);
    });
  });

  testWidgets('the watchlist feed is switched on, gets a new address and is switched off', (tester) async {
    var feed = <String, Object?>{'enabled': false};
    final server = await open(tester, {
      'GET /api/rss': (_) => feed,
      'POST /api/rss': (r) {
        final b = jsonDecode(r.body) as Map;
        if (b['enabled'] == true) feed = {'enabled': true, 'url': 'http://nas:8484/rss/a1'};
        if (b['regenerate'] == true) feed = {'enabled': true, 'url': 'http://nas:8484/rss/b2'};
        if (b['enabled'] == false) feed = {'enabled': false};
        return feed;
      },
    }, tab: 'Watchlist: RSS-Feed');
    await server.run(() async {
      await tester.tap(find.text('Einschalten'));
      await settle(tester, 4);
      expect(find.text('http://nas:8484/rss/a1'), findsOneWidget);
      await tester.tap(find.text('Neue Adresse'));
      await settle(tester, 4);
      expect(find.text('http://nas:8484/rss/b2'), findsOneWidget);
      await tester.tap(find.text('Ausschalten'));
      await settle(tester, 4);
    });
    expect(server.sent, ['POST /api/rss {"enabled":true}', 'POST /api/rss {"regenerate":true}', 'POST /api/rss {"enabled":false}']);
    expect(find.text('Einschalten'), findsOneWidget);
  });

  test('a time is written as a day and an hour, nonsense as a dash', () {
    final d = DateTime(2026, 3, 7, 9, 5);
    expect(fmtDateTime(d.millisecondsSinceEpoch / 1000), '07.03.2026 09:05');
    for (final x in [null, 0, -5, 'x', 9e12]) {
      expect(fmtDateTime(x), '–', reason: '$x');
    }
  });
}

/// The texts come in reading order, top to bottom.
bool _inOrder(WidgetTester tester, List<String> texts) {
  final at = [for (final t in texts) tester.getTopLeft(find.text(t)).dy];
  for (var i = 1; i < at.length; i++) {
    if (at[i] <= at[i - 1]) return false;
  }
  return true;
}
