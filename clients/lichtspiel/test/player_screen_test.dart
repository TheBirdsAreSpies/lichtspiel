import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/remote.dart';
import 'package:lichtspiel/screens/player.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// The player screen, over a stand-in for mpv: what it opens (the file, or the converted stream, where it was
/// left off), what it tells the server, trying the converted stream once when the file does not play, the
/// tracks of the languages chosen, the next episode (counted down, or asked for), "Still watching?", the owner
/// stopping it, and a remote control's orders.

/// mpv as far as the screen uses it: what was asked of it lands in [calls], the test moves it along with
/// [emit] and [end].
class FakeMpv extends PlatformPlayer {
  FakeMpv() : super(configuration: const PlayerConfiguration());
  final calls = <String>[];
  Media? opened;

  void emit({bool? playing, Duration? position, Duration? duration, double? volume, Tracks? tracks}) {
    state = state.copyWith(playing: playing, position: position, duration: duration, volume: volume, tracks: tracks);
    if (playing != null) playingController.add(playing);
    if (position != null) positionController.add(position);
    if (duration != null) durationController.add(duration);
    if (volume != null) volumeController.add(volume);
    if (tracks != null) tracksController.add(tracks);
  }

  void end() {
    state = state.copyWith(completed: true, playing: false);
    completedController.add(true);
  }

  void fail(String e) => errorController.add(e);

  @override
  Future<void> open(Playable playable, {bool play = true}) async {
    final m = playable as Media;
    opened = m;
    calls.add('open ${m.uri} at ${m.start?.inSeconds ?? 0} s');
    emit(position: m.start ?? Duration.zero, duration: const Duration(minutes: 50), playing: play);
  }

  @override
  Future<void> play() async {
    calls.add('play');
    emit(playing: true);
  }

  @override
  Future<void> pause() async {
    calls.add('pause');
    emit(playing: false);
  }

  @override
  Future<void> playOrPause() async {
    calls.add('playOrPause');
    emit(playing: !state.playing);
  }

  @override
  Future<void> seek(Duration d) async {
    calls.add('seek ${d.inSeconds} s');
    emit(position: d);
  }

  @override
  Future<void> setRate(double rate) async => calls.add('rate $rate');

  @override
  Future<void> setVolume(double volume) async {
    calls.add('volume $volume');
    emit(volume: volume);
  }

  @override
  Future<void> setAudioTrack(AudioTrack track) async => calls.add('audio ${track.id}');

  @override
  Future<void> setSubtitleTrack(SubtitleTrack track) async => calls.add('subtitle ${track.id}');

