import 'package:material_ui/material_ui.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/discovery.dart';
import 'package:lichtspiel/screens/login.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// Signing in: a server found on the home network taken when it is the only one, the home profiles (with a PIN
/// asked for), the password with the two-step code when the server wants one, and what goes wrong said in words.

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    FlutterSecureStorage.setMockInitialValues({});
  });

  final profiles = [
    {'id': 2, 'username': 'lizzie', 'display_name': 'Lizzie'},
    {'id': 3, 'username': 'bo', 'has_pin': true},
  ];

  /// A server at nas:8484 with two home profiles; a password sign-in answers from [login].
  FakeServer nas({Object? Function(http.Request)? login, Object? Function(http.Request)? home}) => FakeServer({
        '/api/status': (_) => {'name': 'NAS', 'machine_id': 'm1'},
        '/api/home': home ?? (_) => {'profiles': profiles},
        'POST /api/home/2/login': (_) => {'token': 'tok-lizzie'},
        'POST /api/home/3/login': (r) => r.body.contains('"pin":"1234"') ? {'token': 'tok-bo'} : FakeServer.json({'error': 'Wrong PIN'}, 403),
        'POST /api/login': login ?? (_) => {'token': 'tok-pw'},
      });

  Future<List<Api>> show(WidgetTester tester, FakeServer server, {List<FoundServer> found = const [], String? saved, Future<void> Function()? then}) async {
    if (saved != null) SharedPreferences.setMockInitialValues({'server': saved});
    bigWindow(tester, size: const Size(800, 1400));
    final signedIn = <Api>[];
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: LoginScreen(onSignedIn: signedIn.add, discover: () async => found)));
      await settle(tester, 4);
      await then?.call();
    });
    return signedIn;
  }

  Finder field(String label) => find.widgetWithText(TextField, label);

  testWidgets('the only server found on the network is taken and its home profiles are shown', (tester) async {
    final server = nas();
    await show(tester, server, found: const [FoundServer('Wohnzimmer', 'http://nas:8484', 'm1')]);
    expect(find.text('Im Netzwerk gefunden'), findsOneWidget);
    expect(find.text('Wohnzimmer'), findsOneWidget);
    expect(find.text('nas:8484'), findsOneWidget);
    expect(find.byIcon(Icons.check), findsOneWidget, reason: 'the server taken is ticked');
    expect(find.text('Oder Adresse eingeben'), findsOneWidget);
    expect(find.text('Lizzie'), findsOneWidget);
    expect(find.text('bo 🔒'), findsOneWidget);
    expect(find.text('oder mit Passwort anmelden'), findsOneWidget);
    expect(server.asked, contains('GET /api/home'));
  });

  testWidgets('with two servers found none is taken; a tap takes one', (tester) async {
    final server = nas();
    await show(tester, server, found: const [FoundServer('A', 'http://nas:8484', 'm1'), FoundServer('B', 'http://other:8484', 'm2')], then: () async {
      expect(find.byIcon(Icons.check), findsNothing);
      expect(find.text('Lizzie'), findsNothing);
      await tester.tap(find.text('A'));
      await settle(tester, 4);
    });
    expect(find.byIcon(Icons.check), findsOneWidget);
    expect(find.text('Lizzie'), findsOneWidget);
  });

  testWidgets('a profile without a PIN signs in at a tap, and the server is kept', (tester) async {
    final server = nas();
    final signedIn = await show(tester, server, saved: 'http://nas:8484', then: () async {
      await tester.tap(find.text('Lizzie'));
      await settle(tester, 4);
    });
    expect(server.sent, ['POST /api/home/2/login {"pin":"","device":"Lichtspiel App"}']);
    expect(signedIn.single.token, 'tok-lizzie');
    expect(signedIn.single.base, 'http://nas:8484');
    expect((await SharedPreferences.getInstance()).getString('server'), 'http://nas:8484');
  });

  testWidgets('a profile with a PIN asks for it; cancelled sends nothing, a wrong one is said', (tester) async {
    final server = nas();
    final signedIn = await show(tester, server, saved: 'nas', then: () async {
      await tester.tap(find.text('bo 🔒'));
      await settle(tester, 4);
      expect(find.text('PIN für bo'), findsOneWidget);
      await tester.tap(find.text('Abbrechen'));
      await settle(tester, 4);
      expect(server.sent, isEmpty);

      await tester.tap(find.text('bo 🔒'));
      await settle(tester, 4);
      await tester.enterText(find.byType(TextField).last, '0000');
      await tester.tap(find.widgetWithText(FilledButton, 'Anmelden').last);
      await settle(tester, 4);
      expect(find.text('Falsche PIN'), findsOneWidget);

      await tester.tap(find.text('bo 🔒'));
      await settle(tester, 4);
      await tester.enterText(find.byType(TextField).last, '1234');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await settle(tester, 4);
    });
    expect(server.sent.last, 'POST /api/home/3/login {"pin":"1234","device":"Lichtspiel App"}');
    expect(signedIn.single.token, 'tok-bo');
  });

  testWidgets('a password signs in; when the server wants a code, a field for it comes and the code is sent', (tester) async {
    final server = nas(login: (r) => r.body.contains('"code":"123456"') ? {'token': 'tok-pw'} : FakeServer.json({'error': 'Code required', 'needs_code': true}, 401));
    final signedIn = await show(tester, server, then: () async {
      expect(find.text('Lizzie'), findsNothing, reason: 'no address yet, so no profiles');
      await tester.enterText(field('Server'), 'nas');
      await tester.enterText(field('Benutzername'), 'fabian');
      await tester.enterText(field('Passwort'), 'geheim');
      await tester.tap(find.widgetWithText(FilledButton, 'Anmelden'));
      await settle(tester, 4);
      expect(field('Code aus der Authenticator-App'), findsOneWidget);
      await tester.enterText(field('Code aus der Authenticator-App'), '123456');
      await tester.tap(find.widgetWithText(FilledButton, 'Anmelden'));
      await settle(tester, 4);
    });
    expect(server.sent, [
      'POST /api/login {"username":"fabian","password":"geheim","device":"Lichtspiel App"}',
      'POST /api/login {"username":"fabian","password":"geheim","device":"Lichtspiel App","code":"123456"}',
    ]);
    expect(signedIn.single.token, 'tok-pw');
    expect(signedIn.single.base, 'http://nas:8484');
  });

  testWidgets("a wrong password is said as the server says it, with no hint about the address", (tester) async {
    final server = nas(login: (_) => FakeServer.json({'error': 'Nicht dieses Passwort'}, 401));
    await show(tester, server, saved: 'http://nas:8484', then: () async {
      await tester.enterText(field('Benutzername'), 'fabian');
      await tester.enterText(field('Passwort'), 'falsch');
      await tester.tap(find.widgetWithText(FilledButton, 'Anmelden'));
      await settle(tester, 4);
    });
    expect(find.text('Nicht dieses Passwort'), findsOneWidget);
    expect(field('Code aus der Authenticator-App'), findsNothing);
  });

  testWidgets('a server out of reach is said with a hint about the address', (tester) async {
    final server = FakeServer({'/api/status': (_) => throw http.ClientException('Connection refused')});
    final signedIn = await show(tester, server, saved: 'http://nas:8484', then: () async {
      await tester.enterText(field('Benutzername'), 'fabian');
      await tester.enterText(field('Passwort'), 'geheim');
      await tester.tap(find.widgetWithText(FilledButton, 'Anmelden'));
      await settle(tester, 4);
    });
    expect(signedIn, isEmpty);
    expect(find.text('Verbindung abgelehnt – läuft der Server?\nAdresse prüfen (z. B. 192.168.1.20:8484)'), findsOneWidget);
  });

  testWidgets('"Sign in with a code" needs an address first, and says when the server is out of reach', (tester) async {
    final server = FakeServer({'/api/status': (_) => throw http.ClientException('Connection refused')});
    await show(tester, server, then: () async {
      await tester.tap(find.text('Mit Code anmelden'));
      await settle(tester, 4);
      expect(find.text('Bitte zuerst die Server-Adresse eintragen.'), findsOneWidget);
      await tester.enterText(field('Server'), 'nas');
      await tester.tap(find.text('Mit Code anmelden'));
      await settle(tester, 4);
    });
    expect(server.asked, contains('GET /api/status'));
    expect(find.text('Verbindung abgelehnt – läuft der Server?\nAdresse prüfen (z. B. 192.168.1.20:8484)'), findsOneWidget);
  });

  testWidgets('home profiles the server does not offer (outside the home network) leave only the password', (tester) async {
    await show(tester, nas(home: (_) => FakeServer.json({'error': 'Only in the home network'}, 403)), saved: 'http://nas:8484');
    expect(find.text('oder mit Passwort anmelden'), findsNothing);
    expect(field('Passwort'), findsOneWidget);
  });
}
