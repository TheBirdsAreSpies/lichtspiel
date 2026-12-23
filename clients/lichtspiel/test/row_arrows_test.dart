import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/row_arrows.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  Widget page(TargetPlatform platform, {int n = 20}) => MaterialApp(
        theme: ThemeData(platform: platform),
        scrollBehavior: const RowArrowsBehavior(),
        home: Scaffold(
          body: SizedBox(
            height: 200,
            child: ListView(scrollDirection: Axis.horizontal, children: [for (var i = 0; i < n; i++) SizedBox(width: 140, child: Text('T$i'))]),
          ),
        ),
      );
  Future<void> over(WidgetTester tester) async {
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: const Offset(300, 500));
    addTearDown(mouse.removePointer);
    await tester.pump();
    await mouse.moveTo(const Offset(300, 100));
    await tester.pumpAndSettle();
  }

  final l = find.byIcon(Icons.chevron_left), r = find.byIcon(Icons.chevron_right);

  testWidgets('a row on a computer has arrows under the mouse, only where there is more', (tester) async {
    await tester.pumpWidget(page(TargetPlatform.windows));
    await tester.pumpAndSettle();
    expect(r, findsNothing);
    await over(tester);
    expect(l, findsNothing);
    await tester.tap(r);
    await tester.pumpAndSettle();
    final at = tester.state<ScrollableState>(find.byType(Scrollable)).position;
    expect(at.pixels, closeTo(800 * .85, 1));
    expect(l, findsOneWidget);
    for (var i = 0; i < 4 && r.evaluate().isNotEmpty; i++) {
      await tester.tap(r);
      await tester.pumpAndSettle();
    }
    expect(at.pixels, at.maxScrollExtent);
    expect(r, findsNothing);
  });

  testWidgets('none in a row that fits, and none on a phone', (tester) async {
    await tester.pumpWidget(page(TargetPlatform.windows, n: 3));
    await over(tester);
    expect(r, findsNothing);
    await tester.pumpWidget(page(TargetPlatform.android));
    await tester.pumpAndSettle();
    expect(r, findsNothing);
  });
}
