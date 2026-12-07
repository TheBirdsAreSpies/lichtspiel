import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/tv_field.dart';
import 'package:lichtspiel/widgets/tv_rows.dart';

/// A title's page or the statistics as a TV shows them: a menu at the side, buttons at the top, then a long
/// stretch with nothing to focus (text, charts), a button far below.
final scroll = ScrollController();
Widget page() => MaterialApp(
      home: Scaffold(
        body: Row(children: [
          SizedBox(width: 80, child: Column(children: [for (var i = 0; i < 8; i++) TextButton(onPressed: () {}, child: Text('Menu $i'))])),
          Expanded(
            child: TvScroll(
              controller: scroll,
              child: ListView(controller: scroll, children: [
                Row(children: [TextButton(onPressed: () {}, child: const Text('Play')), TextButton(onPressed: () {}, child: const Text('Trailer'))]),
                const SizedBox(height: 1500, child: Text('A long text')),
                TextButton(onPressed: () {}, child: const Text('Far below')),
              ]),
            ),
          ),
        ]),
      ),
    );

String focused() {
  var text = '';
  void find(Element e) {
    if (text.isEmpty && e.widget is Text) text = (e.widget as Text).data ?? '';
    if (text.isEmpty) e.visitChildren(find);
  }
  (FocusManager.instance.primaryFocus!.context! as Element).visitChildren(find);
  return text;
}

void main() {
  setUp(() => onTv = true);
  tearDown(() => onTv = false);

  testWidgets('▼ over a stretch with nothing to focus scrolls the page, never into the menu; then reaches the button below', (t) async {
    await t.pumpWidget(page());
    await t.tap(find.text('Play'));
    FocusManager.instance.primaryFocus?.unfocus();
    Focus.of(t.element(find.text('Play'))).requestFocus();
    await t.pump();
    expect(focused(), 'Play');
    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pumpAndSettle();
    expect(focused(), isNot(startsWith('Menu')));
    expect(scroll.offset, greaterThan(0));
    for (var i = 0; i < 6 && focused() != 'Far below'; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await t.pumpAndSettle();
      expect(focused(), isNot(startsWith('Menu')));
    }
    expect(focused(), 'Far below');
    // At the end ▼ stays; ▲ goes back up the same way.
    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pumpAndSettle();
    expect(focused(), 'Far below');
    for (var i = 0; i < 8 && focused() != 'Play'; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.arrowUp);
      await t.pumpAndSettle();
      expect(focused(), isNot(startsWith('Menu')));
    }
    expect(focused(), 'Play');
  });
}
