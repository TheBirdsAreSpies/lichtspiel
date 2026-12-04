import 'package:flutter/material.dart';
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
