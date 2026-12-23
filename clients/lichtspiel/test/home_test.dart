import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/home.dart';
import 'package:lichtspiel/widgets/activity.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/spotlight.dart';
import 'package:lichtspiel/widgets/states.dart';

/// The start page: its rows in the server's order with "Coming soon" after continue watching and the
/// watchlist, "Etwas Kurzes" on the first row it picks from, the banner as the account wants it, and
/// "Refresh" loading it all anew.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, Object?> _it(String id, String title) => {'ratingKey': id, 'id': int.parse(id), 'type': 'movie', 'title': title, 'year': 2000, 'thumb': '/t/$id'};

Map<String, Object?> _hub(String id, String title, List<Map<String, Object?>> items) => {'hubIdentifier': id, 'title': title, 'Metadata': items};

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the start page on a computer (the rows' titles all in sight) with the server answering /hubs
  /// with [hubs], /api/upcoming with [coming], /api/me with [me] and /library/sections with [sections]; any
  /// other path goes to [other] if given. [asked] gets each path asked.
  Future<void> show(WidgetTester tester, List<Map<String, Object?>> Function() hubs,
      {List<Map<String, Object?>> coming = const [],
      Map<String, Object?> me = const {},
      List<Map<String, Object?>> sections = const [],
      http.Response? Function(http.Request r)? other,
      List<String>? asked,
      bool hubsFail = false,
      Future<void> Function()? then}) async {
    tester.view.physicalSize = const Size(1600, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      asked?.add(r.url.path);
      switch (r.url.path) {
        case '/hubs':
          return hubsFail ? _json({'error': 'kaputt'}, 500) : _json({'MediaContainer': {'Hub': hubs()}});
        case '/api/upcoming':
          return _json({'entries': coming});
        case '/api/me':
          return _json(me);
        case '/library/sections':
          return _json({'MediaContainer': {'Directory': sections}});
      }
      return other?.call(r) ?? _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: HomeScreen(api: api)));
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      await then?.call();
      // (The banner turns on a timer.)
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  /// The rows' titles, top to bottom.
  List<String> rows(WidgetTester tester, List<String> among) {
    final found = [for (final t in among) if (find.text(t).evaluate().isNotEmpty) (t, tester.getTopLeft(find.text(t).first).dy)];
    found.sort((a, b) => a.$2.compareTo(b.$2));
    return [for (final f in found) f.$1];
  }

  const titles = ['Weiterschauen', 'Merkliste', 'Demnächst', 'Neu hinzugefügt', 'Leer'];
  final allHubs = [
    _hub('continueWatching', 'Weiterschauen', [_it('1', 'Heat')]),
    _hub('watchlist', 'Merkliste', [_it('2', 'Casino')]),
    _hub('recentlyAddedMovies', 'Neu hinzugefügt', [_it('3', 'Ronin')]),
    _hub('empty', 'Leer', []),
  ];

  testWidgets('titles are selected in the rows as in a library, and marked watched together', (tester) async {
    final asked = <String>[];
    var seen = false;
    await show(tester, () => [_hub('continueWatching', 'Weiterschauen', [if (!seen) _it('1', 'Heat'), _it('2', 'Casino')])], me: {'prefs': {'homeLayout': '{"banner":false}'}}, asked: asked, other: (r) {
      if (r.url.path == '/:/scrobble') seen = true;
      return null;
    }, then: () async {
      List<Poster> posters() => tester.widgetList<Poster>(find.byType(Poster)).toList();
      posters().first.onPick!();
      await tester.pump();
      expect(find.text('1 ausgewählt'), findsOneWidget);
      expect([for (final p in posters()) p.picked], [true, false]);
      await tester.tap(find.widgetWithText(TextButton, 'Gesehen'));
      for (var i = 0; i < 8; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
      expect(asked, contains('/:/scrobble'));
      expect(find.text('1 ausgewählt'), findsNothing);
      expect([for (final p in posters()) p.item['title']], ['Casino']);
      await tester.pump(const Duration(seconds: 10));
    });
  });

  testWidgets('"Coming soon" comes after continue watching and the watchlist; an empty row is left out', (tester) async {
    await show(tester, () => allHubs, coming: [{'kind': 'movie', 'title': 'Dune 3', 'date': '2026-12-20'}], me: {'prefs': {'homeLayout': '{"banner":false}'}}, then: () async {
      expect(rows(tester, titles), ['Weiterschauen', 'Merkliste', 'Demnächst', 'Neu hinzugefügt']);
    });
  });

  testWidgets('without anything coming there is no "Coming soon" row', (tester) async {
    await show(tester, () => allHubs, me: {'prefs': {'homeLayout': '{"banner":false}'}}, then: () async {
      expect(rows(tester, titles), ['Weiterschauen', 'Merkliste', 'Neu hinzugefügt']);
    });
  });

  testWidgets('"Etwas Kurzes" sits on continue watching, else on the watchlist, else nowhere', (tester) async {
    double shortAt() => tester.getTopLeft(find.text('Etwas Kurzes')).dy;
    await show(tester, () => allHubs, me: {'prefs': {'homeLayout': '{"banner":false}'}}, then: () async {
      expect(find.text('Etwas Kurzes'), findsOneWidget);
      expect((shortAt() - tester.getTopLeft(find.text('Weiterschauen')).dy).abs(), lessThan(20));
    });
    await show(tester, () => [_hub('continueWatching', 'Weiterschauen', []), ...allHubs.skip(1)], me: {'prefs': {'homeLayout': '{"banner":false}'}}, then: () async {
      expect(find.text('Etwas Kurzes'), findsOneWidget);
      expect((shortAt() - tester.getTopLeft(find.text('Merkliste')).dy).abs(), lessThan(20));
    });
    await show(tester, () => allHubs.skip(2).toList(), me: {'prefs': {'homeLayout': '{"banner":false}'}}, then: () async {
      expect(find.text('Etwas Kurzes'), findsNothing);
    });
  });

  testWidgets('the banner is there unless the account turned it off, and a broken setting keeps it', (tester) async {
    for (final (me, banner) in [
      (<String, Object?>{}, true),
      ({'prefs': {'homeLayout': '{"banner":false}'}}, false),
      ({'prefs': {'homeLayout': {'banner': false}}}, false),
      ({'prefs': {'homeLayout': '{"banner":true,"bannerFrom":"new"}'}}, true),
      ({'prefs': {'homeLayout': '{kaputt'}}, true),
    ]) {
      await show(tester, () => allHubs, me: me, then: () async {
        expect(find.byType(Spotlight), banner ? findsOneWidget : findsNothing, reason: '$me');
      });
    }
  });

  testWidgets('a banner "at random" takes titles not seen yet from each movie and TV library in turn', (tester) async {
    final lists = <String>[];
    await show(
      tester,
      () => allHubs,
      me: {'prefs': {'homeLayout': '{"bannerFrom":"random"}'}},
      sections: [
        {'key': '1', 'type': 'movie', 'title': 'Filme'},
        {'key': '2', 'type': 'show', 'title': 'Serien'},
        {'key': '3', 'type': 'artist', 'title': 'Musik'},
        {'key': '4', 'type': 'movie', 'title': 'Kaputt'},
      ],
      other: (r) {
        final m = RegExp(r'^/library/sections/(\d)/all$').firstMatch(r.url.path);
        if (m == null) return null;
        lists.add('${m[1]} ${r.url.query}');
        return switch (m[1]) {
          '1' => _json({'MediaContainer': {'Metadata': [_it('11', 'Alien'), _it('12', 'Brazil'), _it('13', 'Cobra')]}}),
          '2' => _json({'MediaContainer': {'Metadata': [for (final (id, t) in [('21', 'Dark'), ('22', 'Ozark')]) {..._it(id, t), 'type': 'show'}]}}),
          _ => _json({'error': 'kaputt'}, 500),
        };
      },
      then: () async {
        final spots = tester.widget<Spotlight>(find.byType(Spotlight)).spots;
        expect([for (final s in spots) '${s.it['title']} (${s.label})'], ['Alien (Filme)', 'Dark (Serien)', 'Brazil (Filme)', 'Ozark (Serien)', 'Cobra (Filme)']);
      },
    );
    // Not the music; the movies by "unwatched", the shows by episodes not seen; four each, shuffled.
    expect(lists..sort(), [
      '1 sort=random%3Aasc&unwatched=1&start=0&size=4',
      '2 sort=random%3Aasc&unwatched_leaves=1&start=0&size=4',
      '4 sort=random%3Aasc&unwatched=1&start=0&size=4',
    ]);
  });

  testWidgets('a title taken off "Continue watching" goes from the row, and a poster opens its page', (tester) async {
    var hubs = [
      _hub('continueWatching', 'Weiterschauen', [_it('1', 'Heat'), _it('5', 'Thief')]),
      _hub('recentlyAddedMovies', 'Neu hinzugefügt', [_it('3', 'Ronin'), _it('6', 'Collateral')]),
    ];
    final asked = <String>[];
    final removed = <String>[];
    await show(tester, () => hubs, me: {'prefs': {'homeLayout': '{"banner":false}'}}, asked: asked, other: (r) {
      if (r.url.path != '/api/continue/remove') return null;
      removed.add(r.body);
      hubs = [_hub('continueWatching', 'Weiterschauen', [_it('5', 'Thief')]), hubs[1]];
      return _json({});
    }, then: () async {
      // Only the row "Continue watching" offers it.
      await tester.longPress(find.text('Ronin').first);
      await tester.pumpAndSettle();
      expect(find.text('Aus „Weiterschauen“ entfernen'), findsNothing);
      await tester.tapAt(const Offset(5, 5));
      await tester.pumpAndSettle();

      await tester.longPress(find.text('Heat').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Aus „Weiterschauen“ entfernen'));
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(removed, ['{"ids":["1"]}']);
      expect(find.text('Aus „Weiterschauen“ entfernt'), findsOneWidget);
      expect(asked.where((p) => p == '/hubs'), hasLength(2));
      expect(find.text('Heat'), findsNothing);
      expect(find.text('Thief'), findsWidgets);

      await tester.tap(find.text('Collateral').first);
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(asked, contains('/library/metadata/6'));
    });
  });

  testWidgets('no rows yet says the libraries may still be scanned', (tester) async {
    await show(tester, () => [], then: () async {
      expect(find.textContaining('Noch nichts da'), findsOneWidget);
    });
  });

  testWidgets('a failing server shows the error with "Try again"', (tester) async {
    await show(tester, () => allHubs, hubsFail: true, then: () async {
      expect(find.byType(ErrorView), findsOneWidget);
      expect(find.text('Erneut versuchen'), findsOneWidget);
    });
  });

  testWidgets('"Refresh" loads the rows anew and shows what changed', (tester) async {
    var hubs = allHubs;
    final asked = <String>[];
    await show(tester, () => hubs, me: {'prefs': {'homeLayout': '{"banner":false}'}}, asked: asked, then: () async {
      expect(find.text('Ronin'), findsWidgets);
      hubs = [_hub('recentlyAddedMovies', 'Neu hinzugefügt', [_it('4', 'Tenet')])];
      await tester.tap(find.byTooltip('Aktualisieren'));
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(tester.takeException(), isNull);
      expect(asked.where((p) => p == '/hubs'), hasLength(2));
      expect(find.text('Tenet'), findsWidgets);
      expect(find.text('Ronin'), findsNothing);
    });
  });

  testWidgets('new titles come in by themselves: when the server finished something, and now and then; not under a dialog', (tester) async {
    var hubs = allHubs;
    final asked = <String>[];
    int times() => asked.where((p) => p == '/hubs').length;
    Future<void> after(Duration d) async {
      await tester.pump(d);
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
    }

    await show(tester, () => hubs, me: {'prefs': {'homeLayout': '{"banner":false}'}}, asked: asked, then: () async {
      hubs = [_hub('recentlyAddedMovies', 'Neu hinzugefügt', [_it('4', 'Tenet')])];
      Activity.finished.value++;
      Activity.finished.value++;
      await after(Duration.zero);
      expect(times(), 1, reason: 'not more often than every 8 seconds');
      await after(const Duration(seconds: 8));
      expect(times(), 2);
      expect(find.text('Tenet'), findsWidgets);
      expect(find.text('Ronin'), findsNothing);
      showDialog<void>(context: tester.element(find.byType(HomeScreen)), builder: (_) => const Text('Dialog'));
      hubs = allHubs;
      await after(const Duration(minutes: 3));
      await after(const Duration(seconds: 9));
      expect(times(), 2, reason: 'waits under a dialog');
      Navigator.pop(tester.element(find.text('Dialog')));
      await after(const Duration(seconds: 9));
      await after(const Duration(seconds: 9));
      expect(times(), 3);
      expect(find.text('Ronin'), findsWidgets);
    });
  });

  testWidgets('typing in the bar opens the search with it', (tester) async {
    await show(tester, () => allHubs, me: {'prefs': {'homeLayout': '{"banner":false}'}}, then: () async {
      await tester.enterText(find.byType(TextField), 'h');
      await tester.pumpAndSettle(const Duration(milliseconds: 50));
      expect(find.byType(TextField, skipOffstage: false), findsNWidgets(2), reason: 'no search page was opened');
      final fields = tester.widgetList<TextField>(find.byType(TextField, skipOffstage: false)).map((f) => f.controller!.text).toList();
      expect(fields, ['', 'h'], reason: 'the bar is emptied, the search has the letter');
    });
  });
}
