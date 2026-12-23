import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';

/// The player on a computer with a mouse: over the seek bar the time, the chapter and a still; the chapter marks
/// on the bar for a moment after the mouse moved; a mouse moved while the sleep timer fades the sound out
/// switches it off.

Map<String, Object?> _mc(List<Object?> items) => {'MediaContainer': {'Metadata': items}};

/// On a computer (flutter_test pretends to be Android, a phone with touch controls).
final computer = TargetPlatformVariant.only(TargetPlatform.windows);

void main() {
  late FakeMpv mpv;
  final api = Api('http://nas:8484', 't');

  setUp(() {
    SharedPreferences.setMockInitialValues({});
    mpv = FakeMpv();
    PlayerScreen.makePlayer = () => Player(platformPlayer: mpv);
    PlayerScreen.debugNoVideo = true;
  });
  tearDown(() {
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
    PlayerScreen.sleepAt = null;
    PlayerScreen.sleepEnd = false;
  });

  /// A movie of 50 minutes; with [chapters] it has those.
  FakeServer server({List<Map<String, Object?>> chapters = const [], bool media = true}) => FakeServer({
        '/library/metadata/1': (_) => _mc([
              {'ratingKey': '1', 'type': 'movie', 'title': 'Heat', 'duration': 3000000, if (media) 'Media': [{'Part': [{'key': '/p/1'}]}]},
            ]),
        '/library/metadata/1/decision': (_) => {'direct': '/library/parts/1/file.mkv', 'hls': '/video/1/master.m3u8', 'method': 'direct'},
        '/library/metadata/1/chapters': (_) => {'MediaContainer': {'Chapter': chapters}},
        '/api/ticket': (_) => {'ticket': 'tk'},
      });

  Future<void> open(WidgetTester tester, FakeServer s) async {
    bigWindow(tester, size: const Size(1280, 800));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(home: launcherFor(api)));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
    });
  }

  Future<void> close(WidgetTester tester, FakeServer s) => s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 20);
      });

  Future<TestGesture> mouse(WidgetTester tester) async {
    final g = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await g.addPointer(location: const Offset(640, 300));
    addTearDown(g.removePointer);
    return g;
  }

  /// The still's address and the line under it, when the tip over the seek bar shows.
  (String?, String?) tip(WidgetTester tester) {
    final still = find.byWidgetPredicate((w) => w is Image && w.image is NetworkImage);
    final text = find.byWidgetPredicate((w) => w is Text && w.maxLines == 2 && (w.data ?? '').contains(':'));
    return (
      still.evaluate().isEmpty ? null : (tester.widget<Image>(still).image as NetworkImage).url,
      text.evaluate().isEmpty ? null : tester.widget<Text>(text).data,
    );
  }

  double ticks(WidgetTester tester) => tester
      .widget<AnimatedOpacity>(find.ancestor(of: find.byType(StreamBuilder<Duration>), matching: find.byType(AnimatedOpacity)).first)
      .opacity;

  testWidgets('the button for subtitles only when there are some, and not in the settings', (tester) async {
    final s = server();
    await open(tester, s);
    expect(find.byIcon(Icons.closed_caption_outlined), findsNothing);
    await s.run(() async {
      await tester.tap(find.byIcon(Icons.settings));
      await settle(tester);
    });
    expect(find.text('Untertitel'), findsNothing);
    await s.run(() async {
      await tester.tapAt(const Offset(20, 400));
      await settle(tester);
      mpv.emit(tracks: Tracks(subtitle: [SubtitleTrack.auto(), SubtitleTrack.no(), SubtitleTrack('4', 'English', 'en')]));
      await settle(tester);
    });
    expect(find.byIcon(Icons.closed_caption_outlined), findsOneWidget);
    await close(tester, s);
  }, variant: computer);

  testWidgets("a show's logo that does not load: its name, and the episode only once", (tester) async {
    final s = FakeServer({
      ...server().routes,
      '/library/metadata/1': (_) => _mc([
            {'ratingKey': '1', 'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Dark', 'grandparentRatingKey': '9', 'parentIndex': 1, 'index': 2, 'duration': 3000000, 'Media': [{'Part': [{'key': '/p/1'}]}]},
          ]),
    });
    await open(tester, s);
    await s.run(() async {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
      await settle(tester);
    });
    expect(find.text('Dark · S1E2 · Pilot'), findsOneWidget);
    expect(find.text('S1E2 · Pilot'), findsNothing);
    expect(tester.widget<Text>(find.text('Dark · S1E2 · Pilot')).style!.color, Colors.white);
    final clock = find.byWidgetPredicate((w) => w is Text && RegExp(r'^\d+:\d\d( [AP]M)?$').hasMatch(w.data ?? ''));
    expect(tester.widget<Text>(clock.first).style!.color, Colors.white);
    await close(tester, s);
  }, variant: computer);

  testWidgets('over the seek bar: the time, the chapter and a still; the chapter marks show for a moment', (tester) async {
    final s = server(chapters: [
      {'title': 'Chapter 1', 'start': 0},
      {'title': 'Chapter 2', 'start': 600000},
      {'title': 'Die Höhle', 'start': 2400000},
    ]);
    await open(tester, s);
    expect(ticks(tester), 0);
    final g = await mouse(tester);

    // Over the middle of the picture: no tip, but the marks come.
    await g.moveTo(const Offset(640, 300));
    await tester.pump();
    expect(tip(tester), (null, null));
    expect(ticks(tester), 1);
    final marks = find.descendant(of: find.byType(AnimatedOpacity).first, matching: find.byType(Positioned));
    expect(marks, findsNWidgets(2), reason: 'one mark for each chapter after the first');

    // Over the bar, half way: 25:00 in the second chapter (its name made German), the still of 25:00.
    await g.moveTo(const Offset(640, 800 - 70));
    await tester.pump();
    expect(tip(tester), ('http://nas:8484/library/parts/1/frame?t=1500', '25:00 · Kapitel 2'));
    // At the right end: the last chapter, the tip kept inside the window.
    await g.moveTo(const Offset(1260, 800 - 70));
    await tester.pump();
    expect(tip(tester).$2, startsWith('49:'));
    expect(tip(tester).$2, endsWith('· Die Höhle'));
    expect(tester.getTopRight(find.byWidgetPredicate((w) => w is Text && w.maxLines == 2)).dx, lessThan(1280));
    // Beside the bar (at the very edge, or below it): nothing.
    await g.moveTo(const Offset(5, 800 - 70));
    await tester.pump();
    expect(tip(tester), (null, null));
    await g.moveTo(const Offset(640, 800 - 20));
    await tester.pump();
    expect(tip(tester), (null, null));

    // Three seconds without the mouse moving: the marks go.
    await tester.pump(const Duration(seconds: 3));
    expect(ticks(tester), 0);
    await close(tester, s);
  }, variant: computer);

  testWidgets('a title with one chapter or none shows the time alone, without marks; one without a file no still', (tester) async {
    final s = server(chapters: [{'title': 'Chapter 1', 'start': 0}], media: false);
    await open(tester, s);
    final g = await mouse(tester);
    await g.moveTo(const Offset(640, 800 - 70));
    await tester.pump();
    expect(tip(tester), (null, '25:00'));
    final marks = find.descendant(of: find.byType(AnimatedOpacity).first, matching: find.byType(Positioned));
    expect(marks, findsNothing);
    await close(tester, s);
  }, variant: computer);

  testWidgets('a mouse moved while the sleep timer fades the sound out switches it off', (tester) async {
    final s = server();
    await open(tester, s);
    final g = await mouse(tester);
    // Not before it fades: the timer stays.
    PlayerScreen.sleepAt = DateTime.now().add(const Duration(minutes: 10));
    await g.moveTo(const Offset(600, 300));
    await tester.pump();
    expect(PlayerScreen.sleepAt, isNotNull);

    PlayerScreen.sleepAt = DateTime.now().add(const Duration(seconds: 10));
    await s.run(() async {
      await tester.pump(const Duration(seconds: 1));
      await settle(tester, 2);
    });
    expect(mpv.state.volume, lessThan(100), reason: 'the sound fades');
    tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
    await g.moveTo(const Offset(620, 320));
    await tester.pump();
    expect(PlayerScreen.sleepAt, isNull);
    expect(mpv.state.volume, 100, reason: 'the sound back as it was');
    await settle(tester, 2);
    expect(find.text('Sleep-Timer aus'), findsOneWidget);
    await close(tester, s);
  }, variant: computer);
}

/// A button that opens the player for the movie 1.
Widget launcherFor(Api api) => Builder(
      builder: (c) => Scaffold(
        body: TextButton(
          onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: const {'ratingKey': '1'}))),
          child: const Text('los'),
        ),
      ),
    );
