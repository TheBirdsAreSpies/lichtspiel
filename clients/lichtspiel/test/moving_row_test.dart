import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/moving_row.dart';
import 'package:material_ui/material_ui.dart';

/// A row whose titles change while it is shown: the ones that stay slide to their new place, a new one fades in.
void main() {
  Future<void> show(WidgetTester tester, List<String> ids, {bool calm = false}) => tester.pumpWidget(MaterialApp(
        home: MediaQuery(
          data: MediaQueryData(size: const Size(800, 600), disableAnimations: calm),
          child: MovingRow(ids: ids, width: 100, gap: 10, padding: EdgeInsets.zero, builder: (_, i) => SizedBox(width: 100, child: TextButton(onPressed: () {}, child: Text(ids[i])))),
        ),
      ));
  double at(WidgetTester tester, String id) => tester.getTopLeft(find.widgetWithText(TextButton, id)).dx;
  double opacity(WidgetTester tester, String id) => tester.widget<Opacity>(find.ancestor(of: find.text(id), matching: find.byType(Opacity)).first).opacity;

  testWidgets('a new one fades in, the others slide aside; one taken off, they slide back', (tester) async {
    await show(tester, ['a', 'b']);
    expect(at(tester, 'b'), 110);
    await show(tester, ['new', 'a', 'b']);
    expect(at(tester, 'a'), 0, reason: 'starts where it was');
    expect(opacity(tester, 'new'), 0);
    await tester.pump(const Duration(milliseconds: 100));
    final way = at(tester, 'a');
    expect(way, inExclusiveRange(0, 110));
    // Changed again on the way: on from there.
    await show(tester, ['a', 'b']);
    expect(at(tester, 'a'), closeTo(way, .1));
    await tester.pumpAndSettle();
    expect(at(tester, 'a'), 0);
    expect(at(tester, 'b'), 110);
    expect(opacity(tester, 'a'), 1);
  });

  testWidgets('a poster keeps the focus when its place changes', (tester) async {
    await show(tester, ['a', 'b']);
    Focus.of(tester.element(find.text('b'))).requestFocus();
    await tester.pump();
    await show(tester, ['new', 'a', 'b']);
    await tester.pumpAndSettle();
    expect(Focus.of(tester.element(find.text('b'))).hasFocus, isTrue);
    expect(at(tester, 'b'), 220);
  });

  testWidgets('less motion asked for, or another list altogether: simply there; the same title twice is fine', (tester) async {
    await show(tester, ['a', 'b'], calm: true);
    await show(tester, ['new', 'a', 'b'], calm: true);
    expect(at(tester, 'a'), 110);
    expect(opacity(tester, 'new'), 1);
    await show(tester, ['x', 'x']);
    expect(find.text('x'), findsNWidgets(2));
    expect(opacity(tester, 'x'), 1);
    expect(tester.takeException(), isNull);
  });
}
