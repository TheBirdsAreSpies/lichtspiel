import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/detail.dart';
import 'package:lichtspiel/widgets/spotlight.dart';

import 'support/server.dart';

/// The start page's banner (widgets/spotlight.dart) on the screen: each title in turn about nine seconds, a dot
/// or a swipe for another, a finger or the remote on it holding it, nothing turning when the system asks for less
/// motion, a new list starting at the first; a title's logo instead of its name, its facts and buttons (resume, play,
/// the next episode, which version, more info).

final _api = Api('http://nas:8484', 't');

final Spot _movie = (
  it: {
    'ratingKey': '1',
    'type': 'movie',
    'title': 'Heat',
    'year': 1995,
    'duration': 10200000,
    'viewOffset': 600000,
    'genres': ['Krimi', 'Drama', 'Thriller'],
    'summary': 'Ein Räuber und ein Polizist.',
    'Media': [
      {'id': 1, 'videoResolution': '1080'},
      {'id': 2, 'videoResolution': '4k'},
    ],
  },
  label: 'Weiterschauen',
);
final Spot _episode = (
  it: {'ratingKey': '22', 'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Dark', 'grandparentRatingKey': '20', 'parentIndex': 1, 'index': 1},
  label: 'Neue Folgen',
);
final Spot _show = (it: {'ratingKey': '30', 'type': 'show', 'title': 'Andor', 'leafCount': 12}, label: '');

FakeServer _server() => FakeServer({
      '/library/metadata/1': (_) => {
            'MediaContainer': {
              'Metadata': [
                {'ratingKey': '1', 'clearLogo': '/library/metadata/1/clearLogo'},
              ],
            },
          },
      '/library/metadata/30': (_) => {
            'MediaContainer': {
              'Metadata': [
                {'ratingKey': '30'},
              ],
            },
          },
      '/library/metadata/30/allLeaves': (_) => {'MediaContainer': {'Metadata': []}},
    });

Future<void> _banner(WidgetTester tester, FakeServer server, List<Spot> spots, {bool calm = false}) => server.run(() async {
      bigWindow(tester, size: const Size(1280, 900));
      await tester.pumpWidget(_app(spots, calm: calm));
      await settle(tester);
    });

Widget _app(List<Spot> spots, {bool calm = false}) => MaterialApp(
      home: MediaQuery(
        data: MediaQueryData(size: const Size(1280, 900), disableAnimations: calm),
        child: Scaffold(body: ListView(children: [Spotlight(api: _api, spots: spots)])),
      ),
    );

/// The title shown now (only its text is built): its name, or its logo's label.
bool _showing(WidgetTester tester, String title) =>
    find.text(title).evaluate().isNotEmpty || find.bySemanticsLabel(title).evaluate().isNotEmpty;

