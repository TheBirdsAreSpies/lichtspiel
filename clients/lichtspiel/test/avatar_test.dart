import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/widgets/avatar.dart';

import 'support/server.dart';

/// Profile pictures: the emoji or the initial, and choosing an emoji sends it where it goes.

void main() {
  final api = Api('http://nas:8484', 't');

  testWidgets('the emoji, else the initial', (tester) async {
    await tester.pumpWidget(MaterialApp(home: Row(children: [
      UserAvatar(api: api, user: const {'username': 'anna'}),
      UserAvatar(api: api, user: const {'username': 'ben', 'avatar': '🦊'}),
    ])));
    expect(find.text('A'), findsOneWidget);
    expect(find.text('🦊'), findsOneWidget);
  });

  testWidgets('an emoji is sent where it goes', (tester) async {
    Map<String, dynamic>? got;
    final s = FakeServer({'PUT /api/users/2/avatar': (_) => {'ok': true, 'avatar': '🐻', 'avatar_url': null}});
    await s.run(() async {
      await tester.pumpWidget(launcher((c) async => got = await avatarDialog(c, api, '/api/users/2/avatar', 'Ben')));
      await tester.tap(find.text('los'));
      await settle(tester);
      expect(find.text('Profilbild für Ben'), findsOneWidget);
      await tester.tap(find.text('🐻'));
      await settle(tester);
    });
    expect(s.sent, ['PUT /api/users/2/avatar {"emoji":"🐻"}']);
    expect(got?['avatar'], '🐻');
  });
}
