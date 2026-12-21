import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/notices.dart';

import 'support/server.dart';

/// The bell: how many are new on it, the list with what each says, a tap marks one read, all read and
/// clearing; switched off, no bell.

void main() {
  var n = 0;
  final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
  List<Map<String, dynamic>> list() => [
        {'id': 4, 'kind': 'episode', 'at': now - 120, 'read': false, 'count': 1, 'detail': 'S1E4 · Walkabout', 'latest': '34', 'item': {'ratingKey': '30', 'title': 'Lost'}},
        {'id': 3, 'kind': 'episode', 'at': now - 7200, 'read': false, 'count': 3, 'detail': '', 'item': {'ratingKey': '40', 'title': 'Dark'}},
        {'id': 2, 'kind': 'wish', 'at': now - 86400 * 2, 'read': true, 'count': 1, 'item': {'ratingKey': '10', 'title': 'Heat'}},
        {'id': 1, 'kind': 'plugin', 'at': now - 86400 * 3, 'read': true, 'count': 1, 'text': 'Sicherung fertig', 'item': null},
      ];

  FakeServer server() {
    final l = list();
    return FakeServer({
      'GET /api/notifications': (_) => {'unread': l.where((x) => x['read'] != true).length, 'notifications': l},
      'POST /api/notifications/read': (_) => {'ok': true},
      'DELETE /api/notifications': (_) => {'ok': true},
    });
  }

  testWidgets('the bell says how many are new and lists what each says', (tester) async {
    bigWindow(tester);
    final api = Api('http://nas${n++}:8484', 't');
    final s = server();
    await s.run(() async {
      Notices.of(api).start(true);
      await tester.pumpWidget(MaterialApp(home: Scaffold(appBar: AppBar(actions: [NoticeBell(api: api)]))));
      await settle(tester);
      expect(find.text('2'), findsOneWidget);
      await tester.tap(find.byType(NoticeBell));
      await settle(tester);
    });
    expect(find.text('Neue Folge von Lost'), findsOneWidget);
    expect(find.textContaining('S1E4 · Walkabout · '), findsOneWidget);
    expect(find.text('3 neue Folgen von Dark'), findsOneWidget);
    expect(find.text('Dein Wunsch ist da'), findsOneWidget);
    expect(find.text('Sicherung fertig'), findsOneWidget);
    await s.run(() async {
      await tester.tap(find.text('Alle als gelesen markieren'));
      await settle(tester);
    });
    expect(s.sent, contains('POST /api/notifications/read {}'));
    expect(Notices.of(api).unread, 0);
    await s.run(() async {
      await tester.tap(find.byTooltip('Alle löschen'));
      await settle(tester);
    });
    expect(s.sent.last, 'DELETE /api/notifications');
    expect(find.textContaining('Nichts Neues'), findsOneWidget);
    Notices.of(api).stop();
  });

  testWidgets('switched off: no bell', (tester) async {
    final api = Api('http://nas${n++}:8484', 't');
    final s = server();
    await s.run(() async {
      Notices.of(api).start(false);
      await tester.pumpWidget(MaterialApp(home: Scaffold(appBar: AppBar(actions: [NoticeBell(api: api)]))));
      await settle(tester);
    });
    expect(find.byType(IconButton), findsNothing);
    expect(s.asked, isEmpty);
  });

  test('what a notification says', () {
    expect(noticeText({'kind': 'download', 'item': {'title': 'Heat'}}), ('Dein Download ist fertig', 'Heat'));
    expect(noticeText({'kind': 'episode', 'count': 1, 'detail': 'S1E1 · Pilot', 'item': {'title': 'Lost'}}), ('Neue Folge von Lost', 'S1E1 · Pilot'));
  });
}
