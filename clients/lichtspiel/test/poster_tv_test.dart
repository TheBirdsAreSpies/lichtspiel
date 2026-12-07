import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/tv_field.dart';

/// A poster as a TV shows it: the remote reaches only the poster; OK opens the title, OK held opens its menu.
void main() {
  setUp(() => onTv = true);
  tearDown(() => onTv = false);

  /// A poster with the remote on it; [onTap]: the title opens.
  Future<void> open(WidgetTester t, void Function() onTap, {Map<String, dynamic>? item}) async {
    await t.pumpWidget(MaterialApp(
      home: Scaffold(body: Poster(api: Api('http://nas:8484', 't'), item: item ?? {'ratingKey': '1', 'type': 'movie', 'title': 'Alien'}, onTap: onTap, onPick: () {})),
    ));
    await t.sendKeyEvent(LogicalKeyboardKey.tab); // into the poster
    await t.pump();
  }

  testWidgets('OK pressed shortly opens the title, without the buttons over the picture', (t) async {
    var taps = 0;
    await open(t, () => taps++);
    expect(find.byIcon(Icons.more_vert), findsNothing);
    expect(find.byIcon(Icons.play_arrow), findsNothing);
    await t.sendKeyDownEvent(LogicalKeyboardKey.select);
    await t.pump(const Duration(milliseconds: 100));
    await t.sendKeyUpEvent(LogicalKeyboardKey.select);
    await t.pump(const Duration(milliseconds: 600));
    expect(taps, 1);
    expect(find.text('Auswählen'), findsNothing);
  });

  testWidgets('OK held down opens the menu (play, pick …) and not the title', (t) async {
    var taps = 0;
    await open(t, () => taps++);
    await t.sendKeyDownEvent(LogicalKeyboardKey.select);
    await t.pump(const Duration(milliseconds: 600));
    await t.pumpAndSettle();
    await t.sendKeyUpEvent(LogicalKeyboardKey.select);
    await t.pumpAndSettle();
    expect(find.text('Abspielen'), findsOneWidget);
    expect(find.text('Auswählen'), findsOneWidget);
    expect(taps, 0);
  });

  // OK on Movies in the menu at the side took the remote to the library's first poster while OK was still
  // down, and its coming up there opened that title.
  testWidgets('OK pressed elsewhere and let go on the poster does not open the title', (t) async {
    var taps = 0;
    final menu = FocusNode(debugLabel: 'menu', skipTraversal: true); // (Tab goes to the poster)
    addTearDown(menu.dispose);
    late FocusNode poster;
    await t.pumpWidget(MaterialApp(
      home: Scaffold(
        body: Row(children: [
          Focus(
            focusNode: menu,
            onKeyEvent: (_, e) {
              if (e is! KeyDownEvent || e.logicalKey != LogicalKeyboardKey.select) return KeyEventResult.ignored;
              poster.requestFocus();
              return KeyEventResult.handled;
            },
            child: const SizedBox(width: 80, height: 80),
          ),
          Poster(api: Api('http://nas:8484', 't'), item: const {'ratingKey': '1', 'type': 'movie', 'title': 'Alien'}, onTap: () => taps++, onPick: () {}),
        ]),
      ),
    ));
    await t.sendKeyEvent(LogicalKeyboardKey.tab);
    await t.pump();
    poster = FocusManager.instance.primaryFocus!;
    menu.requestFocus();
    await t.pump();

    await t.sendKeyDownEvent(LogicalKeyboardKey.select);
    await t.pump();
    expect(FocusManager.instance.primaryFocus, poster);
    await t.pump(const Duration(milliseconds: 100));
    await t.sendKeyUpEvent(LogicalKeyboardKey.select);
    await t.pumpAndSettle();
    expect(taps, 0);
    expect(find.text('Abspielen'), findsNothing);

    // An OK pressed on it then opens it.
    await t.sendKeyDownEvent(LogicalKeyboardKey.select);
    await t.pump(const Duration(milliseconds: 100));
    await t.sendKeyUpEvent(LogicalKeyboardKey.select);
    await t.pump(const Duration(milliseconds: 600));
    expect(taps, 1);
  });

  testWidgets("a show's menu plays its episode up next", (t) async {
    await open(t, () {}, item: {'ratingKey': '2', 'type': 'show', 'title': 'Dark', 'leafCount': 26, 'viewedLeafCount': 3});
    await t.sendKeyDownEvent(LogicalKeyboardKey.select);
    await t.pump(const Duration(milliseconds: 600));
    await t.sendKeyUpEvent(LogicalKeyboardKey.select);
    await t.pumpAndSettle();
    expect(find.text('Nächste Folge'), findsOneWidget);
    expect(find.text('Abspielen'), findsNothing);
  });
}
