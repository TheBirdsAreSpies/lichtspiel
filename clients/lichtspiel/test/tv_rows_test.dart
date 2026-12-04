import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/tv_field.dart';
import 'package:lichtspiel/widgets/tv_rows.dart';

/// The home page as a TV shows it: a menu at the side, the banner's buttons, rows of posters in sideways
/// lists, and buttons by the rows' titles directly in the page.
Widget page() {
  Widget row(String name, {String? button}) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [Text(name), const Spacer(), if (button != null) TextButton(onPressed: () {}, child: Text(button))]),
        SizedBox(
          height: 150,
          child: ListView(scrollDirection: Axis.horizontal, children: [
            for (var i = 0; i < 8; i++) SizedBox(width: 100, child: TextButton(onPressed: () {}, child: Text('$name $i'))),
          ]),
        ),
      ]);
  return MaterialApp(
    home: Scaffold(
      body: Row(children: [
        SizedBox(width: 80, child: Column(children: [TextButton(onPressed: () {}, child: const Text('Home')), TextButton(onPressed: () {}, child: const Text('Movies'))])),
        Expanded(
          child: TvRows(
            child: ListView(children: [
              TvRow(
                child: SizedBox(
                  height: 300,
                  child: Align(
                    alignment: Alignment.bottomLeft,
                    child: Row(mainAxisSize: MainAxisSize.min, children: [TextButton(onPressed: () {}, child: const Text('Resume')), TextButton(onPressed: () {}, child: const Text('More info'))]),
                  ),
                ),
              ),
              TvRow(child: row('Continue', button: 'Short')),
              TvRow(child: row('Coming', button: 'Calendar')),
              TvRow(child: row('New')),
            ]),
          ),
        ),
      ]),
    ),
  );
}

String focused() {
  final w = FocusManager.instance.primaryFocus?.context?.widget;
  final ctx = FocusManager.instance.primaryFocus!.context!;
  var text = '';
  void find(Element e) {
    if (text.isEmpty && e.widget is Text) text = (e.widget as Text).data ?? '';
    if (text.isEmpty) e.visitChildren(find);
  }
  (ctx as Element).visitChildren(find);
  return text.isEmpty ? '$w' : text;
}

void main() {
  setUp(() => onTv = true);
  tearDown(() => onTv = false);

  testWidgets('▼ / ▲ go row by row, to the posters, and stay out of the menu', (t) async {
    t.view.physicalSize = const Size(960, 540);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(page());
    Focus.of(t.element(find.text('Resume'))).requestFocus();
    await t.pump();
    expect(focused(), 'Resume');

    Future<void> key(LogicalKeyboardKey k) async {
      await t.sendKeyEvent(k);
      await t.pumpAndSettle();
    }

    await key(LogicalKeyboardKey.arrowDown);
    expect(focused(), 'Continue 0');
    await key(LogicalKeyboardKey.arrowDown);
    expect(focused(), 'Coming 0');
    await key(LogicalKeyboardKey.arrowRight);
    await key(LogicalKeyboardKey.arrowRight);
    expect(focused(), 'Coming 2');
    await key(LogicalKeyboardKey.arrowDown);
    expect(focused(), 'New 2');
    await key(LogicalKeyboardKey.arrowUp);
    expect(focused(), 'Coming 2');
    // The title's button, then the row above.
    await key(LogicalKeyboardKey.arrowUp);
    expect(focused(), 'Calendar');
    await key(LogicalKeyboardKey.arrowUp);
    expect(focused(), startsWith('Continue'));
    await key(LogicalKeyboardKey.arrowUp);
    expect(focused(), 'Short');
    await key(LogicalKeyboardKey.arrowUp);
    expect(focused(), anyOf('Resume', 'More info'));
    // The first row: ▲ stays.
    final at = focused();
    await key(LogicalKeyboardKey.arrowUp);
    expect(focused(), at);
  });
}
