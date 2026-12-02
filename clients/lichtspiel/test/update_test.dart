import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/update.dart';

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
}
