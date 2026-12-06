import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/versions.dart';

import 'support/server.dart';

/// A title with several versions (4K and 1080p) asks which one plays when it is started from a poster; the
/// one chosen plays with the title's progress, closing the question plays nothing.

Map<String, dynamic> _heat() => {
      'ratingKey': '7',
      'id': 7,
      'type': 'movie',
      'title': 'Heat',
      'viewOffset': 60000,
      'Media': [
        {'id': 7, 'height': 1080, 'size': 12.1e9},
        {'id': 9, 'height': 2160, 'size': 58.3e9},
        {'id': 11, 'height': 0, 'size': 0},
      ],
    };

void main() {
  test('a version is named by its height, edition and size', () {
    expect(versionName({'height': 2160, 'size': 58.3e9}), '4K · 58.3 GB');
    expect(versionName({'height': 1080, 'edition': "Director's Cut", 'size': 700e6}), "1080p · Director's Cut · 700 MB");
    expect(versionName({}), '');
  });

  test('a version plays as an item of its own with the title\'s progress; 0 is the title\'s own file', () {
    final it = _heat();
    expect(asVersion(it, 0), same(it));
    final v = asVersion(it, 1);
    expect(v['id'], 9);
    expect(v['ratingKey'], '9');
    expect(v['viewOffset'], 60000);
    expect(v['Media'], isNull);
    expect(asVersion(it, 5), same(it), reason: 'a version that is not there: the title');
    expect(versionsOf({'Media': [{'id': 1}]}), isEmpty);
    expect(versionsOf({'title': 'x'}), isEmpty);
  });

  testWidgets('with one file nothing is asked', (tester) async {
    Map<String, dynamic>? got;
    final one = {'id': 1, 'Media': [{'id': 1, 'height': 1080}]};
    await tester.pumpWidget(launcher((c) async => got = await chooseVersion(c, one)));
    await tester.tap(find.text('los'));
    await tester.pumpAndSettle();
    expect(find.text('Welche Version?'), findsNothing);
    expect(got, same(one));
  });

  testWidgets('with several it asks, and the one chosen plays', (tester) async {
    Map<String, dynamic>? got;
    await tester.pumpWidget(launcher((c) async => got = await chooseVersion(c, _heat())));
    await tester.tap(find.text('los'));
    await tester.pumpAndSettle();
    expect(find.text('Welche Version?'), findsOneWidget);
    expect(find.text('1080p · 12.1 GB'), findsOneWidget);
    expect(find.text('Version 3'), findsOneWidget, reason: 'a version not analyzed yet still has a name');
    await tester.tap(find.text('4K · 58.3 GB'));
    await tester.pumpAndSettle();
    expect(got?['id'], 9);
  });

  testWidgets('closing the question plays nothing', (tester) async {
    Object? got = 'not asked';
    await tester.pumpWidget(launcher((c) async => got = await chooseVersion(c, _heat())));
    await tester.tap(find.text('los'));
    await tester.pumpAndSettle();
    await tester.tapAt(const Offset(5, 5));
    await tester.pumpAndSettle();
    expect(got, isNull);
  });
}
