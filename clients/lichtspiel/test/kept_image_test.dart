import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/kept_image.dart';

/// Pictures kept on the device (widgets/kept_image.dart): asked for once, not when they may only be kept
/// briefly or have no change time in their address, shown when the server is gone, emptied at signing out.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory dir;
  late HttpServer server;
  late String base;
  var asked = 0, age = 86400;

  setUp(() async {
    HttpOverrides.global = null; // (the test binding answers 400 to everything)
    asked = 0;
    age = 86400;
    dir = await Directory.systemTemp.createTemp('pictures');
    PictureStore.cacheDir = () async => dir;
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((r) {
      asked++;
      r.response.headers.set('cache-control', 'private, max-age=$age');
      r.response.add([1, 2, 3]);
      r.response.close();
    });
    base = 'http://127.0.0.1:${server.port}/library/metadata/1/thumb';
    await PictureStore.open();
  });
  tearDown(() async {
    PictureStore.close();
    await server.close(force: true);
    await dir.delete(recursive: true);
  });

  Future<void> kept(int n) async {
    final d = Directory('${dir.path}/pictures');
    for (var i = 0; i < 100 && d.listSync().where((f) => !f.path.endsWith('.tmp')).length != n; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 20));
    }
    expect(d.listSync().length, n);
  }

  test('asked for once, also when the server is gone; emptied at signing out', () async {
    expect(await PictureStore.bytes('$base?v=1&w=360', null), [1, 2, 3]);
    await kept(1);
    await server.close(force: true);
    expect(await PictureStore.bytes('$base?v=1&w=360', null), [1, 2, 3]);
    expect(asked, 1);
    await PictureStore.clear();
    await kept(0);
    await expectLater(PictureStore.bytes('$base?v=1&w=360', null), throwsA(anything));
  });

  test('a changed picture is another one; one to be kept briefly is not', () async {
    await PictureStore.bytes('$base?v=1', null);
    await kept(1);
    await PictureStore.bytes('$base?v=2', null);
    await kept(2);
    age = 60;
    await PictureStore.bytes('$base?v=3', null);
    await Future<void>.delayed(const Duration(milliseconds: 200));
    await kept(2);
    expect(PictureStore.keeps(base), isFalse);
    expect(PictureStore.keeps('https://image.tmdb.org/a.jpg?v=1'), isFalse);
  });
}
