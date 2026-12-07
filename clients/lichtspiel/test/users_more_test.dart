import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/users.dart';

import 'support/server.dart';

/// Users & invites beyond the ticks (users_test.dart): adding a local user (and what the server refuses),
/// inviting someone to some libraries with the link on the clipboard, a new password, the age limit, an
/// invite's link copied and the invite withdrawn or deleted, and what fails said.

final _users = [
  {'id': 1, 'username': 'fabian', 'admin': true},
  {'id': 2, 'username': 'lizzie', 'admin': false, 'max_age': 12},
];

final _invites = [
  {'code': 'a', 'status': 'open', 'expires_at': 1798675200, 'url': 'http://nas/i/a'},
  {'code': 'c', 'status': 'expired', 'email': 'alt@example.org'},
];

void main() {
  final api = Api('http://nas:8484', 't');
  late List<String> clipboard;

  setUp(() {
    clipboard = [];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') clipboard.add('${(call.arguments as Map)['text']}');
      return null;
    });
  });
  tearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));

  /// The server; [more] answers some requests otherwise (a refusal, a failure).
  FakeServer server([Map<String, Object? Function(http.Request)> more = const {}]) => FakeServer({
        'GET /api/users': (_) => {'users': _users},
        'GET /api/invites': (_) => {'invites': _invites},
        '/api/me': (_) => {'id': 1, 'admin': true},
        '/library/sections': (_) => {
              'MediaContainer': {
                'Directory': [
                  {'key': '1', 'type': 'movie', 'title': 'Filme'},
                  {'key': '2', 'type': 'show', 'title': 'Serien'},
                ],
              },
            },
        'POST /api/invites': (_) => {'url': 'http://nas/i/neu'},
        ...more,
      });

  Future<void> open(WidgetTester tester, FakeServer s) async {
    bigWindow(tester, size: const Size(1280, 1400));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: UsersScreen(api: api)));
      await settle(tester);
    });
  }

  /// Taps [f]; a message still shown is put away first (the next one would wait behind it).
  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
        await tester.pump();
        await tester.tap(f);
        await settle(tester, 12);
      });

  Finder inDialog(Finder f) => find.descendant(of: find.byType(AlertDialog), matching: f);
  Finder card(String name) => find.ancestor(of: find.text(name), matching: find.byType(Card)).first;
  int loads(FakeServer s) => s.asked.where((a) => a == 'GET /api/users').length;

  testWidgets('a local user: name, password, PIN, home profile and admin are sent; the page loads again', (tester) async {
    final s = server();
    await open(tester, s);
    await tap(tester, s, find.text('Lokaler Benutzer'));
    expect(find.text('Lokalen Benutzer anlegen'), findsOneWidget);
    await tester.enterText(find.widgetWithText(TextField, 'Benutzername'), 'anna');
    await tester.enterText(find.widgetWithText(TextField, 'Passwort (mindestens 6 Zeichen)'), 'geheim1');
    await tester.enterText(inDialog(find.byType(TextField)).at(2), '1234');
    await tap(tester, s, find.widgetWithText(SwitchListTile, 'Home-Profil'));
    await tap(tester, s, inDialog(find.widgetWithText(SwitchListTile, 'Admin')));
    await tap(tester, s, find.text('Hinzufügen'));
    expect(s.sent, contains('POST /api/users {"username":"anna","password":"geheim1","admin":true,"home":true,"pin":"1234"}'));
    expect(find.text('anna wurde angelegt'), findsOneWidget);
    expect(find.byType(AlertDialog), findsNothing);
    expect(loads(s), 2);
  });

  testWidgets('a local user the server refuses: why, in the dialog, which stays open', (tester) async {
    final s = server({'POST /api/users': (_) => FakeServer.json({'error': 'Den Namen gibt es schon'}, 400)});
    await open(tester, s);
    await tap(tester, s, find.text('Lokaler Benutzer'));
    await tester.enterText(find.widgetWithText(TextField, 'Benutzername'), 'lizzie');
    await tap(tester, s, find.text('Hinzufügen'));
    expect(inDialog(find.textContaining('Den Namen gibt es schon')), findsOneWidget);
    await tap(tester, s, inDialog(find.text('Abbrechen')));
    expect(find.byType(AlertDialog), findsNothing);
    expect(loads(s), 1);
  });

  testWidgets('an invite: to some libraries; the link goes on the clipboard and is shown', (tester) async {
    final s = server();
    await open(tester, s);
    await tap(tester, s, find.text('Einladen'));
    await tester.enterText(find.widgetWithText(TextField, 'E-Mail (optional)'), 'anna@example.org');
    await tester.enterText(find.widgetWithText(TextField, 'Nachricht (optional)'), 'Viel Spaß');
    await tester.enterText(find.widgetWithText(TextField, 'Link gilt (Tage)'), '14');
    await tap(tester, s, find.text('Zum Admin machen'));
    await tap(tester, s, find.text('Link erstellen'));

    expect(find.text('Bibliotheken für die Einladung'), findsOneWidget);
    await tap(tester, s, find.text('Alle, auch künftige'));
    await tap(tester, s, inDialog(find.text('Serien')));
    await tap(tester, s, inDialog(find.text('OK')));
    expect(s.sent, contains('POST /api/invites {"email":"anna@example.org","note":"Viel Spaß","days":14,"admin":true,"allowed_sections":[1]}'));
    expect(clipboard, ['http://nas/i/neu']);
    expect(find.text('Einladung bereit'), findsOneWidget);
    expect(find.text('http://nas/i/neu'), findsOneWidget);
    await tap(tester, s, inDialog(find.text('OK')));
    expect(loads(s), 2);
  });

  testWidgets('an invite: cancelled at the libraries sends nothing; to all of them sends no list', (tester) async {
    final s = server();
    await open(tester, s);
    await tap(tester, s, find.text('Einladen'));
    await tap(tester, s, find.text('Link erstellen'));
    await tap(tester, s, inDialog(find.text('Abbrechen')));
    expect(s.sent, isEmpty);

    await tap(tester, s, find.text('Einladen'));
    await tap(tester, s, find.text('Link erstellen'));
    await tap(tester, s, inDialog(find.text('OK')));
    expect(s.sent.single, 'POST /api/invites {"email":"","note":"","days":7,"admin":false}');
  });

  testWidgets('an invite the server refuses says why', (tester) async {
    final s = server({'POST /api/invites': (_) => FakeServer.json({'error': 'Keine Mails möglich'}, 500)});
    await open(tester, s);
    await tap(tester, s, find.text('Einladen'));
    await tap(tester, s, find.text('Link erstellen'));
    await tap(tester, s, inDialog(find.text('OK')));
    expect(find.textContaining('Keine Mails möglich'), findsOneWidget);
    expect(clipboard, isEmpty);
  });

  testWidgets('a new password for someone; one the server refuses says why; an empty one sends nothing', (tester) async {
    var refuse = false;
    final s = server({'PATCH /api/users/2': (_) => refuse ? FakeServer.json({'error': 'Zu kurz'}, 400) : {}});
    await open(tester, s);
    await tap(tester, s, find.descendant(of: card('lizzie'), matching: find.text('Passwort')));
    expect(find.text('Neues Passwort für lizzie'), findsOneWidget);
    await tester.enterText(inDialog(find.byType(TextField)), 'neu-123');
    await tap(tester, s, inDialog(find.text('OK')));
    expect(s.sent, ['PATCH /api/users/2 {"password":"neu-123"}']);
    expect(find.text('Passwort geändert'), findsOneWidget);

    refuse = true;
    await tap(tester, s, find.descendant(of: card('lizzie'), matching: find.text('Passwort')));
    await tester.enterText(inDialog(find.byType(TextField)), 'x');
    await s.run(() async {
      tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await settle(tester, 12);
    });
    expect(find.textContaining('Zu kurz'), findsOneWidget);

    await tap(tester, s, find.descendant(of: card('lizzie'), matching: find.text('Passwort')));
    await tap(tester, s, inDialog(find.text('OK')));
    expect(s.sent, hasLength(2));
  });

  testWidgets('the age limit and "Hide unrated" are sent; a change refused says why and shows what is kept', (tester) async {
    var refuse = false;
    final s = server({'PATCH /api/users/2': (_) => refuse ? FakeServer.json({'error': 'Nicht erlaubt'}, 403) : {}});
    await open(tester, s);
    await tap(tester, s, find.text('bis 12'));
    await tap(tester, s, find.text('bis 16').last);
    expect(s.sent.last, 'PATCH /api/users/2 {"max_age":16}');
    await tap(tester, s, find.descendant(of: find.ancestor(of: find.text('Ohne Altersfreigabe ausblenden'), matching: find.byType(Row)).first, matching: find.byType(Checkbox)));
    expect(s.sent.last, 'PATCH /api/users/2 {"block_unrated":true}');
    final before = loads(s);

    refuse = true;
    await tap(tester, s, find.descendant(of: find.ancestor(of: find.descendant(of: card('lizzie'), matching: find.text('Home-Profil')), matching: find.byType(Row)).first, matching: find.byType(Checkbox)));
    expect(find.textContaining('Nicht erlaubt'), findsOneWidget);
    expect(loads(s), before + 1, reason: 'loaded again, to show what the server kept');
  });

  testWidgets("an open invite's link is copied; it is withdrawn, an expired one deleted, after asking", (tester) async {
    final s = server({'DELETE /api/invites/c': (_) => FakeServer.json({'error': 'Schon weg'}, 404)});
    await open(tester, s);
    expect(find.text('alt@example.org'), findsOneWidget);
    await tap(tester, s, find.byTooltip('Link kopieren'));
    expect(clipboard, ['http://nas/i/a']);
    expect(find.text('Link kopiert'), findsOneWidget);

    await tap(tester, s, find.byTooltip('Einladung zurückziehen'));
    expect(find.text('Diese Einladung zurückziehen?'), findsOneWidget);
    await tap(tester, s, find.text('Abbrechen'));
    expect(s.sent, isEmpty);
    await tap(tester, s, find.byTooltip('Einladung zurückziehen'));
    await tap(tester, s, find.text('Ja'));
    expect(s.sent, ['DELETE /api/invites/a']);

    await tap(tester, s, find.byTooltip('Löschen'));
    expect(find.text('Diese Einladung löschen?'), findsOneWidget);
    await tap(tester, s, find.text('Ja'));
    expect(s.sent.last, 'DELETE /api/invites/c');
    expect(find.textContaining('Schon weg'), findsOneWidget);
  });

  testWidgets('removing someone the server will not remove says why', (tester) async {
    final s = server({'DELETE /api/users/2': (_) => FakeServer.json({'error': 'Hat noch Downloads'}, 409)});
    await open(tester, s);
    await tap(tester, s, find.descendant(of: card('lizzie'), matching: find.text('Entfernen')));
    await tap(tester, s, find.text('Ja'));
    expect(find.textContaining('Hat noch Downloads'), findsOneWidget);
  });

  testWidgets('a page that does not load says why', (tester) async {
    final s = server({'GET /api/users': (_) => FakeServer.json({'error': 'Nur für Admins'}, 403)});
    await open(tester, s);
    expect(find.textContaining('Nur für Admins'), findsOneWidget);
  });
}
