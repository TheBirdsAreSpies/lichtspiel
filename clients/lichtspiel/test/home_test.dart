import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/home.dart';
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
  /// with [hubs], /api/upcoming with [coming] and /api/me with [me]; [asked] gets each path asked.
  Future<void> show(WidgetTester tester, List<Map<String, Object?>> Function() hubs,
      {List<Map<String, Object?>> coming = const [], Map<String, Object?> me = const {}, List<String>? asked, bool hubsFail = false, Future<void> Function()? then}) async {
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
          return _json({'MediaContainer': {'Directory': []}});
      }
      return _json({});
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
