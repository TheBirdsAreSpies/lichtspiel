import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/glass.dart';
import 'package:material_ui/material_ui.dart';

/// The see-through top bar: the page starts below it (and below the filters under it) and scrolls behind it.
void main() {
  for (final head in [null, const SizedBox(height: 90, child: Text('Filter'))]) {
    testWidgets('the page starts below the bar${head == null ? '' : ' and its filters'} and scrolls behind', (tester) async {
      await tester.pumpWidget(MaterialApp(
        home: GlassPage(
          title: const Text('Titel'),
          head: head,
          body: (_, top) => ListView(padding: EdgeInsets.only(top: top), children: [for (var i = 0; i < 40; i++) SizedBox(height: 50, child: Text('Zeile $i'))]),
        ),
      ));
      final bar = kToolbarHeight + (head == null ? 0 : 100);
      expect(tester.getTopLeft(find.text('Zeile 0')).dy, bar);
      await tester.drag(find.byType(ListView), const Offset(0, -60));
      await tester.pump();
      expect(tester.getTopLeft(find.text('Zeile 0')).dy, lessThan(bar));
      expect(find.text('Zeile 0'), findsOneWidget);
    });
  }
}
