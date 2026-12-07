import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/update.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// A server whose /api/app answers one after another from [answers] (the last one again when they run out).
class _Server extends Api {
  final List<Map<String, dynamic>> answers;
  final asked = <String>[];
  _Server(this.answers) : super('http://nas:8484', 't');
  @override
  Future<dynamic> get(String path, {bool slow = false, Duration? wait}) async {
    asked.add(path);
    return answers[asked.length - 1 < answers.length ? asked.length - 1 : answers.length - 1];
  }
}

void main() {
  test('versions are ordered like the server orders them', () {
    expect(AppUpdate.compare('0.10.0', '0.9.2'), 1);
    expect(AppUpdate.compare('0.4.1', '0.4.0'), 1);
    expect(AppUpdate.compare('0.4.0', '0.4.0'), 0);
    expect(AppUpdate.compare('0.4.0', '0.4.0-rc.1'), 1);
    expect(AppUpdate.compare('0.4.0-rc.1', '0.3.9'), 1);
    expect(AppUpdate.compare('0.3.0', '0.4.0'), -1);
  });

  test('Android is offered the APK the server has, only when it is newer', () {
    final info = {'ready': true, 'version': '0.4.0', 'size': 58000000, 'latest': '0.4.0', 'repo': 'TheBirdsAreSpies/lichtspiel'};
    expect(AppUpdate.offer(info, '0.3.0', android: true), const AppRelease('0.4.0', size: 58000000));
    expect(AppUpdate.offer(info, '0.4.0', android: true), isNull);
    expect(AppUpdate.offer(info, '0.5.0', android: true), isNull);
    // Not fetched yet: nothing to load, even when GitHub has a newer one.
    expect(AppUpdate.offer({'ready': false, 'version': null, 'latest': '0.4.0'}, '0.3.0', android: true), isNull);
    // A build without a version takes any.
    expect(AppUpdate.offer(info, '', android: true)?.version, '0.4.0');
    expect(AppUpdate.offer('nonsense', '0.3.0', android: true), isNull);
  });

  test('the other systems get the release page of the newest version', () {
    final r = AppUpdate.offer({'ready': false, 'version': null, 'latest': '0.4.0', 'repo': 'someone/fork'}, '0.3.0', android: false);
    expect(r, const AppRelease('0.4.0', page: 'https://github.com/someone/fork/releases/tag/v0.4.0'));
    expect(AppUpdate.offer({'latest': '0.3.0'}, '0.3.0', android: false), isNull);
  });

  // "Check for updates" said the app was up to date the first time: the server's answer named the APK it had
  // while it went to fetch the newer one. The app now waits while the server says "fetching".
  testWidgets('a check waits while the server fetches a newer app, and asked by hand it says so', (t) async {
    final server = _Server([
      {'ready': true, 'version': '0.0.1', 'latest': '0.0.1', 'fetching': true},
      {'ready': true, 'version': '0.0.1', 'latest': '99.0.0', 'fetching': true},
      {'ready': true, 'version': '99.0.0', 'latest': '99.0.0', 'fetching': false, 'size': 5},
    ]);
    AppRelease? got;
    var done = false;
    AppUpdate.check(server, look: true).then((r) {
      got = r;
      done = true;
    });
    await t.pump();
    expect(done, isFalse);
    await t.pump(const Duration(seconds: 2));
    expect(done, isFalse);
    await t.pump(const Duration(seconds: 2));
    expect(done, isTrue);
    expect(server.asked, ['/api/app?look=1', '/api/app', '/api/app']);
    expect(got?.version, '99.0.0');
    expect(AppUpdate.available.value, got);
  });

  testWidgets('a server that keeps fetching is waited for two minutes at most', (t) async {
    final server = _Server([
      {'ready': true, 'version': '0.0.1', 'fetching': true},
    ]);
    var done = false;
    AppUpdate.check(server).then((_) => done = true);
    await t.pump(const Duration(seconds: 119));
    expect(done, isFalse);
    await t.pump(const Duration(seconds: 2));
    expect(done, isTrue);
    expect(server.asked.first, '/api/app');
    expect(server.asked.length, 61);
  });

  group('the APK', () {
    late Directory dir;
    setUp(() {
      dir = Directory.systemTemp.createTempSync('lichtspiel-update');
      AppUpdate.cacheDir = () async => dir;
    });
    tearDown(() => dir.deleteSync(recursive: true));

    /// A server whose /app.apk sends [bytes], saying it is [length] long.
    MockClient apk(List<int> bytes, {int? length, int status = 200}) => MockClient.streaming((r, _) async {
          expect(r.url.toString(), 'http://nas:8484/app.apk');
          return http.StreamedResponse(Stream.fromIterable([for (var i = 0; i < bytes.length; i += 3) bytes.sublist(i, i + 3 > bytes.length ? bytes.length : i + 3)]), status, contentLength: length ?? bytes.length);
        });

    final api = Api('http://nas:8484', 't');

    test('is loaded whole into the cache, with its progress', () async {
      final seen = <double?>[];
      final f = await AppUpdate.download(api, const AppRelease('9.0.0'), apk(List.generate(10, (i) => i)), seen.add, () => false);
      expect(f.path, endsWith('/updates/lichtspiel-9.0.0-android.apk'));
      expect(f.readAsBytesSync(), List.generate(10, (i) => i));
      expect(seen, [0.3, 0.6, 0.9, 1.0]);
    });

    test('cut off, refused or cancelled is an error, not an APK', () async {
      await expectLater(AppUpdate.download(api, const AppRelease('9.0.0'), apk([1, 2, 3], length: 10), (_) {}, () => false), throwsA('Verbindung abgebrochen (0 MB von 0 MB)'));
      await expectLater(AppUpdate.download(api, const AppRelease('9.0.0'), apk([], status: 404), (_) {}, () => false), throwsA('Fehler 404'));
      await expectLater(AppUpdate.download(api, const AppRelease('9.0.0'), apk([1, 2, 3, 4, 5, 6]), (_) {}, () => true), throwsA('Abgebrochen'));
    });

    test('without a length from the server, the release\'s size counts, and without either the progress is open', () async {
      final seen = <double?>[];
      final noLength = MockClient.streaming((r, _) async => http.StreamedResponse(Stream.value([1, 2]), 200));
      await expectLater(AppUpdate.download(api, const AppRelease('9.0.0', size: 4), noLength, seen.add, () => false), throwsA('Verbindung abgebrochen (0 MB von 0 MB)'));
      expect(seen, [0.5]);
      seen.clear();
      await AppUpdate.download(api, const AppRelease('9.0.0'), noLength, seen.add, () => false);
      expect(seen, [null]);
    });
  });

  group('the dialog', () {
    final api = Api('http://nas:8484', 't');
    final calls = <String>[];
    var canInstall = false, installs = true;

    setUp(() {
      SharedPreferences.setMockInitialValues({});
      calls.clear();
      canInstall = false;
      installs = true;
      final dir = Directory.systemTemp.createTempSync('lichtspiel-update');
      AppUpdate.cacheDir = () async => dir;
      addTearDown(() => dir.deleteSync(recursive: true));
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('lichtspiel/update'), (c) async {
        calls.add(c.method);
        return switch (c.method) { 'canInstall' => canInstall, 'install' => installs, _ => true };
      });
    });
    tearDown(() {
      AppUpdate.debugAndroid = null;
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('lichtspiel/update'), null);
    });

    Future<void> open(WidgetTester tester, AppRelease r, {bool offerSkip = false}) async {
      bigWindow(tester);
      await tester.pumpWidget(launcher((c) => AppUpdate.show(c, api, r, offerSkip: offerSkip)));
      await tester.tap(find.text('los'));
      await settle(tester, 4);
    }

    /// Lets the download (real files) and the channel's answers happen.
    Future<void> work(WidgetTester tester) async {
      for (var i = 0; i < 6; i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump(const Duration(milliseconds: 50));
      }
    }

    testWidgets('elsewhere it names the version and offers the release page, later or skipping it', (tester) async {
      AppUpdate.debugAndroid = false;
      await open(tester, const AppRelease('9.0.0', page: 'https://github.com/x/y/releases/tag/v9.0.0'), offerSkip: true);
      expect(find.text('Lichtspiel 9.0.0 ist da (diese App: ein eigener Build).'), findsOneWidget);
      expect(find.text('Die Release-Seite hat sie für jedes System.'), findsOneWidget);
      expect(find.text('Release-Seite öffnen'), findsOneWidget);
      await tester.tap(find.text('Diese Version überspringen'));
      await settle(tester, 4);
      await settle(tester, 10);
      expect(find.byType(AlertDialog), findsNothing);
      expect((await SharedPreferences.getInstance()).getString('updateSkipped'), '9.0.0');

      await open(tester, const AppRelease('9.0.0'));
      expect(find.text('Diese Version überspringen'), findsNothing, reason: 'asked for by hand: nothing to skip');
      await tester.tap(find.text('Später'));
      await settle(tester, 10);
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets('on Android it loads the APK, has installing allowed once, goes on by itself when back, then installs', (tester) async {
      AppUpdate.debugAndroid = true;
      await http.runWithClient(() async {
        await open(tester, const AppRelease('9.0.0', size: 58000000));
        expect(find.text('Die App lädt sie von deinem Server (58 MB), dann fragt Android, ob sie installiert werden soll. Einstellungen und Downloads bleiben.'), findsOneWidget);
        await tester.tap(find.text('Aktualisieren'));
        await work(tester);
        expect(calls, ['canInstall', 'allow']);
        expect(find.textContaining('Android muss Lichtspiel einmal erlauben'), findsOneWidget);

        // Allowed in the system's settings, then back in the app: on by itself, without loading again.
        canInstall = true;
        tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await work(tester);
      }, () => MockClient((r) async => http.Response('APK', 200)));
      expect(calls, ['canInstall', 'allow', 'canInstall', 'install']);
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets('an installer that does not open is said, and can be tried again', (tester) async {
      AppUpdate.debugAndroid = true;
      canInstall = true;
      installs = false;
      await http.runWithClient(() async {
        await open(tester, const AppRelease('9.0.0'));
        await tester.tap(find.text('Aktualisieren'));
        await work(tester);
        expect(find.text('Das Update hat nicht geklappt: Der Installer ließ sich nicht öffnen'), findsOneWidget);
        installs = true;
        await tester.tap(find.text('Erneut versuchen'));
        await work(tester);
      }, () => MockClient((r) async => http.Response('APK', 200)));
      expect(calls, ['canInstall', 'install', 'canInstall', 'install']);
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets('a download the server refuses is said', (tester) async {
      AppUpdate.debugAndroid = true;
      await http.runWithClient(() async {
        await open(tester, const AppRelease('9.0.0'));
        await tester.tap(find.text('Aktualisieren'));
        await work(tester);
      }, () => MockClient((r) async => http.Response('', 503)));
      expect(find.text('Das Update hat nicht geklappt: Fehler 503'), findsOneWidget);
      expect(calls, isEmpty);
    });
  });
}
