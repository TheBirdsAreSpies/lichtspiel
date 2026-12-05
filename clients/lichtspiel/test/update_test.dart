import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/update.dart';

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
}
