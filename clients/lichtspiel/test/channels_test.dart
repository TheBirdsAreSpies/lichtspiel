import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/channels.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// Own channels: what is on now and next on each, the programme, the suggestions made with one tap, and no
/// making or changing for someone who is not an admin.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

final _now = DateTime.now().millisecondsSinceEpoch;
Map<String, Object?> _ep(int id, int index, String title) => {'id': id, 'ratingKey': '$id', 'type': 'episode', 'title': title, 'grandparentTitle': 'Lost', 'parentIndex': 1, 'index': index};
Map<String, Object?> _slot(int start, int minutes, Object item) => {'start': start, 'end': start + minutes * 60000, 'offset': _now - start, 'item': item};
final _lost = {'id': 1, 'name': 'Lost-TV', 'source': 'show', 'value': '30', 'section': null, 'shuffle': false, 'label': 'Lost',
  'now': _slot(_now - 10 * 60000, 40, _ep(32, 1, 'Pilot')), 'next': _slot(_now + 30 * 60000, 45, _ep(33, 2, 'Tabula Rasa'))};

void main() {
  final api = Api('http://nas:8484', 't');
  setUp(() => SharedPreferences.setMockInitialValues({}));

  Future<void> show(WidgetTester tester, List<String> sent, Future<void> Function() body, {bool admin = true}) async {
    tester.view.physicalSize = const Size(1200, 2000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      sent.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
      switch (r.url.path) {
        case '/api/channels':
          if (r.method == 'GET') return _json({'channels': [_lost], 'now': _now, 'can_edit': admin});
        case '/api/channels/1':
          return _json({'channel': {..._lost, 'guide': [_lost['now'], _lost['next']]}, 'now': _now});
        case '/api/channels/suggestions':
          return _json({'suggestions': [
            {'name': 'Komödie', 'source': 'genre', 'value': 'Komödie', 'shuffle': true, 'count': 40},
            {'name': 'James Bond', 'source': 'collection', 'value': 'James Bond', 'shuffle': false, 'count': 25},
          ]});
      }
      if (r.url.path.contains('thumb')) return http.Response('', 404);
      return _json({'ok': true});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: ChannelsScreen(api: api)));
      for (var i = 0; i < 4; i++) {
        await tester.pump();
      }
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  testWidgets('a channel with what is on now and what comes next', (tester) async {
    await show(tester, [], () async {
      expect(find.text('LOST-TV'), findsOneWidget);
      expect(find.text('Lost · S1E1 · Pilot'), findsOneWidget);
      expect(find.textContaining('Danach '), findsOneWidget);
      expect(find.textContaining('Lost · S1E2 · Tabula Rasa'), findsOneWidget);
      final bar = tester.widget<LinearProgressIndicator>(find.byType(LinearProgressIndicator));
      expect(bar.value, closeTo(.25, .01));
    });
  });

  testWidgets('the TV guide: every channel with its hours (also from a server that has only each one\'s own), kept on the device', (tester) async {
    final sent = <String>[];
    await show(tester, sent, () async {
      await tester.tap(find.text('Fernsehzeitung'));
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(sent, contains('GET /api/channels/1'));
      expect(find.byKey(const ValueKey('tv-guide')), findsOneWidget);
      expect(find.text('Lost-TV'), findsOneWidget);
      expect(find.textContaining('S1E1 · Pilot'), findsOneWidget);
      final next = find.ancestor(of: find.textContaining('S1E2 · Tabula Rasa'), matching: find.byType(InkWell));
      expect(tester.getSize(next).width, closeTo(45 * 5 - 3, .5));
      expect((await SharedPreferences.getInstance()).getBool('channelGuide'), isTrue);
    });
  });

  testWidgets('the programme of the next hours', (tester) async {
    await show(tester, [], () async {
      await tester.tap(find.byType(PopupMenuButton<String>));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Programm'));
      await tester.pumpAndSettle();
      expect(find.text('Programm von Lost-TV'), findsOneWidget);
      expect(find.text('Jetzt'), findsOneWidget);
      expect(find.descendant(of: find.byType(AlertDialog), matching: find.text('S1E2 · Tabula Rasa')), findsOneWidget);
    });
  });

  testWidgets('suggestions: all ticked, one taken off, the rest made with one tap', (tester) async {
    final sent = <String>[];
    await show(tester, sent, () async {
      await tester.tap(find.byTooltip('Vorschläge'));
      await tester.pumpAndSettle();
      expect(find.text('Genre · 40 Filme · gemischt'), findsOneWidget);
      await tester.tap(find.text('James Bond'));
      await tester.pump();
      await tester.tap(find.text('1 anlegen'));
      await tester.pumpAndSettle();
      expect(sent.where((s) => s.startsWith('POST')), ['POST /api/channels {"name":"Komödie","source":"genre","value":"Komödie","section":null,"shuffle":true}']);
    });
  });

  testWidgets('someone who is no admin: no making, changing or removing', (tester) async {
    await show(tester, [], admin: false, () async {
      expect(find.byTooltip('Vorschläge'), findsNothing);
      expect(find.byTooltip('Neuer Sender'), findsNothing);
      await tester.tap(find.byType(PopupMenuButton<String>));
      await tester.pumpAndSettle();
      expect(find.text('Ändern'), findsNothing);
      expect(find.text('Programm'), findsOneWidget);
    });
  });
}
