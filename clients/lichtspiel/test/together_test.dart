import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/widgets/guest_link.dart' show GuestLinks;
import 'package:lichtspiel/widgets/together.dart';

void main() {
  final api = Api('http://nas:8484', 't');

  /// A server answering from [answers] by "METHOD path" (anything else: 404), keeping what was sent in [asked].
  MockClient server(Map<String, Object?> answers, List<String> asked) => MockClient((r) async {
        final key = '${r.method} ${r.url.path}';
        asked.add('$key${r.body.isEmpty ? '' : ' ${r.body}'}');
        if (!answers.containsKey(key)) return http.Response(jsonEncode({'error': 'Not found'}), 404, headers: {'content-type': 'application/json'});
        return http.Response(jsonEncode(answers[key]), 200, headers: {'content-type': 'application/json'});
      });

  Future<void> run(WidgetTester tester, MockClient client, Future<void> Function() body) => http.runWithClient(body, () => client);

  Future<void> page(WidgetTester tester, Future<void> Function(BuildContext) open) async {
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: Builder(builder: (c) => TextButton(onPressed: () => open(c), child: const Text('open'))))));
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
  }

  testWidgets('a room: the link and code, the people who may see it, inviting some', (tester) async {
    final asked = <String>[];
    final client = server({
      'POST /api/together': {'code': 'abc123'},
      'GET /api/together/abc123/people': {
        'people': [
          {'id': 2, 'name': 'Lizzie', 'online': true},
          {'id': 3, 'name': 'Bo'},
          {'id': 4, 'name': 'Kim', 'in_room': true},
        ],
      },
      'POST /api/together/abc123/invite': {},
    }, asked);
    await run(tester, client, () async {
      await page(tester, (c) => watchTogether(c, api, {'ratingKey': '7', 'viewOffset': 60000}));
      expect(asked.first, 'POST /api/together {"item":"7","position":60000}');
      expect(find.text('Gemeinsam ansehen'), findsOneWidget);
      expect(find.text('http://nas:8484/#/together/abc123'), findsOneWidget);
      expect(find.textContaining('abc123'), findsNWidgets(2));
      // Who is in the room already is not offered.
      expect(find.text('Lizzie'), findsOneWidget);
      expect(find.text('online'), findsOneWidget);
      expect(find.text('Kim'), findsNothing);
      FilledButton invite() => tester.widget<FilledButton>(find.widgetWithText(FilledButton, 'Einladen'));
      expect(invite().onPressed, isNull);
      await tester.tap(find.text('Bo'));
      await tester.pump();
      expect(invite().onPressed, isNotNull);
      await tester.tap(find.text('Einladen'));
      await tester.pumpAndSettle();
      expect(asked.last, 'POST /api/together/abc123/invite {"users":[3]}');
      expect(find.text('eingeladen'), findsOneWidget);
      expect(invite().onPressed, isNull);
      await tester.tap(find.text('Schließen'));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
    });
  });

  testWidgets('guests without an account: a link, letting them steer, ending it', (tester) async {
    GuestLinks.rooms = true;
    addTearDown(() => GuestLinks.rooms = false);
    final asked = <String>[];
    final client = server({
      'POST /api/together': {'code': 'x'},
      'GET /api/together/x/people': {'people': []},
      'POST /api/together/x/guest': {'guest': {'link': 'http://nas:8484/#/join/g1', 'control': false}, 'publicUrl': true},
      'DELETE /api/together/x/guest': {'ok': true},
    }, asked);
    await run(tester, client, () async {
      await page(tester, (c) => watchTogether(c, api, {'id': 7}));
      await tester.tap(find.text('Gäste einladen'));
      await tester.pumpAndSettle();
      expect(asked.last, 'POST /api/together/x/guest {}');
      expect(find.text('http://nas:8484/#/join/g1'), findsOneWidget);
      await tester.ensureVisible(find.text('Gäste dürfen auch abspielen, anhalten und springen'));
      await tester.tap(find.text('Gäste dürfen auch abspielen, anhalten und springen'));
      await tester.pumpAndSettle();
      expect(asked.last, 'POST /api/together/x/guest {"control":true}');
      await tester.ensureVisible(find.text('Beenden'));
      await tester.tap(find.text('Beenden'));
      await tester.pumpAndSettle();
      expect(asked.last, 'DELETE /api/together/x/guest');
      expect(find.text('Gäste einladen'), findsOneWidget);
    });
  });

  testWidgets('nobody else may see it; a room that cannot be opened is said', (tester) async {
    final client = server({'POST /api/together': {'code': 'x'}, 'GET /api/together/x/people': {'people': []}}, []);
    await run(tester, client, () async {
      await page(tester, (c) => watchTogether(c, api, {'id': 7}));
      expect(find.text('Sonst darf hier niemand diesen Titel sehen.'), findsOneWidget);
    });
    await tester.pumpWidget(const SizedBox());
    await run(tester, server({}, []), () async {
      await page(tester, (c) => watchTogether(c, api, {'id': 7}));
      expect(find.byType(AlertDialog), findsNothing);
      expect(find.byType(SnackBar), findsOneWidget);
    });
  });

  testWidgets('joining by a link or a code asks for the room', (tester) async {
    for (final typed in ['abc123', 'http://nas:8484/#/together/abc123', ' http://nas:8484/#/together/abc123/ ']) {
      final asked = <String>[];
      await run(tester, server({}, asked), () async {
        await page(tester, (c) => joinTogetherDialog(c, api));
        expect(find.text('Einem Raum beitreten'), findsOneWidget);
        await tester.enterText(find.byType(TextField), typed);
        await tester.tap(find.text('Beitreten'));
        await tester.pumpAndSettle();
      });
      // The room does not exist here: said, and no player opened.
      expect(asked, ['GET /api/together/abc123'], reason: typed);
      expect(find.byType(SnackBar), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    }
  });

  testWidgets('joining cancelled asks nothing', (tester) async {
    final asked = <String>[];
    await run(tester, server({}, asked), () async {
      await page(tester, (c) => joinTogetherDialog(c, api));
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle();
    });
    expect(asked, isEmpty);
  });

  testWidgets('an invitation from someone: shown once, "Nein, danke" declines it', (tester) async {
    final asked = <String>[];
    final client = server({
      'GET /api/together/invites': {
        'invites': [
          {'code': 'r1', 'by': 'Lizzie', 'title': 'Heat', 'members': ['Lizzie', 'Bo']},
        ],
      },
      'DELETE /api/together/r1/invite': {},
    }, asked);
    await run(tester, client, () async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: Builder(builder: (c) {
        TogetherInvites.start(c, api);
        return const SizedBox();
      }))));
      await tester.pump(const Duration(seconds: 15));
      await tester.pumpAndSettle();
      expect(find.text('Lizzie lädt dich ein, „Heat“ gemeinsam anzusehen.'), findsOneWidget);
      expect(find.text('Schon dabei: Bo'), findsOneWidget);
      await tester.tap(find.text('Nein, danke'));
      await tester.pumpAndSettle();
      expect(asked.last, 'DELETE /api/together/r1/invite');
      // The same invitation is not shown again.
      await tester.pump(const Duration(seconds: 15));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
      TogetherInvites.stop();
    });
  });
}
