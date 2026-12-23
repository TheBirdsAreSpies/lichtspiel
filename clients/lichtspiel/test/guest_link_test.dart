import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/widgets/guest_link.dart';
import 'package:material_ui/material_ui.dart';

import 'support/server.dart';

/// "Guest link…": a link made with how long it works, how often it may be started and a note; the links there
/// are, and ending one.

void main() {
  testWidgets('a guest link is made, listed and ended', (tester) async {
    bigWindow(tester);
    final share = {'code': 'abc', 'link': 'http://nas:8484/#/watch/abc', 'title': 'Heat', 'note': 'Oma', 'expiresAt': 2000000000, 'maxPlays': 2, 'plays': 0, 'active': true};
    var shares = <Map>[];
    final s = FakeServer({
      'GET /api/shares': (_) => {'shares': shares, 'publicUrl': false},
      'POST /api/shares': (_) {
        shares = [share];
        return share;
      },
      'DELETE /api/shares/abc': (_) {
        shares = [];
        return {'ok': true};
      },
    });
    await s.run(() async {
      await tester.pumpWidget(launcher((c) => guestLinkDialog(c, Api('http://nas:8484', 't'), {'id': 10, 'title': 'Heat'})));
      await tester.tap(find.text('los'));
      await settle(tester);
      expect(find.text('Gastlink für „Heat“'), findsOneWidget);
      expect(find.textContaining('keine öffentliche Adresse'), findsOneWidget);
      await tester.tap(find.text('3 Tage'));
      await settle(tester);
      await tester.tap(find.text('7 Tage').last);
      await settle(tester);
      await tester.tap(find.text('einmal'));
      await settle(tester);
      await tester.tap(find.text('2-mal').last);
      await settle(tester);
      await tester.enterText(find.byType(TextField), 'Oma');
      await tester.tap(find.text('Link erstellen'));
      await settle(tester);
      expect(s.sent.last, 'POST /api/shares {"item":10,"days":7,"plays":2,"note":"Oma"}');
      expect(find.text('http://nas:8484/#/watch/abc'), findsOneWidget);
      expect(find.text('Heat · Oma'), findsOneWidget);
      await tester.tap(find.byTooltip('Beenden'));
      await settle(tester);
      expect(s.sent.last, 'DELETE /api/shares/abc');
      expect(find.text('Heat · Oma'), findsNothing);
    });
  });
}
