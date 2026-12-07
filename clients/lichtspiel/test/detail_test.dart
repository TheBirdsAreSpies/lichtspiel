import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';

/// A title's page: the age rating first in its line, in a frame, and the Rotten Tomatoes audience score's
/// popcorn bucket tipped over below 60 %.

Map<String, dynamic> _movie({String? contentRating, String? audience}) => {
      'ratingKey': '1',
      'id': 1,
      'type': 'movie',
      'title': 'Heat',
      'year': 1995,
      'duration': 10200000,
      'contentRating': ?contentRating,
      'extra': {
        'ratings': {
          'imdb': {'score': '8.3/10'},
          if (audience != null) 'rotten_tomatoes_audience': {'score': audience},
        },
      },
    };

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

Future<void> _show(WidgetTester tester, Map<String, dynamic> movie) async {
  tester.view.physicalSize = const Size(1280, 800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final client = MockClient((r) async {
    if (r.url.path == '/api/me') return _json({'admin': false});
    if (r.url.path == '/library/metadata/1') return _json({'MediaContainer': {'Metadata': [movie]}});
    return _json({});
  });
  await http.runWithClient(() async {
    // (A page from before would keep its state, and with it the title it loaded.)
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(MaterialApp(theme: ThemeData.dark(useMaterial3: true), home: DetailScreen(api: Api('http://nas:8484', 't'), id: '1')));
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
  }, () => client);
  expect(tester.takeException(), isNull);
}

/// The line under the title: the Text.rich whose spans hold the year.
InlineSpan _metaLine(WidgetTester tester) {
  final line = tester.widgetList<Text>(find.byType(Text)).firstWhere((t) => t.textSpan?.toPlainText().contains('1995') ?? false);
  return line.textSpan!;
}

final _tipped = find.byWidgetPredicate((w) => w is Transform && w.child is Opacity && (w.child as Opacity).child is Text && ((w.child as Opacity).child as Text).data == '🍿');

void main() {
  testWidgets('the age rating stands first in the line, framed, and only once', (tester) async {
    await _show(tester, _movie(contentRating: 'FSK 16'));
    expect(find.text('FSK 16'), findsOneWidget);
    final spans = (_metaLine(tester) as TextSpan).children!;
    expect(spans.first, isA<WidgetSpan>(), reason: 'the age rating is not first');
    expect(spans.last.toPlainText(), isNot(contains('FSK')), reason: 'the age rating is in the line a second time');
    final frame = tester.widget<Container>(find.ancestor(of: find.text('FSK 16'), matching: find.byType(Container)).first);
    expect((frame.decoration as BoxDecoration).border, isNotNull);
  });

  testWidgets('without an age rating there is no empty frame', (tester) async {
    for (final rating in [null, '']) {
      await _show(tester, _movie(contentRating: rating));
      final spans = (_metaLine(tester) as TextSpan).children!;
      expect(spans.whereType<WidgetSpan>(), isEmpty, reason: 'contentRating $rating');
    }
  });

  testWidgets('the popcorn bucket stands from 60 % and lies tipped over below', (tester) async {
    for (final (score, tipped) in [('51%', true), ('59%', true), ('60%', false), ('85%', false), ('2.5/5', true), ('4/5', false), ('5.2/10', true)]) {
      await _show(tester, _movie(audience: score));
      expect(find.text('🍿'), findsOneWidget, reason: score);
      expect(_tipped, tipped ? findsOneWidget : findsNothing, reason: score);
    }
  });
}
