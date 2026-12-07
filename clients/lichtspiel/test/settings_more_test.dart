import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/i18n.dart';
import 'package:lichtspiel/screens/libraries.dart';
import 'package:lichtspiel/screens/maintenance.dart';
import 'package:lichtspiel/screens/plugins.dart';
import 'package:lichtspiel/screens/server_settings.dart';
import 'package:lichtspiel/screens/settings.dart';
import 'package:lichtspiel/screens/users.dart';
import 'package:lichtspiel/theme.dart';
import 'package:lichtspiel/theme_music.dart';
import 'package:lichtspiel/update.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// More of the settings (screens/settings.dart, beyond settings_test.dart): the owner's buttons to the other
/// pages; the language; posters in black and white; the source code; what the server refuses on each tab (the
/// name, sharing, the banner, two-step sign-in, looking for an update, a new token, signing a device out, the
/// feed); a home layout that cannot be read; the subtitle size and the theme music on this device; the feed's
/// link copied.

const _err = 'Server sagt nein';

Map<String, Object?> _me({Map<String, Object?> prefs = const {}}) => {'id': 1, 'username': 'fabian', 'full_name': 'Fabian', 'two_factor': false, 'prefs': {...prefs}};

http.Response _no(http.Request _) => FakeServer.json({'error': _err}, 500);

