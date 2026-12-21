import 'dart:io';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/offline.dart';
import 'package:lichtspiel/screens/downloads.dart' show DownloadRights;
import 'package:lichtspiel/screens/offline.dart';

import 'support/server.dart';

/// "On the go": the next unwatched episodes of a kept show are loaded (specials and watched ones left out),
/// the server's copy removed again, what was watched deleted and the next one loaded, progress made offline
/// passed on later, nothing loaded without Wi-Fi; the page lists what is kept and a show's dialog keeps it.

Map<String, dynamic> ep(int id, int season, int index, {bool watched = false}) =>
    {'ratingKey': '$id', 'type': 'episode', 'title': 'Folge $index', 'grandparentTitle': 'Dark', 'parentIndex': season, 'index': index, 'viewCount': watched ? 1 : 0, 'duration': 3000000};

void main() {
  late Directory dir;
  var n = 0;
  setUp(() async {
    dir = await Directory.systemTemp.createTemp('offline');
    Offline.baseDir = () async => dir;
    Offline.mayLoad = (_) async => true;
    DownloadRights.allowed = true;
    DownloadRights.convert = true;
  });
  tearDown(() async {
    try {
      await dir.delete(recursive: true);
    } catch (_) {}
  });

  /// A server with the show's episodes ([eps]) whose downloads are ready at once.
  FakeServer server(List<Map<String, dynamic>> Function() eps) {
    final downloads = <Map<String, dynamic>>[];
    return FakeServer({
      '/library/metadata/10/allLeaves': (_) => {'MediaContainer': {'Metadata': eps()}},
      'POST /api/downloads': (r) {
        final id = RegExp(r'"ids":\["(\d+)"\]').firstMatch(r.body)![1]!;
        final q = RegExp(r'"quality":"([^"]+)"').firstMatch(r.body)![1]!;
        downloads.add({'id': 100 + downloads.length, 'item': {'id': int.parse(id)}, 'quality': q, 'state': 'ready', 'url': '/api/downloads/${100 + downloads.length}/file'});
        return {'ok': true};
      },
      'GET /api/downloads': (_) => {'downloads': downloads},
      for (var i = 100; i < 110; i++)
        '/api/downloads/$i/file': (_) => http.Response('video$i', 200, headers: {'content-disposition': 'attachment; filename="Dark - S01E0$i.mkv"'}),
    });
  }

  test('loads the next unwatched episodes, then the next one when one was watched, and passes on offline progress', () async {
    final api = Api('http://nas${n++}:8484', 't');
    final store = Offline.of(api)..enabled = true;
    var watched = <int>{11};
    final s = server(() => [ep(9, 0, 1), for (final (i, e) in [11, 12, 13, 14].indexed) ep(e, 1, i + 1, watched: watched.contains(e))]);
    await s.run(() async {
      await store.keep({'ratingKey': '10', 'title': 'Dark'}, 2, 'original');
      await store.sync();
    });
    expect([for (final e in store.episodes('10')) e['ratingKey']], ['12', '13']);
    expect(await store.fileFor('12')!.readAsString(), 'video100');
    expect(store.fileFor('12')!.path, endsWith('12.mkv'));
    expect(s.sent.where((x) => x.startsWith('DELETE')), ['DELETE /api/downloads/100', 'DELETE /api/downloads/101'], reason: "the server's copies go");
    expect(store.status, 'Alles ist da.');

    // 12 watched offline: passed on with the next sync, then it goes and 14 comes.
    await store.progress('12', 2900000, 'stopped', sent: false);
    final kept = Offline.of(api);
    expect(kept, same(store));
    watched = {11, 12};
    s.sent.clear();
    await s.run(store.sync);
    expect(s.sent.first, startsWith('POST /:/timeline?ratingKey=12&time=2900000&state=stopped'));
    expect([for (final e in store.episodes('10')) e['ratingKey']], ['13', '14']);
    expect(store.fileFor('12'), isNull);
    expect(store.itemFor('14')?['title'], 'Folge 4');
  });

  test('without Wi-Fi nothing is loaded, and a forgotten show leaves nothing behind', () async {
    final api = Api('http://nas${n++}:8484', 't');
    final store = Offline.of(api)..enabled = true;
    Offline.mayLoad = (mobile) async => mobile;
    final s = server(() => [ep(11, 1, 1), ep(12, 1, 2)]);
    await s.run(() async {
      await store.keep({'ratingKey': '10', 'title': 'Dark'}, 3, 'original');
      await store.sync();
    });
    expect(store.episodes('10'), isEmpty);
    expect(store.status, '2 Folgen warten aufs WLAN.');
    expect(s.sent.where((x) => x.startsWith('POST /api/downloads')), isEmpty);
    await s.run(() => store.setMobile(true));
    await s.run(store.sync);
    expect(store.episodes('10').length, 2);
    await store.forget('10');
    expect(store.shows, isEmpty);
    expect(store.episodes('10'), isEmpty);
    expect(dir.listSync(recursive: true).whereType<File>().map((f) => f.path.split(Platform.pathSeparator).last), ['offline.json']);
  });

  testWidgets('the page lists the kept episodes, and a show is kept from its dialog', (tester) async {
    bigWindow(tester);
    final api = Api('http://nas${n++}:8484', 't');
    final store = Offline.of(api)..enabled = true;
    final s = server(() => [ep(11, 1, 1), ep(12, 1, 2)]);
    await tester.runAsync(store.load);
    await s.run(() async {
      await tester.pumpWidget(launcher((c) => keepOfflineDialog(c, api, {'ratingKey': '10', 'title': 'Dark'})));
      await tester.tap(find.text('los'));
      await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 100)));
      await settle(tester);
      expect(find.text('„Dark“ für unterwegs'), findsOneWidget);
      await tester.tap(find.text('Behalten'));
      await tester.runAsync(() => Future.delayed(const Duration(milliseconds: 300)));
      await settle(tester);
      await tester.runAsync(store.sync);
      await tester.pumpWidget(MaterialApp(home: OfflineScreen(api: api)));
      await settle(tester);
    });
    expect(store.shows['10'], {'title': 'Dark', 'thumb': null, 'count': 3, 'quality': '720p-3'});
    expect(find.text('Dark'), findsOneWidget);
    expect(find.text('S1E1 · Folge 1'), findsOneWidget);
    expect(find.text('S1E2 · Folge 2'), findsOneWidget);
    expect(find.text('2 von den nächsten 3'), findsOneWidget);
  });
}
