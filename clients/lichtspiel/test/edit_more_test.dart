import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/edit.dart';

import 'support/server.dart';

/// The details dialog beyond its fields (edit_test.dart): the pictures (from TMDB, from an address, removed,
/// and what fails), the info tab, detecting the credits again, and saving refused.

final _movie = <String, dynamic>{
  'ratingKey': '42', 'type': 'movie', 'title': 'Heat', 'year': 1995,
  'addedAt': 1700000000, 'updatedAt': 1700003600000, 'Media': [{'file': '/filme/Heat (1995).mkv'}],
};

void main() {
  final api = Api('http://nas:8484', 't');

  FakeServer server([Map<String, Object? Function(http.Request)> more = const {}]) => FakeServer({
        '/api/settings': (_) => {'languages': []},
        '/library/metadata/42/markers': (_) => {'source': 'chapters', 'introSource': 'none'},
        '/library/metadata/42/images/poster': (_) => {
              'images': [
                {'url': 'https://tmdb/p1.jpg', 'preview': 'https://tmdb/p1_w.jpg', 'lang': 'de'},
                {'url': 'https://tmdb/p2.jpg', 'preview': 'https://tmdb/p2_w.jpg'},
              ],
            },
        '/library/metadata/42/images/art': (_) => {'images': []},
        '/library/metadata/42/images/logo': (_) => FakeServer.json({'error': 'TMDB antwortet nicht'}, 502),
        ...more,
      });

  Future<void> open(WidgetTester tester, FakeServer s, {Map<String, dynamic>? it}) async {
    bigWindow(tester, size: const Size(1200, 1000));
    await s.run(() async {
      await tester.pumpWidget(launcher((c) => editDetailsDialog(c, api, it ?? Map<String, dynamic>.from(_movie))));
      await tester.tap(find.text('los'));
      await settle(tester, 12);
    });
  }

  /// Taps [f]; a message still shown is put away first (the next one would wait behind it).
  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
        await tester.pump();
        await tester.tap(f);
        await settle(tester, 12);
      });

  /// The part of the pictures tab for [label] ("Plakat", "Hintergrund", …).
  Finder part(String label) => find.byWidgetPredicate((w) => w.runtimeType.toString() == '_ImagePicker' && (w as dynamic).label == label);
  Finder inPart(String label, Finder f) => find.descendant(of: part(label), matching: f);

  /// Scrolls the open tab until [f] is in sight (the pictures lower down are built only then).
  Future<void> see(WidgetTester tester, Finder f) async {
    final list = find.byWidgetPredicate((w) => w is Scrollable && w.axisDirection == AxisDirection.down).hitTestable().first;
    await tester.scrollUntilVisible(f, 120, scrollable: list);
    await settle(tester, 4);
  }

  Future<void> pictures(WidgetTester tester, FakeServer s) async {
    await tap(tester, s, find.text('Bilder'));
  }

  testWidgets('a poster from TMDB: its pictures to pick from, the language on them; the one tapped is kept', (tester) async {
    final s = server();
    await open(tester, s);
    await pictures(tester, s);
    await tap(tester, s, inPart('Plakat', find.text('Von TMDB wählen')));
    expect(find.text('DE'), findsOneWidget);
    await tap(tester, s, find.byType(InkWell).last);
    expect(s.sent, contains('PUT /library/metadata/42/image/poster {"url":"https://tmdb/p2.jpg"}'));
    expect(find.text('Bild gespeichert'), findsOneWidget);
    await see(tester, find.text('Quadrat-Poster'));
    expect(inPart('Logo', find.text('Kein Bild')), findsOneWidget, reason: 'a movie without a logo');
    expect(inPart('Quadrat-Poster', find.text('Von TMDB wählen')), findsNothing, reason: 'TMDB has no square posters');
  });

  testWidgets('TMDB without pictures of a kind, or not answering, says so', (tester) async {
    final s = server();
    await open(tester, s);
    await pictures(tester, s);
    await tap(tester, s, inPart('Hintergrund', find.text('Von TMDB wählen')));
    expect(find.text('TMDB hat dafür keine Bilder dieser Art.'), findsOneWidget);
    await see(tester, inPart('Logo', find.text('Von TMDB wählen')));
    await tap(tester, s, inPart('Logo', find.text('Von TMDB wählen')));
    expect(find.textContaining('TMDB antwortet nicht'), findsOneWidget);
    expect(s.sent, isEmpty);
  });

  testWidgets('a picture from an address; one with none typed sends nothing; a logo given then shows', (tester) async {
    final s = server();
    await open(tester, s);
    await pictures(tester, s);
    await see(tester, inPart('Logo', find.text('Adresse nutzen')));
    await tap(tester, s, inPart('Logo', find.text('Adresse nutzen')));
    expect(s.sent, isEmpty);
    await tester.enterText(inPart('Logo', find.byType(TextField)), ' https://bilder/logo.png ');
    await tap(tester, s, inPart('Logo', find.text('Adresse nutzen')));
    expect(s.sent, ['PUT /library/metadata/42/image/logo {"url":"https://bilder/logo.png"}']);
    expect(tester.widget<Image>(inPart('Logo', find.byType(Image))).image, isA<NetworkImage>().having((i) => i.url, 'url', startsWith('http://nas:8484/library/metadata/42/logo?t=')), reason: 'it shows the new one');
  });

  testWidgets('a picture removed, and one the server will not take', (tester) async {
    final s = server({'PUT /library/metadata/42/image/art': (_) => FakeServer.json({'error': 'Kein Bild'}, 400)});
    await open(tester, s);
    await pictures(tester, s);
    await tap(tester, s, inPart('Plakat', find.text('Entfernen')));
    expect(s.sent, ['DELETE /library/metadata/42/image/poster']);
    expect(find.text('Bild entfernt'), findsOneWidget);
    expect(inPart('Plakat', find.text('Kein Bild')), findsOneWidget);

    await tester.enterText(inPart('Hintergrund', find.byType(TextField)), 'https://kaputt');
    await tap(tester, s, inPart('Hintergrund', find.text('Adresse nutzen')));
    expect(find.descendant(of: find.byType(SnackBar), matching: find.textContaining('Kein Bild')), findsOneWidget);
  });

  testWidgets('the info tab: its number, kind, when added and updated, and its file', (tester) async {
    final s = server();
    await open(tester, s);
    await tap(tester, s, find.text('Info'));
    final text = tester.widget<SelectableText>(find.byType(SelectableText)).data!;
    expect(text, startsWith('ID: 42\nArt: movie\nHinzugefügt: '));
    expect(text, contains('\nZuletzt aktualisiert: '));
    expect(text, endsWith('\nPfad: /filme/Heat (1995).mkv'));
    expect(RegExp(r'\d\d\.\d\d\.\d{4} \d\d:\d\d').allMatches(text), hasLength(2), reason: 'seconds and milliseconds both read as dates');
  });

  testWidgets('"Detect credits again" asks the server, and says it is on it, or why not', (tester) async {
    var fail = false;
    final s = server({'POST /library/metadata/42/credits': (_) => fail ? FakeServer.json({'error': 'Kein ffmpeg'}, 500) : {}});
    await open(tester, s);
    await tap(tester, s, find.text('Marker'));
    await tap(tester, s, find.text('Abspann erneut suchen'));
    expect(s.sent, ['POST /library/metadata/42/credits']);
    expect(find.text('Abspann wird gesucht …'), findsOneWidget);
    fail = true;
    await tap(tester, s, find.text('Abspann erneut suchen'));
    expect(find.textContaining('Kein ffmpeg'), findsOneWidget);
  });

  testWidgets('saving refused: why, in the dialog, which stays open to try again', (tester) async {
    final s = server({'PUT /library/metadata/42': (_) => FakeServer.json({'error': 'Nur lesbar'}, 403)});
    await open(tester, s);
    await tap(tester, s, find.text('Speichern'));
    expect(find.descendant(of: find.byType(AlertDialog), matching: find.textContaining('Nur lesbar')), findsOneWidget);
    expect(tester.widget<FilledButton>(find.widgetWithText(FilledButton, 'Speichern')).onPressed, isNotNull);
  });
}
