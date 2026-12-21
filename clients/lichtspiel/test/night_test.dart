import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/night.dart';

import 'support/server.dart';

/// Movie night in the app: started with its choices, the way in for the others (QR code, link), swiping with
/// the thumbs, and the match.

void main() {
  final api = Api('http://nas:8484', 't');
  Map<String, dynamic> film(String id, String title) => {'id': id, 'title': title, 'year': 1995, 'summary': 'Worum es geht', 'duration': 6000000, 'genres': ['Krimi'], 'poster': '/api/night/K7Q2MX/poster/$id'};
  final films = [film('10', 'Heat'), film('11', 'Alien')];
  Map<String, dynamic> night(Map<String, bool> votes, {Map? matched}) => {
        'code': 'K7Q2MX', 'link': 'http://nas:8484/#/night/K7Q2MX', 'qr': '', 'host': 'Anna', 'key': 'hostkey',
        'people': [{'name': 'Anna', 'voted': votes.length, 'done': false}, {'name': 'Oma', 'voted': 2, 'done': true}],
        'films': films, 'matched': matched, 'done': false, 'top': [], 'me': {'name': 'Anna', 'votes': votes},
      };

  testWidgets('started with its choices, then swiped to a match', (tester) async {
    bigWindow(tester);
    final votes = <String, bool>{};
    final s = FakeServer({
      'POST /api/night': (_) => night({}),
      'POST /api/night/K7Q2MX/vote': (r) {
        final like = r.body.contains('"like":true');
        votes[RegExp(r'"id":"(\d+)"').firstMatch(r.body)![1]!] = like;
        return night(Map.of(votes), matched: like ? films[1] : null);
      },
      'GET /api/night/K7Q2MX': (_) => night(Map.of(votes)),
      'DELETE /api/night/K7Q2MX': (_) => {'ok': true},
    });
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: NightScreen(api: api)));
      await settle(tester);
      await tester.tap(find.text('Filmabend starten'));
      await settle(tester);
      expect(s.sent.first, 'POST /api/night {"unwatched":true,"genre":"","count":20}');
      expect(find.text('Code: K7Q2MX'), findsOneWidget);
      expect(find.text('http://nas:8484/#/night/K7Q2MX'), findsOneWidget);
      expect(find.text('Oma · 2/2'), findsOneWidget);
      expect(find.text('Heat (1995)'), findsOneWidget);
      await tester.tap(find.byTooltip('Heute nicht'));
      await settle(tester);
      expect(find.text('Alien (1995)'), findsOneWidget);
      await tester.tap(find.byTooltip('Ja, gern'));
      await settle(tester);
      expect(find.text('Treffer!'), findsOneWidget);
      expect(find.text('Abspielen'), findsOneWidget);
      await tester.tap(find.text('Beenden'));
      await settle(tester);
    });
    expect(s.sent.where((x) => x.contains('/vote')), ['POST /api/night/K7Q2MX/vote {"key":"hostkey","id":"10","like":false}', 'POST /api/night/K7Q2MX/vote {"key":"hostkey","id":"11","like":true}']);
    expect(s.sent.last, 'DELETE /api/night/K7Q2MX');
    expect(find.text('Filmabend starten'), findsOneWidget);
  });
}
