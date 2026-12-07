import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/tv_field.dart';

void main() {
  tearDown(() => onTv = false);

  Future<(FocusNode, FocusNode, FocusNode)> pump(WidgetTester t) async {
    final a = FocusNode(), b = FocusNode(), button = FocusNode();
    await t.pumpWidget(MaterialApp(home: Scaffold(body: Column(children: [
      TvField(focusNode: a, builder: (f, ro) => TextField(focusNode: f, readOnly: ro, key: const Key('a'))),
      TvField(focusNode: b, builder: (f, ro) => TextField(focusNode: f, readOnly: ro, key: const Key('b'))),
      OutlinedButton(focusNode: button, onPressed: () {}, child: const Text('Sign in with a code')),
    ]))));
    return (a, b, button);
  }

  bool readOnly(WidgetTester t, String key) => t.widget<TextField>(find.byKey(Key(key))).readOnly;

  testWidgets('on a TV the remote passes the fields and OK opens one', (t) async {
    onTv = true;
    final (a, b, button) = await pump(t);
    a.requestFocus();
    await t.pump();
    expect(readOnly(t, 'a'), isTrue); // reached, keyboard not open
    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pump();
    expect(b.hasFocus, isTrue);
    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pump();
    expect(button.hasFocus, isTrue); // down to "Sign in with a code"
    await t.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await t.pump();
    expect(b.hasFocus, isTrue);
    await t.sendKeyEvent(LogicalKeyboardKey.select);
    await t.pump();
    expect(readOnly(t, 'b'), isFalse); // OK: editable, the keyboard opens
    await t.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await t.pump();
    expect(a.hasFocus, isTrue);
    expect(readOnly(t, 'b'), isTrue);
  });

  testWidgets('elsewhere the field is as it is', (t) async {
    final (a, _, _) = await pump(t);
    a.requestFocus();
    await t.pump();
    expect(readOnly(t, 'a'), isFalse);
  });
}
