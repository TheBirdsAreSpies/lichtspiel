import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/cast.dart';
import 'package:lichtspiel/remote.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:lichtspiel/widgets/poster.dart';
import 'package:lichtspiel/widgets/tv_controls.dart';
import 'package:lichtspiel/widgets/tv_field.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';
import 'support/server.dart';
import 'support/tv.dart';

/// The player screen beyond playing and going on: its settings menu (quality, speed, sound, subtitles and their
/// timing, chapters, night mode, the sleep timer), its keys on a computer and a TV's remote (scanning), skipping
/// the recap or the credits, the episode before, the queue, the next film of a collection, pre-rolls,
/// "Previously on", watching together and a song's words.

Map<String, Object?> _mc(List<Object?> items) => {'MediaContainer': {'Metadata': items}};

Map<String, Object?> _episode(int n, {int offset = 0, Map<String, Object?> extra = const {}}) => {
      'ratingKey': '$n',
      'type': 'episode',
      'title': 'Folge $n',
      'grandparentTitle': 'Dark',
      'grandparentRatingKey': '100',
      'parentIndex': 1,
      'index': n,
      'duration': 3000000,
      'viewOffset': offset,
      'Media': [{'Part': [{'key': '/p/$n'}]}],
      ...extra,
    };

/// The server's decision: the file as it is in the original quality, else converted.
Object? Function(http.Request) _decision(String n) => (r) => {
      'direct': '/library/parts/$n/file.mkv',
      'hls': '/video/$n/master.m3u8',
      'method': r.url.queryParameters['quality'] == 'original' && r.url.queryParameters['audio'] == null ? 'direct' : 'transcode',
    };

