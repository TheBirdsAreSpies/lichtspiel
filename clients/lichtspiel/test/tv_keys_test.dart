import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/tv_field.dart';

void main() {
  setUp(() => onTv = true);
  tearDown(() => onTv = false);

  testWidgets('a text field reached with the arrows keeps the keyboard closed; OK opens it; ▼ leaves it', (t) async {
    final field = FocusNode();
    await t.pumpWidget(MaterialApp(
      builder: (_, child) => TvKeys(child: child!),
      home: Scaffold(
        body: Column(children: [
          TextButton(autofocus: true, onPressed: () {}, child: const Text('Above')),
          TextField(focusNode: field),
          TextButton(onPressed: () {}, child: const Text('Below')),
        ]),
      ),
    ));
    await t.pumpAndSettle();
    String now() => FocusManager.instance.primaryFocus == field ? 'field' : (FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<TextButton>()?.child as Text?)?.data ?? '?';
    expect(now(), 'Above');

    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pumpAndSettle();
    expect(now(), 'field');
    expect(t.testTextInput.isVisible, isFalse);

    await t.sendKeyEvent(LogicalKeyboardKey.select);
    await t.pumpAndSettle();
    expect(t.testTextInput.isVisible, isTrue);

    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pumpAndSettle();
    expect(now(), 'Below');
    expect(t.testTextInput.isVisible, isFalse);

    await t.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await t.pumpAndSettle();
    expect(now(), 'field');
    expect(t.testTextInput.isVisible, isFalse);
    await t.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await t.pumpAndSettle();
    expect(now(), 'Above');
  });

  testWidgets('"Done" on the keyboard keeps the remote on the field (not back at the top of the page)', (t) async {
    final field = FocusNode();
    await t.pumpWidget(MaterialApp(
      builder: (_, child) => TvKeys(child: child!),
      home: Scaffold(body: Column(children: [TextButton(onPressed: () {}, child: const Text('Top')), TextField(focusNode: field, autofocus: true), TextButton(onPressed: () {}, child: const Text('Below'))])),
    ));
    await t.pumpAndSettle();
    expect(FocusManager.instance.primaryFocus, field);
    await t.testTextInput.receiveAction(TextInputAction.done);
    await t.pumpAndSettle();
    expect(FocusManager.instance.primaryFocus, field);
    await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await t.pumpAndSettle();
    expect((FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<TextButton>()?.child as Text?)?.data, 'Below');
  });

  testWidgets('a field that takes the focus by itself opens the keyboard', (t) async {
    await t.pumpWidget(MaterialApp(builder: (_, child) => TvKeys(child: child!), home: const Scaffold(body: TextField(autofocus: true))));
    await t.pumpAndSettle();
    expect(t.testTextInput.isVisible, isTrue);
  });
}
