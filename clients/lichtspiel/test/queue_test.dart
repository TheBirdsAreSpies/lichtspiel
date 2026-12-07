import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:lichtspiel/widgets/queue.dart';

/// The queue dialog ("Zur Warteschlange"): what it lists, and moving up, removing and clearing.

void main() {
  final api = Api('http://nas:8484', 't');
  final q = PlayerScreen.userQueue;
  tearDown(q.clear);

  Future<void> open(WidgetTester tester) async {
    await tester.pumpWidget(MaterialApp(
      home: Builder(builder: (context) => TextButton(onPressed: () => showQueueDialog(context, api), child: const Text('auf'))),
    ));
    await tester.tap(find.text('auf'));
    await tester.pumpAndSettle();
  }

  /// The titles in the dialog, top to bottom.
  List<String> titles(WidgetTester tester) =>
      tester.widgetList<ListTile>(find.byType(ListTile)).map((t) => (t.title as Text).data!).toList();

  testWidgets('empty: it says how to fill it, and offers neither Play nor Clear', (tester) async {
    await open(tester);
    expect(find.text('Warteschlange (0)'), findsOneWidget);
    expect(find.textContaining('Die Warteschlange ist leer'), findsOneWidget);
    expect(find.text('Abspielen'), findsNothing);
    expect(find.text('Leeren'), findsNothing);
  });

  testWidgets('it names a movie, an episode with its show and number, and a song with its artist', (tester) async {
    q.addAll([
      {'type': 'movie', 'title': 'Heat'},
      {'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Lost', 'parentIndex': 1, 'index': 2},
      {'type': 'track', 'title': 'Teardrop', 'grandparentTitle': 'Massive Attack'},
    ]);
    await open(tester);
    expect(find.text('Warteschlange (3)'), findsOneWidget);
    expect(titles(tester), ['Heat', 'Lost · S1E2 Pilot', 'Massive Attack · Teardrop']);
    // The first has nothing above it to move past.
    expect(find.byTooltip('Nach oben'), findsNWidgets(2));
  });

  testWidgets('moving up, removing and clearing change the queue itself', (tester) async {
    q.addAll([for (final t in ['A', 'B', 'C']) {'type': 'movie', 'title': t}]);
    await open(tester);
    await tester.tap(find.byTooltip('Nach oben').last);
    await tester.pump();
    expect(titles(tester), ['A', 'C', 'B']);
    expect([for (final x in q) x['title']], ['A', 'C', 'B']);
    await tester.tap(find.byTooltip('Entfernen').first);
    await tester.pump();
    expect(titles(tester), ['C', 'B']);
    expect(find.text('Warteschlange (2)'), findsOneWidget);
    await tester.tap(find.text('Leeren'));
    await tester.pump();
    expect(q, isEmpty);
    expect(find.textContaining('Die Warteschlange ist leer'), findsOneWidget);
    await tester.tap(find.text('Schließen'));
    await tester.pumpAndSettle();
    expect(find.text('Warteschlange (0)'), findsNothing);
  });
}
