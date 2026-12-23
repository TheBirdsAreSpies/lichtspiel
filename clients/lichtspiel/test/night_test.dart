import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/night.dart';

import 'support/server.dart';

/// Movie night in the app: started with its choices (movies, shows or both, a genre from the list, a length from
/// the quick choices), the way in for the others (QR code, link, folded away once someone joined), swiping with
/// the thumbs, back and skip, and the match.

void main() {
  final api = Api('http://nas:8484', 't');
  Map<String, dynamic> film(String id, String title) => {'id': id, 'title': title, 'year': 1995, 'summary': 'Worum es geht', 'duration': 6000000, 'genres': ['Krimi'], 'poster': '/api/night/K7Q2MX/poster/$id'};
  final films = [{...film('10', 'Heat'), 'directors': ['Michael Mann'], 'cast': [{'name': 'Al Pacino', 'role': 'Vincent Hanna'}]}, film('11', 'Alien'), film('12', 'Up')];
  Map<String, dynamic> night(Map<String, bool> votes, {Map? matched}) => {
        'code': 'K7Q2MX', 'link': 'http://nas:8484/#/night/K7Q2MX', 'qr': '', 'host': 'Anna', 'key': 'hostkey',
        'people': [{'name': 'Anna', 'voted': votes.length, 'done': false}, {'name': 'Oma', 'voted': 3, 'done': true}],
        'films': films, 'matched': matched, 'done': false, 'top': [], 'me': {'name': 'Anna', 'votes': votes},
      };

  testWidgets('started with its choices, then swiped to a match', (tester) async {
    bigWindow(tester);
    final votes = <String, bool>{};
    final s = FakeServer({
      'POST /api/night': (_) => night({}),
      'GET /api/night': (r) => {'count': r.url.query.contains('kind=show') ? 4 : 30, 'genres': [{'name': 'Krimi', 'count': 12}]},
      'POST /api/night/K7Q2MX/vote': (r) {
        final id = RegExp(r'"id":"(\d+)"').firstMatch(r.body)![1]!;
        if (r.body.contains('"undo":true')) {
          votes.remove(id);
          return night(Map.of(votes));
        }
        final like = r.body.contains('"like":true');
        votes[id] = like;
        return night(Map.of(votes), matched: like && id == '11' ? films[1] : null);
      },
      'GET /api/night/K7Q2MX': (_) => night(Map.of(votes)),
      'DELETE /api/night/K7Q2MX': (_) => {'ok': true},
    });
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: NightScreen(api: api)));
      await settle(tester);
      expect(s.asked.first, 'GET /api/night?kind=movie&unwatched=1');
      expect(find.text('30 Titel zur Auswahl'), findsOneWidget);
      await tester.tap(find.text('Serien'));
      await settle(tester);
      expect(s.asked.last, 'GET /api/night?kind=show&unwatched=1');
      expect(find.text('4 Titel zur Auswahl'), findsOneWidget);
      await tester.tap(find.text('egal').first);
      await settle(tester);
      await tester.tap(find.text('Krimi (12)').last);
      await settle(tester);
      await tester.tap(find.text('12'));
      await settle(tester);
      expect(s.asked.last, 'GET /api/night?kind=show&unwatched=1&max_age=12');
      await tester.tap(find.text('1990er'));
      await settle(tester);
      expect(s.asked.last, 'GET /api/night?kind=show&unwatched=1&max_age=12&year_from=1990&year_to=1999');
      await tester.tap(find.text('90'));
      await settle(tester);
      await tester.tap(find.text('Filmabend starten'));
      await settle(tester);
      expect(s.sent.first, 'POST /api/night {"kind":"show","unwatched":true,"genre":"Krimi","count":20,"max_age":12,"year_from":1990,"year_to":1999,"max_minutes":90}');
      // Someone joined already: the QR code is folded away, and opens again by hand.
      expect(find.text('Code: K7Q2MX'), findsNothing);
      await tester.tap(find.byTooltip('Andere einladen'));
      await settle(tester);
      expect(find.text('Code: K7Q2MX'), findsOneWidget);
      expect(find.text('http://nas:8484/#/night/K7Q2MX'), findsOneWidget);
      expect(find.text('Oma · 3/3'), findsOneWidget);
      expect(find.text('Heat (1995)'), findsOneWidget);
      // Left and opened again: the same night.
      await tester.pumpWidget(const SizedBox());
      await tester.pumpWidget(MaterialApp(home: NightScreen(api: api)));
      await settle(tester);
      expect(find.text('Heat (1995)'), findsOneWidget);
      // "More": the whole plot and the cast, until folded away again.
      await tester.tap(find.text('Mehr'));
      await settle(tester);
      expect(find.text('Al Pacino · Vincent Hanna'), findsOneWidget);
      expect(find.textContaining('Michael Mann'), findsOneWidget);
      await tester.tap(find.text('Weniger'));
      await settle(tester);
      expect(find.text('Al Pacino · Vincent Hanna'), findsNothing);
      // Skipped: Heat comes last.
      await tester.tap(find.byTooltip('Überspringen'));
      await settle(tester);
      expect(find.text('Alien (1995)'), findsOneWidget);
      // The first card done: the QR code folds away; opened again by hand it stays.
      expect(find.text('Code: K7Q2MX'), findsNothing);
      await tester.tap(find.byTooltip('Andere einladen'));
      await settle(tester);
      await tester.tap(find.byTooltip('Heute nicht'));
      await settle(tester);
      expect(find.text('Up (1995)'), findsOneWidget);
      expect(find.text('Code: K7Q2MX'), findsOneWidget);
      // Back: Alien again.
      await tester.tap(find.byTooltip('Zurück'));
      await settle(tester);
      expect(find.text('Alien (1995)'), findsOneWidget);
      await tester.tap(find.byTooltip('Ja, gern'));
      await settle(tester);
      expect(find.text('Treffer!'), findsOneWidget);
      expect(find.text('Abspielen'), findsOneWidget);
      await tester.tap(find.text('Beenden'));
      await settle(tester);
    });
    expect(s.sent.where((x) => x.contains('/vote')), [
      'POST /api/night/K7Q2MX/vote {"key":"hostkey","id":"11","like":false}',
      'POST /api/night/K7Q2MX/vote {"key":"hostkey","id":"11","undo":true}',
      'POST /api/night/K7Q2MX/vote {"key":"hostkey","id":"11","like":true}',
    ]);
    expect(s.sent.last, 'DELETE /api/night/K7Q2MX');
    expect(find.text('Filmabend starten'), findsOneWidget);
  });
}
