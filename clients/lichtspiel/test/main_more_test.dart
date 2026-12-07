import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/i18n.dart';
import 'package:lichtspiel/main.dart';
import 'package:lichtspiel/screens/login.dart';
import 'package:lichtspiel/screens/shell.dart';
import 'package:lichtspiel/theme.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// More of the app's frame (lib/main.dart, beyond main_test.dart): a saved sign-in the server no longer knows
/// leads to the sign-in; signing in takes the account's look and language; a new language builds the screens
/// anew; the mouse's back button goes one screen back.

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({'server': 'http://192.168.1.20:8484'});
    FlutterSecureStorage.setMockInitialValues({'token': 'alt'});
  });
  tearDown(() async {
    I18n.lang.value = 'de';
    await AppTheme.set(theme: 'system', accentName: 'rose', dim: true, gray: false);
  });

  /// The server: the old token is refused, a new one gets the account with its look and language.
  MockClient server() => MockClient((r) async {
        if (r.url.path == '/api/me') {
          return r.headers.values.any((v) => v.contains('alt'))
              ? http.Response('{"error":"Please sign in"}', 401)
              : http.Response('{"id":1,"username":"fabian","prefs":{"theme":"dark","lang":"en"}}', 200, headers: {'content-type': 'application/json'});
        }
        return http.Response('{}', 200, headers: {'content-type': 'application/json'});
      });

  Future<void> frames(WidgetTester tester, [int n = 20]) async {
    for (var i = 0; i < n; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  testWidgets('a saved sign-in the server no longer knows: the sign-in; signing in takes the look and language of the account', (tester) async {
    await http.runWithClient(() async {
      await tester.pumpWidget(const LichtspielApp());
      await frames(tester);
      expect(find.byType(LoginScreen), findsOneWidget);
      tester.widget<LoginScreen>(find.byType(LoginScreen)).onSignedIn(Api('http://192.168.1.20:8484', 'neu'));
      await frames(tester);
      expect(find.byType(AppShell), findsOneWidget);
      expect(AppTheme.choice.value, 'dark');
      expect(I18n.lang.value, 'en');
      await tester.pumpWidget(const SizedBox());
      await tester.pump(Api.timeout);
    }, server);
  });

  testWidgets('a new language builds the screens anew; the mouse\'s back button goes one screen back', (tester) async {
    FlutterSecureStorage.setMockInitialValues({'token': 'neu'});
    await http.runWithClient(() async {
      await tester.pumpWidget(const LichtspielApp());
      await frames(tester);
      expect(find.byType(AppShell), findsOneWidget);
      I18n.lang.value = 'de';
      await frames(tester);
      NavigatorState nav() => Navigator.of(tester.element(find.byType(AppShell)));
      nav().push(MaterialPageRoute(builder: (_) => const Scaffold(body: Text('Unterseite'))));
      await frames(tester);
      expect(find.text('Unterseite'), findsOneWidget);
      // A click with the mouse's back button.
      final g = await tester.createGesture(kind: PointerDeviceKind.mouse, buttons: kBackMouseButton);
      await g.down(const Offset(200, 200));
      await g.up();
      await frames(tester);
      expect(find.text('Unterseite'), findsNothing);
      // A page open, then another language: the app starts again from its first screen.
      nav().push(MaterialPageRoute(builder: (_) => const Scaffold(body: Text('Unterseite'))));
      await frames(tester);
      I18n.lang.value = 'en';
      await frames(tester);
      expect(find.text('Unterseite'), findsNothing);
      expect(find.byType(AppShell), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await tester.pump(Api.timeout);
    }, server);
  });
}