void main() {
  testWidgets('scrolled out of sight it holds still, and goes on when it is back', (tester) async {
    final server = _server();
    await server.run(() async {
      await tester.pumpWidget(MaterialApp(home: Scaffold(body: ListView(children: [Spotlight(api: _api, spots: [_episode, _show]), const SizedBox(height: 5000)]))));
      await settle(tester, 30);
      final page = tester.state<ScrollableState>(find.byType(Scrollable).first).position;
      page.jumpTo(3000);
      await tester.pump();
      await tester.pump(const Duration(seconds: 20));
      page.jumpTo(0);
      await tester.pump();
      expect(_showing(tester, 'Dark'), isTrue, reason: 'it turned while nobody saw it');
      await tester.pump(const Duration(seconds: 10));
      await settle(tester, 30);
      expect(_showing(tester, 'Andor'), isTrue);
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('a movie: its logo, label, facts and summary; resume from where it was', (tester) async {
    final server = _server();
    await _banner(tester, server, [_movie, _episode, _show]);
    expect(find.text('WEITERSCHAUEN'), findsOneWidget);
    expect(find.text('1995 · 2 h 50 min · Krimi · Drama'), findsOneWidget);
    expect(find.text('Ein Räuber und ein Polizist.'), findsOneWidget);
    expect(find.text('Fortsetzen ab 10:00'), findsOneWidget);
    expect(find.text('Heat'), findsOneWidget, reason: 'the logo that does not load shows the name');
    expect(server.asked, containsAll(['GET /library/metadata/1', 'GET /library/metadata/30']));
    expect(server.asked.where((a) => a.contains('/22')), isEmpty, reason: 'an episode shows its show\'s name, no logo');
    await server.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('each in turn; a dot or a swipe picks another; a new list starts at the first', (tester) async {
    final server = _server();
    await _banner(tester, server, [_movie, _episode, _show]);
    await server.run(() async {
      await tester.pump(const Duration(seconds: 9));
      await settle(tester, 30);
    });
    expect(_showing(tester, 'Dark'), isTrue);
    expect(find.text('S1 E1 · Pilot'), findsOneWidget);
    expect(find.text('Abspielen'), findsOneWidget);
    await server.run(() async {
      await tester.tap(find.byTooltip('Andor'));
      await settle(tester, 30);
    });
    expect(_showing(tester, 'Andor'), isTrue);
    expect(find.text('Nächste Folge abspielen'), findsOneWidget);
    // Swiped to the left: the next one, after the last the first.
    await server.run(() async {
      await tester.fling(find.byType(Spotlight), const Offset(-400, 0), 1500);
      await settle(tester, 30);
    });
    expect(_showing(tester, 'Heat'), isTrue);
    // To the right: the one before.
    await server.run(() async {
      await tester.fling(find.byType(Spotlight), const Offset(400, 0), 1500);
      await settle(tester, 30);
    });
    expect(_showing(tester, 'Andor'), isTrue);
    await server.run(() async {
      await tester.pumpWidget(_app([_episode, _movie]));
      await settle(tester, 30);
    });
    expect(_showing(tester, 'Dark'), isTrue);
    await server.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('a finger on it holds it; the remote on its buttons does not, and goes along to the next title\'s', (tester) async {
    final server = _server();
    await _banner(tester, server, [_movie, _episode]);
    await server.run(() async {
      final finger = await tester.startGesture(tester.getCenter(find.byType(Spotlight)));
      await tester.pump(const Duration(seconds: 12));
      expect(_showing(tester, 'Heat'), isTrue);
      await finger.up();
      Focus.of(tester.element(find.text('Mehr Infos'))).requestFocus();
      await tester.pump();
      await tester.pump(const Duration(seconds: 9));
      await settle(tester, 30);
    });
    expect(_showing(tester, 'Dark'), isTrue);
    // The same button of the next title, not the first.
    expect(FocusManager.instance.primaryFocus, Focus.of(tester.element(find.text('Mehr Infos'))));
    await server.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('less motion: nothing turns by itself', (tester) async {
    final server = _server();
    await _banner(tester, server, [_movie, _episode], calm: true);
    await server.run(() => tester.pump(const Duration(seconds: 20)));
    expect(_showing(tester, 'Heat'), isTrue);
    await server.run(() => tester.pumpWidget(const SizedBox()));
  });

  testWidgets('play asks which version; the next episode of a show; more info opens the page', (tester) async {
    final server = _server();
    await _banner(tester, server, [_movie, _show]);
    await server.run(() async {
      await tester.tap(find.text('Fortsetzen ab 10:00'));
      await settle(tester);
      expect(find.text('Welche Version?'), findsOneWidget);
      await tester.tapAt(const Offset(5, 5));
      await settle(tester);
      expect(find.text('Welche Version?'), findsNothing);
      await tester.tap(find.byTooltip('Andor'));
      await settle(tester, 30);
      await tester.tap(find.text('Nächste Folge abspielen'));
      await settle(tester);
      expect(server.asked, contains('GET /library/metadata/30/allLeaves'));
      await tester.tap(find.text('Mehr Infos'));
      await settle(tester);
      expect(tester.widget<DetailScreen>(find.byType(DetailScreen)).id, '30');
      await tester.pumpWidget(const SizedBox());
    });
  });
}
