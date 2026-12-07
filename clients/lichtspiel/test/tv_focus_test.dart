import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/tv_field.dart';
import 'package:lichtspiel/widgets/tv_focus.dart';

/// The frame a TV draws around what the remote is on (widgets/tv_focus.dart).
void main() {
  setUp(() => onTv = true);
  tearDown(() => onTv = false);

  Widget button(String name) => TextButton(onPressed: () {}, child: Text(name));

  Future<void> show(WidgetTester t, Widget body) async {
    t.view.physicalSize = const Size(800, 600);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(MaterialApp(home: TvFocusRing(child: Scaffold(body: body))));
  }

  Future<void> focus(WidgetTester t, String name) async {
    Focus.of(t.element(find.text(name, skipOffstage: false))).requestFocus();
    await t.pump();
    await t.pump();
  }

  /// Where the frame is drawn (null: none).
  Rect? ring(WidgetTester t) {
    final paint = t.widgetList<CustomPaint>(find.byType(CustomPaint)).where((p) => p.painter.runtimeType.toString() == '_Ring').single;
    final canvas = TestRecordingCanvas();
    paint.painter!.paint(canvas, const Size(800, 600));
    final rr = canvas.invocations.where((i) => i.invocation.memberName == #drawRRect);
    return rr.isEmpty ? null : (rr.single.invocation.positionalArguments.first as RRect).outerRect;
  }

  testWidgets('a frame around what the remote is on, sliding to the next', (t) async {
    await show(t, Column(children: [button('Play'), const SizedBox(height: 200), button('More info')]));
    expect(ring(t), isNull);

    await focus(t, 'Play');
    final play = t.getRect(find.byType(TextButton).first);
    expect(ring(t)!.center.dy, closeTo(play.center.dy, 1));
    expect(ring(t)!.contains(t.getCenter(find.text('Play'))), isTrue);

    await focus(t, 'More info');
    final more = t.getRect(find.byType(TextButton).last);
    // On its way …
    await t.pump(const Duration(milliseconds: 60));
    expect(ring(t)!.center.dy, inExclusiveRange(play.center.dy + 1, more.center.dy - 1));
    // … and there.
    await t.pumpAndSettle();
    expect(ring(t)!.center.dy, closeTo(more.center.dy, 1));
  });

  testWidgets('none around what shows its focus itself (the posters)', (t) async {
    await show(t, Column(children: [button('Play'), TvOwnFocus(child: button('Poster'))]));
    await focus(t, 'Play');
    expect(ring(t), isNotNull);
    await focus(t, 'Poster');
    await t.pumpAndSettle();
    expect(ring(t), isNull);
  });

  testWidgets('none over what lies outside its list (a row scrolled under the menu)', (t) async {
    await show(
      t,
      Align(
        alignment: Alignment.topLeft,
        child: SizedBox(
          width: 250,
          height: 60,
          child: ListView(scrollDirection: Axis.horizontal, children: [for (var i = 0; i < 6; i++) SizedBox(width: 100, child: button('Chip $i'))]),
        ),
      ),
    );
    await focus(t, 'Chip 1');
    expect(ring(t), isNotNull);
    // Built (just beyond the list's edge), but not to be seen.
    await focus(t, 'Chip 3');
    await t.pumpAndSettle();
    expect(ring(t), isNull);
  });

  testWidgets('elsewhere than on a TV, no frame', (t) async {
    onTv = false;
    await show(t, button('Play'));
    await focus(t, 'Play');
    expect(find.byWidgetPredicate((w) => w is CustomPaint && w.painter.runtimeType.toString() == '_Ring'), findsNothing);
  });
}
