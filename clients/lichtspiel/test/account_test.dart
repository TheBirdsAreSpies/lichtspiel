import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/theme.dart';
import 'package:lichtspiel/widgets/account.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// The person's menu at the top right of the main screens.
void main() {
  final api = Api('http://nas:8484', 't');
  Widget page() => Scaffold(appBar: AppBar(actions: [AccountButton(api: api)]));
  tearDown(() {
    AccountButton.me.value = null;
    AccountButton.onSignOut = null;
  });

  testWidgets('signing out from the menu, after a question', (tester) async {
    var out = 0;
    AccountButton.onSignOut = () => out++;
    await tester.pumpWidget(MaterialApp(home: page()));
    expect(find.byType(PopupMenuButton<VoidCallback>), findsNothing, reason: 'not known yet who it is');
    AccountButton.me.value = {'username': 'fabi'};
    await tester.pump();
    await tester.tap(find.text('F'));
    await tester.pumpAndSettle();
    expect(find.text('fabi'), findsOneWidget);
    expect(find.text('Einstellungen'), findsOneWidget);
    await tester.tap(find.text('Abmelden'));
    await tester.pumpAndSettle();
    expect(out, 0);
    await tester.tap(find.widgetWithText(FilledButton, 'Abmelden'));
    await tester.pumpAndSettle();
    expect(out, 1);
  });

  testWidgets('the look is switched in the menu, which stays open, and kept with the account', (tester) async {
    SharedPreferences.setMockInitialValues({});
    await AppTheme.set(theme: 'system', accentName: 'rose');
    AccountButton.me.value = {'username': 'fabi'};
    final s = FakeServer({'/api/me/prefs': (_) => {}});
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: page()));
      await tester.tap(find.text('F'));
      await settle(tester, 6);
      await tester.tap(find.byTooltip('OLED'));
      await settle(tester, 4);
      await tester.tap(find.byKey(const ValueKey('accent-green')));
      await settle(tester, 4);
    });
    expect((AppTheme.choice.value, AppTheme.accent.value), ('oled', 'green'));
    expect(s.sent, ['POST /api/me/prefs {"theme":"oled"}', 'POST /api/me/prefs {"accent":"green"}']);
    expect(find.text('Abmelden'), findsOneWidget);
    await AppTheme.set(theme: 'system', accentName: 'rose');
  });

  testWidgets('not on a page opened over another one', (tester) async {
    AccountButton.me.value = {'username': 'fabi'};
    await tester.pumpWidget(MaterialApp(home: Builder(builder: (c) => TextButton(onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => page())), child: const Text('auf')))));
    await tester.tap(find.text('auf'));
    await tester.pumpAndSettle();
    expect(find.text('F'), findsNothing);
  });
}