  @override
  Future<void> dispose() async {
    calls.add('dispose');
    await super.dispose();
  }
}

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
    RemotePlayer.stop();
  });

  /// A server with the episodes 1–3 of a show; [decision] answers how a title is played.
  FakeServer server({Object? Function(http.Request)? decision, Object? Function(http.Request)? timeline, Map<String, Object?> extra = const {}}) => FakeServer({
        '/library/metadata/1': (_) => _mc([_episode(1, offset: 120000, extra: extra)]),
        '/library/metadata/2': (_) => _mc([_episode(2)]),
        '/library/metadata/100/allLeaves': (_) => _mc([_episode(1), _episode(2), _episode(3)]),
        '/library/metadata/1/decision': decision ?? (r) => {'direct': '/library/parts/1/file.mkv', 'hls': '/video/1/master.m3u8', 'method': 'directplay', 'allowed': true},
        '/library/metadata/2/decision': (_) => {'direct': '/library/parts/2/file.mkv', 'hls': '/video/2/master.m3u8'},
        'POST /:/timeline': timeline ?? (_) => {},
      });

  Future<void> open(WidgetTester tester, FakeServer s, {Map<String, dynamic>? item}) async {
    bigWindow(tester, size: const Size(1280, 800));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Builder(builder: (c) => TextButton(onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: item ?? {'ratingKey': '1'}))), child: const Text('los'))),
      ));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
    });
  }

  /// Closes the player (as Back does) and lets it say so.
  Future<void> close(WidgetTester tester, FakeServer s) => s.run(() async {
        Navigator.of(tester.element(find.byType(PlayerScreen))).maybePop();
        await settle(tester, 20);
      });

  testWidgets('opens the file where it was left off, says every 10 s how far it got, and where it stopped when closed', (tester) async {
    final s = server();
    await open(tester, s);
    expect(mpv.calls.take(2), ['open http://nas:8484/library/parts/1/file.mkv at 120 s', 'rate 1.0']);
    expect(mpv.opened!.httpHeaders, api.auth, reason: 'the sign-in goes as a header, not in the address');
    expect(s.asked, contains('GET /library/metadata/1/decision?native=1&quality=original'));

    await s.run(() async {
      mpv.emit(position: const Duration(minutes: 3));
      await tester.pump(const Duration(seconds: 10));
      await settle(tester, 2);
    });
    expect(s.sent.where((x) => x.startsWith('POST /:/timeline')), ['POST /:/timeline?ratingKey=1&time=180000&state=playing&client=app']);

    await close(tester, s);
    expect(find.byType(PlayerScreen), findsNothing);
    expect(s.sent.last, 'POST /:/timeline?ratingKey=1&time=180000&state=stopped&client=app');
    expect(mpv.calls.last, 'dispose');
  });

  testWidgets('a quality below the original plays the converted stream', (tester) async {
    SharedPreferences.setMockInitialValues({'quality': '720p-4'});
    final s = server();
    await open(tester, s);
    expect(s.asked, contains('GET /library/metadata/1/decision?native=1&quality=720p-4'));
    expect(mpv.calls.first, 'open http://nas:8484/video/1/master.m3u8 at 120 s');
    await close(tester, s);
  });

  testWidgets('a file that does not play is tried once as the converted stream, then the error is said', (tester) async {
    final s = server();
    await open(tester, s);
    mpv.emit(playing: false);
    await s.run(() async {
      mpv.fail('Failed to open');
      await settle(tester, 6);
    });
    expect(mpv.calls.where((c) => c.startsWith('open')), ['open http://nas:8484/library/parts/1/file.mkv at 120 s', 'open http://nas:8484/video/1/master.m3u8 at 120 s']);
    expect(find.textContaining('Wiedergabe fehlgeschlagen'), findsNothing);

    mpv.emit(playing: false);
    await s.run(() async {
      mpv.fail('Still nothing');
      await settle(tester, 6);
    });
    expect(find.text('Wiedergabe fehlgeschlagen:\nStill nothing'), findsOneWidget);
    expect(mpv.calls.last, 'pause');
    await close(tester, s);
  });

  testWidgets('an error while the picture keeps moving is not one', (tester) async {
    final s = server();
    await open(tester, s);
    await s.run(() async {
      mpv.fail('one HLS segment');
      await tester.pump(const Duration(seconds: 1));
      mpv.emit(position: const Duration(minutes: 2, seconds: 3));
      await tester.pump(const Duration(seconds: 3));
      await settle(tester, 2);
    });
    expect(mpv.calls.where((c) => c.startsWith('open')).length, 1);
    expect(find.textContaining('Wiedergabe fehlgeschlagen'), findsNothing);
    await close(tester, s);
  });

  testWidgets('the sound and subtitles of the languages chosen are picked from the tracks', (tester) async {
    SharedPreferences.setMockInitialValues({'audioLang': 'de', 'subLang': 'en'});
    final s = server();
    await open(tester, s);
    await s.run(() async {
      mpv.emit(
        tracks: Tracks(
          audio: [AudioTrack.auto(), AudioTrack.no(), AudioTrack('1', 'English', 'eng'), AudioTrack('2', 'Deutsch', 'ger')],
          subtitle: [SubtitleTrack.auto(), SubtitleTrack.no(), SubtitleTrack('3', 'Forced', 'deu'), SubtitleTrack('4', 'English', 'en')],
        ),
      );
      await settle(tester, 2);
    });
    expect(mpv.calls, containsAllInOrder(['audio 2', 'subtitle 4']));
    await close(tester, s);
  });

  testWidgets('"None" chosen for the show switches subtitles off from the start', (tester) async {
    SharedPreferences.setMockInitialValues({'subLang': 'en'});
    final s = server(extra: {'trackPick': {'subtitle': 'off'}});
    await open(tester, s);
    await s.run(() async {
      mpv.emit(tracks: Tracks(subtitle: [SubtitleTrack.auto(), SubtitleTrack.no(), SubtitleTrack('4', 'English', 'en')]));
      await settle(tester, 2);
    });
    expect(mpv.calls.where((c) => c.startsWith('subtitle')), ['subtitle no']);
    await close(tester, s);
  });

  testWidgets('at the end: watched, and the next episode counted down from 10 s, then played', (tester) async {
    final s = server();
    await open(tester, s);
    await s.run(() async {
      mpv.end();
      await settle(tester, 2);
    });
    expect(s.sent, containsAll(['POST /:/scrobble?key=1', 'POST /:/timeline?ratingKey=1&time=0&state=stopped&client=app']));
    expect(find.text('Als Nächstes · in 10 s'), findsOneWidget);
    expect(find.text('S1E2 · Folge 2'), findsOneWidget);

    final second = FakeMpv();
    PlayerScreen.makePlayer = () => Player(platformPlayer: second);
    await s.run(() async {
      await tester.pump(const Duration(seconds: 10));
      await settle(tester, 10);
    });
    expect(second.calls.first, 'open http://nas:8484/library/parts/2/file.mkv at 0 s');
    expect(mpv.calls.last, 'dispose');
    expect(find.byType(PlayerScreen), findsOneWidget);
    mpv = second;
    await close(tester, s);
  });

  testWidgets('without "next episode by itself" it is offered, and "Cancel" leaves it', (tester) async {
    SharedPreferences.setMockInitialValues({'autoNext': false});
    final s = server();
    await open(tester, s);
    await s.run(() async {
      mpv.end();
      await settle(tester, 2);
      await tester.pump(const Duration(seconds: 15));
    });
    expect(find.text('Als Nächstes'), findsOneWidget, reason: 'no countdown');
    expect(mpv.calls.where((c) => c.startsWith('open')).length, 1);
    await s.run(() async {
      await tester.tap(find.text('Abbrechen'));
      await settle(tester, 20);
    });
    expect(find.byType(PlayerScreen), findsNothing, reason: 'it had ended, so "Cancel" closes it');
  });

  testWidgets('after three episodes in a row by themselves it asks whether someone still watches, and stops after 30 s', (tester) async {
    final s = server();
    bigWindow(tester, size: const Size(1280, 800));
    await s.run(() async {
      await tester.pumpWidget(MaterialApp(
        home: Builder(builder: (c) => TextButton(onPressed: () => Navigator.push(c, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: const {'ratingKey': '1'}, autoRun: 3))), child: const Text('los'))),
      ));
      await tester.tap(find.text('los'));
      await settle(tester, 6);
      mpv.end();
      await settle(tester, 2);
    });
    expect(find.text('Schaust du noch? · stoppt in 30 s'), findsOneWidget);
    await s.run(() async {
      await tester.pump(const Duration(seconds: 31));
      await settle(tester, 20);
    });
    expect(find.byType(PlayerScreen), findsNothing);
  });

  testWidgets('the last one ends and the player closes', (tester) async {
    final s = FakeServer({
      '/library/metadata/1': (_) => _mc([{..._episode(1), 'grandparentRatingKey': null, 'type': 'clip'}]),
      '/library/metadata/1/decision': (_) => {'direct': '/library/parts/1/file.mkv'},
    });
    await open(tester, s);
    await s.run(() async {
      mpv.end();
      await settle(tester, 20);
    });
    expect(find.byType(PlayerScreen), findsNothing);
    expect(s.sent, contains('POST /:/scrobble?key=1'));
  });

  testWidgets('the owner stopping the playback pauses it, says so and closes the player', (tester) async {
    final s = server(timeline: (r) => r.url.queryParameters['state'] == 'playing' ? {'stopped': true, 'message': 'Wartung um 22 Uhr'} : {});
    await open(tester, s);
    await s.run(() async {
      await tester.pump(const Duration(seconds: 10));
      await settle(tester, 4);
    });
    expect(find.text('Wiedergabe beendet'), findsOneWidget);
    expect(find.text('Wartung um 22 Uhr'), findsOneWidget);
    expect(mpv.calls.last, 'pause');
    await s.run(() async {
      await tester.tap(find.text('OK'));
      await settle(tester, 20);
    });
    expect(find.byType(PlayerScreen), findsNothing);
  });

  testWidgets("a remote control's orders go to the player, and it tells what plays", (tester) async {
    final s = server();
    await open(tester, s);
    final state = tester.state(find.byType(PlayerScreen)) as RemoteTarget;
    expect(state.remoteState(), {
      'item': '1',
      'title': 'Dark',
      'subtitle': 'S1E1 · Folge 1',
      'position': 120000,
      'duration': 3000000,
      'paused': false,
      'volume': 100,
      'next': 'S1E2 · Folge 2',
      'thumb': null,
    });
    mpv.calls.clear();
    for (final (a, v) in [('pause', null), ('resume', null), ('toggle', null), ('skip', 30000), ('skip', -999999), ('seek', 60000), ('volume', 140)]) {
      state.remoteCommand(a, v);
      await tester.pump();
    }
    expect(mpv.calls, ['pause', 'play', 'playOrPause', 'seek 150 s', 'seek 0 s', 'seek 60 s', 'volume 100.0']);
    await s.run(() async {
      state.remoteCommand('stop', null);
      await settle(tester, 20);
    });
    expect(find.byType(PlayerScreen), findsNothing);
  });

  testWidgets('"Skip intro" shows during the intro and jumps to its end', (tester) async {
    final s = server(extra: {'intro': {'start': 60000, 'end': 150000}});
    await open(tester, s);
    await s.run(() async {
      mpv.emit(position: const Duration(seconds: 70));
      await settle(tester, 4);
    });
    expect(find.text('Intro überspringen'), findsOneWidget);
    await tester.tap(find.text('Intro überspringen'));
    await tester.pump();
    expect(mpv.calls.last, 'seek 150 s');
    await s.run(() async {
      await settle(tester, 4);
    });
    expect(find.text('Intro überspringen'), findsNothing);
    await close(tester, s);
  });
}