void main() {
  final launched = <String>[];
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    FlutterSecureStorage.setMockInitialValues({});
    AppUpdate.available.value = null;
    launched.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), (c) async {
      launched.add('${(c.arguments as Map)['url']}');
      return true;
    });
  });
  tearDown(() async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), null);
    await AppTheme.set(theme: 'system', accentName: 'rose', dim: true, gray: false);
    I18n.lang.value = 'de';
  });

  Future<FakeServer> open(WidgetTester tester, Map<String, Object? Function(http.Request)> routes, {String tab = 'Konto', bool admin = false}) async {
    bigWindow(tester, size: const Size(1280, 2600));
    final server = FakeServer({'/api/plugins/panels': (_) => {'panels': []}, ...routes});
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: SettingsScreen(api: Api('http://nas:8484', 't'), admin: admin)));
      await settle(tester, 4);
      if (tab != 'Konto') {
        await tester.tap(find.text(tab));
        await settle(tester, 10);
      }
    });
    return server;
  }

  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        await tester.ensureVisible(f);
        await tester.pump();
        await tester.tap(f);
        await settle(tester, 6);
      });

  /// The message [text] is shown; then it is taken away, so the next one can be seen.
  Future<void> said(WidgetTester tester, String text) async {
    expect(find.text(text), findsOneWidget);
    ScaffoldMessenger.of(tester.element(find.byType(Scaffold).first)).removeCurrentSnackBar();
    await tester.pump();
  }

  testWidgets("the owner's buttons open the libraries, the server, the plugins, maintenance and the users", (tester) async {
    final s = await open(tester, {'/api/me': (_) => _me()}, admin: true);
    for (final (label, type) in [
      ('Bibliotheken', LibrariesScreen),
      ('Server', ServerSettingsScreen),
      ('Plugins', PluginsScreen),
      ('Wartung', MaintenanceScreen),
      ('Benutzer & Einladungen', UsersScreen),
    ]) {
      await tap(tester, s, find.widgetWithText(TextButton, label));
      expect(find.byType(type), findsOneWidget, reason: label);
      await s.run(() async {
        Navigator.of(tester.element(find.byType(type))).pop();
        await settle(tester, 10);
      });
    }
  });

  testWidgets('the language, posters in black and white, the source code; a home layout that cannot be read is the usual one', (tester) async {
    final s = await open(tester, {'/api/me': (_) => _me(prefs: {'homeLayout': '{kaputt'})});
    expect(find.text('Banner oben'), findsOneWidget);
    await tap(tester, s, find.text('Gesehene Poster schwarz-weiß'));
    expect(AppTheme.watchedGray.value, isTrue);
    await tap(tester, s, find.text('Quellcode'));
    expect(launched, ['https://github.com/TheBirdsAreSpies/lichtspiel']);
    await tap(tester, s, find.text('Deutsch'));
    await tap(tester, s, find.text('English').last);
    expect(I18n.lang.value, 'en');
    expect(s.sent, ['POST /api/me/prefs {"watchedGray":"1"}', 'POST /api/me/prefs {"lang":"en"}']);
  });

  testWidgets('what the server refuses on the account is said: the name, sharing, the banner, two-step sign-in, an update', (tester) async {
    final s = await open(tester, {
      '/api/me': (_) => _me(),
      'POST /api/me/profile': _no,
      'POST /api/me/prefs': _no,
      'POST /api/me/2fa/setup': _no,
      '/api/app': (r) => r.url.queryParameters['look'] == '1' ? _no(r) : {'ready': false, 'latest': ''},
    });
    await tap(tester, s, find.text('Speichern'));
    await said(tester, _err);
    await tap(tester, s, find.text('Anderen zeigen, was ich schaue'));
    await said(tester, _err);
    await tap(tester, s, find.text('Banner oben'));
    await said(tester, _err);
    await tap(tester, s, find.text('Einrichten'));
    await said(tester, _err);
    await tap(tester, s, find.text('Nach Updates suchen'));
    await said(tester, _err);
  });

  testWidgets('the subtitle size and the theme music are kept on this device', (tester) async {
    final s = await open(tester, {'/api/me': (_) => _me()}, tab: 'Wiedergabe');
    await tap(tester, s, find.text('Normal'));
    await tap(tester, s, find.text('Groß').last);
    expect(s.sent, ['POST /api/me/prefs {"subSize":"130"}']);
    Finder switchOf(String label) => find.descendant(of: find.ancestor(of: find.text(label), matching: find.byType(Row)).first, matching: find.byType(Switch));
    await tap(tester, s, switchOf('Titelmusik spielen'));
    await tap(tester, s, switchOf('Titelmusik wiederholen'));
    final p = await SharedPreferences.getInstance();
    expect(p.getInt('subSize'), 130);
    expect(p.getBool(ThemeMusic.playKey), isFalse);
    expect(p.getBool(ThemeMusic.loopKey), isFalse);
    expect(s.sent, hasLength(1), reason: 'the theme music is not sent');
  });

  testWidgets('a new token or a device signed out that the server refuses is said', (tester) async {
    final s = await open(tester, {
      '/api/tokens': (_) => {'tokens': [{'id': 1, 'device': 'Firefox', 'created_at': 1700000000}]},
      'POST /api/tokens/rotate': _no,
      'DELETE /api/tokens/1': _no,
    }, tab: 'Geräte');
    await tap(tester, s, find.text('Token erneuern'));
    await tap(tester, s, find.text('Ja'));
    await said(tester, _err);
    await tap(tester, s, find.text('Abmelden'));
    await tap(tester, s, find.widgetWithText(FilledButton, 'Abmelden'));
    await said(tester, _err);
  });

  testWidgets("the feed's link is copied; a change the server refuses is said", (tester) async {
    String? copied;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied = '${(c.arguments as Map)['text']}';
      return null;
    });
    addTearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final s = await open(tester, {
      'GET /api/rss': (_) => {'enabled': true, 'url': 'http://nas:8484/rss/a1'},
      'POST /api/rss': _no,
    }, tab: 'Watchlist: RSS-Feed');
    await tap(tester, s, find.text('Link kopieren'));
    expect(copied, 'http://nas:8484/rss/a1');
    await said(tester, 'Link kopiert');
    await tap(tester, s, find.text('Neue Adresse'));
    await said(tester, _err);
    expect(find.text('http://nas:8484/rss/a1'), findsOneWidget, reason: 'the address stays');
  });
}
