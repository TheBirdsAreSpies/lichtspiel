import 'package:material_ui/material_ui.dart';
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

/// A long page: a banner kept alive when scrolled away (as the start page's), then [n] rows, of which the
/// list builds only those near the screen.
Widget longPage({int n = 12}) => MaterialApp(
      home: Scaffold(
        body: TvRows(
          // (Little built beyond the screen, so going up the row above is soon the first one built.)
          child: ListView(scrollCacheExtent: const ScrollCacheExtent.pixels(50), children: [
            const TvRow(child: _Banner()),
            for (var r = 0; r < n; r++)
              TvRow(
                child: SizedBox(
                  height: 200,
                  child: ListView(scrollDirection: Axis.horizontal, children: [
                    for (var i = 0; i < 4; i++) SizedBox(width: 100, child: TextButton(onPressed: () {}, child: Text('Row $r $i'))),
                  ]),
                ),
              ),
          ]),
        ),
      ),
    );

class _Banner extends StatefulWidget {
  const _Banner();
  @override
  State<_Banner> createState() => _BannerState();
}

class _BannerState extends State<_Banner> with AutomaticKeepAliveClientMixin {
  @override
  bool get wantKeepAlive => true;
  @override
  Widget build(BuildContext context) {
    super.build(context);
    return SizedBox(height: 300, child: Align(alignment: Alignment.bottomLeft, child: TextButton(onPressed: () {}, child: const Text('Resume'))));
  }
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

  testWidgets('▲ into a row shows its title too, not only its posters', (t) async {
    t.view.physicalSize = const Size(960, 400);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(page());
    Focus.of(t.element(find.text('Resume'))).requestFocus();
    await t.pump();
    for (final k in [LogicalKeyboardKey.arrowDown, LogicalKeyboardKey.arrowDown, LogicalKeyboardKey.arrowDown, LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowUp]) {
      await t.sendKeyEvent(k);
      await t.pumpAndSettle();
    }
    expect(focused(), startsWith('Continue'));
    expect(t.getRect(find.text('Continue')).top, greaterThanOrEqualTo(0));
  });

  // ▲ far down the page jumped to its top, with the focus left in the middle: the first of the rows built was
  // taken for the page's first row. And the banner, scrolled away and kept, sorted last (its place NaN), so ▼
  // from the last row went up to it.
  testWidgets('far down the page ▲ goes to the row above, and ▼ from the last row stays', (t) async {
    t.view.physicalSize = const Size(960, 540);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(longPage());
    Focus.of(t.element(find.text('Resume'))).requestFocus();
    await t.pump();

    Future<void> key(LogicalKeyboardKey k) async {
      await t.sendKeyEvent(k);
      await t.pumpAndSettle();
    }

    double top() => t.state<ScrollableState>(find.byType(Scrollable).first).position.pixels;

    for (var r = 0; r < 8; r++) {
      await key(LogicalKeyboardKey.arrowDown);
    }
    expect(focused(), 'Row 7 0');
    expect(find.text('Resume', skipOffstage: false), findsOneWidget); // kept, though far away
    // Row by row up, each time to the one above, the page still far down and that row on the screen (going up,
    // the row above is soon the first of those built).
    for (final r in [6, 5, 4]) {
      await key(LogicalKeyboardKey.arrowUp);
      expect(focused(), 'Row $r 0');
      expect(top(), greaterThan(800));
      expect(t.getRect(find.text('Row $r 0')).top, inInclusiveRange(0, 540));
    }

    for (var r = 0; r < 12; r++) {
      await key(LogicalKeyboardKey.arrowDown);
    }
    expect(focused(), 'Row 11 0');
    await key(LogicalKeyboardKey.arrowDown);
    expect(focused(), 'Row 11 0');

    // All the way up again: the banner, with the page at its top.
    for (var r = 0; r < 12; r++) {
      await key(LogicalKeyboardKey.arrowUp);
    }
    expect(focused(), 'Resume');
    expect(top(), 0);
  });
}
