import 'dart:convert';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:lichtspiel/screens/playlists.dart';
import 'package:lichtspiel/widgets/activity.dart';
import 'package:lichtspiel/widgets/pick.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// A library keeps its sorting and filters on the device, the playlists their kind, whose and order,
/// "Etwas Kurzes" keeps to a library's filters, and a letter in the bar loads only the page it leads to.

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

/// A library of [size] titles, A to Z in equal runs, each page as asked for. [asked] gets every request.
MockClient _library(List<Uri> asked, {int size = 2}) => MockClient((r) async {
      asked.add(r.url);
      final p = r.url.path;
      if (p == '/library/sections/1/all') {
        final start = int.parse(r.url.queryParameters['start'] ?? '0'), n = int.parse(r.url.queryParameters['size'] ?? '60');
        return _json({
          'MediaContainer': {
            'totalSize': size,
            'Metadata': [
              for (var i = start; i < size && i < start + n; i++) {'ratingKey': '${i + 1}', 'id': i + 1, 'type': 'movie', 'title': 'Titel ${i + 1}', 'thumb': '/x'},
            ],
          },
        });
      }
      if (p == '/library/sections/1/firstCharacter') {
        final per = size ~/ 26;
        return _json({
          'MediaContainer': {
            'Directory': [for (var c = 0; c < 26; c++) {'key': String.fromCharCode(65 + c), 'title': String.fromCharCode(65 + c), 'size': per}],
          },
        });
      }
      if (p == '/playlists') return _json({'MediaContainer': {'size': 0, 'Metadata': []}});
      return _json({});
    });