void main() {
  late FakeMpv mpv;
  final api = Api('http://nas:8484', 't');

  setUp(() {
    SharedPreferences.setMockInitialValues({});
    mpv = FakeMpv();
    PlayerScreen.makePlayer = () => Player(platformPlayer: mpv);
    PlayerScreen.debugNoVideo = true;
    PlayerScreen.userQueue.clear();
  });
  tearDown(() {
    PlayerScreen.makePlayer = Player.new;
    PlayerScreen.debugNoVideo = false;
    PlayerScreen.userQueue.clear();
    PlayerScreen.sleepAt = null;
    PlayerScreen.sleepEnd = false;
    Poster.admin = false;
    onTv = false;
    RemotePlayer.stop();
  });

  /// A server with the episodes 1–3 of a show (the first left off at 2:00); [more] adds or replaces routes.
  FakeServer server({Map<String, Object? Function(http.Request)> more = const {}, Map<String, Object?> extra = const {}}) => FakeServer({
        '/library/metadata/1': (_) => _mc([_episode(1, offset: 120000, extra: extra)]),
        '/library/metadata/2': (_) => _mc([_episode(2)]),
        '/library/metadata/3': (_) => _mc([_episode(3)]),
        '/library/metadata/100/allLeaves': (_) => _mc([_episode(1), _episode(2), _episode(3)]),
        '/library/metadata/1/decision': _decision('1'),
        '/library/metadata/2/decision': _decision('2'),
        '/api/ticket': (_) => {'ticket': 'tk'},
        ...more,
      });

  Future<void> open(WidgetTester tester, FakeServer s, {Map<String, dynamic>? item, Map<String, dynamic>? catchUp, String? together}) async {
    bigWindow(tester, size: const Size(1280, 800));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Builder(
          builder: (c) => TextButton(
            onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: item ?? {'ratingKey': '1'}, catchUp: catchUp, together: together))),
            child: const Text('los'),
          ),
        ),
      ));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
    });
  }

  Future<void> close(WidgetTester tester, FakeServer s) => s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 20);
      });

  /// Taps [f] (a message still at the bottom is put away first: it would cover the buttons there).
  Future<void> tap(WidgetTester tester, FakeServer s, Finder f) => s.run(() async {
        tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
        await tester.pump();
        await tester.tap(f);
        await settle(tester, 6);
      });

  /// Puts the message at the bottom away, so the one queued behind it shows.
  Future<void> nextSnack(WidgetTester tester) async {
    tester.state<ScaffoldMessengerState>(find.byType(ScaffoldMessenger)).removeCurrentSnackBar();
    await tester.pump();
  }

  /// Lets the pre-roll go on to the next one: cancelling a stream finishes in the root zone, which the test's
  /// clock does not run by itself.
  Future<void> nextPreroll(WidgetTester tester, FakeServer s) => s.run(() async {
        for (var i = 0; i < 3; i++) {
          await tester.runAsync(() => Future<void>.delayed(Duration.zero));
          await settle(tester, 2);
        }
      });

  /// Closes the settings menu as a tap beside it does.
  Future<void> closeMenu(WidgetTester tester) async {
    await tester.tapAt(const Offset(20, 400));
    await settle(tester, 6);
  }

  /// The next player (the next title replaces this one) plays over [next].
  FakeMpv nextPlayer() {
    final next = FakeMpv();
    PlayerScreen.makePlayer = () => Player(platformPlayer: next);
    return next;
  }

  testWidgets('the menu: a lower quality plays the converted stream from where it was, and is kept', (tester) async {
    final s = server();
    await open(tester, s);
    expect(find.text('Direkt'), findsOneWidget, reason: 'how it plays, under the title');
    await tap(tester, s, find.byIcon(Icons.settings));
    expect(find.text('Originalqualität  ›'), findsOneWidget);
    await tap(tester, s, find.text('Qualität'));
    await tap(tester, s, find.text('720p 4 Mbit/s'));
    expect(mpv.calls.where((c) => c.startsWith('open')).last, 'open http://nas:8484/video/1/master.m3u8 at 120 s');
    expect(s.asked, contains('GET /library/metadata/1/decision?native=1&quality=720p-4'));
    expect(s.sent, contains('POST /api/me/prefs {"quality":"720p-4"}'));
    expect(find.text('Umgewandelt'), findsOneWidget);
    expect((await SharedPreferences.getInstance()).getString('quality'), '720p-4');

    // Converted, a failure is said at once (there is nothing left to try).
    await s.run(() async {
      mpv.emit(playing: false);
      mpv.fail('broken');
      await settle(tester, 4);
    });
    expect(find.text('Wiedergabe fehlgeschlagen:\nbroken'), findsOneWidget);
    expect(mpv.calls.where((c) => c.startsWith('open')).length, 2);
    await tap(tester, s, find.text('Zurück'));
    await s.run(() => settle(tester, 20));
    await s.run(() => settle(tester, 20));
    expect(find.byType(PlayerScreen), findsNothing);
  });

  testWidgets('the menu: speed, night mode, the next episode by itself, kept on the device and in the account', (tester) async {
    final s = server();
    await open(tester, s);
    await tap(tester, s, find.byIcon(Icons.settings));
    expect(find.text('Normal  ›'), findsOneWidget);
    await tap(tester, s, find.text('Wiedergabegeschwindigkeit'));
    await tap(tester, s, find.text('1,5×'));
    expect(mpv.calls.last, 'rate 1.5');
    expect(s.sent, contains('POST /api/me/prefs {"speed":"1.5"}'));
    await tap(tester, s, find.text('Wiedergabegeschwindigkeit'));
    expect(find.text('1,5×  ›'), findsOneWidget, reason: 'back on the first page');

    await tap(tester, s, find.text('Nachtmodus'));
    expect(find.text('Nachtmodus an: Laute Stellen sind leiser, Stimmen deutlicher.'), findsOneWidget);
    expect(s.sent, contains('POST /api/me/prefs {"nightMode":"1"}'));
    await tap(tester, s, find.text('Nächste Folge automatisch abspielen'));
    expect(s.sent, contains('POST /api/me/prefs {"autoNext":"0"}'));
    await closeMenu(tester);

    // The next time the player opens it plays at that speed, at once.
    final p = await SharedPreferences.getInstance();
    expect([p.getDouble('speed'), p.getBool('nightMode'), p.getBool('autoNext')], [1.5, true, false]);
    await close(tester, s);
    mpv = nextPlayer();
    await open(tester, s);
    expect(mpv.calls.take(2), ['open http://nas:8484/library/parts/1/file.mkv at 120 s', 'rate 1.5']);
    await close(tester, s);
  });

  testWidgets('subtitles: off, one in the file and one beside it, remembered for the show; their size', (tester) async {
    final s = server(extra: {
      'Media': [
        {
          'Part': [{'key': '/p/1'}],
          'subtitles': [
            {'key': '/library/streams/9', 'language': 'en', 'title': 'SDH'},
            {'key': '/library/streams/8', 'language': 'de', 'embedded': true},
          ],
        },
      ],
    });
    await open(tester, s);
    expect(s.asked, contains('GET /api/ticket?item=1'), reason: 'a file beside the video needs a ticket to load');
    await s.run(() async {
      mpv.emit(tracks: Tracks(subtitle: [SubtitleTrack.auto(), SubtitleTrack.no(), SubtitleTrack('4', 'Forced', 'de')]));
      await settle(tester, 2);
    });

    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    expect(find.text('de · Forced'), findsOneWidget);
    expect(find.text('Englisch · SDH'), findsOneWidget);
    expect(find.text('Untertitel-Timing'), findsNothing, reason: 'only for the owner');
    await tap(tester, s, find.text('de · Forced'));
    expect(mpv.calls.last, 'subtitle 4');
    expect(s.sent, containsAll(['POST /api/me/prefs {"subLang":"de"}', 'PUT /api/items/1/tracks {"subtitle":"de"}']));

    // "C" opens the same menu.
    await s.run(() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
      await settle(tester, 6);
    });
    await tap(tester, s, find.text('Englisch · SDH'));
    expect(mpv.calls.last, 'subtitle http://nas:8484/library/streams/9?ticket=tk');
    expect(s.sent, contains('PUT /api/items/1/tracks {"subtitle":"en"}'));

    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Groß'));
    expect(s.sent, contains('POST /api/me/prefs {"subSize":"130"}'));
    await tap(tester, s, find.text('Aus'));
    expect(mpv.calls.last, 'subtitle no');
    expect(s.sent, contains('PUT /api/items/1/tracks {"subtitle":"off"}'));

    await tap(tester, s, find.byIcon(Icons.settings));
    expect(find.text('Aus  ›'), findsOneWidget, reason: 'the first page says what is on');
    expect(find.text('Untertitel'), findsNothing, reason: 'they have a button of their own');
    await closeMenu(tester);
    await close(tester, s);
  });

  testWidgets("the owner moves a subtitle file's timing: by half a second, by the sound, back as it was", (tester) async {
    Poster.admin = true;
    var applied = false;
    final s = server(extra: {
      'Media': [
        {
          'Part': [{'key': '/p/1'}],
          'subtitles': [{'key': '/library/streams/9', 'language': 'en'}],
        },
      ],
    }, more: {
      'PUT /library/streams/9/timing': (r) => {'offsetMs': r.body.contains('reset') ? 0 : 1500},
      'POST /library/streams/9/sync': (_) => applied ? {'applied': true, 'offsetMs': -2300} : {'applied': false, 'message': 'Zu leise'},
    });
    await open(tester, s);
    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Englisch'));
    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    expect(find.text('Mit dem Ton synchronisieren'), findsOneWidget);

    await tap(tester, s, find.text('0,5 s später'));
    expect(s.sent, contains('PUT /library/streams/9/timing {"delta_ms":500}'));
    expect(find.text('Untertitel um 1,5 s verschoben'), findsOneWidget);
    expect(mpv.calls.last, matches(RegExp(r'^subtitle http://nas:8484/library/streams/9\?r=\d+&ticket=tk$')), reason: 'loaded again, not from the cache');

    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Mit dem Ton synchronisieren'));
    await nextSnack(tester);
    expect(find.text('Zu leise'), findsOneWidget);
    applied = true;
    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Mit dem Ton synchronisieren'));
    await nextSnack(tester);
    expect(find.text('Untertitel um -2,3 s verschoben'), findsOneWidget);

    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Zeit zurücksetzen'));
    expect(s.sent, contains('PUT /library/streams/9/timing {"reset":true}'));
    expect(find.text('Untertitel-Zeiten zurückgesetzt'), findsOneWidget);
    await close(tester, s);
  });

  testWidgets('the owner moves the timing of a subtitle in the file: it comes from the server then; pictures have none', (tester) async {
    Poster.admin = true;
    final s = server(extra: {
      'Media': [
        {
          'Part': [{'key': '/p/1'}],
          'subtitles': [
            {'key': '/library/parts/1/subtitles/0', 'language': 'eng', 'codec': 'subrip', 'embedded': true},
            {'key': '/library/parts/1/subtitles/1', 'language': 'ger', 'codec': 'hdmv_pgs_subtitle', 'embedded': true},
            {'key': '/library/parts/1/subtitles/2', 'language': 'fre', 'codec': 'ass', 'embedded': true, 'offsetMs': 700},
          ],
        },
      ],
    }, more: {
      'POST /library/parts/1/subtitles/0/sync': (_) => {'applied': true, 'offsetMs': 900},
    });
    await open(tester, s);
    await s.run(() async {
      mpv.emit(tracks: Tracks(subtitle: [SubtitleTrack.auto(), SubtitleTrack.no(), SubtitleTrack('1', 'Voll', 'eng'), SubtitleTrack('2', 'Bild', 'ger'), SubtitleTrack('3', 'Fr', 'fre')]));
      await settle(tester, 2);
    });
    final cc = find.byIcon(Icons.closed_caption_outlined);
    await tap(tester, s, cc);
    await tap(tester, s, find.text('ger · Bild'));
    await tap(tester, s, cc);
    expect(find.text('Mit dem Ton synchronisieren'), findsNothing);
    await tap(tester, s, find.text('eng · Voll'));
    expect(mpv.calls.last, 'subtitle 1', reason: 'as it is in the file');
    await tap(tester, s, cc);
    await tap(tester, s, find.text('Mit dem Ton synchronisieren'));
    expect(mpv.calls.last, matches(RegExp(r'^subtitle http://nas:8484/library/parts/1/subtitles/0\?r=\d+&ticket=tk$')));
    // Moved before: from the server at once.
    await tap(tester, s, cc);
    expect(find.text('Untertitel-Zeiten · 0,9 s'), findsOneWidget);
    await tap(tester, s, find.text('fre · Fr'));
    expect(mpv.calls.last, 'subtitle http://nas:8484/library/parts/1/subtitles/2?ticket=tk');
    await close(tester, s);
  });

  testWidgets("a subtitle file's timing the server cannot move is said", (tester) async {
    Poster.admin = true;
    final s = server(extra: {
      'Media': [
        {
          'Part': [{'key': '/p/1'}],
          'subtitles': [{'key': '/library/streams/9', 'language': 'en'}],
        },
      ],
    }, more: {
      'PUT /library/streams/9/timing': (_) => FakeServer.json({'error': 'Datei schreibgeschützt'}, 500),
      'POST /library/streams/9/sync': (_) => FakeServer.json({'error': 'Kein Ton'}, 500),
    });
    await open(tester, s);
    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Englisch'));
    final loaded = mpv.calls.where((c) => c.startsWith('subtitle http')).length;

    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('0,5 s später'));
    expect(find.textContaining('Datei schreibgeschützt'), findsOneWidget);
    await tap(tester, s, find.byIcon(Icons.closed_caption_outlined));
    await tap(tester, s, find.text('Mit dem Ton synchronisieren'));
    await nextSnack(tester);
    expect(find.textContaining('Kein Ton'), findsOneWidget);
    expect(mpv.calls.where((c) => c.startsWith('subtitle http')), hasLength(loaded), reason: 'not loaded again');
    await close(tester, s);
  });

  testWidgets('the break on a channel: a countdown with what comes then; left in it, nothing is reported', (tester) async {
    final s = server();
    bigWindow(tester, size: const Size(1280, 800));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Builder(
          builder: (c) => TextButton(
            onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: const {'ratingKey': '1', 'viewOffset': 0}, channel: '3', airAt: DateTime.now().add(const Duration(minutes: 5))))),
            child: const Text('los'),
          ),
        ),
      ));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
    });
    expect(find.text('Pause'), findsOneWidget);
    expect(find.textContaining(RegExp(r'^(5:00|4:5\d)$')), findsOneWidget);
    expect(find.textContaining('geht es weiter mit'), findsOneWidget);
    expect(mpv.calls.where((c) => c.startsWith('open')), isEmpty);
    await tap(tester, s, find.text('Schließen'));
    await s.run(() => settle(tester, 20));
    expect(find.text('Pause'), findsNothing);
    expect(s.sent.where((x) => x.contains('timeline')), isEmpty);
  });

  testWidgets('the sound: a track of the file, remembered for the show', (tester) async {
    final s = server();
    await open(tester, s);
    await s.run(() async {
      mpv.emit(tracks: Tracks(audio: [AudioTrack.auto(), AudioTrack.no(), AudioTrack('1', 'English', 'eng'), AudioTrack('2', 'Deutsch', 'ger')]));
      await settle(tester, 2);
    });
    await tap(tester, s, find.byIcon(Icons.settings));
    expect(find.text('eng · English  ›'), findsOneWidget, reason: 'mpv on "auto" plays the first');
    await tap(tester, s, find.text('Tonspur'));
    await tap(tester, s, find.text('ger · Deutsch'));
    expect(mpv.calls.last, 'audio 2');
    expect(s.sent, contains('PUT /api/items/1/tracks {"audio":"de"}'));
    await close(tester, s);
  });

  testWidgets("converted, the file's other sound tracks are asked from the server", (tester) async {
    SharedPreferences.setMockInitialValues({'quality': '720p-4'});
    final s = server(extra: {
      'Media': [
        {
          'Part': [{'key': '/p/1'}],
          'streams': [
            {'kind': 'audio', 'index': 1, 'language': 'eng', 'codec': 'ac3', 'channels': 6},
            {'kind': 'audio', 'index': 2, 'language': 'ger', 'codec': 'aac', 'channels': 2, 'title': 'Kommentar'},
          ],
        },
      ],
    });
    await open(tester, s);
    await tap(tester, s, find.byIcon(Icons.settings));
    expect(find.text('wählen  ›'), findsOneWidget);
    await tap(tester, s, find.text('Tonspur'));
    expect(find.text('Englisch · AC3 · 6ch'), findsOneWidget);
    await s.run(() async {
      mpv.emit(position: const Duration(minutes: 5));
      await tester.tap(find.text('Deutsch · AAC · 2ch · Kommentar'));
      await settle(tester, 6);
    });
    expect(s.asked, contains('GET /library/metadata/1/decision?native=1&quality=720p-4&audio=2'));
    expect(mpv.calls.where((c) => c.startsWith('open')).last, 'open http://nas:8484/video/1/master.m3u8 at 300 s');
    expect(s.sent, contains('PUT /api/items/1/tracks {"audio":"de"}'));
    await close(tester, s);
  });

  testWidgets("chapters: the one playing under the bar, and the list jumps to one", (tester) async {
    final s = server(more: {
      '/library/metadata/1/chapters': (_) => {
            'MediaContainer': {
              'Chapter': [
                {'title': 'Chapter 1', 'start': 0},
                {'title': 'Die Höhle', 'start': 600000},
              ],
            },
          },
    });
    await open(tester, s);
    expect(find.text('· Kapitel 1'), findsOneWidget);
    await tap(tester, s, find.byIcon(Icons.list));
    expect(tester.widget<ListTile>(find.widgetWithText(ListTile, 'Kapitel 1')).selected, isTrue);
    await tap(tester, s, find.text('Die Höhle'));
    expect(mpv.calls.last, 'seek 600 s');
    expect(find.text('· Die Höhle'), findsOneWidget);

    await tap(tester, s, find.byIcon(Icons.settings));
    expect(find.text('2  ›'), findsOneWidget, reason: 'the first page counts them');
    await tap(tester, s, find.text('Kapitel'));
    expect(find.text('10:00'), findsOneWidget);
    await closeMenu(tester);
    await close(tester, s);
  });

  testWidgets('the keys: space, the arrows (10 s back, 30 s on, louder, quieter), M mutes, Esc closes', (tester) async {
    final s = server();
    await open(tester, s);
    mpv.calls.clear();
    for (final k in [
      LogicalKeyboardKey.space,
      LogicalKeyboardKey.arrowLeft,
      LogicalKeyboardKey.arrowRight,
      LogicalKeyboardKey.arrowUp,
      LogicalKeyboardKey.arrowDown,
      LogicalKeyboardKey.keyM,
      LogicalKeyboardKey.keyM,
    ]) {
      await tester.sendKeyEvent(k);
      await tester.pump();
    }
    expect(mpv.calls, ['playOrPause', 'seek 110 s', 'seek 140 s', 'volume 100.0', 'volume 95.0', 'volume 0.0', 'volume 100.0']);
    await s.run(() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await settle(tester, 20);
    });
    expect(find.byType(PlayerScreen), findsNothing);
  });

  testWidgets('N skips to the next episode; one sharing its file with others counts as seen to its end', (tester) async {
    final s = server(extra: {'sharedFile': {'id': 'f1'}});
    await open(tester, s);
    final next = nextPlayer();
    await s.run(() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.keyN);
      await settle(tester, 20);
    });
    expect(s.sent, contains('POST /:/timeline?ratingKey=1&time=3000000&state=stopped&client=app'));
    expect(s.sent, isNot(contains('POST /:/scrobble?key=1')));
    expect(next.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
    mpv = next;
    await close(tester, s);
  });

  testWidgets('"Skip recap" jumps past it; in the credits "Next episode" counts this one as watched and plays on', (tester) async {
    final s = server(extra: {'recap': {'start': 0, 'end': 90000}, 'credits': [2700000]});
    await open(tester, s);
    await s.run(() async {
      mpv.emit(position: const Duration(seconds: 30));
      await settle(tester, 2);
    });
    await tap(tester, s, find.text('Rückblick überspringen'));
    expect(mpv.calls.last, 'seek 90 s');
    expect(find.text('Rückblick überspringen'), findsNothing);

    await s.run(() async {
      mpv.emit(position: const Duration(minutes: 46));
      await settle(tester, 2);
    });
    final next = nextPlayer();
    await tap(tester, s, find.text('Nächste Folge: S1E2 · Folge 2'));
    await s.run(() => settle(tester, 10));
    expect(s.sent, containsAll(['POST /:/scrobble?key=1', 'POST /:/timeline?ratingKey=1&time=0&state=stopped&client=app']));
    expect(next.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
    mpv = next;
    await close(tester, s);
  });

  testWidgets('"Previous" passes over the episodes in the same file; before the first it goes back to the start', (tester) async {
    final shared = {'sharedFile': {'id': 'f1'}};
    final s = server(more: {
      '/library/metadata/3': (_) => _mc([_episode(3, extra: shared)]),
      '/library/metadata/100/allLeaves': (_) => _mc([_episode(1), _episode(2, extra: shared), _episode(3, extra: shared)]),
    });
    await open(tester, s, item: {'ratingKey': '3'});
    final before = nextPlayer();
    await s.run(() async {
      (tester.state(find.byType(PlayerScreen)) as RemoteTarget).remoteCommand('previous', null);
      await settle(tester, 20);
    });
    expect(before.calls.first, 'open http://nas:8484/library/parts/1/file.mkv at 0 s', reason: '2 is in the file of 3');
    mpv = before;

    // The first episode has none before it.
    final again = nextPlayer();
    await s.run(() async {
      mpv.emit(position: const Duration(seconds: 5));
      (tester.state(find.byType(PlayerScreen)) as RemoteTarget).remoteCommand('previous', null);
      await settle(tester, 4);
    });
    expect(again.calls, isEmpty);
    expect(mpv.calls.last, 'seek 0 s');
    await close(tester, s);
  });

  testWidgets('"Previous" early in an episode plays the one before from its start, later it goes back to the start', (tester) async {
    final s = server();
    await open(tester, s, item: {'ratingKey': '2'});
    final state = tester.state(find.byType(PlayerScreen)) as RemoteTarget;
    await s.run(() async {
      mpv.emit(position: const Duration(seconds: 40));
      state.remoteCommand('previous', null);
      await settle(tester, 4);
    });
    expect(mpv.calls.last, 'seek 0 s');

    final before = nextPlayer();
    await s.run(() async {
      state.remoteCommand('previous', null);
      await settle(tester, 20);
    });
    expect(before.calls.first, 'open http://nas:8484/library/parts/1/file.mkv at 0 s', reason: 'from its start, not where it was left off');
    mpv = before;

    final next = nextPlayer();
    await s.run(() async {
      (tester.state(find.byType(PlayerScreen)) as RemoteTarget).remoteCommand('next', null);
      await settle(tester, 20);
    });
    expect(next.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
    mpv = next;
    await close(tester, s);
  });

  testWidgets('a title put in the queue plays next, before the next episode, and leaves the queue', (tester) async {
    PlayerScreen.userQueue.add({'ratingKey': '7', 'type': 'movie', 'title': 'Heat'});
    final s = server(more: {
      '/library/metadata/7': (_) => _mc([{'ratingKey': '7', 'type': 'movie', 'title': 'Heat', 'viewOffset': 60000}]),
      '/library/metadata/7/decision': _decision('7'),
    });
    await open(tester, s);
    expect((tester.state(find.byType(PlayerScreen)) as RemoteTarget).remoteState()!['next'], 'Heat');
    final next = nextPlayer();
    await s.run(() async {
      mpv.end();
      await settle(tester, 2);
      await tester.pump(const Duration(seconds: 10));
      await settle(tester, 10);
    });
    expect(next.calls.first, 'open http://nas:8484/library/parts/7/file.mkv at 60 s');
    expect(PlayerScreen.userQueue, isEmpty);
    mpv = next;
    await close(tester, s);
  });

  group('a movie', () {
    Map<String, Object?> movie(String id, {int offset = 0}) =>
        {'ratingKey': id, 'type': 'movie', 'title': 'Teil $id', 'year': 2000 + int.parse(id), 'duration': 6000000, 'viewOffset': offset, 'Media': [{}]};

    FakeServer movies(List<Object?> preroll) => FakeServer({
          '/library/metadata/5': (_) => _mc([movie('5')]),
          '/library/metadata/6': (_) => _mc([movie('6', offset: 30000)]),
          '/library/metadata/5/decision': _decision('5'),
          '/library/metadata/6/decision': _decision('6'),
          '/api/preroll': (_) => {'urls': preroll},
          '/library/metadata/5/related': (_) => {
                'MediaContainer': {
                  'Hub': [
                    {
                      'hubIdentifier': 'movie.collection',
                      'Metadata': [
                        {'ratingKey': '4', 'type': 'movie', 'title': 'Teil 4', 'year': 2004, 'viewCount': 1},
                        {'ratingKey': '3', 'type': 'movie', 'title': 'Teil 3', 'year': 1990},
                        {'ratingKey': '6', 'type': 'movie', 'title': 'Teil 6', 'year': 2006},
                      ],
                    },
                  ],
                },
              },
        });

    testWidgets('from the start: the pre-rolls first ("Next video", or the end of one), then the movie', (tester) async {
      final s = movies(['/preroll/a.mp4', '/preroll/b.mp4', '/preroll/c.mp4']);
      await open(tester, s, item: {'ratingKey': '5'});
      expect(mpv.calls.first, 'open http://nas:8484/preroll/a.mp4 at 0 s');
      expect(find.text('Alle überspringen'), findsOneWidget);
      await tap(tester, s, find.text('Nächstes Video'));
      await nextPreroll(tester, s);
      expect(mpv.calls.where((c) => c.startsWith('open')).last, 'open http://nas:8484/preroll/b.mp4 at 0 s');
      await s.run(() async {
        mpv.end();
        await settle(tester, 4);
      });
      await nextPreroll(tester, s);
      expect(mpv.calls.where((c) => c.startsWith('open')).last, 'open http://nas:8484/preroll/c.mp4 at 0 s');
      await s.run(() async {
        mpv.fail('404');
        await settle(tester, 4);
      });
      await nextPreroll(tester, s);
      expect(mpv.calls.where((c) => c.startsWith('open')).last, 'open http://nas:8484/library/parts/5/file.mkv at 0 s');
      expect(find.text('Nächstes Video'), findsNothing);
      await close(tester, s);
    });

    testWidgets('one pre-roll is skipped with "Skip"; at the end the next film of the collection is offered, not started', (tester) async {
      final s = movies(['/preroll/a.mp4']);
      await open(tester, s, item: {'ratingKey': '5'});
      expect(find.text('Nächstes Video'), findsNothing);
      await tap(tester, s, find.text('Überspringen'));
      await nextPreroll(tester, s);
      expect(mpv.calls.where((c) => c.startsWith('open')).last, 'open http://nas:8484/library/parts/5/file.mkv at 0 s');

      await s.run(() async {
        mpv.end();
        await settle(tester, 2);
        await tester.pump(const Duration(seconds: 15));
      });
      expect(find.text('Als Nächstes'), findsOneWidget, reason: 'no countdown');
      expect(find.text('Teil 6'), findsOneWidget, reason: 'the first unseen one not older than this');
      final next = nextPlayer();
      await tap(tester, s, find.text('Jetzt abspielen'));
      await s.run(() => settle(tester, 10));
      expect(next.calls.first, 'open http://nas:8484/library/parts/6/file.mkv at 30 s', reason: 'no pre-roll where it was left off');
      mpv = next;
      await close(tester, s);
    });
  });

  testWidgets('"Previously on" plays up to its end without saving anything, then the episode; or "Go on" at once', (tester) async {
    final s = server();
    await open(tester, s, catchUp: {'until': 200000, 'then': {'ratingKey': '2'}});
    expect(find.text('Was bisher geschah · Dark · S1E1 · Folge 1'), findsOneWidget);
    final next = nextPlayer();
    await s.run(() async {
      mpv.emit(position: const Duration(seconds: 200));
      await tester.pump(const Duration(seconds: 10));
      await settle(tester, 20);
    });
    expect(next.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
    expect(s.sent.where((x) => x.contains('ratingKey=1') || x.contains('key=1')), isEmpty);
    mpv = next;
    await close(tester, s);

    mpv = nextPlayer();
    await open(tester, s, catchUp: {'until': 200000, 'then': {'ratingKey': '2'}});
    final then = nextPlayer();
    await tap(tester, s, find.text('Weiter zur Folge'));
    await s.run(() => settle(tester, 10));
    expect(then.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
    mpv = then;
    await close(tester, s);
  });

  group('the sleep timer', () {
    testWidgets('chosen in the menu; in its last 20 s the sound fades, then it pauses and the sound comes back', (tester) async {
      final s = server();
      await open(tester, s);
      await tap(tester, s, find.byIcon(Icons.settings));
      expect(find.text('Aus  ›'), findsOneWidget, reason: 'the sleep timer');
      await tap(tester, s, find.text('Sleep-Timer'));
      await tap(tester, s, find.text('30 Minuten'));
      expect(find.text('Sleep-Timer: noch 30 Min.'), findsOneWidget);
      expect(PlayerScreen.sleepAt, isNotNull);

      PlayerScreen.sleepAt = DateTime.now().add(const Duration(seconds: 10));
      mpv.calls.clear();
      await s.run(() async {
        await tester.pump(const Duration(seconds: 1));
        await settle(tester, 2);
      });
      final v = double.parse(mpv.calls.single.split(' ').last);
      expect(v, inInclusiveRange(40, 50), reason: 'about half way down');

      await nextSnack(tester);
      PlayerScreen.sleepAt = DateTime.now().subtract(const Duration(seconds: 1));
      await s.run(() async {
        await tester.pump(const Duration(seconds: 1));
        await settle(tester, 2);
      });
      expect(mpv.calls.skip(1), ['pause', 'volume 100.0']);
      expect(s.sent, contains('POST /:/timeline?ratingKey=1&time=120000&state=paused&client=app'));
      expect(find.text('Sleep-Timer: angehalten. Gute Nacht!'), findsOneWidget);
      expect(PlayerScreen.sleepAt, isNull);

      await tap(tester, s, find.byIcon(Icons.settings));
      await tap(tester, s, find.text('Sleep-Timer'));
      await tap(tester, s, find.text('15 Minuten'));
      await close(tester, s);
      expect(PlayerScreen.sleepAt, isNull, reason: 'closing the player switches it off');
    });

    testWidgets('"End of this episode": at the end it stops instead of going on', (tester) async {
      final s = server();
      await open(tester, s);
      await tap(tester, s, find.byIcon(Icons.settings));
      await tap(tester, s, find.text('Sleep-Timer'));
      await tap(tester, s, find.text('Ende dieser Folge'));
      expect(find.text('Sleep-Timer: Ende des Titels'), findsOneWidget);
      await s.run(() async {
        mpv.end();
        await settle(tester, 20);
      });
      expect(find.byType(PlayerScreen), findsNothing);
      expect(PlayerScreen.sleepEnd, isFalse);
    });

    testWidgets('"End of this episode" with credits: it stops where they begin, counted as watched', (tester) async {
      final s = server(extra: {'credits': [2700000]});
      await open(tester, s);
      PlayerScreen.sleepEnd = true;
      await s.run(() async {
        mpv.emit(position: const Duration(minutes: 46));
        await tester.pump(const Duration(seconds: 1));
        await settle(tester, 20);
      });
      expect(find.byType(PlayerScreen), findsNothing);
      expect(s.sent, contains('POST /:/scrobble?key=1'));
    });
  });

  group('watching together', () {
    testWidgets("follows the room: who is in it, a jump and a pause by others, another video; leaving closes the room", (tester) async {
      final answers = <Map<String, Object?>>[
        {'seq': 1, 'item': '1', 'position': 120000, 'paused': false, 'members': [{'id': 1, 'name': 'Ich'}]},
        {'seq': 2, 'item': '1', 'position': 300000, 'paused': true, 'members': [{'id': 1, 'name': 'Ich'}, {'id': 2, 'name': 'Anna'}]},
        {'seq': 3, 'item': '1', 'position': 300000, 'paused': false, 'members': [{'id': 1, 'name': 'Ich'}, {'id': 2, 'name': 'Anna'}]},
        {'seq': 4, 'item': '2', 'position': 0, 'paused': false, 'members': [{'id': 1, 'name': 'Ich'}, {'id': 2, 'name': 'Anna'}]},
      ];
      var i = 0;
      final s = server(more: {
        '/api/me': (_) => {'id': 1},
        'GET /api/together/ABC': (_) => answers[i < answers.length ? i : answers.length - 1],
      });
      await open(tester, s, together: 'ABC');
      expect(find.textContaining('gemeinsam (warte auf andere)'), findsWidgets);

      i = 1;
      await s.run(() async {
        await tester.pump(const Duration(seconds: 2));
        await settle(tester, 4);
      });
      expect(find.textContaining('zusammen mit Anna'), findsWidgets);
      expect(find.text('Zusammen schauen: Anna'), findsOneWidget);
      expect(mpv.calls, containsAllInOrder(['seek 300 s', 'pause']));

      i = 2;
      await s.run(() async {
        await tester.pump(const Duration(seconds: 2));
        await settle(tester, 4);
      });
      expect(mpv.calls.last, 'play');

      i = 3;
      final next = nextPlayer();
      await s.run(() async {
        await tester.pump(const Duration(seconds: 2));
        await settle(tester, 20);
      });
      expect(next.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
      expect(s.sent.where((x) => x.startsWith('DELETE')), isEmpty, reason: 'moving on with the room is not leaving it');
      mpv = next;
      await close(tester, s);
      expect(s.sent, contains('DELETE /api/together/ABC'));
    });

    testWidgets('a room that cannot be joined says so', (tester) async {
      final s = server(more: {
        '/api/me': (_) => {'id': 1},
        'GET /api/together/ABC': (_) => FakeServer.json({'error': 'Raum nicht gefunden'}, 404),
      });
      await open(tester, s, together: 'ABC');
      expect(find.textContaining('Raum nicht gefunden'), findsOneWidget);
      await close(tester, s);
    });

    testWidgets('the room not answering three times in a row ends it', (tester) async {
      var down = false;
      final s = server(more: {
        '/api/me': (_) => {'id': 1},
        'GET /api/together/ABC': (_) => down ? http.Response('weg', 500) : {'seq': 1, 'item': '1', 'position': 120000, 'paused': false, 'members': []},
      });
      await open(tester, s, together: 'ABC');
      down = true;
      await s.run(() async {
        await tester.pump(const Duration(seconds: 4));
        await settle(tester, 4);
      });
      expect(find.byType(PlayerScreen), findsOneWidget, reason: 'a short drop does not end it');
      await s.run(() async {
        await tester.pump(const Duration(seconds: 2));
        await settle(tester, 20);
      });
      expect(find.byType(PlayerScreen), findsNothing);
    });
  });

  testWidgets("a song's words follow the music; a line jumps there; the button hides them", (tester) async {
    final s = FakeServer({
      '/library/metadata/1': (_) => _mc([{'ratingKey': '1', 'type': 'track', 'title': 'Lied', 'viewOffset': 120000, 'duration': 240000}]),
      '/library/metadata/1/decision': _decision('1'),
      '/library/metadata/1/lyrics': (_) => {
            'synced': true,
            'lines': [
              {'t': 0, 'text': 'Eins'},
              {'t': 130000, 'text': 'Zwei'},
              {'t': 200000, 'text': ''},
            ],
          },
    });
    await open(tester, s);
    Text line(String t) => tester.widget<Text>(find.text(t));
    expect(line('Eins').style!.fontWeight, FontWeight.w700);
    expect(line('Zwei').style!.color, Colors.white54);
    await tap(tester, s, find.text('Zwei'));
    expect(mpv.calls.last, 'seek 130 s');
    expect(line('Zwei').style!.fontWeight, FontWeight.w700);
    await tap(tester, s, find.byIcon(Icons.lyrics));
    expect(find.text('Zwei'), findsNothing);
    expect(find.byIcon(Icons.lyrics_outlined), findsOneWidget);
    await close(tester, s);
  });

  testWidgets('a title that does not load says so, and "Back" closes the player', (tester) async {
    final s = FakeServer({'/library/metadata/1': (_) => http.Response('kaputt', 500)});
    await open(tester, s);
    expect(find.textContaining('Wiedergabe fehlgeschlagen'), findsOneWidget);
    await tap(tester, s, find.text('Zurück'));
    await s.run(() => settle(tester, 20));
    await s.run(() => settle(tester, 20));
    expect(find.byType(PlayerScreen), findsNothing);
  });

  group("a TV's remote", () {
    setUp(() => onTv = true);

    testWidgets('◀ / ▶ jump 10 s back and 30 s on; ⏯, play and pause keys', (tester) async {
      final s = server();
      await open(tester, s);
      mpv.calls.clear();
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      await tester.pump();
      expect(find.text('-47:30'), findsOneWidget, reason: 'the bar shows after a jump');
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      for (final k in [LogicalKeyboardKey.mediaPlayPause, LogicalKeyboardKey.mediaPlay, LogicalKeyboardKey.mediaPause]) {
        await tester.sendKeyEvent(k);
      }
      await tester.pump();
      expect(mpv.calls, ['seek 150 s', 'seek 140 s', 'playOrPause', 'play', 'pause']);
      await tester.pump(const Duration(seconds: 4));
      expect(find.text('-47:30'), findsNothing, reason: 'and goes after a moment');
      await close(tester, s);
    });

    testWidgets('held, ▶ scans at ×2, each press faster; OK plays on from there', (tester) async {
      final s = server();
      await open(tester, s);
      mpv.calls.clear();
      await tester.sendKeyDownEvent(LogicalKeyboardKey.arrowRight);
      await tester.sendKeyRepeatEvent(LogicalKeyboardKey.arrowRight);
      await tester.pump(const Duration(seconds: 1));
      expect(find.text(' ×2'), findsOneWidget);
      expect(find.text('2:20'), findsOneWidget, reason: '20 s a second');
      await tester.sendKeyUpEvent(LogicalKeyboardKey.arrowRight);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text(' ×4'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.select);
      await tester.pump();
      expect(mpv.calls, ['pause', 'seek 160 s', 'play']);
      expect(find.text(' ×4'), findsNothing);
      await close(tester, s);
    });

    testWidgets('⏪ scans back; Back returns to where it began, and the player stays', (tester) async {
      final s = server();
      await open(tester, s);
      mpv.calls.clear();
      await tester.sendKeyEvent(LogicalKeyboardKey.mediaRewind);
      await tester.pump(const Duration(seconds: 1));
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.text(' ×4'), findsOneWidget);
      expect(find.byIcon(Icons.fast_rewind), findsOneWidget);
      await s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 4);
      });
      expect(find.byType(PlayerScreen), findsOneWidget);
      expect(mpv.calls, ['pause', 'play'], reason: 'no jump: on from where it was');
      await close(tester, s);
    });

    Map<String, Object? Function(http.Request)> chapters() => {
          '/library/metadata/1/chapters': (_) => {
                'MediaContainer': {
                  'Chapter': [
                    for (var i = 0; i < 12; i++) {'title': 'Chapter ${i + 1}', 'start': i * 200000, 'thumb': '/c/$i'},
                  ],
                },
              },
        };

    Future<void> press(WidgetTester tester, FakeServer s, List<LogicalKeyboardKey> keys) => s.run(() async {
          for (final k in keys) {
            await tester.sendKeyEvent(k);
            await settle(tester, 8);
          }
        });
    const up = LogicalKeyboardKey.arrowUp, down = LogicalKeyboardKey.arrowDown, right = LogicalKeyboardKey.arrowRight, ok = LogicalKeyboardKey.select;

    testWidgets('OK shows the controls; OK pauses, ▶ jumps, Back hides them and the player stays', (tester) async {
      final s = server(more: chapters());
      await open(tester, s);
      expect(find.byType(TvControls), findsNothing);
      mpv.calls.clear();
      await press(tester, s, [ok]);
      expect(find.byType(TvControls), findsOneWidget);
      expect(find.text('Kapitel'), findsOneWidget);
      expect(find.textContaining('S1E1 · Folge 1 • 50 Min.'), findsOneWidget);
      await press(tester, s, [right, ok]);
      expect(mpv.calls, ['seek 150 s', 'playOrPause']);
      expect(find.byType(TvControls), findsOneWidget);
      await tester.pump(const Duration(seconds: 8));
      expect(find.byType(TvControls), findsOneWidget, reason: 'paused they stay');
      await close(tester, s);
      expect(find.byType(TvControls), findsNothing);
      expect(find.byType(PlayerScreen), findsOneWidget);
      await close(tester, s);
      expect(find.byType(PlayerScreen), findsNothing);
    });

    testWidgets('they go by themselves while it plays, and ▶ jumps again', (tester) async {
      final s = server(more: chapters());
      await open(tester, s);
      await press(tester, s, [up]);
      expect(find.byType(TvControls), findsOneWidget);
      await tester.pump(const Duration(seconds: 7));
      await tester.pump();
      expect(find.byType(TvControls), findsNothing);
      mpv.calls.clear();
      await press(tester, s, [right]);
      expect(mpv.calls, ['seek 150 s']);
      await close(tester, s);
    });

    testWidgets('▼ to the chapters, on from the one playing; OK goes there', (tester) async {
      final s = server(more: chapters());
      await open(tester, s);
      mpv.emit(position: const Duration(seconds: 1450)); // chapter 8
      await press(tester, s, [ok, down]);
      mpv.calls.clear();
      await press(tester, s, [right]);
      expect(mpv.calls, isEmpty, reason: 'no jump: along the row');
      await press(tester, s, [ok]);
      expect(mpv.calls, ['seek 1600 s'], reason: 'chapter 9');
      mpv.calls.clear();
      await press(tester, s, [ok]);
      expect(mpv.calls, ['playOrPause'], reason: 'back on the seek bar');
      await close(tester, s);
      await close(tester, s);
    });

    testWidgets('▲ to the buttons: the subtitles, the settings; the row after the chapters plays an episode', (tester) async {
      final s = server(more: chapters());
      await open(tester, s);
      await s.run(() async {
        mpv.emit(tracks: Tracks(subtitle: [SubtitleTrack.auto(), SubtitleTrack.no(), SubtitleTrack('4', 'English', 'en')]));
        await settle(tester);
      });
      await press(tester, s, [ok, up, ok]);
      expect(find.text('Untertitelgröße'), findsOneWidget);
      await s.run(() async {
        Navigator.of(tester.element(find.text('Untertitelgröße'))).pop();
        await settle(tester, 8);
      });
      await press(tester, s, [right, right, ok]);
      expect(find.text('Sleep-Timer'), findsOneWidget, reason: 'the settings');
      await s.run(() async {
        Navigator.of(tester.element(find.text('Sleep-Timer'))).pop();
        await settle(tester, 8);
      });
      final next = nextPlayer();
      await press(tester, s, [down, down, down, right, ok]);
      await s.run(() => settle(tester, 20));
      expect(s.asked, contains('GET /library/metadata/3'));
      expect(s.sent.where((x) => x.contains('scrobble')), isEmpty, reason: 'left in the middle, not watched');
      mpv = next;
      await close(tester, s);
    });

    testWidgets('OK skips the intro while its button shows, and shows the controls otherwise', (tester) async {
      final s = server(extra: {'intro': {'start': 100000, 'end': 180000}});
      await open(tester, s);
      mpv.calls.clear();
      await press(tester, s, [ok]);
      expect(mpv.calls, ['seek 180 s']);
      expect(find.byType(TvControls), findsNothing);
      await press(tester, s, [ok]);
      expect(find.byType(TvControls), findsOneWidget);
      await close(tester, s);
      await close(tester, s);
    });

    testWidgets('at the end the remote is on "Play now"', (tester) async {
      final s = server();
      await open(tester, s);
      await press(tester, s, [ok]);
      await s.run(() async {
        mpv.end();
        await settle(tester, 4);
      });
      expect(find.byType(TvControls), findsNothing);
      final next = nextPlayer();
      await press(tester, s, [ok]);
      await s.run(() => settle(tester, 20));
      expect(next.calls.where((c) => c.startsWith('open')), isNotEmpty);
      mpv = next;
      await close(tester, s);
    });
  });

  group('on a TV (Chromecast)', () {
    late FakeTv fake;
    const room = CastDevice(id: 'tv1', name: 'Wohnzimmer', host: '127.0.0.1');

    tearDown(() {
      PlayerScreen.tv = null;
      CastFinder.devices.value = const [];
    });

    /// A TV the player finds already playing for it (as when the title before played there). What the TV says
    /// comes in the zone it was connected in: there [s] answers the requests that follow.
    Future<void> connect(WidgetTester tester, FakeServer s) => tester.runAsync(() => s.run(() async {
          fake = FakeTv();
          await fake.start();
          PlayerScreen.tv = await CastSession.over(room, await Socket.connect(InternetAddress.loopbackIPv4, fake.server.port));
        }));

    /// Lets the TV and the app talk (over a real connection) and the screen follow.
    Future<void> talk(WidgetTester tester, FakeServer s, [int rounds = 8]) => s.run(() async {
          for (var i = 0; i < rounds; i++) {
            await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
            await tester.pump(const Duration(milliseconds: 50));
          }
        });

    Map<String, dynamic> last(String type) => fake.got.lastWhere((m) => m.json['type'] == type).json;
    int count(String type) => fake.got.where((m) => m.json['type'] == type).length;

    testWidgets('the file plays on the TV from where it was left off; the screen steers it; "Stop casting" goes on here', (tester) async {
      final s = server();
      await connect(tester, s);
      await open(tester, s);
      await talk(tester, s);
      expect(find.text('Läuft auf Wohnzimmer'), findsOneWidget);
      expect(mpv.calls.where((c) => c.startsWith('open')), isEmpty, reason: 'the app itself plays nothing');
      expect(s.asked, contains('GET /library/metadata/1/decision?quality=original&offset=120.000'));
      final load = last('LOAD');
      expect(load['media']['contentId'], 'http://nas:8484/library/parts/1/file?ticket=tk&X-Plex-Product=Chromecast&X-Plex-Device-Name=Wohnzimmer');
      expect(load['currentTime'], 120);
      expect(load['media']['metadata']['title'], 'Dark · S1E1 · Folge 1');
      expect(s.sent.where((x) => x.contains('state=playing')), isNotEmpty, reason: 'the TV playing is told to the server');
      expect((tester.state(find.byType(PlayerScreen)) as RemoteTarget).remoteState()!['volume'], 40, reason: "the TV's volume");

      await tap(tester, s, find.byIcon(Icons.pause));
      await talk(tester, s);
      expect(count('PAUSE'), 1);
      expect(find.byIcon(Icons.play_arrow), findsOneWidget);
      expect(find.text('0:12'), findsOneWidget, reason: 'where the TV says it paused');

      await tap(tester, s, find.byTooltip('+30 s'));
      await talk(tester, s, 2);
      expect(last('SEEK')['currentTime'], 42);
      await tap(tester, s, find.byTooltip('-10 s'));
      await talk(tester, s, 2);
      expect(last('SEEK')['currentTime'], 32);
      await tap(tester, s, find.byIcon(Icons.volume_up));
      await talk(tester, s, 2);
      expect(last('SET_VOLUME')['volume'], {'muted': true});

      await tap(tester, s, find.text('Streamen beenden'));
      await talk(tester, s, 4);
      expect(count('STOP'), 1);
      expect(PlayerScreen.tv, isNull);
      expect(mpv.calls.where((c) => c.startsWith('open')).single, 'open http://nas:8484/library/parts/1/file.mkv at 32 s');
      await close(tester, s);
      await tester.runAsync(fake.close);
    });

    testWidgets('converted, a jump asks for the stream again from there; at its end the next episode plays on the TV', (tester) async {
      SharedPreferences.setMockInitialValues({'quality': '720p-4'});
      final s = server();
      await connect(tester, s);
      await open(tester, s);
      await talk(tester, s);
      expect(last('LOAD')['media']['contentId'], startsWith('http://nas:8484/video/transcode/1/stream.mp4?quality=720p-4&offset=120.000&ticket=tk'));
      expect(last('LOAD')['currentTime'], 0, reason: 'the stream starts where it was asked for');

      await tap(tester, s, find.byTooltip('+30 s'));
      await talk(tester, s);
      expect(count('LOAD'), 2);
      expect(last('LOAD')['media']['contentId'], contains('offset=150.'));

      await tester.runAsync(() async => fake.mediaStatus('IDLE', idle: 'FINISHED'));
      await talk(tester, s);
      expect(s.sent, contains('POST /:/scrobble?key=1'));
      expect(find.text('Als Nächstes · in 10 s'), findsOneWidget);
      final next = nextPlayer();
      await tap(tester, s, find.text('Jetzt abspielen'));
      await talk(tester, s);
      expect(last('LOAD')['media']['contentId'], startsWith('http://nas:8484/video/transcode/2/stream.mp4?quality=720p-4&offset=0.000'));
      expect(count('STOP'), 0, reason: 'the TV stays on for the next one');
      expect(next.calls.where((c) => c.startsWith('open')), isEmpty);
      mpv = next;
      await close(tester, s);
      await talk(tester, s, 4);
      expect(count('STOP'), 1, reason: 'closing the player stops it');
      await tester.runAsync(fake.close);
    });

    testWidgets('text subtitles go along in the language chosen, can be switched off; the TV going away goes on here', (tester) async {
      SharedPreferences.setMockInitialValues({'subLang': 'en'});
      final s = server(extra: {
        'Media': [
          {
            'Part': [{'key': '/p/1'}],
            'subtitles': [
              {'key': '/library/streams/10', 'language': 'en', 'codec': 'pgs'},
              {'key': '/library/streams/9', 'language': 'en', 'codec': 'srt', 'title': 'SDH'},
            ],
          },
        ],
      });
      await connect(tester, s);
      await open(tester, s);
      await talk(tester, s);
      final track = (last('LOAD')['media']['tracks'] as List).single;
      expect(track['trackContentId'], 'http://nas:8484/library/streams/9?ticket=tk', reason: 'a picture subtitle the TV cannot show');
      expect(track['name'], 'en · SDH');

      await tap(tester, s, find.byTooltip('Untertitel'));
      await s.run(() => settle(tester, 6));
      await tap(tester, s, find.widgetWithText(CheckedPopupMenuItem<int>, 'Aus'));
      await talk(tester, s);
      expect(count('LOAD'), 2);
      expect(last('LOAD')['media']['tracks'], isNull);

      await tester.runAsync(fake.close);
      await talk(tester, s);
      expect(find.text('Der Fernseher hat aufgehört – es geht hier weiter.'), findsOneWidget);
      expect(mpv.calls.where((c) => c.startsWith('open')).single, startsWith('open http://nas:8484/library/parts/1/file.mkv at 12'));
      await close(tester, s);
    });

    testWidgets('the cast button lists the TVs found; one that does not answer is said', (tester) async {
      // Something that hangs up at once, so the secure connection fails without waiting.
      final mute = (await tester.runAsync(() => ServerSocket.bind(InternetAddress.loopbackIPv4, 0)))!;
      mute.listen((c) => c.destroy());
      CastFinder.devices.value = [CastDevice(id: 'tv9', name: 'Küche', host: '127.0.0.1', port: mute.port)];
      final s = server(more: {'/api/status': (_) => {'lan_url': 'http://192.168.1.5:8484/'}});
      await open(tester, s);
      await tap(tester, s, find.byIcon(Icons.cast));
      expect(find.text('Auf einem Fernseher abspielen (Chromecast)'), findsOneWidget);
      await tap(tester, s, find.text('Küche'));
      await talk(tester, s, 20);
      await nextSnack(tester);
      expect(find.text('Küche antwortet nicht.'), findsOneWidget);
      expect(PlayerScreen.tv, isNull);
      expect(mpv.calls, isNot(contains('stop')), reason: 'it goes on playing here');
      await close(tester, s);
      await tester.runAsync(mute.close);
    });

    testWidgets("the TV's screen: space pauses, the arrows jump, a tap on the bar goes there, Esc closes", (tester) async {
      final s = server();
      await connect(tester, s);
      await open(tester, s);
      await talk(tester, s);
      await tester.sendKeyEvent(LogicalKeyboardKey.space);
      await talk(tester, s);
      expect(count('PAUSE'), 1);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await talk(tester, s, 2);
      expect(last('SEEK')['currentTime'], 2);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      await talk(tester, s, 2);
      expect(last('SEEK')['currentTime'], 32);
      // The middle of the bar: half of the 50 minutes.
      await tester.tap(find.byType(Slider).first);
      await talk(tester, s, 2);
      expect((last('SEEK')['currentTime'] as num).toDouble(), closeTo(1500, 60));
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await talk(tester, s, 20);
      await s.run(() => settle(tester, 20));
      expect(find.byType(PlayerScreen), findsNothing);
      expect(count('STOP'), 1);
      await tester.runAsync(fake.close);
    });

    testWidgets("the sleep timer pauses the TV; the TV gets the show's poster", (tester) async {
      final s = server(extra: {'grandparentThumb': '/library/metadata/100/thumb/5'});
      await connect(tester, s);
      await open(tester, s);
      await talk(tester, s);
      expect(last('LOAD')['media']['metadata']['images'], [
        {'url': 'http://nas:8484/library/metadata/100/thumb/5?ticket=tk'},
      ]);
      PlayerScreen.sleepAt = DateTime.now().subtract(const Duration(seconds: 1));
      await s.run(() => tester.pump(const Duration(seconds: 1)));
      await talk(tester, s);
      expect(count('PAUSE'), 1);
      expect(PlayerScreen.sleepAt, isNull);
      expect(find.text('Sleep-Timer: angehalten. Gute Nacht!'), findsOneWidget);
      await close(tester, s);
      await tester.runAsync(fake.close);
    });

    testWidgets('a video the TV refuses is said', (tester) async {
      final s = server();
      await connect(tester, s);
      fake.refuse = true;
      await open(tester, s);
      await talk(tester, s);
      expect(count('LOAD'), 1);
      expect(find.text('Der Fernseher konnte dieses Video nicht abspielen.'), findsOneWidget);
      await close(tester, s);
      await tester.runAsync(fake.close);
    });

    testWidgets("a server reached as localhost is given to the TV by its address on the home network", (tester) async {
      // Asking a TV that does not answer is enough for the player to learn the server's address at home.
      final mute = (await tester.runAsync(() => ServerSocket.bind(InternetAddress.loopbackIPv4, 0)))!;
      mute.listen((c) => c.destroy());
      CastFinder.devices.value = [CastDevice(id: 'tv9', name: 'Küche', host: '127.0.0.1', port: mute.port)];
      final s = server(more: {'/api/status': (_) => {'lan_url': 'http://192.168.1.5:8484/'}});
      await open(tester, s);
      await tap(tester, s, find.byIcon(Icons.cast));
      await tap(tester, s, find.text('Küche'));
      await talk(tester, s, 20);
      await close(tester, s);
      await tester.runAsync(mute.close);

      await connect(tester, s);
      await s.run(() async {
        await tester.pumpWidget(MaterialApp(home: launcher((c) => Navigator.push(c, MaterialPageRoute(builder: (_) => PlayerScreen(api: Api('http://localhost:8484', 't'), item: const {'ratingKey': '1'}))))));
        await tester.tap(find.text('los'));
        await settle(tester, 6);
      });
      await talk(tester, s);
      expect(last('LOAD')['media']['contentId'], startsWith('http://192.168.1.5:8484/library/parts/1/file?ticket=tk'));
      await close(tester, s);
      await tester.runAsync(fake.close);
    });
  });
}
