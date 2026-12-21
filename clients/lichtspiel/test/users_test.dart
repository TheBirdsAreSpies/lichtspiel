import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/users.dart';

/// Users & invites (admin): what each person may, what an admin cannot be kept from or take from themselves,
/// the libraries' picker (cancelled: nothing sent; "all": null, also for future ones), removing only after
/// asking, and the invites with their state.

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

final _users = [
  {'id': 1, 'username': 'fabian', 'display_name': 'Fabian', 'admin': true},
  {'id': 2, 'username': 'lizzie', 'admin': false, 'allowed_sections': [1, 9], 'max_age': 12, 'has_pin': true},
  {'id': 3, 'username': 'bo', 'admin': false, 'allowed_sections': [], 'screen_time': {'minutes': 90, 'weekend_minutes': 120, 'bedtime': '20:00', 'until': '07:00'}},
  {'id': 4, 'username': 'kim', 'admin': false, 'allow_download': true},
];

final _invites = [
  {'code': 'a', 'status': 'open', 'email': 'x@example.org', 'expires_at': 1798675200, 'note': 'Für dich', 'url': 'http://nas/i/a'},
  {'code': 'b', 'status': 'used', 'used_by': 'bo'},
  {'code': 'c', 'status': 'expired'},
];

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the page; [sent] gets every change asked of the server ("PATCH /api/users/2 {...}").
  Future<void> show(WidgetTester tester, List<String> sent, {List<Map<String, Object?>>? invites}) async {
    tester.view.physicalSize = const Size(1280, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      if (r.method != 'GET') sent.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
      switch (r.url.path) {
        case '/api/users':
          return _json({'users': _users});
        case '/api/invites':
          return _json({'invites': invites ?? _invites});
        case '/api/me':
          return _json({'id': 1, 'admin': true});
        case '/library/sections':
          return _json({'MediaContainer': {'Directory': [{'key': '1', 'type': 'movie', 'title': 'Filme'}, {'key': '2', 'type': 'show', 'title': 'Serien'}]}});
      }
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: UsersScreen(api: api)));
      await tester.pump();
      await tester.pump();
    }, () => client);
  }

  /// Runs [body] with the same server as [show] (the taps' requests go out through it).
  Future<void> act(WidgetTester tester, List<String> sent, Future<void> Function() body) => http.runWithClient(body, () => MockClient((r) async {
        if (r.method != 'GET') sent.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
        if (r.url.path == '/api/users') return _json({'users': _users});
        if (r.url.path == '/api/invites') return _json({'invites': _invites});
        if (r.url.path == '/api/me') return _json({'id': 1, 'admin': true});
        if (r.url.path == '/library/sections') {
          return _json({'MediaContainer': {'Directory': [{'key': '1', 'type': 'movie', 'title': 'Filme'}, {'key': '2', 'type': 'show', 'title': 'Serien'}]}});
        }
        return _json({});
      }));

  /// The card of [name].
  Finder card(String name) => find.ancestor(of: find.text(name), matching: find.byType(Card)).first;

  /// Whether the checkbox labelled [label] in [name]'s card is ticked, and whether it can be changed.
  (bool, bool) box(WidgetTester tester, String name, String label) {
    final row = find.ancestor(of: find.descendant(of: card(name), matching: find.text(label)), matching: find.byType(Row)).first;
    final c = tester.widget<Checkbox>(find.descendant(of: row, matching: find.byType(Checkbox)));
    return (c.value!, c.onChanged != null);
  }

  testWidgets('who may see which libraries: all, none, by name, and one that is gone by its number', (tester) async {
    await show(tester, []);
    expect(find.descendant(of: card('Fabian'), matching: find.text('Bibliotheken: alle (Admin)')), findsOneWidget);
    expect(find.descendant(of: card('lizzie'), matching: find.text('Bibliotheken: Filme, #9')), findsOneWidget);
    expect(find.descendant(of: card('bo'), matching: find.text('Bibliotheken: keine')), findsOneWidget);
    expect(find.descendant(of: card('kim'), matching: find.text('Bibliotheken: alle')), findsOneWidget);
  });

  testWidgets('yourself: no Password or Remove, and Admin cannot be taken off', (tester) async {
    await show(tester, []);
    expect(find.descendant(of: card('Fabian'), matching: find.text('(du)')), findsOneWidget);
    expect(find.descendant(of: card('Fabian'), matching: find.text('Passwort')), findsNothing);
    expect(find.descendant(of: card('Fabian'), matching: find.text('Entfernen')), findsNothing);
    expect(box(tester, 'Fabian', 'Admin'), (true, false));
    expect(find.descendant(of: card('lizzie'), matching: find.text('Entfernen')), findsOneWidget);
    expect(box(tester, 'lizzie', 'Admin'), (false, true));
  });

  testWidgets('an admin may always delete and download, has no library choice and no age limit', (tester) async {
    await show(tester, []);
    expect(box(tester, 'Fabian', 'Darf Dateien löschen'), (true, false));
    expect(box(tester, 'Fabian', 'Darf herunterladen'), (true, false));
    expect(find.descendant(of: card('Fabian'), matching: find.text('Ändern')), findsNothing);
    expect(find.descendant(of: card('Fabian'), matching: find.text('Altersgrenze:')), findsNothing);
    expect(box(tester, 'kim', 'Darf herunterladen'), (true, true));
    expect(box(tester, 'kim', 'Darf Dateien löschen'), (false, true));
    // "Hide unrated" only with an age limit.
    expect(find.descendant(of: card('lizzie'), matching: find.text('Ohne Altersfreigabe ausblenden')), findsOneWidget);
    expect(find.descendant(of: card('kim'), matching: find.text('Ohne Altersfreigabe ausblenden')), findsNothing);
    expect(find.descendant(of: card('lizzie'), matching: find.text('PIN 🔒')), findsOneWidget);
  });

  testWidgets('a tick is sent at once', (tester) async {
    final sent = <String>[];
    await show(tester, sent);
    await act(tester, sent, () async {
      await tester.tap(find.descendant(of: find.ancestor(of: find.descendant(of: card('kim'), matching: find.text('Darf Dateien löschen')), matching: find.byType(Row)).first, matching: find.byType(Checkbox)));
      await tester.pump();
      await tester.pump();
    });
    expect(sent, ['PATCH /api/users/4 {"allow_delete":true}']);
  });

  testWidgets('the libraries: cancelled sends nothing, one taken off sends the rest (as numbers), "all" sends null', (tester) async {
    final sent = <String>[];
    await show(tester, sent);
    Future<void> change(String name) async {
      await tester.tap(find.descendant(of: card(name), matching: find.text('Ändern')).first);
      await tester.pumpAndSettle();
    }

    await act(tester, sent, () async {
      await change('kim');
      expect(find.text('Bibliotheken für kim'), findsOneWidget);
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle();
      expect(sent, isEmpty, reason: 'a cancelled choice was sent');

      // kim sees all: taking off "all" and then "Serien" leaves "Filme".
      await change('kim');
      await tester.tap(find.text('Alle, auch künftige'));
      await tester.pump();
      await tester.tap(find.text('Serien'));
      await tester.pump();
      await tester.tap(find.text('OK'));
      await tester.pumpAndSettle();
      expect(sent.last, 'PATCH /api/users/4 {"allowed_sections":[1]}');

      // bo sees none: "all" gives null (all, also future ones).
      await change('bo');
      await tester.tap(find.text('Alle, auch künftige'));
      await tester.pump();
      await tester.tap(find.text('OK'));
      await tester.pumpAndSettle();
      expect(sent.last, 'PATCH /api/users/3 {"allowed_sections":null}');
    });
  });

  testWidgets('screen time: in a line on the card, changed in its dialog (a bedtime needs both times)', (tester) async {
    final sent = <String>[];
    await show(tester, sent);
    expect(find.descendant(of: card('bo'), matching: find.text('Bildschirmzeit: 1,5 Std. am Tag · 2 Std. am Wochenende · Schlafenszeit 20:00–07:00')), findsOneWidget);
    expect(find.descendant(of: card('kim'), matching: find.text('Bildschirmzeit: keine Grenze')), findsOneWidget);
    await act(tester, sent, () async {
      await tester.tap(find.byKey(const ValueKey('screen-3')));
      await tester.pumpAndSettle();
      expect(find.text('Bildschirmzeit für bo'), findsOneWidget);
      final fields = find.byType(TextField);
      await tester.enterText(fields.at(0), '60');
      await tester.enterText(fields.at(1), '');
      await tester.enterText(fields.at(3), '');
      await tester.tap(find.text('Speichern'));
      await tester.pump();
      expect(find.text('Eine Schlafenszeit braucht beide Zeiten, von und bis'), findsOneWidget);
      expect(sent, isEmpty);
      await tester.enterText(fields.at(3), '06:30');
      await tester.tap(find.text('Speichern'));
      await tester.pumpAndSettle();
      expect(sent, ['PATCH /api/users/3 {"screen_time":{"minutes":60,"weekend_minutes":null,"bedtime":"20:00","until":"06:30"}}']);
    });
  });

  testWidgets('removing someone asks first, and only "Yes" removes', (tester) async {
    final sent = <String>[];
    await show(tester, sent);
    await act(tester, sent, () async {
      await tester.tap(find.descendant(of: card('bo'), matching: find.text('Entfernen')));
      await tester.pumpAndSettle();
      expect(find.text('bo entfernen?'), findsOneWidget);
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle();
      expect(sent, isEmpty);
      await tester.tap(find.descendant(of: card('bo'), matching: find.text('Entfernen')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Ja'));
      await tester.pumpAndSettle();
    });
    expect(sent, ['DELETE /api/users/3']);
  });

  testWidgets('a PIN left empty removes it; a cancelled one sends nothing', (tester) async {
    final sent = <String>[];
    await show(tester, sent);
    await act(tester, sent, () async {
      await tester.tap(find.descendant(of: card('lizzie'), matching: find.text('PIN 🔒')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle();
      expect(sent, isEmpty);
      await tester.tap(find.descendant(of: card('lizzie'), matching: find.text('PIN 🔒')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('OK'));
      await tester.pumpAndSettle();
    });
    expect(sent, ['PATCH /api/users/2 {"pin":""}']);
  });

  testWidgets('the invites: open with its date and note and a link to copy, used by whom, expired', (tester) async {
    await show(tester, []);
    expect(find.text('x@example.org'), findsOneWidget);
    expect(find.text('offen bis ${_day(1798675200)} · Für dich'), findsOneWidget);
    expect(find.text('benutzt von bo'), findsOneWidget);
    expect(find.text('abgelaufen'), findsOneWidget);
    expect(find.text('jeder mit dem Link'), findsNWidgets(2));
    expect(find.byTooltip('Einladung zurückziehen'), findsOneWidget);
    expect(find.byTooltip('Löschen'), findsNWidgets(2));
    expect(find.byIcon(Icons.copy), findsOneWidget);
  });

  testWidgets('no invites says so', (tester) async {
    await show(tester, [], invites: []);
    expect(find.text('Keine Einladungen.'), findsOneWidget);
  });
}

String _day(int s) {
  final d = DateTime.fromMillisecondsSinceEpoch(s * 1000);
  return '${'${d.day}'.padLeft(2, '0')}.${'${d.month}'.padLeft(2, '0')}.${d.year}';
}