Future<void> _settle(WidgetTester tester, [int times = 10]) async {
  for (var i = 0; i < times; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

void main() {
  final api = Api('http://nas:8484', 't');
  const movies = {'key': '1', 'type': 'movie', 'title': 'Filme'};

  setUp(() {
    // A computer: the library has its app bar, the letters their bar at the side.
    final view = TestWidgetsFlutterBinding.instance.platformDispatcher.views.first;
    view.physicalSize = const Size(1280, 800);
    view.devicePixelRatio = 1;
  });
  tearDown(() => TestWidgetsFlutterBinding.instance.platformDispatcher.views.first.reset());

  testWidgets('a library opens with the sorting and filters kept on the device, and keeps a change', (tester) async {
    SharedPreferences.setMockInitialValues({
      'library:1': jsonEncode({'type': '', 'sort': 'year', 'desc': true, 'container': '', 'from': '1990', 'to': '', 'filters': {'unwatched': 'true', 'genre': 'Drama'}}),
    });
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: api, section: movies)));
      await _settle(tester);
    }, () => _library(asked));
    final first = asked.firstWhere((u) => u.path == '/library/sections/1/all').queryParameters;
    expect(first['sort'], 'year:desc');
    expect(first['unwatched'], 'true');
    expect(first['genre'], 'Drama');
    expect(first['year>'], '1990');
    // What it asked with is kept again (a reload writes it), so it stays on the next time.
    final kept = jsonDecode((await SharedPreferences.getInstance()).getString('library:1')!) as Map;
    expect(kept['sort'], 'year');
    expect(kept['desc'], true);
    expect(kept['filters'], {'unwatched': 'true', 'genre': 'Drama'});
  });

  testWidgets('new titles come in by themselves at the top, and when the library is shown again', (tester) async {
    SharedPreferences.setMockInitialValues({});
    var ids = [1, 2];
    var asked = 0;
    final client = MockClient((r) async {
      if (r.url.path != '/library/sections/1/all') return _json({});
      asked++;
      return _json({'MediaContainer': {'totalSize': ids.length, 'Metadata': [for (final i in ids) {'ratingKey': '$i', 'id': i, 'type': 'movie', 'title': 'Titel $i'}]}});
    });
    Future<void> show(int tab) => tester.pumpWidget(MaterialApp(home: IndexedStack(index: tab, children: [LibraryScreen(api: api, section: movies), const Text('andere')])));
    double at(int i) => tester.getTopLeft(find.text('Titel $i').last).dx;
    await http.runWithClient(() async {
      await show(0);
      await _settle(tester);
      final first = at(1);
      ids = [9, 1, 2];
      Activity.finished.value++;
      await tester.pump(const Duration(seconds: 8));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 60));
      expect(find.text('Titel 9'), findsWidgets);
      expect(at(1), greaterThan(first));
      final way = at(1);
      await _settle(tester);
      expect(at(1), greaterThan(way), reason: 'it slid to its place');
      expect(at(9), first);
      // Behind another tab nothing is asked; shown again, what came meanwhile is there soon.
      await show(1);
      ids = [7, 9, 1, 2];
      final before = asked;
      Activity.finished.value++;
      await tester.pump(const Duration(seconds: 20));
      await tester.pump(const Duration(seconds: 20));
      expect(asked, before);
      await show(0);
      await tester.pump(const Duration(seconds: 9));
      await _settle(tester);
      expect(find.text('Titel 7'), findsWidgets);
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  });

  testWidgets('an empty library closes without a fault, and its first title comes in by itself', (tester) async {
    SharedPreferences.setMockInitialValues({});
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: api, section: movies)));
      await _settle(tester);
      await tester.pumpWidget(const SizedBox());
      expect(tester.takeException(), isNull);
    }, () => _library(asked, size: 0));
    var size = 0;
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: api, section: movies)));
      await _settle(tester);
      size = 1;
      Activity.finished.value++;
      await tester.pump(const Duration(seconds: 8));
      await _settle(tester);
      expect(find.text('Titel 1'), findsWidgets);
      await tester.pumpWidget(const SizedBox());
    }, () => MockClient((r) async => r.url.path == '/library/sections/1/all'
        ? _json({'MediaContainer': {'totalSize': size, 'Metadata': [if (size > 0) {'ratingKey': '1', 'id': 1, 'type': 'movie', 'title': 'Titel 1'}]}})
        : _json({})));
  });

  testWidgets('a collection, or a list opened with filters of its own, neither takes nor keeps the library\'s', (tester) async {
    final saved = jsonEncode({'sort': 'year', 'desc': true, 'filters': {'unwatched': 'true'}});
    SharedPreferences.setMockInitialValues({'library:1': saved});
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: api, section: movies, initialFilters: const {'genre': 'Komödie'})));
      await _settle(tester);
      await tester.pumpWidget(MaterialApp(home: LibraryScreen(key: const ValueKey('c'), api: api, section: movies, collection: 'Bond')));
      await _settle(tester);
    }, () => _library(asked));
    final lists = asked.where((u) => u.path == '/library/sections/1/all').map((u) => u.queryParameters).toList();
    expect(lists, isNotEmpty);
    for (final q in lists) {
      expect(q['sort'], 'title:asc');
      expect(q.containsKey('unwatched'), isFalse);
    }
    expect(lists.first['genre'], 'Komödie');
    expect(lists.last['collection'], 'Bond');
    expect((await SharedPreferences.getInstance()).getString('library:1'), saved);
  });

  testWidgets('a letter in the bar scrolls straight to it and loads only the page there', (tester) async {
    SharedPreferences.setMockInitialValues({});
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LibraryScreen(api: api, section: movies)));
      await _settle(tester);
      // 2600 titles, a hundred to each letter: "O" begins at 1400, on page 23 of 60 each.
      await tester.tap(find.text('O'));
      await _settle(tester, 20);
    }, () => _library(asked, size: 2600));
    final pages = asked.where((u) => u.path == '/library/sections/1/all').map((u) => int.parse(u.queryParameters['start']!) ~/ 60).toSet();
    expect(pages, contains(0));
    expect(pages, contains(1400 ~/ 60));
    // Not every page up to the letter (before, "O" loaded half the library), only those around it.
    expect(pages.where((p) => p > 1 && p < 1400 ~/ 60 - 1), isEmpty);
    // (Its poster without a picture: the title on the card and under it.)
    expect(find.text('Titel 1401'), findsWidgets);
    expect(tester.takeException(), isNull);
  });

  testWidgets('"Etwas Kurzes" in a library keeps to its filters and says so', (tester) async {
    SharedPreferences.setMockInitialValues({'shortMinutes': 30});
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(
        home: Scaffold(
          body: Builder(
            builder: (c) => TextButton(
              onPressed: () => shortDialog(c, api, library: (id: '1', name: 'Filme', type: 'movie'), where: const {'genre': 'Drama', 'unwatched': 'false'}),
              child: const Text('los'),
            ),
          ),
        ),
      ));
      await tester.tap(find.text('los'));
      await _settle(tester, 5);
    }, () => _library(asked, size: 0));
    final q = asked.single.queryParameters;
    expect(q['genre'], 'Drama');
    // Its own come last: never what is watched, whatever the library's filter.
    expect(q['unwatched'], 'true');
    expect(q['duration<'], '30');
    expect(find.textContaining('mit den dort eingestellten Filtern'), findsOneWidget);
    expect(find.text('Nichts Ungesehenes aus „Filme“ passt zu diesen Filtern und in 30 Minuten.'), findsOneWidget);
  });

  testWidgets('the playlists open with the kind, whose and order kept on the device, and keep them', (tester) async {
    SharedPreferences.setMockInitialValues({'playlists:': ['smart', 'me', 'duration:desc']});
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: PlaylistsScreen(api: api))));
      await _settle(tester);
    }, () => _library(asked));
    expect(asked.first.queryParameters, {'kind': 'smart', 'owner': 'me', 'sort': 'duration:desc'});
    expect((await SharedPreferences.getInstance()).getStringList('playlists:'), ['smart', 'me', 'duration:desc']);
  });

  testWidgets('kept playlist choices the app no longer knows are left out, and each library keeps its own', (tester) async {
    SharedPreferences.setMockInitialValues({'playlists:': ['smart', 'me', 'duration:desc'], 'playlists:4': ['gone', 'others', 'nope']});
    final asked = <Uri>[];
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: PlaylistsScreen(api: api, section: '4'))));
      await _settle(tester);
    }, () => _library(asked));
    expect(asked.first.queryParameters, {'owner': 'others', 'section': '4', 'sort': 'pinned:desc,title'});
  });
}
