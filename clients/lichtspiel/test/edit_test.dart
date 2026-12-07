import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/edit.dart';

/// Editing a title's details: what is sent (numbers as numbers, an empty sort title left to the server,
/// no edition for a show), a year or rating that is not a number refused instead of taken away, and the
/// intro and credits markers (only changed ones sent, times checked, a hand-set one taken back).

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, dynamic> _movie({String type = 'movie'}) => {
      'ratingKey': '42', 'type': type, 'title': 'Heat', 'titleSort': 'Heat', 'year': 1995, 'rating': 8.3, 'contentRating': 'FSK 16', 'studio': 'Warner',
      'summary': 'Ein Überfall.', 'genres': ['Krimi', 'Drama'],
      'extra': {'directors': ['Michael Mann'], 'labels': ['Lieblinge'], 'original_title': 'Heat', 'originally_available': '1995-12-15T00:00:00Z'},
    };

void main() {
  final api = Api('http://nas:8484', 't');

  /// Opens the dialog for [it]; [sent] gets each PUT ("/path body"), [result] what the dialog gave back.
  Future<void> open(WidgetTester tester, Map<String, dynamic> it, List<String> sent, Future<void> Function() body,
      {Map<String, Object?>? markers, List<bool>? result, List<String>? asked}) async {
    tester.view.physicalSize = const Size(1200, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      asked?.add('${r.method} ${r.url.path}');
      if (r.method == 'PUT') {
        sent.add('${r.url.path} ${r.body}');
        return _json({'ok': true});
      }
      if (r.url.path == '/api/settings') return _json({'languages': [{'code': 'en-US', 'name': 'English'}]});
      if (r.url.path.endsWith('/markers')) return _json(markers ?? {});
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(
        home: Builder(builder: (context) => TextButton(onPressed: () async {
          final r = await editDetailsDialog(context, api, it);
          result?.add(r);
        }, child: const Text('auf'))),
      ));
      await tester.tap(find.text('auf'));
      await tester.pumpAndSettle();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  /// The text field in the line named [label].
  Finder field(String label) => find.descendant(of: find.ancestor(of: find.text(label), matching: find.byType(Row)).first, matching: find.byType(TextField));

  /// Scrolls the open tab until the line named [label] is in sight.
  Future<void> reach(WidgetTester tester, String label) async {
    final list = find.byWidgetPredicate((w) => w is Scrollable && w.axisDirection == AxisDirection.down).hitTestable().first;
    await tester.scrollUntilVisible(find.text(label), 80, scrollable: list);
    await tester.pumpAndSettle();
  }

  Future<void> pill(WidgetTester tester, String name) async {
    await tester.tap(find.text(name));
    await tester.pumpAndSettle();
  }

  Future<void> save(WidgetTester tester) async {
    await tester.tap(find.text('Speichern'));
    await tester.pumpAndSettle();
  }

  Map<String, dynamic> details(List<String> sent) => jsonDecode(sent.firstWhere((s) => s.startsWith('/library/metadata/42 ')).substring('/library/metadata/42 '.length));

  testWidgets('saving sends every field: lists as text, numbers as numbers, an empty sort title left out', (tester) async {
    final sent = <String>[];
    final result = <bool>[];
    await open(tester, _movie(), sent, () async {
      expect(find.text('Details bearbeiten · Heat'), findsOneWidget);
      expect(tester.widget<TextField>(field('Jahr')).controller!.text, '1995');
      await tester.enterText(field('Sortiertitel'), '  ');
      await reach(tester, 'Bewertung (0–10)');
      await tester.enterText(field('Bewertung (0–10)'), '7,5');
      await tester.enterText(field('Jahr'), ' 1996 ');
      await save(tester);
    }, result: result);
    final b = details(sent);
    expect(b['title'], 'Heat');
    expect(b.containsKey('sort_title'), isFalse);
    expect(b['year'], 1996);
    expect(b['rating'], 7.5);
    expect(b['genres'], 'Krimi, Drama');
    expect(b['directors'], 'Michael Mann');
    expect(b['labels'], 'Lieblinge');
    expect(b['originally_available'], '1995-12-15');
    expect(b['edition'], '');
    expect((b['language_override'], b['credits_detection'], b['use_original_title']), ('', '', ''));
    expect(result, [true]);
  });

  testWidgets('an emptied year or rating is taken away', (tester) async {
    final sent = <String>[];
    await open(tester, _movie(), sent, () async {
      await tester.enterText(field('Jahr'), '');
      await reach(tester, 'Bewertung (0–10)');
      await tester.enterText(field('Bewertung (0–10)'), '');
      await save(tester);
    });
    expect((details(sent)['year'], details(sent)['rating']), (null, null));
  });

  testWidgets('a year or rating that is not a number is refused, not taken away', (tester) async {
    final sent = <String>[];
    final result = <bool>[];
    await open(tester, _movie(), sent, () async {
      await tester.enterText(field('Jahr'), '199o');
      await save(tester);
      expect(find.text('Jahr: bitte eine Zahl wie 1999 eingeben.'), findsOneWidget);
      await tester.enterText(field('Jahr'), '1999');
      await reach(tester, 'Bewertung (0–10)');
      await tester.enterText(field('Bewertung (0–10)'), 'acht');
      await save(tester);
      expect(find.text('Bewertung: bitte eine Zahl von 0 bis 10 eingeben.'), findsOneWidget);
      expect(sent, isEmpty);
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle();
    }, result: result);
    expect(result, [false]);
  });

  testWidgets('a show has no edition, no markers, and none are asked for', (tester) async {
    final sent = <String>[];
    final asked = <String>[];
    await open(tester, _movie(type: 'show'), sent, () async {
      expect(find.text('Marker'), findsNothing);
      expect(find.textContaining('Edition'), findsNothing);
      await save(tester);
    }, asked: asked);
    expect(details(sent).containsKey('edition'), isFalse);
    expect(asked.where((a) => a.endsWith('/markers')), isEmpty);
  });

  testWidgets('the advanced choices are sent', (tester) async {
    final sent = <String>[];
    await open(tester, _movie(), sent, () async {
      await pill(tester, 'Erweitert');
      await tester.tap(find.text('Mediathek-Standard').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('English').last);
      await tester.pumpAndSettle();
      await save(tester);
    });
    expect(details(sent)['language_override'], 'en-US');
  });

  group('markers', () {
    final markers = {'intro': [60000, 90000], 'credits': [6600000], 'source': 'chapters', 'introSource': 'manual', 'watchedAt': 6500000, 'duration': 6900000};

    testWidgets('they show where they come from and when it counts as watched', (tester) async {
      await open(tester, _movie(), [], () async {
        await pill(tester, 'Marker');
        expect(find.text('Intro: von Hand gesetzt.\nAbspann: aus einem Kapitel „Credits“ in der Datei. Das Video gilt ab 1:48:20 von 1:55:00 als gesehen.'), findsOneWidget);
        expect(tester.widget<TextField>(field('Intro beginnt bei (Std:Min:Sek)')).controller!.text, '0:01:00');
        expect(tester.widget<TextField>(field('Abspann beginnt bei')).controller!.text, '1:50:00');
      }, markers: markers);
    });

    testWidgets('unchanged ones are not sent', (tester) async {
      final sent = <String>[];
      await open(tester, _movie(), sent, () async {
        await save(tester);
      }, markers: markers);
      expect(sent.where((s) => s.contains('/markers')), isEmpty);
    });

    testWidgets('changed ones go as milliseconds; minutes:seconds and seconds alone are times too', (tester) async {
      final sent = <String>[];
      await open(tester, _movie(), sent, () async {
        await pill(tester, 'Marker');
        await tester.enterText(field('Intro beginnt bei (Std:Min:Sek)'), '75');
        await tester.enterText(field('Intro endet bei'), '2:05');
        await tester.enterText(field('Abspann beginnt bei'), '1:52:30');
        await save(tester);
      }, markers: markers);
      expect(sent.last, '/library/metadata/42/markers {"credits":[6750000],"intro":[75000,125000]}');
    });

    testWidgets('a wrong time or an intro ending before it starts is refused', (tester) async {
      final sent = <String>[];
      await open(tester, _movie(), sent, () async {
        await pill(tester, 'Marker');
        await tester.enterText(field('Abspann beginnt bei'), '1:5x:00');
        await save(tester);
        expect(find.text('Abspann: bitte eine Zeit wie 1:52:30 eingeben.'), findsOneWidget);
        await tester.enterText(field('Abspann beginnt bei'), '1:50:00');
        await tester.enterText(field('Intro endet bei'), '0:30');
        await save(tester);
        expect(find.text('Intro: Anfang und Ende angeben, das Ende nach dem Anfang.'), findsOneWidget);
      }, markers: markers);
      expect(sent, isEmpty);
    });

    testWidgets('emptied: a hand-set intro is taken back, credits found in the file stay', (tester) async {
      final sent = <String>[];
      await open(tester, _movie(), sent, () async {
        await pill(tester, 'Marker');
        await tester.enterText(field('Intro beginnt bei (Std:Min:Sek)'), '');
        await tester.enterText(field('Intro endet bei'), '');
        await tester.enterText(field('Abspann beginnt bei'), '');
        await save(tester);
      }, markers: markers);
      expect(sent.last, '/library/metadata/42/markers {"intro":null}');
    });
  });
}
