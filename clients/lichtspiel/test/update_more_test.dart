import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/shell.dart';
import 'package:lichtspiel/update.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// More of lib/update.dart: an app built with a version is offered a newer one at the start (once, not a skipped
/// one, not when the server does not answer; on Android the APK of an earlier update removed), the shell asks a
/// few seconds after it opened; the release page opened from the dialog; a download cancelled.

final _api = Api('http://nas:8484', 't');

void main() {
  final launched = <String>[];
  late Directory cache;
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    AppUpdate.available.value = null;
    AppUpdate.debugVersion = '1.0.0';
    launched.clear();
    cache = Directory.systemTemp.createTempSync('lichtspiel-update');
    AppUpdate.cacheDir = () async => cache;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), (c) async {
      launched.add('${(c.arguments as Map)['url']}');
      return true;
    });
  });
  tearDown(() {
    AppUpdate.debugVersion = null;
    AppUpdate.debugAndroid = null;
    AppUpdate.available.value = null;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), null);
    cache.deleteSync(recursive: true);
  });

  test('a release is the same as another with the same version, size and page', () {
    expect(const AppRelease('2.0.0', size: 5), AppRelease('2.0.0', size: int.parse('5')));
    expect(const AppRelease('2.0.0', size: 5).hashCode, AppRelease('2.0.0', size: int.parse('5')).hashCode);
    expect(const AppRelease('2.0.0', page: 'a') == const AppRelease('2.0.0', page: 'b'), isFalse);
  });

  Future<void> start(WidgetTester tester, FakeServer s) => s.run(() async {
        bigWindow(tester);
        await tester.pumpWidget(launcher((c) => AppUpdate.onStart(c, _api)));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
      });

  testWidgets('at the start a newer version is offered, with skipping it; the release page opens from it', (tester) async {
    AppUpdate.debugAndroid = false;
    final s = FakeServer({'/api/app': (_) => {'latest': '9.0.0'}});
    await start(tester, s);
    expect(find.text('Lichtspiel 9.0.0 ist da (diese App: 1.0.0).'), findsOneWidget);
    expect(find.text('Diese Version überspringen'), findsOneWidget);
    await s.run(() async {
      await tester.tap(find.text('Release-Seite öffnen'));
      await settle(tester, 10);
    });
    expect(launched, ['https://github.com/TheBirdsAreSpies/lichtspiel/releases/tag/v9.0.0']);
    expect(find.byType(AlertDialog), findsNothing);
  });

  testWidgets('a version skipped, none newer, or a server that does not answer: nothing is offered', (tester) async {
    AppUpdate.debugAndroid = false;
    SharedPreferences.setMockInitialValues({'updateSkipped': '9.0.0'});
    var answer = <String, Object?>{'latest': '9.0.0'};
    var fail = false;
    final s = FakeServer({'/api/app': (_) => fail ? FakeServer.json({'error': 'weg'}, 500) : answer});
    await start(tester, s);
    expect(find.byType(AlertDialog), findsNothing, reason: 'skipped');
    answer = {'latest': '1.0.0'};
    await start(tester, s);
    expect(find.byType(AlertDialog), findsNothing, reason: 'not newer');
    fail = true;
    await start(tester, s);
    expect(find.byType(AlertDialog), findsNothing, reason: 'no answer');
    expect(s.asked.where((a) => a == 'GET /api/app'), hasLength(3));
  });

  testWidgets('a build without a version is not asked at the start', (tester) async {
    AppUpdate.debugVersion = '';
    final s = FakeServer({'/api/app': (_) => {'latest': '9.0.0'}});
    await start(tester, s);
    expect(s.asked, isEmpty);
  });

  testWidgets('on Android the APK of an earlier update is removed at the start', (tester) async {
    AppUpdate.debugAndroid = true;
    final old = File('${cache.path}/updates/lichtspiel-0.9.0-android.apk')..createSync(recursive: true);
    final s = FakeServer({'/api/app': (_) => {'ready': true, 'version': '9.0.0', 'size': 1000}});
    await tester.runAsync(() async {
      await s.run(() async {
        bigWindow(tester);
        await tester.pumpWidget(launcher((c) => AppUpdate.onStart(c, _api)));
        await tester.tap(find.text('los'));
        for (var i = 0; i < 5; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 20));
          await tester.pump();
        }
      });
    });
    expect(old.existsSync(), isFalse);
    expect(find.text('Aktualisieren'), findsOneWidget);
  });

  testWidgets('a download under way is cancelled: the dialog closes', (tester) async {
    AppUpdate.debugAndroid = true;
    final never = Completer<http.StreamedResponse>();
    await http.runWithClient(() async {
      bigWindow(tester);
      await tester.pumpWidget(launcher((c) => AppUpdate.show(c, _api, const AppRelease('9.0.0'))));
      await tester.tap(find.text('los'));
      await settle(tester, 4);
      await tester.tap(find.text('Aktualisieren'));
      for (var i = 0; i < 4; i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(find.text('Lichtspiel 9.0.0 wird geladen …'), findsOneWidget);
      await tester.tap(find.text('Abbrechen'));
      await settle(tester, 10);
    }, () => MockClient.streaming((_, _) => never.future));
    expect(find.byType(AlertDialog), findsNothing);
  });

  testWidgets('the shell asks a few seconds after it opened', (tester) async {
    AppUpdate.debugAndroid = false;
    final s = FakeServer({'/api/app': (_) => {'latest': '9.0.0'}, '/api/plugins/panels': (_) => {'panels': []}});
    bigWindow(tester, size: const Size(1280, 900));
    await s.run(() async {
      await tester.pumpWidget(const MaterialApp(home: SizedBox()));
      await tester.pumpWidget(MaterialApp(home: AppShell(api: _api, onSignOut: () {})));
      await settle(tester);
      expect(find.text('Eine neue Version der App'), findsNothing);
      await tester.pump(const Duration(seconds: 3));
      await settle(tester, 10);
    });
    expect(find.text('Eine neue Version der App'), findsOneWidget);
    await s.run(() async {
      await tester.tap(find.text('Später'));
      await settle(tester, 10);
      await tester.pumpWidget(const SizedBox());
    });
  });
}
