import 'package:media_kit/media_kit.dart';

/// mpv as far as the player screen uses it: what was asked of it lands in [calls], the test moves it along with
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
  Future<void> stop() async => calls.add('stop');

  @override
  Future<void> seek(Duration d) async {
    calls.add('seek ${d.inSeconds} s');
    emit(position: d);
  }

  @override
  Future<void> setPlaylistMode(PlaylistMode mode) async => calls.add('playlist ${mode.name}');

  @override
  Future<void> setRate(double rate) async => calls.add('rate $rate');

  @override
  Future<void> setVolume(double volume) async {
    calls.add('volume $volume');
    emit(volume: volume);
  }

  @override
  Future<void> setAudioTrack(AudioTrack track) async {
    calls.add('audio ${track.id}');
    state = state.copyWith(track: state.track.copyWith(audio: track));
  }

  @override
  Future<void> setSubtitleTrack(SubtitleTrack track) async {
    calls.add('subtitle ${track.id}');
    state = state.copyWith(track: state.track.copyWith(subtitle: track));
  }

  @override
  Future<void> dispose() async {
    calls.add('dispose');
    await super.dispose();
  }
}
