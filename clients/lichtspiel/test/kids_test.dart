import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/shell.dart';
import 'package:lichtspiel/widgets/poster.dart';

import 'support/server.dart';

/// Kids mode: "More" keeps signing out (to switch the profile), without the settings and the grown-ups' pages.

void main() {
  tearDown(() => Poster.kids = false);

  testWidgets('"More" in kids mode has no settings, statistics or remote control', (tester) async {
    bigWindow(tester);
    final api = Api('http://nas:8484', 't');
    Widget more() => MaterialApp(home: MoreScreen(api: api, admin: false, onSignOut: () {}));
    await tester.pumpWidget(more());
    expect(find.text('Einstellungen'), findsOneWidget);
    Poster.kids = true;
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(more());
    expect(find.text('Einstellungen'), findsNothing);
    expect(find.text('Statistik'), findsNothing);
    expect(find.text('Fernbedienung'), findsNothing);
    expect(find.text('Abmelden'), findsOneWidget);
  });
}
