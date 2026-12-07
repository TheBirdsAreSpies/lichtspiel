import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/widgets/bar.dart';
import 'package:lichtspiel/widgets/states.dart';

void main() {
  Future<void> wide(WidgetTester tester, double width) async {
    tester.view.physicalSize = Size(width, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  group('the top bar', () {
    final pressed = <String>[];
    final actions = [
      for (final n in ['Neu', 'Suchen', 'Sortieren']) BarAction(Icons.star, n, () => pressed.add(n)),
    ];
    setUp(pressed.clear);

    Future<void> bar(WidgetTester tester, {bool labels = false, int keep = 0}) => tester.pumpWidget(MaterialApp(
          home: Builder(builder: (c) => Scaffold(appBar: AppBar(actions: barActions(c, actions, labels: labels, keep: keep)))),
        ));

    testWidgets('side by side where there is room, with their names if asked', (tester) async {
      await wide(tester, 1200);
      await bar(tester, labels: true);
      expect(find.byType(TextButton), findsNWidgets(3));
      await tester.tap(find.text('Suchen'));
      await bar(tester);
      expect(find.byType(IconButton), findsNWidgets(3));
      expect(find.text('Suchen'), findsNothing);
      await tester.tap(find.byTooltip('Sortieren'));
      expect(pressed, ['Suchen', 'Sortieren']);
    });

    testWidgets('narrow: the first ones as icons, the rest in a menu', (tester) async {
      await wide(tester, 400);
      await bar(tester, keep: 1);
      expect(find.byTooltip('Neu'), findsOneWidget);
      expect(find.byTooltip('Suchen'), findsNothing);
      await tester.tap(find.byTooltip('Mehr'));
      await tester.pumpAndSettle();
      expect(find.text('Neu'), findsNothing);
      await tester.tap(find.text('Sortieren'));
      await tester.pumpAndSettle();
      expect(pressed, ['Sortieren']);
    });

    testWidgets('narrow with everything shown has no menu', (tester) async {
      await wide(tester, 400);
      await bar(tester, keep: 3);
      expect(find.byTooltip('Mehr'), findsNothing);
      expect(find.byType(IconButton), findsNWidgets(3));
    });

    testWidgets("a TV's tabs: the page shown in the middle, the others open their pages", (tester) async {
      await tester.pumpWidget(MaterialApp(
        home: Builder(builder: (c) => Scaffold(body: tvTabs(c, 'Filme', before: [actions[0]], after: [actions[1]]))),
      ));
      final labels = tester.widgetList<Text>(find.descendant(of: find.byType(TextButton), matching: find.byType(Text))).map((t) => t.data);
      expect(labels, ['Neu', 'Filme', 'Suchen']);
      await tester.tap(find.text('Filme'));
      await tester.tap(find.text('Suchen'));
      expect(pressed, ['Suchen']);
    });

    testWidgets('a menu chip: the choice made, nothing when the menu is left', (tester) async {
      final chosen = <String>[];
      await tester.pumpWidget(MaterialApp(
        home: Scaffold(
          body: Center(
            child: MenuChip<String>(
              label: const Text('Sortierung'),
              items: () => [const PopupMenuItem(value: 'title', child: Text('Titel')), const PopupMenuItem(value: 'year', child: Text('Jahr'))],
              onSelected: chosen.add,
            ),
          ),
        ),
      ));
      await tester.tap(find.text('Sortierung'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Jahr'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Sortierung'));
      await tester.pumpAndSettle();
      await tester.tapAt(const Offset(5, 5));
      await tester.pumpAndSettle();
      expect(chosen, ['year']);
    });
  });

  group('states', () {
    test("the server's and the network's errors are shown, anything else is not shown raw", () {
      expect(errorText(ApiError(500, 'Der Server antwortet nicht')), 'Der Server antwortet nicht');
      expect(errorText(StateError('type Null is not a subtype')), 'Etwas ist schiefgelaufen');
    });

    Future<void> show(WidgetTester tester, Widget w) => tester.pumpWidget(MaterialApp(home: Scaffold(body: w)));

    testWidgets('an error with a button to try again; offline has its own picture', (tester) async {
      var again = 0;
      await show(tester, ErrorView(error: ApiError(500, 'Kaputt'), onRetry: () => again++));
      expect(find.text('Kaputt'), findsOneWidget);
      expect(find.byIcon(Icons.error_outline), findsOneWidget);
      await tester.tap(find.text('Erneut versuchen'));
      expect(again, 1);
      await show(tester, ErrorView(error: ApiError(0, 'Keine Verbindung')));
      expect(find.byIcon(Icons.cloud_off_outlined), findsOneWidget);
      expect(find.text('Erneut versuchen'), findsNothing);
    });

    testWidgets('a plain text is a quiet note', (tester) async {
      await show(tester, const ErrorView(error: 'Nichts gefunden'));
      expect(find.text('Nichts gefunden'), findsOneWidget);
      expect(find.byIcon(Icons.inbox_outlined), findsOneWidget);
      await show(tester, const ErrorView(error: 'Leer', icon: Icons.movie));
      expect(find.byIcon(Icons.movie), findsOneWidget);
    });

    testWidgets('"Rückgängig" undoes, and a new message takes the place of the last', (tester) async {
      var undone = 0;
      await show(tester, Builder(builder: (c) => TextButton(onPressed: () => undoSnack(c, 'Entfernt', () => undone++), child: const Text('x'))));
      await tester.tap(find.text('x'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('x'));
      await tester.pumpAndSettle();
      expect(find.text('Entfernt'), findsOneWidget);
      await tester.tap(find.text('Rückgängig'));
      await tester.pumpAndSettle();
      expect(undone, 1);
    });

    testWidgets('the skeletons pulse while loading and stop when gone', (tester) async {
      await show(tester, const RowsSkeleton());
      expect(find.byType(PosterBone), findsWidgets);
      await tester.pump(const Duration(milliseconds: 450));
      await show(tester, const GridSkeleton());
      expect(find.byType(PosterBone), findsWidgets);
      await show(tester, const SizedBox());
      // No animation is left running (the test fails on a ticker left behind).
    });

    testWidgets('a text field freed after its dialog has gone, not while it closes', (tester) async {
      final c = TextEditingController(text: 'abc');
      await show(tester, Builder(builder: (ctx) => TextButton(
            onPressed: () async {
              await showDialog<void>(context: ctx, builder: (d) => AlertDialog(content: TextField(controller: c), actions: [TextButton(onPressed: () => Navigator.pop(d), child: const Text('zu'))]));
              disposeAfterDialog(c);
            },
            child: const Text('auf'),
          )));
      await tester.tap(find.text('auf'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('zu'));
      await tester.pumpAndSettle();
      expect(find.byType(TextField), findsNothing);
      expect(() => c.addListener(() {}), throwsFlutterError);
    });
  });
}
