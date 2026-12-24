import 'dart:async';
import 'dart:math' show min, sqrt;
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'package:window_manager/window_manager.dart' show DragToMoveArea;
import 'package:shared_preferences/shared_preferences.dart';
import 'channels.dart' show airTime;
import '../api.dart';
import '../cast.dart';
import '../clock.dart';
import '../theme_music.dart';
import '../widgets/player_clock.dart';
import '../widgets/poster.dart';
import '../widgets/states.dart';
import '../widgets/tv_controls.dart';
import '../widgets/tv_field.dart' show onTv;
import '../i18n.dart';
import '../media_session.dart';
import '../pip.dart';
import '../remote.dart';
import '../tracks.dart';
import '../languages.dart';
import '../offline.dart';

const _speeds = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
/// The server's names (QUALITIES in src/playback/transcode.rs); also offered in Settings.
Map<String, String> get playerQualities => {
  'original': tr('Original quality'),
  '1080p-20': '1080p 20 Mbit/s',
  '1080p-12': '1080p 12 Mbit/s',
  '1080p-8': '1080p 8 Mbit/s',
  '720p-4': '720p 4 Mbit/s',
  '720p-3': '720p 3 Mbit/s',
  '720p-2': '720p 2 Mbit/s',
  '480p-1.5': tr('480p 1.5 Mbit/s'),
  '320p-0.7': tr('320p 0.7 Mbit/s'),
};
Map<int, String> get playerSubSizes => {75: tr('Small'), 100: tr('Normal'), 130: tr('Large'), 170: tr('Very large')};

/// Older versions saved 2160/1080/720/480/360, which the server does not know (it then converts at full size).
String qualityKey(String? q) =>
    playerQualities.containsKey(q) ? q! : const {'1080': '1080p-20', '720': '720p-4', '480': '480p-1.5', '360': '320p-0.7'}[q] ?? 'original';

/// Older versions offered 125/150/200 %: use the nearest size offered now.
int subSizeKey(int? v) => v == null ? 100 : playerSubSizes.keys.reduce((a, b) => (b - v).abs() < (a - v).abs() ? b : a);

const _stillWatchingAfter = 3;

/// mpv reads a negative seek as "counted from the end", so going back stops at the start.
Duration back10(Duration p) => p < const Duration(seconds: 10) ? Duration.zero : p - const Duration(seconds: 10);

/// Keeps a player choice on this device and in the account.
Future<void> savePlayerPref(Api api, String k, Object v) async {
  final p = await SharedPreferences.getInstance();
  if (v is String) await p.setString(k, v);
  if (v is double) await p.setDouble(k, v);
  if (v is int) await p.setInt(k, v);
  if (v is bool) await p.setBool(k, v);
  // The account keeps it too (like the web player); Settings copies the account's values over this device's.
  try {
    await api.post('/api/me/prefs', {k: v is bool ? (v ? '1' : '0') : '$v'});
  } catch (_) {}
}

/// Plays through libmpv, which handles mkv/HEVC/HDR/ASS directly, so the server's direct URL is used.
/// With a quality below "Original" the server converts (HLS). Settings like the web player: quality, speed,
/// audio track, subtitles and their size, chapters, skip intro, next episode by itself, "still watching?".
class PlayerScreen extends StatefulWidget {
  /// "Zur Warteschlange": plays before anything else that would follow (kept while the app runs).
  static final List<Map<String, dynamic>> userQueue = [];
  /// The sleep timer, kept over the episodes that follow until it fires or the player closes:
  /// pause at [sleepAt], or stop at the end of the title ([sleepEnd]).
  static DateTime? sleepAt;
  static bool sleepEnd = false;
  /// The TV the titles play on (Chromecast), kept over the titles that follow until the player closes.
  static CastSession? tv;
  /// A test's stand-ins (libmpv does not run in `flutter test`): the player, made over a PlatformPlayer of the
  /// test's own, and [debugNoVideo] leaving out the picture and media_kit's controls (the app's own over it stay).
  @visibleForTesting
  static Player Function() makePlayer = Player.new;
  @visibleForTesting
  static bool debugNoVideo = false;
  final Api api;
  final Map<String, dynamic> item;
  final List<Map<String, dynamic>> queue; // what follows (a playlist, the rest of a season, ...)
  final int autoRun; // episodes in a row that played by themselves
  final String? together; // the code of a "Zusammen schauen" room: play, pause and jumps are shared
  /// "Was bisher geschah": {'until': ms, 'then': the episode}: plays [item] up to `until` without saving anything
  /// about it (no progress, no viewing), then the episode.
  final Map<String, dynamic>? catchUp;
  /// Watching an own channel (its id): no resume point, nothing marked watched, and after the title what is on
  /// then, from where it is ("Sender").
  final String? channel;

  /// In a channel's break: when this title begins. Until then the player counts down.
  final DateTime? airAt;
  const PlayerScreen({super.key, required this.api, required this.item, this.queue = const [], this.autoRun = 0, this.together, this.catchUp, this.channel, this.airAt});
  @override
  State<PlayerScreen> createState() => _PlayerScreenState();
}

const _iso3 = {'en': 'eng', 'de': 'deu', 'fr': 'fra', 'es': 'spa', 'it': 'ita', 'pt': 'por', 'nl': 'nld', 'sv': 'swe', 'da': 'dan', 'no': 'nor', 'fi': 'fin', 'pl': 'pol', 'ru': 'rus', 'tr': 'tur', 'ja': 'jpn', 'ko': 'kor', 'zh': 'zho'};

/// A track language (two or three letters, bibliographic or terminologic) against a two-letter preference.
bool _sameLang(String? track, String want) {
  final t = (track ?? '').toLowerCase();
  if (t.isEmpty) return false;
  final w = want.toLowerCase();
  return t == w || t == _iso3[w] || (w == 'de' && t == 'ger') || (w == 'fr' && t == 'fre') || (w == 'zh' && t == 'chi') || (w == 'nl' && t == 'dut');
}

/// The player's title as a logo with the rest after it ([rest], an episode's number and name); [full], all in
/// words, when the logo does not load.
class _LogoTitle extends StatefulWidget {
  final String url, name;
  final Map<String, String>? headers;
  final Widget? rest;
  final Widget full;
  final double height;
  const _LogoTitle({super.key, required this.url, required this.name, required this.headers, required this.rest, required this.full, required this.height});
  @override
  State<_LogoTitle> createState() => _LogoTitleState();
}

class _LogoTitleState extends State<_LogoTitle> {
  bool broken = false;
  late final ImageProvider image = NetworkImage(widget.url, headers: widget.headers);
  double ratio = 0; // width by height, once it is loaded
  ImageStream? stream;
  late final listener = ImageStreamListener((i, _) {
    final r = i.image.width / i.image.height;
    i.dispose();
    if (mounted && r != ratio) setState(() => ratio = r);
  }, onError: (_, _) {
    if (mounted) setState(() => broken = true);
  });

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (stream == null) (stream = image.resolve(createLocalImageConfiguration(context))).addListener(listener);
  }

  @override
  void dispose() {
    stream?.removeListener(listener);
    super.dispose();
  }

  // Logos cover about the same area whatever their shape: at the same height one in several lines looks tiny beside a wide one.
  // (On a phone the bar has no room for that.)
  double get height => ratio <= 0 || widget.height < 50 ? widget.height : min(widget.height, sqrt(widget.height * widget.height * 2 / ratio));

  @override
  Widget build(BuildContext context) => broken
      ? widget.full
      : LayoutBuilder(builder: (_, box) => Row(children: [
          ConstrainedBox(
            constraints: BoxConstraints(maxHeight: height, maxWidth: (box.maxWidth * .5).clamp(80, 320)),
            child: Image(image: image, height: height, fit: BoxFit.contain, alignment: Alignment.centerLeft, semanticLabel: widget.name, errorBuilder: (_, _, _) => const SizedBox.shrink()),
          ),
          if (widget.rest != null) Flexible(child: Padding(padding: const EdgeInsets.only(left: 10), child: widget.rest)),
        ]));
}

class _PlayerScreenState extends State<PlayerScreen> implements RemoteTarget {
  final player = PlayerScreen.makePlayer();
  late final VideoController controller = VideoController(player);
  final subs = <StreamSubscription>[];
  Timer? ticker, countdown, sleepTimer;
  double? sleepVol; // the volume before the sleep timer began to fade it out
  bool goingOn = false; // the next title replaces this player (the sleep timer stays)

  Map<String, dynamic> it = {};

  // media_kit builds its bars once, before the title is loaded, and a setState here does not reach them: what in them
  // depends on the title listens to this ([_live]).
  final _changes = ValueNotifier<int>(0);
  Widget _live(Widget Function() build) => ValueListenableBuilder<int>(valueListenable: _changes, builder: (_, _, _) => build());

  @override
  void setState(VoidCallback fn) {
    super.setState(fn);
    _changes.value++;
  }

  String? error;
  bool triedHls = false;
  bool checkingError = false; // an error came while playing; waiting to see whether playback goes on
  String get id => '${widget.item['ratingKey'] ?? widget.item['id']}';

  // Preferences (kept between videos).
  String quality = 'original';
  double speed = 1;
  int subSize = 100;
  bool autoNext = true;
  bool night = false; // night mode (see [applyNight])
  String subLang = '';
  String audioLang = '';
  bool subOff = false; // "None" chosen for its movie or show: no subtitles at the start
  int? audioIdx; // the file's audio track asked from the server (when the picture is converted)
  bool converted = false; // the server sends the picture converted: the app sees one audio track only
  bool restoredAudio = false;
  String subTicket = ''; // lets the subtitle tracks load: libmpv sends no sign-in header for them
  SubtitleTrack? pickedSub; // what was chosen here (the player's own state can lag behind or say "auto")
  // The chapter marks on the seek bar show like the bar itself: after the mouse moved, for three seconds.
  final ticksOn = ValueNotifier<bool>(false);
  Timer? ticksTimer;
  final hoverPos = ValueNotifier<Offset?>(null); // the mouse over the video (for the seek bar's time, chapter and still)

  void mouseMoved() {
    // Somebody is there: the sleep timer that is fading the sound out is switched off.
    if (sleepVol != null && PlayerScreen.sleepAt != null) {
      setSleep(null);
      tell(tr('Sleep timer off'));
    }
    if (!ticksOn.value) ticksOn.value = true;
    ticksTimer?.cancel();
    ticksTimer = Timer(const Duration(seconds: 3), () => ticksOn.value = false);
  }

  /// Over the seek bar: the time, the chapter's name and a still from the server, like the web app.
  Widget seekTip() {
    return Positioned.fill(
      child: IgnorePointer(
        child: ValueListenableBuilder<Offset?>(
          valueListenable: hoverPos,
          builder: (_, pos, _) => LayoutBuilder(builder: (_, box) {
            final total = player.state.duration.inMilliseconds;
            if (pos == null || total <= 0) return const SizedBox();
            final fromBottom = box.maxHeight - pos.dy;
            if (fromBottom < 52 || fromBottom > 96 || pos.dx < 16 || pos.dx > box.maxWidth - 16) return const SizedBox();
            final ms = ((pos.dx - 16) / (box.maxWidth - 32) * total).round().clamp(0, total);
            Map<String, dynamic>? chap;
            if (chapters.length > 1) {
              for (final c in chapters) {
                if (((c['start'] ?? 0) as num) <= ms) chap = c;
              }
            }
            final name = chap == null ? '' : ' · ${chap['title']}'.replaceFirstMapped(RegExp(r'Chapter (\d+)$'), (m) => tr('Chapter {m}', {'m': m[1]}));
            const w = 208.0;
            final left = (pos.dx - w / 2).clamp(8.0, box.maxWidth - w - 8);
            final step = ms ~/ 10000 * 10;
            return Stack(children: [
              Positioned(
                left: left,
                bottom: 100,
                width: w,
                child: DecoratedBox(
                  decoration: BoxDecoration(color: Colors.black87, borderRadius: BorderRadius.circular(6)),
                  child: Padding(
                    padding: const EdgeInsets.all(4),
                    child: Column(mainAxisSize: MainAxisSize.min, children: [
                      if (it['Media'] != null)
                        AspectRatio(
                          aspectRatio: 16 / 9,
                          child: Image.network(widget.api.abs('/library/parts/$id/frame?t=$step'), headers: widget.api.auth, fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => const SizedBox()),
                        ),
                      const SizedBox(height: 4),
                      Text('${fmtClock(ms)}$name', textAlign: TextAlign.center, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white, fontSize: 12)),
                    ]),
                  ),
                ),
              ),
            ]);
          }),
        ),
      ),
    );
  }

  // ---- The remote on a TV, as in Plex: ◀ / ▶ jump 10 s back / 30 s on; held down they scan at ×2, and
  // each further press goes ×4, ×8, ×16 (the other way slower, then backwards). The picture stands still
  // meanwhile with a still of where the scan is; OK (or play) goes on from there, Back returns to where it began.
  static const scanSpeeds = [-16, -8, -4, -2, 2, 4, 8, 16];
  /// Seconds of the video one second of scanning passes at ×1 (×2: 20 s a second, ×16: 2:40 a second).
  static const scanRate = 10;
  int scan = 0; // the speed, 0 when not scanning
  int scanMs = 0; // where the scan is
  bool scanPlaying = false; // the video played when the scan began
  bool keyHeld = false; // the arrow down now has repeated (a scan began, so letting go jumps not)
  bool keyDown = false; // ◀ / ▶ was pressed here (not on a button), so letting go jumps
  final tvFocus = FocusNode(skipTraversal: true), tvBar = FocusNode(); // the remote on the picture, on the controls' seek bar
  final cardFocus = FocusNode(); // on the "Up next" card's first button
  final tvOn = ValueNotifier<bool>(false); // the controls show (a TV)
  Timer? scanTimer, barTimer;
  final scanView = ValueNotifier<int>(0); // bumped when the bar below has something new to show
  bool barOn = false; // the bar shows after a jump, for a moment

  int get durMs {
    final d = player.state.duration.inMilliseconds;
    return d > 0 ? d : ((it['duration'] ?? 0) as num).toInt();
  }

  void showTv() {
    if (tvOn.value) return;
    barOn = false;
    scanView.value++;
    setState(() => tvOn.value = true); // (Back now hides them instead of leaving the player)
  }

  void hideTv() {
    if (!tvOn.value) return;
    tvFocus.requestFocus();
    setState(() => tvOn.value = false);
  }

  /// The "Up next" card came up: the remote goes to its first button.
  void tvCard() {
    if (!onTv) return;
    hideTv();
    // (The card itself comes with the next position, or the next frame.)
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && nextCard && cardFocus.context != null) cardFocus.requestFocus();
    });
  }

  /// What there is to skip now: the button's text and what it does.
  (String, VoidCallback)? skipNow() {
    final pos = player.state.position.inMilliseconds / 1000;
    VoidCallback to(double s) => () => player.seek(Duration(milliseconds: (s * 1000).round()));
    if (widget.catchUp != null) return (tr('Go on to the episode'), catchUpDone);
    if (intro != null && pos >= intro![0] && pos < intro![1]) return (tr('Skip intro'), to(intro![1]));
    if (recap != null && pos >= recap![0] && pos < recap![1]) return (tr('Skip recap'), to(recap![1]));
    if (next != null && credits.isNotEmpty && pos >= credits.first && !nextCard) return (tr('Next episode: {nextName}', {'nextName': nextName(next!)}), () => playNext());
    return null;
  }

  String chapterName(Map<String, dynamic> c) => '${c['title']}'.replaceFirstMapped(RegExp(r'^Chapter (\d+)$'), (m) => tr('Chapter {m}', {'m': m[1]}));

  /// An episode chosen from the row below the seek bar: this one is left where it is (not marked as watched).
  void playFrom(List<Map<String, dynamic>> list, int i) {
    countdown?.cancel();
    goingOn = true; // (the sleep timer stays)
    final n = list[i];
    PlayerScreen.userQueue.removeWhere((x) => '${x['ratingKey'] ?? x['id']}' == '${n['ratingKey'] ?? n['id']}');
    Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: n, queue: list.sublist(i + 1))));
  }

  /// The controls on a TV (see [TvControls]), and the circle while the video loads.
  Widget tvControls() => Stack(children: [
        Center(
          child: StreamBuilder<bool>(
            stream: player.stream.buffering,
            initialData: player.state.buffering,
            builder: (_, snap) => snap.data == true ? const CircularProgressIndicator(color: Colors.white) : const SizedBox.shrink(),
          ),
        ),
        Positioned.fill(
          child: ValueListenableBuilder<bool>(
            valueListenable: tvOn,
            builder: (_, on, _) => !on
                ? const SizedBox.shrink()
                // (With the position: what can be skipped and the chapter change while it plays.)
                : StreamBuilder<Duration>(stream: player.stream.position, builder: (_, _) => tvPanel()),
          ),
        ),
      ]);

  Widget tvPanel() {
    final ep = it['type'] == 'episode';
    final name = '${(ep ? it['grandparentTitle'] : it['title']) ?? it['title'] ?? widget.item['title'] ?? ''}';
    final text = Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 26, fontWeight: FontWeight.w600, color: Colors.white));
    final min = ((it['duration'] ?? 0) as num) ~/ 60000;
    final ms = player.state.position.inMilliseconds;
    final follow = widget.together != null || widget.catchUp != null || suggested || next == null ? const <Map<String, dynamic>>[] : [next!, ...queue.where((x) => x != next)];
    return TvControls(
      player: player,
      bar: tvBar,
      title: logoUrl.isEmpty
          ? text
          : ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 64, maxWidth: 320),
              child: Image.network(widget.api.img(logoUrl), headers: widget.api.auth, fit: BoxFit.contain, alignment: Alignment.centerLeft, semanticLabel: name, errorBuilder: (_, _, _) => text),
            ),
      info: [
        if (widget.catchUp != null) tr('Previously on ·').replaceAll('·', '').trim(),
        if (ep) 'S${it['parentIndex'] ?? 0}E${it['index'] ?? 0} · ${it['title']}' else if (it['year'] != null) '${it['year']}',
        if (min > 0) min < 60 ? tr('{m} min', {'m': min}) : tr('{m} h {m2} min', {'m': min ~/ 60, 'm2': min % 60}),
        if (method.isNotEmpty) {'direct': tr('Direct'), 'remux': tr('Remuxed'), 'transcode': tr('Converted')}[method] ?? method,
        if (tgNames.isNotEmpty) tgNames,
      ].join(' • '),
      skip: skipNow(),
      buttons: [
        if (hasSubs) TvButton(Icons.closed_caption_outlined, tr('Subtitles'), () => openMenu('subs')),
        TvButton(Icons.volume_up, tr('Audio track'), () => openMenu('audio')),
        TvButton(Icons.settings, tr('Settings'), () => openMenu()),
        if (lyrics.isNotEmpty) TvButton(lyricsOn ? Icons.lyrics : Icons.lyrics_outlined, tr('Lyrics'), () => setState(() => lyricsOn = !lyricsOn)),
        if (next != null) TvButton(Icons.skip_next, tr('Next episode'), () => playNext()),
      ],
      marks: [for (final c in chapters.skip(1)) ((c['start'] ?? 0) as num).toInt()],
      rows: [
        if (chapters.length > 1)
          TvCards(tr('Chapters'), now: chapters.lastIndexWhere((c) => ((c['start'] ?? 0) as num) <= ms), [
            for (final c in chapters)
              TvCard(
                image: widget.api.img(c['thumb']),
                title: chapterName(c),
                sub: fmtClock((c['start'] ?? 0) as num),
                onTap: () => player.seek(Duration(milliseconds: ((c['start'] ?? 0) as num).toInt())),
              ),
          ]),
        if (follow.isNotEmpty)
          TvCards(tr('Up next'), [
            for (final (i, n) in follow.indexed)
              TvCard(
                image: widget.api.img(n['thumb']),
                title: nextName(n),
                sub: n['type'] == 'episode' ? '${n['grandparentTitle'] ?? ''}' : '${n['year'] ?? ''}',
                onTap: () => playFrom(follow, i),
              ),
          ]),
      ],
      headers: widget.api.auth,
      onHide: hideTv,
    );
  }

  void startScan(int speed) {
    hideTv(); // (the scan shows its own bar, with a still)
    scanMs = posMs;
    scanPlaying = player.state.playing;
    player.pause();
    scan = speed;
    scanTimer?.cancel();
    scanTimer = Timer.periodic(const Duration(milliseconds: 100), (_) {
      final end = durMs > 0 ? durMs - 1000 : scanMs;
      scanMs = (scanMs + scan * scanRate * 100).clamp(0, end < 0 ? 0 : end);
      scanView.value++;
    });
    setState(() {}); // Back now ends the scan instead of the player
  }

  void stepScan(int dir) {
    final i = (scanSpeeds.indexOf(scan) + dir).clamp(0, scanSpeeds.length - 1);
    scan = scanSpeeds[i];
    scanView.value++;
  }

  /// Ends the scan: `go` plays on where it got to, else from where it began.
  void endScan(bool go) {
    scanTimer?.cancel();
    scan = 0;
    if (go) {
      player.seek(Duration(milliseconds: scanMs));
      player.play();
    } else if (scanPlaying) {
      player.play();
    }
    showBar();
    setState(() {});
  }

  void showBar() {
    if (tvOn.value) return; // (the controls have a bar of their own)
    barOn = true;
    scanView.value++;
    barTimer?.cancel();
    barTimer = Timer(const Duration(seconds: 3), () {
      barOn = false;
      scanView.value++;
    });
  }

  KeyEventResult tvKey(FocusNode _, KeyEvent e) {
    final k = e.logicalKey;
    final right = k == LogicalKeyboardKey.arrowRight;
    final left = k == LogicalKeyboardKey.arrowLeft;
    final ff = k == LogicalKeyboardKey.mediaFastForward;
    final rew = k == LogicalKeyboardKey.mediaRewind;
    final ok = isOkKey(k);
    final play = k == LogicalKeyboardKey.mediaPlayPause || k == LogicalKeyboardKey.mediaPlay;
    final pause = k == LogicalKeyboardKey.mediaPause;
    if (scan != 0) {
      if (e is KeyDownEvent) {
        if (right || ff) stepScan(1);
        if (left || rew) stepScan(-1);
        if (ok || play) endScan(true);
      }
      return right || left || ff || rew || ok || play ? KeyEventResult.handled : KeyEventResult.ignored;
    }
    if (ff || rew) {
      if (e is KeyDownEvent) startScan(ff ? 2 : -2);
      return KeyEventResult.handled;
    }
    // On the picture itself or the controls' seek bar; a button or a card takes its keys as anywhere else.
    final here = tvFocus.hasPrimaryFocus || tvBar.hasPrimaryFocus;
    if (here && nextCard && (right || left || ok || k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown)) {
      if (e is KeyDownEvent) cardFocus.requestFocus();
      return KeyEventResult.handled;
    }
    if (here && !tvOn.value && (ok || k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown)) {
      final pre = prerollEnd;
      if (pre != null && !ok) return KeyEventResult.ignored; // (to its buttons)
      if (e is KeyDownEvent) {
        // OK is the skip button's while it shows.
        final skip = ok && skipOn() && widget.catchUp == null ? skipNow() : null;
        if (pre != null) {
          if (!pre.isCompleted) pre.complete(true);
        } else if (skip != null) {
          skip.$2();
        } else {
          showTv();
        }
      }
      return KeyEventResult.handled;
    }
    if (here && (right || left)) {
      if (e is KeyDownEvent) {
        keyHeld = false;
        keyDown = true;
      } else if (e is KeyRepeatEvent && keyDown && !keyHeld) {
        keyHeld = true;
        startScan(right ? 2 : -2);
      } else if (e is KeyUpEvent && keyDown && !keyHeld) {
        keyDown = false;
        player.seek(right ? player.state.position + const Duration(seconds: 30) : back10(player.state.position));
        showBar();
      }
      return KeyEventResult.handled;
    }
    if ((play || pause) && e is KeyDownEvent) {
      // (⏯ switches; a key for play only or pause only, as Alexa may send, does just that.)
      k == LogicalKeyboardKey.mediaPlay ? player.play() : pause ? player.pause() : player.playOrPause();
      showBar();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  /// The bar while scanning (and for a moment after a jump): a still of the place, its time and the speed.
  Widget scanBar() {
    return Positioned(
      left: 32,
      right: 32,
      bottom: 24,
      child: IgnorePointer(
        child: ValueListenableBuilder<int>(
          valueListenable: scanView,
          builder: (_, _, _) {
            if (scan == 0 && !barOn) return const SizedBox();
            final total = durMs;
            final ms = scan != 0 ? scanMs : player.state.position.inMilliseconds;
            // Fewer stills the faster it goes.
            final step = ms ~/ (10000 * (scan.abs() ~/ 2).clamp(1, 8)) * (10 * (scan.abs() ~/ 2).clamp(1, 8));
            return Column(mainAxisSize: MainAxisSize.min, children: [
              if (scan != 0 && it['Media'] != null)
                Container(
                  width: 320,
                  padding: const EdgeInsets.all(4),
                  decoration: BoxDecoration(color: Colors.black87, borderRadius: BorderRadius.circular(6)),
                  child: AspectRatio(
                    aspectRatio: 16 / 9,
                    child: Image.network(widget.api.abs('/library/parts/$id/frame?t=$step'), headers: widget.api.auth, fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => const SizedBox()),
                  ),
                ),
              const SizedBox(height: 12),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
                decoration: BoxDecoration(color: Colors.black87, borderRadius: BorderRadius.circular(8)),
                child: Row(children: [
                  if (scan != 0) ...[
                    Icon(scan > 0 ? Icons.fast_forward : Icons.fast_rewind, color: Colors.white),
                    Text(' ×${scan.abs()}', style: const TextStyle(color: Colors.white, fontSize: 18, fontWeight: FontWeight.bold)),
                    const SizedBox(width: 16),
                  ] else ...[
                    Icon(player.state.playing ? Icons.play_arrow : Icons.pause, color: Colors.white),
                    const SizedBox(width: 16),
                  ],
                  Text(fmtClock(ms), style: const TextStyle(color: Colors.white, fontSize: 16)),
                  const SizedBox(width: 12),
                  Expanded(child: LinearProgressIndicator(value: total > 0 ? (ms / total).clamp(0, 1) : 0, minHeight: 4, backgroundColor: Colors.white24)),
                  const SizedBox(width: 12),
                  Text('-${fmtClock((total - ms).clamp(0, total))}', style: const TextStyle(color: Colors.white70, fontSize: 16)),
                ]),
              ),
            ]);
          },
        ),
      ),
    );
  }

  /// Thin marks on the seek bar at the start of each chapter (the first one is the start).
  Widget chapterTicks() {
    return Positioned(
      left: 16,
      right: 16,
      bottom: 56 + 18 - 7,
      height: 14,
      child: IgnorePointer(
        child: ValueListenableBuilder<bool>(
          valueListenable: ticksOn,
          builder: (_, on, _) => AnimatedOpacity(
            opacity: on ? 1 : 0,
            duration: const Duration(milliseconds: 150),
            child: StreamBuilder<Duration>(
              stream: player.stream.duration,
              builder: (_, snap) {
                final total = (snap.data ?? player.state.duration).inMilliseconds;
                if (total <= 0 || chapters.length < 2) return const SizedBox();
                return LayoutBuilder(
                  builder: (_, box) => Stack(children: [
                    for (final c in chapters.skip(1))
                      Positioned(
                        left: (box.maxWidth * (((c['start'] ?? 0) as num) / total).clamp(0.0, 1.0)) - 1,
                        top: 0,
                        bottom: 0,
                        width: 3,
                        child: const DecoratedBox(decoration: BoxDecoration(color: Colors.white, boxShadow: [BoxShadow(color: Colors.black87, blurRadius: 2)])),
                      ),
                  ]),
                );
              },
            ),
          ),
        ),
      ),
    );
  }

  List<Map<String, dynamic>> externalSubs = []; // subtitle files next to the video
  List<Map<String, dynamic>> embeddedSubs = []; // those in the file, in its order, as the server knows them
  List<Map<String, dynamic>> chapters = [];

  // Settings -> Extras -> pre-roll: a short video before a movie that starts from the beginning.
  Completer<bool>? prerollEnd; // completes with true to skip all of them
  bool prerollSeveral = false;

  Future<void> playPreroll() async {
    List urls;
    try {
      final r = await widget.api.get('/api/preroll');
      urls = (r is Map ? r['urls'] as List? : null) ?? const [];
    } catch (_) {
      return;
    }
    prerollSeveral = urls.length > 1;
    for (final u in urls) {
      if (!mounted) return;
      final end = Completer<bool>();
      prerollEnd = end;
      setState(() {});
      final done = player.stream.completed.listen((c) {
        if (c && !end.isCompleted) end.complete(false);
      });
      final err = player.stream.error.listen((e) {
        if (e.isNotEmpty && !end.isCompleted) end.complete(false);
      });
      try {
        await player.open(Media(widget.api.abs('$u'), httpHeaders: widget.api.auth));
        if (await end.future) break;
      } catch (_) {
        // a pre-roll that does not play is skipped
      } finally {
        await done.cancel();
        await err.cancel();
      }
    }
    prerollEnd = null;
    if (mounted) setState(() {});
  }

  Widget prerollButtons() {
    final end = prerollEnd;
    if (end == null) return const SizedBox.shrink();
    return Positioned(
      right: 24,
      bottom: 110,
      child: Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
        if (prerollSeveral) FilledButton.tonal(onPressed: () => end.isCompleted ? null : end.complete(false), child: Text(tr('Next video'))),
        const SizedBox(height: 8),
        FilledButton(onPressed: () => end.isCompleted ? null : end.complete(true), child: Text(prerollSeveral ? tr('Skip all') : tr('Skip'))),
      ]),
    );
  }

  // The words of a song: lines that follow the music (.lrc, with times) or plain text.
  List<Map<String, dynamic>> lyrics = [];
  bool lyricsSynced = false, lyricsOn = true;
  final lyricScroll = ScrollController();

  void loadLyrics() {
    if (it['type'] != 'track') return;
    widget.api.get('/library/metadata/$id/lyrics').then((l) {
      final lines = ((l is Map ? l['lines'] : null) as List?) ?? const [];
      if (!mounted || lines.isEmpty) return;
      setState(() {
        lyrics = [for (final x in lines) Map<String, dynamic>.from(x)];
        lyricsSynced = l['synced'] == true;
      });
    }).catchError((_) {}); // a song without words
  }

  Widget lyricsPanel() {
    if (lyrics.isEmpty || !lyricsOn) return const SizedBox.shrink();
    return Positioned(
      top: 40,
      bottom: 110,
      right: 16,
      width: 380,
      child: DecoratedBox(
          decoration: BoxDecoration(color: Colors.black54, borderRadius: BorderRadius.circular(8)),
          child: StreamBuilder<Duration>(
            stream: player.stream.position,
            builder: (_, snap) {
              final now = (snap.data ?? player.state.position).inMilliseconds;
              var cur = -1;
              if (lyricsSynced) {
                for (var i = 0; i < lyrics.length; i++) {
                  if (((lyrics[i]['t'] ?? 0) as num) <= now) cur = i;
                }
                if (cur >= 0 && lyricScroll.hasClients) {
                  final target = (cur * 34.0 - 100).clamp(0.0, lyricScroll.position.maxScrollExtent);
                  if ((lyricScroll.offset - target).abs() > 30) lyricScroll.animateTo(target, duration: const Duration(milliseconds: 300), curve: Curves.easeOut);
                }
              }
              return ListView.builder(
                controller: lyricScroll,
                padding: const EdgeInsets.all(12),
                itemExtent: lyricsSynced ? 34 : null,
                itemCount: lyrics.length,
                itemBuilder: (_, i) {
                  final x = lyrics[i];
                  final text = '${x['text'] ?? ''}';
                  return InkWell(
                    onTap: lyricsSynced && x['t'] != null ? () => player.seek(Duration(milliseconds: (x['t'] as num).toInt())) : null,
                    child: Text(text.isEmpty ? ' ' : text, style: TextStyle(fontSize: 16, color: !lyricsSynced || i == cur ? Colors.white : Colors.white54, fontWeight: i == cur ? FontWeight.w700 : FontWeight.normal)),
                  );
                },
              );
            },
          ),
        ),
    );
  }
  List<double> credits = []; // seconds
  List<double>? intro; // start, end in seconds
  List<double>? recap; // the same for "Previously on"
  Map<String, dynamic>? next;
  bool suggested = false; // the next film of a series: offered at the end, not started by itself
  late List<Map<String, dynamic>> queue = [...widget.queue];
  bool nextCard = false, stillWatching = false;
  int left = 0;
  bool restoredSub = false, ended = false;
  String method = '';

  // ---- Chromecast: the TV plays, and this screen becomes its remote control (see cast.dart). As in the
  // web app the TV fetches the file as it is, or the converted MP4 stream from the seek point on.

  CastSession? get tv => PlayerScreen.tv;
  int tvBase = 0; // ms: where the TV's converted stream starts in the title (0: the file as it is)
  bool tvDirect = false;
  List<Map<String, dynamic>> tvSubs = []; // the text subtitles the TV can show
  int? tvSub; // the one it shows (an index in [tvSubs])
  double? tvDrag; // the seek bar while it is dragged (ms)
  Timer? tvTicker;
  VoidCallback? tvListen, tvFinished;
  static String? _lanBase;
  static const _pictureSubs = ['pgs', 'dvd_sub', 'dvb_sub', 'xsub', 'vobsub', 'hdmv'];

  /// Where the title is now, on the TV or here (ms).
  int get posMs => tv != null ? tvBase + (tv!.state.value.position * 1000).round() : player.state.position.inMilliseconds;
  bool get isPlaying => tv != null ? tv!.state.value.playing || tv!.state.value.buffering : player.state.playing;
  bool get canCast => widget.together == null && widget.catchUp == null && it['type'] != 'track';

  /// The address the TV reaches the server at: the app's own, unless that is this computer (localhost).
  String tvAddress(String pathOrUrl) {
    final u = widget.api.abs(pathOrUrl), b = widget.api.base;
    final host = Uri.tryParse(b)?.host ?? '';
    final local = host == 'localhost' || host.startsWith('127.') || host == '::1';
    return local && _lanBase != null && u.startsWith(b) ? _lanBase! + u.substring(b.length) : u;
  }

  String subName(Map x) {
    final parts = [for (final k in ['language', 'title']) if ('${x[k] ?? ''}'.isNotEmpty) '${x[k]}'];
    return parts.isEmpty ? tr('Subtitles') : parts.join(' · ');
  }

  /// The cast button: the TVs found on the home network; while one plays, also "Stop casting".
  Future<void> pickTv() async {
    final pick = await showDialog<Object>(
      context: context,
      builder: (c) => AlertDialog(
        title: Text(tr('Play on a TV (Chromecast)')),
        content: SizedBox(
          width: 360,
          child: ValueListenableBuilder<List<CastDevice>>(
            valueListenable: CastFinder.devices,
            builder: (_, list, _) => list.isEmpty
                ? Row(children: [const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)), const SizedBox(width: 16), Expanded(child: Text(tr('Looking for Chromecasts on the home network …')))])
                : Column(mainAxisSize: MainAxisSize.min, children: [
                    for (final d in list)
                      ListTile(
                        leading: const Icon(Icons.tv),
                        title: Text(d.name),
                        trailing: tv?.device.id == d.id ? const Icon(Icons.check) : null,
                        onTap: () => Navigator.pop(c, d),
                      ),
                  ]),
          ),
        ),
        actions: [
          if (tv != null) TextButton(onPressed: () => Navigator.pop(c, 'stop'), child: Text(tr('Stop casting'))),
          TextButton(onPressed: () => Navigator.pop(c), child: Text(tr('Cancel'))),
        ],
      ),
    );
    if (!mounted) return;
    if (pick == 'stop') return stopCasting();
    if (pick is CastDevice && pick.id != tv?.device.id) await castTo(pick);
  }

  Future<void> castTo(CastDevice d) async {
    final at = posMs;
    tell(tr('Connecting to {device} …', {'device': d.name}));
    if (_lanBase == null) {
      try {
        final lan = '${(await widget.api.status())['lan_url'] ?? ''}';
        if (lan.isNotEmpty) _lanBase = lan.replaceFirst(RegExp(r'/$'), '');
      } catch (_) {}
    }
    final CastSession s;
    try {
      s = await CastSession.connect(d);
    } catch (e) {
      debugPrint('cast: $e');
      tell(tr('{device} does not answer.', {'device': d.name}));
      return;
    }
    if (!mounted) return s.stop();
    final old = tv;
    detachTv();
    old?.stop();
    PlayerScreen.tv = s;
    await player.pause();
    await player.stop();
    attachTv();
    await loadTv(at);
  }

  /// Follows the TV: its end, its errors, losing it (then the title goes on here), pause and play.
  void attachTv() {
    final s = tv!;
    s.onFinished = tvFinished = () {
      if (mounted) finished();
    };
    s.onFailed = () => tell(tr('The TV could not play this video.'));
    s.onClosed = () {
      if (!mounted || PlayerScreen.tv != s) return;
      final at = tvBase + (s.state.value.position * 1000).round();
      detachTv();
      PlayerScreen.tv = null;
      tell(tr('The TV stopped; the title goes on here.'));
      load(at);
    };
    var last = '';
    tvListen = () {
      final p = s.state.value.player;
      if (p != last && (p == 'PLAYING' || p == 'PAUSED')) {
        last = p;
        report(p == 'PLAYING' ? 'playing' : 'paused');
      }
    };
    s.state.addListener(tvListen!);
    tvTicker?.cancel();
    tvTicker = Timer.periodic(const Duration(milliseconds: 500), (_) {
      if (mounted) setState(() {});
    });
    // The text subtitles, the one chosen in the language the person likes.
    final media = (it['Media'] as List?)?.isNotEmpty ?? false ? Map<String, dynamic>.from((it['Media'] as List).first) : <String, dynamic>{};
    tvSubs = [
      for (final x in (media['subtitles'] as List? ?? const []))
        if (x is Map && x['key'] != null && !_pictureSubs.any((k) => '${x['codec'] ?? ''}'.toLowerCase().contains(k))) Map<String, dynamic>.from(x),
    ];
    if (tvSub == null && subLang.isNotEmpty) {
      final i = tvSubs.indexWhere((x) => _sameLang('${x['language'] ?? ''}', subLang) && x['forced'] != true);
      if (i >= 0) tvSub = i;
    }
    if (mounted) setState(() {});
  }

  void detachTv() {
    final s = tv;
    tvTicker?.cancel();
    tvTicker = null;
    if (s != null && tvListen != null) s.state.removeListener(tvListen!);
    tvListen = null;
    // Only when they are still this screen's: the next title's player may have taken the TV over already.
    if (s != null && identical(s.onFinished, tvFinished)) s.onFinished = s.onFailed = s.onClosed = null;
    tvFinished = null;
  }

  /// Sends the title to the TV from [atMs].
  Future<void> loadTv(int atMs) async {
    final s = tv;
    if (s == null) return;
    final media = (it['Media'] as List?)?.isNotEmpty ?? false ? Map<String, dynamic>.from((it['Media'] as List).first) : <String, dynamic>{};
    // A Chromecast plays H.264 up to 1080p for sure.
    var q = quality;
    if (q == 'original' && ((media['height'] ?? 0) as num) > 1080) q = '1080p-20';
    var at = atMs / 1000;
    final audio = audioIdx == null ? '' : '&audio=$audioIdx';
    try {
      final d = Map<String, dynamic>.from(await widget.api.get('/library/metadata/$id/decision?quality=$q&offset=${at.toStringAsFixed(3)}$audio'));
      var m = '${d['method'] ?? ''}';
      if (audioIdx != null && m == 'direct') m = 'remux';
      final tk = await widget.api.itemTicket(id);
      if (!mounted || tv != s) return;
      // A repackaged stream starts at the key frame before `at` (the server says where), a converted one at `at`.
      final start = d['start'];
      if (m == 'remux' && start is num && start <= at) at = start.toDouble();
      tvDirect = m == 'direct';
      method = m;
      tvBase = tvDirect ? 0 : (at * 1000).round();
      final path = tvDirect ? '/library/parts/$id/file' : '/video/transcode/$id/stream.mp4?quality=$q&offset=${at.toStringAsFixed(3)}$audio';
      final url = '${tvAddress(path)}${path.contains('?') ? '&' : '?'}ticket=${Uri.encodeQueryComponent(tk)}'
          '&X-Plex-Product=Chromecast&X-Plex-Device-Name=${Uri.encodeQueryComponent(s.device.name)}';
      final thumb = '${(it['type'] == 'episode' ? it['grandparentThumb'] : null) ?? it['thumb'] ?? ''}';
      String? image;
      if (thumb.isNotEmpty) {
        try {
          image = tvAddress(await widget.api.ticketLink(thumb));
        } catch (_) {}
      }
      final si = tvSub;
      final sub = si != null && si < tvSubs.length
          ? CastSubtitle(
              url: tvAddress(widget.api.subtitleUrl('${tvSubs[si]['key']}', tk, extra: tvDirect ? '' : 'from=${at.toStringAsFixed(1)}')),
              name: subName(tvSubs[si]),
              language: '${tvSubs[si]['language'] ?? 'und'}',
              scale: subSize / 100,
            )
          : null;
      final episode = it['type'] == 'episode';
      final ok = await s.load(
        url: url,
        contentType: tvDirect && '${media['container'] ?? ''}'.toLowerCase() == 'webm' ? 'video/webm' : 'video/mp4',
        title: episode ? '${it['grandparentTitle'] ?? ''} · ${nextName(it)}' : '${it['title'] ?? ''}',
        subtitle: episode ? '' : '${it['year'] ?? ''}',
        image: image,
        startS: tvDirect ? at : 0,
        sub: sub,
      );
      if (!mounted) return;
      if (ok) {
        report('playing');
      } else if (!s.closed) {
        tell(tr('The TV could not play this video.'));
      }
      setState(() {});
    } catch (e) {
      tell(errorText(e));
    }
  }

  /// A jump on the TV: in the file it seeks; a converted stream is asked for again from there.
  void tvSeek(int ms) {
    final dur = ((it['duration'] ?? 0) as num).toInt();
    ms = ms.clamp(0, dur > 0 ? dur - 1000 : ms);
    if (tvDirect) {
      tv?.seek(ms / 1000);
    } else {
      loadTv(ms);
    }
    setState(() {});
  }

  void tvToggle() {
    final s = tv;
    if (s == null) return;
    s.state.value.playing ? s.pause() : s.play();
  }

  /// Back from the TV to this screen, at the same place.
  Future<void> stopCasting() async {
    final s = tv;
    if (s == null) return;
    final at = posMs;
    detachTv();
    PlayerScreen.tv = null;
    s.stop();
    setState(() {});
    await load(at);
  }

  /// While the TV plays: what plays where, the seek bar, play / pause, jumps, the volume, subtitles.
  Widget tvRemote() {
    final s = tv!;
    final st = s.state.value;
    final dur = ((it['duration'] ?? 0) as num).toInt();
    final pos = posMs.clamp(0, dur > 0 ? dur : 1 << 31);
    final art = widget.api.img('/library/metadata/${it['grandparentRatingKey'] ?? id}/art');
    final title = it['type'] == 'episode' ? '${it['grandparentTitle'] ?? ''} · ${nextName(it)}' : '${it['title'] ?? ''}';
    const white = Colors.white;
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.space): tvToggle,
        const SingleActivator(LogicalKeyboardKey.arrowLeft): () => tvSeek(pos - 10000),
        const SingleActivator(LogicalKeyboardKey.arrowRight): () => tvSeek(pos + 30000),
        const SingleActivator(LogicalKeyboardKey.escape): () => Navigator.maybePop(context),
      },
      child: Focus(
        autofocus: true,
        child: Stack(fit: StackFit.expand, children: [
          Opacity(opacity: .25, child: Image.network(art, headers: widget.api.auth, fit: BoxFit.cover, cacheWidth: 1280, errorBuilder: (_, _, _) => const SizedBox.shrink())),
          SafeArea(
            child: Column(children: [
              Row(children: [
                IconButton(tooltip: tr('Back'), icon: const Icon(Icons.arrow_back, color: white), onPressed: () => Navigator.maybePop(context)),
                Expanded(child: _titleBar(title)),
                IconButton(tooltip: tr('Play on a TV (Chromecast)'), icon: const Icon(Icons.cast_connected, color: white), onPressed: pickTv),
              ]),
              Expanded(
                child: Center(
                  child: Column(mainAxisSize: MainAxisSize.min, children: [
                    const Icon(Icons.cast_connected, size: 64, color: Colors.white70),
                    const SizedBox(height: 12),
                    Text(tr('Playing on {device}', {'device': s.device.name}), style: Theme.of(context).textTheme.titleLarge?.copyWith(color: white)),
                    if (st.buffering) const Padding(padding: EdgeInsets.only(top: 16), child: SizedBox(width: 24, height: 24, child: CircularProgressIndicator(strokeWidth: 2))),
                  ]),
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                child: Column(children: [
                  Row(children: [
                    Text(fmtClock(tvDrag ?? pos), style: const TextStyle(color: white)),
                    Expanded(
                      child: Slider(
                        value: (tvDrag ?? pos.toDouble()).clamp(0, dur > 0 ? dur.toDouble() : 1),
                        max: dur > 0 ? dur.toDouble() : 1,
                        onChanged: dur > 0 ? (v) => setState(() => tvDrag = v) : null,
                        onChangeEnd: (v) {
                          tvDrag = null;
                          tvSeek(v.round());
                        },
                      ),
                    ),
                    Text(fmtClock(dur), style: const TextStyle(color: white)),
                  ]),
                  Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                    IconButton(tooltip: '-10 s', iconSize: 36, color: white, icon: const Icon(Icons.replay_10), onPressed: () => tvSeek(pos - 10000)),
                    const SizedBox(width: 16),
                    IconButton.filled(iconSize: 48, icon: Icon(st.playing ? Icons.pause : Icons.play_arrow), onPressed: tvToggle),
                    const SizedBox(width: 16),
                    IconButton(tooltip: '+30 s', iconSize: 36, color: white, icon: const Icon(Icons.forward_30), onPressed: () => tvSeek(pos + 30000)),
                    if (next != null) ...[const SizedBox(width: 16), IconButton(tooltip: tr('Next episode'), iconSize: 36, color: white, icon: const Icon(Icons.skip_next), onPressed: () => playNext())],
                  ]),
                  const SizedBox(height: 8),
                  Wrap(alignment: WrapAlignment.spaceBetween, crossAxisAlignment: WrapCrossAlignment.center, spacing: 12, children: [
                    Row(mainAxisSize: MainAxisSize.min, children: [
                      IconButton(color: white, icon: Icon(st.muted || st.volume == 0 ? Icons.volume_off : Icons.volume_up), onPressed: () => s.setMuted(!st.muted)),
                      SizedBox(width: 160, child: Slider(value: st.volume.clamp(0, 1), onChanged: s.setVolume)),
                    ]),
                    Row(mainAxisSize: MainAxisSize.min, children: [
                      if (tvSubs.isNotEmpty)
                        PopupMenuButton<int>(
                          tooltip: tr('Subtitles'),
                          icon: Icon(tvSub == null ? Icons.closed_caption_off_outlined : Icons.closed_caption, color: white),
                          onSelected: (i) {
                            tvSub = i < 0 ? null : i;
                            loadTv(posMs);
                          },
                          itemBuilder: (_) => [
                            CheckedPopupMenuItem(value: -1, checked: tvSub == null, child: Text(tr('Off'))),
                            for (var i = 0; i < tvSubs.length; i++) CheckedPopupMenuItem(value: i, checked: tvSub == i, child: Text(subName(tvSubs[i]))),
                          ],
                        ),
                      TextButton.icon(style: TextButton.styleFrom(foregroundColor: white), icon: const Icon(Icons.close), label: Text(tr('Stop casting')), onPressed: stopCasting),
                    ]),
                  ]),
                ]),
              ),
            ]),
          ),
          if (nextCard && next != null) Positioned(right: 24, bottom: 170, child: _nextCard()),
        ]),
      ),
    );
  }

  // ---- Zusammen schauen: everyone in the room plays the same thing at the same place.
  Timer? tgTimer;
  int tgSeq = 0;
  DateTime tgQuiet = DateTime.now(); // changes before this are ours following the room, not told to the others
  dynamic tgMe;
  String tgNames = '';
  bool tgSwitching = false; // moving to another video of the room: do not leave it
  int tgFails = 0; // polls in a row that failed (a short Wi-Fi drop must not end the room)
  int tgLastPos = 0;
  DateTime tgLastAt = DateTime.now();

  Future<void> tgStart() async {
    final code = widget.together!;
    try {
      final me = await widget.api.get('/api/me');
      tgMe = me is Map ? me['id'] : null;
      final st = await widget.api.get('/api/together/$code');
      tgSeq = (st['seq'] as num).toInt();
      tgQuiet = DateTime.now().add(const Duration(seconds: 3));
      tgDraw(st);
      if (st['paused'] == true) await player.pause();
    } catch (e) {
      if (mounted) setState(() => error = '$e');
      return;
    }
    subs.add(player.stream.playing.listen((_) => tgSend()));
    tgLastPos = player.state.position.inMilliseconds;
    tgLastAt = DateTime.now();
    tgTimer = Timer.periodic(const Duration(seconds: 2), (_) => tgPoll());
  }

  void tgDraw(dynamic st) {
    final others = [for (final m in (st['members'] as List? ?? const [])) if (m['id'] != tgMe) '${m['name']}'];
    final text = others.isEmpty ? tr('together (waiting for others)') : tr('together with {others}', {'others': others.join(', ')});
    if (text != tgNames && mounted) {
      final first = tgNames.isEmpty;
      setState(() => tgNames = text);
      if (!first) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(tr('Watching together: {others}', {'others': others.isEmpty ? tr('alone') : others.join(', ')}))));
    }
  }

  Future<void> tgSend({Map<String, dynamic> extra = const {}}) async {
    final code = widget.together;
    if (code == null || !mounted || DateTime.now().isBefore(tgQuiet)) return;
    try {
      final st = await widget.api.post('/api/together/$code', {'position': player.state.position.inMilliseconds, 'paused': !player.state.playing, ...extra});
      if (st is Map && st['seq'] is num) tgSeq = tgSeq > (st['seq'] as num).toInt() ? tgSeq : (st['seq'] as num).toInt();
    } catch (_) {}
  }

  Future<void> tgPoll() async {
    final code = widget.together;
    if (code == null || !mounted || tgSwitching) return;
    // A jump made here (the seek bar, the arrow keys) is told to the others.
    final pos = player.state.position.inMilliseconds;
    final expected = tgLastPos + (player.state.playing ? DateTime.now().difference(tgLastAt).inMilliseconds : 0);
    tgLastPos = pos;
    tgLastAt = DateTime.now();
    if ((pos - expected).abs() > 3000) tgSend();
    dynamic st;
    try {
      st = await widget.api.get('/api/together/$code');
      tgFails = 0;
    } catch (e) {
      if (++tgFails < 3) return;
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('$e')));
        Navigator.maybePop(context);
      }
      return;
    }
    if (!mounted) return;
    tgDraw(st);
    final seq = (st['seq'] as num).toInt();
    if (seq <= tgSeq) return;
    tgSeq = seq;
    tgQuiet = DateTime.now().add(const Duration(seconds: 2));
    if ('${st['item']}' != id) {
      tgSwitching = true;
      ended = true;
      Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: {'id': st['item'], 'ratingKey': '${st['item']}', 'viewOffset': st['position']}, together: code)));
      return;
    }
    final want = (st['position'] as num).toInt();
    if ((player.state.position.inMilliseconds - want).abs() > 2000) {
      await player.seek(Duration(milliseconds: want));
      tgLastPos = want;
      tgLastAt = DateTime.now();
    }
    if (st['paused'] == true && player.state.playing) await player.pause();
    if (st['paused'] != true && !player.state.playing) await player.play();
  }

  bool _themeOff = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // A title page's theme music fades out as the video starts.
    if (!_themeOff) {
      _themeOff = true;
      ThemeMusic.instance.player(ModalRoute.of(context));
    }
  }

  @override
  void initState() {
    super.initState();
    if (widget.together == null) CastFinder.start();
    start();
    // Picture in picture: the button where the device has it (Pip.supported); on Android, while a video plays,
    // leaving the app goes to the small window, and closing that pauses.
    Pip.available();
    Pip.onClosed = _pipClosed;
    subs.add(player.stream.playing.listen((on) => Pip.auto(on && tv == null, w: player.state.width ?? 16, h: player.state.height ?? 9)));
    // Android: the app left without the small window, or the device gone to sleep (the TV switched off):
    // the player pauses instead of playing on unseen (and marking the rest as watched). Not while a TV plays it.
    if (!kIsWeb && defaultTargetPlatform == TargetPlatform.android) {
      life = AppLifecycleListener(onHide: () {
        if (!Pip.active.value && tv == null) player.pause();
      });
    }
  }

  AppLifecycleListener? life;

  /// The small window's ✕ (Windows, macOS): the window back as it was, and the player closes.
  Future<void> closePip() async {
    await Pip.leave();
    if (mounted) Navigator.maybePop(context);
  }

  void _pipClosed() => player.pause();
  Future<void> enterPip() async {
    if (Pip.active.value) return Pip.leave();
    if (isFullscreen(context)) await exitFullscreen(context);
    if (!await Pip.enter(w: player.state.width ?? 16, h: player.state.height ?? 9)) tell(tr('Picture in picture is not available here'));
  }

  Future<void> loadPrefs() async {
    final p = await SharedPreferences.getInstance();
    quality = qualityKey(p.getString('quality'));
    speed = p.getDouble('speed') ?? 1;
    subSize = subSizeKey(p.getInt('subSize'));
    autoNext = p.getBool('autoNext') ?? true;
    subLang = p.getString('subLang') ?? '';
    audioLang = p.getString('audioLang') ?? '';
    night = p.getBool('nightMode') ?? false;
  }

  Future<void> savePref(String k, Object v) => savePlayerPref(widget.api, k, v);

  Future<void> start() async {
    try {
      await loadPrefs();
      // A title kept on this device ("On the go") also plays when the server does not answer.
      Map<String, dynamic> full;
      try {
        full = await widget.api.item(id);
      } catch (e) {
        // (The list is read when the app starts and on the On the go page.)
        full = Offline.of(widget.api).itemFor(id) ?? (throw e);
      }
      it = {...full, if (widget.item['viewOffset'] != null) 'viewOffset': widget.item['viewOffset']};
      // The sound and subtitles chosen for its movie or show (the detail page, or switched here) come first.
      final (pickAudio, pickSub) = trackPick(it);
      if (pickAudio.isNotEmpty) audioLang = pickAudio;
      if (pickSub == 'off') {
        subLang = '';
        subOff = true;
      } else if (pickSub.isNotEmpty) {
        subLang = pickSub.split(':').first;
      }
      final media = (it['Media'] as List?)?.isNotEmpty ?? false ? Map<String, dynamic>.from((it['Media'] as List).first) : <String, dynamic>{};
      final known = ((media['subtitles'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();
      externalSubs = known.where((s) => s['embedded'] != true && s['key'] != null).toList();
      // (Of a title in several files only the first one's are known.)
      embeddedSubs = ((media['Part'] as List?)?.length ?? 1) > 1 ? [] : known.where((s) => s['embedded'] == true).toList();
      if (known.any((s) => s['key'] != null)) subTicket = await widget.api.itemTicket(id);
      credits = ((it['credits'] as List?) ?? const []).map((e) => (e as num) / 1000).toList();
      final i = it['intro'];
      if (i is Map && (i['end'] ?? 0) > (i['start'] ?? 0)) intro = [(i['start'] as num) / 1000, (i['end'] as num) / 1000];
      final r = it['recap'];
      if (r is Map && (r['end'] ?? 0) > (r['start'] ?? 0)) recap = [(r['start'] as num) / 1000, (r['end'] as num) / 1000];
      widget.api.chapters(id).then((c) {
        if (mounted) setState(() => chapters = c);
      });
      findNext();
      loadLyrics();
      // A TV that played the title before goes on with this one.
      if (tv != null && (tv!.closed || !canCast)) {
        tv!.stop();
        PlayerScreen.tv = null;
      }
      if (it['type'] == 'movie' && ((it['viewOffset'] ?? 0) as num) <= 0 && widget.together == null && tv == null && widget.channel == null) await playPreroll();
      if (!mounted) return;
      if (inBreak) await waitForAir();
      if (!mounted) return;
      if (tv != null) {
        attachTv();
        await loadTv(((it['viewOffset'] ?? 0) as num).toInt());
      } else {
        await load(((it['viewOffset'] ?? 0) as num).toInt());
      }
      subs.add(player.stream.error.listen((e) async {
        if (e.isEmpty || checkingError || error != null || tv != null) return; // (the app's own player is idle while a TV plays)
        // media_kit passes many mpv log lines on as errors, and some are not fatal (one failed HLS
        // segment, an external subtitle that does not load). While the film was playing, wait a moment:
        // if the picture keeps moving, mpv carried on and the error is ignored.
        if (player.state.playing) {
          checkingError = true;
          final at = player.state.position;
          await Future.delayed(const Duration(seconds: 3));
          checkingError = false;
          if (!mounted || error != null) return;
          if (player.state.playing && player.state.position - at >= const Duration(milliseconds: 1500)) {
            debugPrint('player: ignored an error, playback went on: $e');
            return;
          }
        }
        if (triedHls || quality != 'original') {
          await player.pause(); // the error screen replaces the picture; the sound must not go on behind it
          if (mounted) setState(() => error = e);
          return;
        }
        triedHls = true;
        await load(player.state.position.inMilliseconds, forceHls: true);
      }));
      subs.add(player.stream.completed.listen((c) {
        if (c && tv == null) finished();
      }));
      subs.add(player.stream.tracks.listen((t) {
        if (!restoredAudio && audioLang.isNotEmpty) {
          final a = t.audio.where((x) => x.id != 'auto' && x.id != 'no' && _sameLang(x.language, audioLang)).firstOrNull;
          if (a != null) {
            restoredAudio = true;
            player.setAudioTrack(a);
          }
        }
        if (subOff && !restoredSub) {
          restoredSub = true;
          player.setSubtitleTrack(SubtitleTrack.no());
          return;
        }
        if (restoredSub || subLang.isEmpty) return;
        final cand = t.subtitle.where((s) => s.id != 'auto' && s.id != 'no' && _sameLang(s.language, subLang)).firstOrNull;
        if (cand != null) {
          restoredSub = true;
          pickedSub = timed(cand);
          player.setSubtitleTrack(pickedSub!);
        }
      }));
      ticker = Timer.periodic(const Duration(seconds: 10), (_) => report(isPlaying ? 'playing' : 'paused'));
      sleepTimer = Timer.periodic(const Duration(seconds: 1), (_) => sleepTick());
      if (widget.together != null) tgStart();
      RemotePlayer.attach(this); // a phone can control it ("Remote control")
      MediaSession.attach(this); // and Alexa on a Fire TV ("Alexa, pause"), Android's media controls
      subs.add(player.stream.playing.listen((_) => MediaSession.update()));
    } catch (e) {
      if (mounted) setState(() => error = '$e');
    }
  }

  Future<void> load(int atMs, {bool forceHls = false}) async {
    // Kept on this device: played from there (another sound track comes from the server while it answers).
    final local = forceHls ? null : Offline.of(widget.api).fileFor(id);
    if (local != null && (audioIdx == null || it['offline'] == true)) {
      method = 'offline';
      converted = false;
      await player.open(Media(local.path, start: Duration(milliseconds: atMs)));
      await player.setRate(speed);
      if (night) await applyNight();
      if (mounted) setState(() {});
      return;
    }
    final d = await widget.api.decision(id, quality: quality, audio: audioIdx);
    method = '${d['method'] ?? ''}';
    final useHls = forceHls || quality != 'original' || audioIdx != null || (d['allowed'] == true && d['method'] == 'transcode');
    converted = useHls;
    final url = useHls ? '${d['hls']}' : '${d['direct'] ?? d['url']}';
    await player.open(Media(widget.api.abs(url), httpHeaders: widget.api.auth, start: Duration(milliseconds: atMs)));
    await player.setRate(speed);
    if (night) await applyNight();
    if (mounted) setState(() {});
  }

  // ---- the break on a channel
  late bool inBreak = widget.airAt != null && widget.airAt!.isAfter(DateTime.now());
  Timer? breakTimer;

  Future<void> waitForAir() {
    final over = Completer<void>();
    if (mounted) setState(() {});
    breakTimer = Timer.periodic(const Duration(milliseconds: 500), (t) {
      if (!mounted) return t.cancel();
      if (widget.airAt!.isAfter(DateTime.now())) return setState(() {});
      t.cancel();
      setState(() => inBreak = false);
      over.complete();
    });
    return over.future;
  }

  Widget breakView() {
    final at = widget.airAt!, left = at.difference(DateTime.now()).inMilliseconds;
    final show = it['type'] == 'episode' ? it['grandparentRatingKey'] : it['ratingKey'] ?? it['id'];
    const white = TextStyle(color: Colors.white, fontSize: 17);
    return Stack(fit: StackFit.expand, children: [
      if (show != null) Image.network(widget.api.img('/library/metadata/$show/art?v=${it['updatedAt'] ?? 0}'), headers: widget.api.auth, fit: BoxFit.cover, errorBuilder: (_, _, _) => const SizedBox()),
      const ColoredBox(color: Color(0xAD000000)),
      Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Text(tr('Break'), style: const TextStyle(color: Colors.white, fontSize: 22, fontWeight: FontWeight.w600)),
            const SizedBox(height: 8),
            Text(fmtClock((left / 1000).ceil().clamp(0, 1 << 30) * 1000), style: const TextStyle(color: Colors.white, fontSize: 84, height: 1.1, fontWeight: FontWeight.w700, fontFeatures: [FontFeature.tabularFigures()])),
            const SizedBox(height: 8),
            Text(tr('Going on at {time} with', {'time': MaterialLocalizations.of(context).formatTimeOfDay(TimeOfDay.fromDateTime(at), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context))}), style: white),
            const SizedBox(height: 4),
            Text(barTitle, textAlign: TextAlign.center, style: const TextStyle(color: Colors.white, fontSize: 21, fontWeight: FontWeight.w600)),
            const SizedBox(height: 20),
            OutlinedButton(
              autofocus: onTv,
              style: OutlinedButton.styleFrom(foregroundColor: Colors.white, side: const BorderSide(color: Colors.white54)),
              onPressed: () => Navigator.maybePop(context),
              child: Text(tr('Close')),
            ),
          ]),
        ),
      ),
    ]);
  }

  /// On a channel: after the title, what is on now, from where it is.
  Future<void> onAir() async {
    if (ended) return;
    ended = true;
    widget.api.timeline(id, player.state.duration.inMilliseconds, 'stopped', channel: true);
    if (sleepAtEnd()) {
      if (mounted) Navigator.pop(context);
      return;
    }
    try {
      final r = await widget.api.get('/api/channels/${widget.channel}?hours=1');
      final now = r is Map && r['channel'] is Map ? (r['channel'] as Map)['now'] : null;
      if (now is Map && mounted) {
        final item = Map<String, dynamic>.from(now['item'] as Map);
        Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: {...item, 'viewOffset': now['offset']}, channel: widget.channel, airAt: airTime(now, r['now']))));
        return;
      }
    } catch (_) {}
    if (mounted) Navigator.pop(context);
  }

  Future<void> findNext() async {
    if (widget.channel != null) return; // a channel goes on with what is on then
    if (PlayerScreen.userQueue.isNotEmpty) {
      next = PlayerScreen.userQueue.first;
    } else if (queue.isNotEmpty) {
      next = queue.first;
    } else if (it['type'] == 'episode' && it['grandparentRatingKey'] != null) {
      try {
        final all = await widget.api.allLeaves('${it['grandparentRatingKey']}');
        final i = all.indexWhere((x) => '${x['ratingKey'] ?? x['id']}' == id);
        // A file with several episodes plays once.
        final files = <Object?>{it['sharedFile']?['id']};
        final rest = [
          for (final x in i < 0 ? const <Map<String, dynamic>>[] : all.sublist(i + 1))
            if (x['sharedFile'] == null || files.add(x['sharedFile']['id'])) x
        ];
        if (rest.isNotEmpty) {
          next = rest.first;
          queue = rest.sublist(1);
        }
      } catch (_) {}
    } else if (it['type'] == 'movie') {
      try {
        final hubs = await widget.api.related(id, count: 50);
        final hub = hubs.where((h) => h['hubIdentifier'] == 'movie.collection').firstOrNull;
        final year = ((it['year'] ?? 0) as num).toInt();
        final list = [
          for (final m in (hub?['Metadata'] as List? ?? const []))
            if (((m['viewCount'] ?? 0) as num) <= 0 && ((m['year'] ?? 9999) as num) >= year) Map<String, dynamic>.from(m)
        ];
        if (list.isNotEmpty) {
          next = list.first;
          suggested = true;
        }
      } catch (_) {}
    }
    if (mounted) setState(() {});
  }

  String nextName(Map<String, dynamic> n) => n['type'] == 'episode' ? 'S${n['parentIndex'] ?? 0}E${n['index'] ?? 0} · ${n['title']}' : '${n['title']}';

  Future<void> report(String state) async {
    if (widget.catchUp != null) return;
    final r = await widget.api.timeline(id, posMs, state, channel: widget.channel != null);
    // Played from this device without the server: passed on with the next sync.
    if (widget.channel == null) Offline.of(widget.api).progress(id, posMs, state, sent: r != null);
    if (r != null && r['stopped'] == true && mounted) {
      stoppedByOwner(r['message'] == null ? '' : tr('${r['message']}'), screenTime: r['screenTime'] == true);
      return;
    }
    // Screen time running out: said at 5 minutes and at the last one.
    final left = r?['minutesLeft'];
    if (left is num && left > 0 && left <= 5) {
      final at = left <= 1 ? 1 : 5;
      if (at < screenWarned) {
        screenWarned = at;
        tell(left <= 1 ? tr('Screen time ends in a minute') : tr('{n} minutes of screen time left today', {'n': left}));
      }
    }
  }

  /// The fewest minutes of screen time left already said.
  int screenWarned = 99;

  /// Stopped from the dashboard, or by screen time (up, or bedtime).
  void stoppedByOwner(String message, {bool screenTime = false}) {
    ticker?.cancel();
    player.pause();
    tv?.pause();
    showDialog(
      context: context,
      builder: (c) => AlertDialog(
        title: Text(screenTime ? tr('Time is up') : tr('Playback stopped')),
        content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          if (!screenTime) Text(tr("The server's owner stopped your playback.")),
          if (message.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 12), child: Text(message)),
        ]),
        actions: [TextButton(onPressed: () => Navigator.pop(c), child: const Text('OK'))],
      ),
    ).then((_) {
      if (mounted) Navigator.pop(context);
    });
  }

  /// Played to the end: watched, then the next one (by itself, or asking), or close.
  void finished() {
    if (widget.catchUp != null) return catchUpDone();
    if (widget.channel != null) {
      onAir();
      return;
    }
    if (ended) return;
    ended = true;
    if (widget.channel == null) widget.api.scrobble(id);
    widget.api.timeline(id, 0, 'stopped', channel: widget.channel != null);
    if (next == null || sleepAtEnd()) {
      if (mounted) Navigator.pop(context);
      return;
    }
    if (!autoNext || suggested) {
      setState(() => nextCard = true);
      tvCard();
    } else if (widget.autoRun >= _stillWatchingAfter) {
      askStillWatching();
    } else {
      startCountdown(10, () => playNext(auto: true));
    }
  }

  // ---------------------------------------------------------------- sleep timer

  static const sleepMinutes = [15, 30, 45, 60, 90, 120];
  static const sleepFadeSecs = 20;

  /// null: off; 0: at the end of this title; else minutes from now.
  void setSleep(int? minutes) {
    sleepRestore();
    PlayerScreen.sleepEnd = minutes == 0;
    PlayerScreen.sleepAt = minutes == null || minutes == 0 ? null : DateTime.now().add(Duration(minutes: minutes));
  }

  String sleepLabel() {
    if (PlayerScreen.sleepEnd) return tr('End of the title');
    final at = PlayerScreen.sleepAt;
    if (at == null) return tr('Off');
    return tr('{x} min left', {'x': (at.difference(DateTime.now()).inSeconds / 60).ceil()});
  }

  void sleepRestore() {
    final v = sleepVol;
    sleepVol = null;
    if (v != null) player.setVolume(v);
  }

  /// At the end of the title: stop instead of going on, when the sleep timer says so.
  bool sleepAtEnd() {
    if (!PlayerScreen.sleepEnd) return false;
    PlayerScreen.sleepEnd = false;
    tell(tr('Sleep timer: stopped after this title. Good night!'));
    return true;
  }

  void sleepTick() {
    if (!mounted || error != null) return;
    // On a TV: paused when the time is up (the end of the title is handled when the TV says it ended).
    if (tv != null) {
      final at = PlayerScreen.sleepAt;
      if (at != null && !DateTime.now().isBefore(at)) {
        PlayerScreen.sleepAt = null;
        tv!.pause();
        tell(tr('Sleep timer: paused. Good night!'));
      }
      return;
    }
    if (widget.catchUp != null) {
      if (player.state.position.inMilliseconds >= (widget.catchUp!['until'] as num)) catchUpDone();
      return;
    }
    if (PlayerScreen.sleepEnd) {
      // The credits count as the end, like "Abspann überspringen".
      final pos = player.state.position.inMilliseconds / 1000, d = player.state.duration.inMilliseconds / 1000;
      if (!ended && player.state.playing && credits.isNotEmpty && pos >= credits.first && pos < d - 3) {
        ended = true;
        if (widget.channel == null) widget.api.scrobble(id);
        widget.api.timeline(id, 0, 'stopped', channel: widget.channel != null);
        sleepAtEnd();
        Navigator.pop(context);
      }
      return;
    }
    final at = PlayerScreen.sleepAt;
    if (at == null) return;
    final left = at.difference(DateTime.now()).inMilliseconds / 1000;
    if (left <= 0) {
      PlayerScreen.sleepAt = null;
      player.pause().then((_) => sleepRestore());
      report('paused');
      tell(tr('Sleep timer: paused. Good night!'));
    } else if (left <= sleepFadeSecs && player.state.playing) {
      sleepVol ??= player.state.volume;
      player.setVolume(sleepVol! * left / sleepFadeSecs);
    }
  }

  void startCountdown(int secs, VoidCallback done) {
    countdown?.cancel();
    setState(() {
      nextCard = true;
      left = secs;
    });
    tvCard();
    countdown = Timer.periodic(const Duration(seconds: 1), (t) {
      if (--left <= 0) {
        t.cancel();
        done();
      } else if (mounted) {
        setState(() {});
      }
    });
  }

  void askStillWatching() {
    setState(() => stillWatching = true);
    startCountdown(30, () {
      if (mounted) Navigator.pop(context);
    });
  }

  /// "Was bisher geschah" is over: on to the episode itself.
  void catchUpDone() {
    if (goingOn || !mounted) return;
    ended = true;
    goingOn = true;
    Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: Map<String, dynamic>.from(widget.catchUp!['then'] as Map), queue: widget.queue)));
  }

  void playNext({bool auto = false}) {
    final n = next;
    if (n == null) return;
    countdown?.cancel();
    if (!ended && widget.catchUp == null) {
      // Skipped ahead: counts as watched, like letting the credits run.
      if (it['sharedFile'] != null) {
        // The other episodes in the file are seen too.
        widget.api.timeline(id, player.state.duration.inMilliseconds, 'stopped', channel: widget.channel != null);
      } else {
        if (widget.channel == null) widget.api.scrobble(id);
        widget.api.timeline(id, 0, 'stopped', channel: widget.channel != null);
      }
    }
    ended = true;
    goingOn = true;
    if (widget.together != null) {
      tgSwitching = true;
      tgQuiet = DateTime.now();
      widget.api.post('/api/together/${widget.together}', {'item': '${n['ratingKey'] ?? n['id']}', 'position': 0, 'paused': false}).catchError((_) {});
    }
    PlayerScreen.userQueue.removeWhere((x) => '${x['ratingKey'] ?? x['id']}' == '${n['ratingKey'] ?? n['id']}');
    Navigator.pushReplacement(
      context,
      MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: n, queue: queue.isNotEmpty && queue.first == n ? queue.sublist(1) : queue, autoRun: auto ? widget.autoRun + 1 : 0, together: widget.together)),
    );
  }

  /// "Previous" (Alexa, Android's media controls): in the first 10 seconds of an episode the one before it
  /// (from its start), else back to the start of this one.
  Future<void> playPrevious() async {
    Future<void> restart() async => remoteCommand('seek', 0);
    if (posMs > 10000 || it['type'] != 'episode' || it['grandparentRatingKey'] == null || widget.together != null) return restart();
    Map<String, dynamic>? prev;
    try {
      final all = await widget.api.allLeaves('${it['grandparentRatingKey']}');
      final i = all.indexWhere((x) => '${x['ratingKey'] ?? x['id']}' == id);
      // (Episodes in the same file as this one are this one.)
      final file = it['sharedFile']?['id'];
      for (var j = i - 1; j >= 0; j--) {
        if (file == null || all[j]['sharedFile']?['id'] != file) {
          prev = all[j];
          break;
        }
      }
    } catch (_) {}
    if (!mounted) return;
    if (prev == null) return restart();
    countdown?.cancel();
    goingOn = true; // (the sleep timer stays)
    Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: {...prev!, 'viewOffset': 0})));
  }

  // ---------------------------------------------------------------- remote control from another device

  @override
  Map<String, dynamic>? remoteState() {
    if (!mounted || it.isEmpty) return null;
    final ep = it['type'] == 'episode';
    final own = player.state.duration.inMilliseconds;
    final n = next;
    return {
      'item': id,
      'title': ep ? '${it['grandparentTitle'] ?? it['title']}' : '${it['title']}',
      'subtitle': ep ? 'S${it['parentIndex'] ?? 0}E${it['index'] ?? 0} · ${it['title']}' : '${it['year'] ?? ''}',
      'position': posMs,
      'duration': tv == null && own > 0 ? own : ((it['duration'] ?? 0) as num).toInt(),
      'paused': !isPlaying,
      // While it plays on the TV, the TV's volume (0–1 there), not the one of the muted player here.
      'volume': tv != null ? (tv!.state.value.volume * 100).round() : player.state.volume.round(),
      'next': n == null ? null : nextName(n),
      'thumb': ep ? it['grandparentThumb'] ?? it['thumb'] : it['thumb'],
    };
  }

  @override
  void remoteCommand(String action, num? value) {
    if (!mounted) return;
    final v = value?.toInt() ?? 0;
    final s = tv;
    switch (action) {
      case 'pause':
        s != null ? s.pause() : player.pause();
      case 'resume':
        s != null ? s.play() : player.play();
      case 'toggle':
        s != null ? tvToggle() : player.playOrPause();
      case 'seek' || 'skip':
        final to = (action == 'skip' ? posMs + v : v).clamp(0, 1 << 40);
        s != null ? tvSeek(to) : player.seek(Duration(milliseconds: to));
      case 'next':
        playNext();
      case 'previous':
        playPrevious();
      case 'stop':
        // Closes what is open over the player (a menu) and the player itself.
        final route = ModalRoute.of(context);
        final nav = Navigator.of(context);
        if (route != null) nav.popUntil((r) => r == route);
        nav.maybePop();
      case 'volume':
        s != null ? s.setVolume(v.clamp(0, 100) / 100) : player.setVolume(v.clamp(0, 100).toDouble());
    }
  }

  @override
  void dispose() {
    life?.dispose();
    RemotePlayer.detach(this);
    MediaSession.detach(this);
    // (The next episode's player has taken it over already when it is not ours any more.)
    if (Pip.onClosed == _pipClosed) {
      Pip.onClosed = null;
      Pip.auto(false);
      Pip.leave(); // (Windows, macOS: the window back as it was)
    }
    tgTimer?.cancel();
    if (widget.together != null && !tgSwitching) widget.api.delete('/api/together/${widget.together}').catchError((_) {});
    ticker?.cancel();
    countdown?.cancel();
    sleepTimer?.cancel();
    if (!goingOn) {
      PlayerScreen.sleepAt = null;
      PlayerScreen.sleepEnd = false;
    }
    scanTimer?.cancel();
    barTimer?.cancel();
    scanView.dispose();
    tvOn.dispose();
    tvFocus.dispose();
    tvBar.dispose();
    cardFocus.dispose();
    ticksTimer?.cancel();
    lyricScroll.dispose();
    ticksOn.dispose();
    hoverPos.dispose();
    for (final s in subs) {
      s.cancel();
    }
    breakTimer?.cancel();
    // (Left in the break: nothing of this title was played.)
    if (!ended && !inBreak && widget.catchUp == null) widget.api.timeline(id, posMs, 'stopped', channel: widget.channel != null);
    // The TV stays on for the next title; closing the player stops it.
    final s = tv;
    detachTv();
    if (!goingOn && s != null) {
      s.stop();
      PlayerScreen.tv = null;
    }
    if (widget.together == null) CastFinder.stop();
    player.dispose();
    super.dispose();
  }

  // ---------------------------------------------------------------- menus

  Future<void> openMenu([String page = 'main']) async {
    await showDialog(
      context: context,
      builder: (_) => _SettingsMenu(state: this, page: page),
    );
    if (mounted) setState(() {});
  }

  Future<void> setQuality(String q) async {
    quality = q;
    savePref('quality', q);
    triedHls = false;
    await load(player.state.position.inMilliseconds);
  }

  Future<void> setSpeed(double v) async {
    speed = v;
    savePref('speed', v);
    await player.setRate(v);
  }

  /// Night mode: mpv evens out the sound (a compressor, the whole lifted again, a limiter at the
  /// end), so explosions don't boom and voices stay clear. Works on any stream and changes at once.
  /// Measured with a tone: -33 / -21 / -3.6 dB come out at -24.5 / -21.6 / -18.7 dB.
  static const nightFilter = 'lavfi=[acompressor=threshold=0.03:ratio=6:attack=5:release=300:makeup=3,alimiter=limit=0.9:level=disabled]';

  Future<void> applyNight() async {
    final pl = player.platform;
    if (pl is NativePlayer) await pl.setProperty('af', night ? nightFilter : '');
  }

  Future<void> setNight(bool on) async {
    night = on;
    savePref('nightMode', on);
    await applyNight();
    tell(on ? tr('Night mode on: loud parts are quieter, voices clearer.') : tr('Night mode off'));
  }

  void setSubSize(int v) {
    subSize = v;
    savePref('subSize', v);
    setState(() {});
  }

  Future<void> pickSubtitle(SubtitleTrack t, {String lang = ''}) async {
    pickedSub = t;
    await player.setSubtitleTrack(t);
    subLang = lang;
    restoredSub = true;
    savePref('subLang', lang);
    if (t.id == 'no') {
      rememberTracks(widget.api, it, subtitle: 'off');
    } else if (lang.isNotEmpty) {
      rememberTracks(widget.api, it, subtitle: lang2(lang));
    }
  }

  /// What the server knows of a subtitle track in the file (the player counts them from 1); null for pictures, which
  /// have no lines to move, and while the server converts (then the tracks are not the file's).
  Map<String, dynamic>? served(SubtitleTrack t) {
    final n = t.uri || converted ? 0 : int.tryParse(t.id) ?? 0;
    if (n < 1 || n > embeddedSubs.length) return null;
    final x = embeddedSubs[n - 1], lang = '${x['language'] ?? ''}';
    if (x['key'] == null || RegExp('pgs|dvd|dvb|vob|xsub').hasMatch('${x['codec'] ?? ''}'.toLowerCase())) return null;
    return lang.isEmpty || (t.language ?? '').isEmpty || _sameLang(t.language, lang) ? x : null;
  }

  /// A track in the file as it is to be shown: with its timing moved it comes from the server, which moves the lines.
  SubtitleTrack timed(SubtitleTrack t) {
    final x = method == 'offline' ? null : served(t);
    return x == null || ((x['offsetMs'] ?? 0) as num) == 0 ? t : fromServer(x);
  }

  // (Without a title the player lists it as "external": the menu leaves those out, it has them from the server.)
  SubtitleTrack fromServer(Map x, {String extra = ''}) => SubtitleTrack.uri(widget.api.subtitleUrl('${x['key']}', subTicket, extra: extra), language: '${x['language'] ?? ''}');

  /// Whether [t] is the server's subtitle [x].
  bool isServed(SubtitleTrack t, Map x) => t.uri && t.id.startsWith('${widget.api.abs('${x['key']}')}?');

  /// Fetches a subtitle file again after its timing changed (the address gets a new tail so nothing is reused).
  Future<void> reloadSub(Map x) async {
    final t = fromServer(x, extra: 'r=${DateTime.now().millisecondsSinceEpoch}');
    pickedSub = t;
    await player.setSubtitleTrack(t);
  }

  void tell(String m) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m), duration: const Duration(seconds: 4)));
  }

  /// Owner: listen to the sound and move the subtitle lines onto the speech.
  Future<void> syncSub(Map x) async {
    tell(tr('Listening to the sound … this takes a moment'));
    try {
      final r = await widget.api.post('${x['key']}/sync');
      if (r['applied'] != true) return tell('${r['message'] ?? tr('Not sure enough, nothing moved')}');
      x['offsetMs'] = r['offsetMs'];
      await reloadSub(x);
      tell(tr('Subtitles moved by {x} s', {'x': decimal(((r['offsetMs'] ?? 0) / 1000).toStringAsFixed(1))}));
    } catch (e) {
      tell('$e');
    }
  }

  /// Owner: move a subtitle file by [ms], or back to how it was (null).
  Future<void> nudgeSub(Map x, int? ms) async {
    try {
      final r = await widget.api.put('${x['key']}/timing', ms == null ? {'reset': true} : {'delta_ms': ms});
      x['offsetMs'] = r['offsetMs'];
      await reloadSub(x);
      tell(ms == null ? tr('Subtitle timing reset') : tr('Subtitles moved by {x} s', {'x': decimal((((r['offsetMs'] ?? 0) as num) / 1000).toStringAsFixed(1))}));
    } catch (e) {
      tell('$e');
    }
  }

  String trackName(dynamic t) {
    final parts = <String>[
      if ((t.language ?? '').toString().isNotEmpty) '${t.language}',
      if ((t.title ?? '').toString().isNotEmpty) '${t.title}',
    ];
    return parts.isEmpty ? tr('Track {id}', {'id': t.id}) : parts.join(' · ');
  }

  // ---------------------------------------------------------------- build

  // A skip button that just came up shows for 10 seconds even when the controls have faded out,
  // then goes with them (moving the mouse or tapping brings it back while the intro or credits run).
  String? skipShown; // 'intro', 'recap', 'credits' or null
  DateTime skipSince = DateTime(0);

  bool skipOn() => ticksOn.value || !player.state.playing || DateTime.now().difference(skipSince) < const Duration(seconds: 10);

  /// (On a TV its controls have the skip button while they show.)
  Widget overlay() => ValueListenableBuilder<bool>(valueListenable: tvOn, builder: (_, hide, _) => hide ? const SizedBox.shrink() : skipOverlay());

  Widget skipOverlay() {
    // (Filled on a TV: OK presses it.)
    final button = onTv ? FilledButton.new : FilledButton.tonal;
    return StreamBuilder<Duration>(
      stream: player.stream.position,
      builder: (context, snap) {
        final pos = (snap.data ?? player.state.position).inMilliseconds / 1000;
        final inIntro = intro != null && pos >= intro![0] && pos < intro![1];
        final inRecap = !inIntro && recap != null && pos >= recap![0] && pos < recap![1];
        final inCredits = next != null && credits.isNotEmpty && pos >= credits.first && !nextCard;
        final kind = inIntro ? 'intro' : inRecap ? 'recap' : inCredits ? 'credits' : null;
        if (kind != skipShown) {
          skipShown = kind;
          skipSince = DateTime.now();
        }
        Widget skip(Widget what) => ValueListenableBuilder<bool>(
              valueListenable: ticksOn,
              builder: (_, _, child) {
                final on = skipOn();
                return AnimatedOpacity(opacity: on ? 1 : 0, duration: const Duration(milliseconds: 250), child: IgnorePointer(ignoring: !on, child: child));
              },
              child: what,
            );
        return Stack(children: [
          if (widget.catchUp != null) Positioned(right: 24, bottom: 110, child: button(onPressed: catchUpDone, child: Text(tr('Go on to the episode')))),
          if (inIntro) Positioned(right: 24, bottom: 110, child: skip(button(onPressed: () => player.seek(Duration(milliseconds: (intro![1] * 1000).round())), child: Text(tr('Skip intro'))))),
          if (inRecap) Positioned(right: 24, bottom: 110, child: skip(button(onPressed: () => player.seek(Duration(milliseconds: (recap![1] * 1000).round())), child: Text(tr('Skip recap'))))),
          if (inCredits && !inIntro)
            Positioned(right: 24, bottom: 110, child: skip(button(onPressed: () => playNext(), child: Text(tr('Next episode: {nextName}', {'nextName': nextName(next!)}))))),
          if (nextCard && next != null) Positioned(right: 24, bottom: 110, child: _nextCard()),
        ]);
      },
    );
  }

  Widget _nextCard() {
    final n = next!;
    return Card(
      color: Colors.black87,
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: SizedBox(
          width: 340,
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            SizedBox(width: 90, child: AspectRatio(aspectRatio: 16 / 9, child: Image.network(widget.api.img(n['thumb'], px: 240), headers: widget.api.auth, fit: BoxFit.cover, cacheWidth: 240, errorBuilder: (_, _, _) => Container(color: Colors.white10)))),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                if (stillWatching)
                  Text(tr('Still watching? · stops in {left} s', {'left': left}), style: const TextStyle(fontWeight: FontWeight.bold))
                else
                  Text(tr('Up next{countdown}', {'countdown': countdown?.isActive == true ? tr(' · in {left} s', {'left': left}) : ''}), style: const TextStyle(color: Colors.white60, fontSize: 12)),
                Text(n['type'] == 'episode' ? '${n['grandparentTitle'] ?? ''}' : '${n['title']}', maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600)),
                if (n['type'] == 'episode') Text(nextName(n), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12)),
                const SizedBox(height: 8),
                // (A Wrap: in German both buttons are about as wide as the card.)
                Wrap(spacing: 8, runSpacing: 4, children: [
                  FilledButton(focusNode: cardFocus, onPressed: () => playNext(), child: Text(stillWatching ? tr('Yes, go on') : tr('Play now'))),
                  TextButton(
                    onPressed: () {
                      countdown?.cancel();
                      if (stillWatching || ended) {
                        Navigator.pop(context);
                      } else {
                        setState(() => nextCard = false);
                      }
                    },
                    child: Text(stillWatching ? tr('Stop') : tr('Cancel')),
                  ),
                ]),
              ]),
            ),
          ]),
        ),
      ),
    );
  }

  /// There are subtitles to choose: in the file or next to it.
  bool get hasSubs => externalSubs.isNotEmpty || player.state.tracks.subtitle.any((t) => t.id != 'auto' && t.id != 'no');

  /// The subtitles' button, only when there are some (those in the file are known once it is open).
  Widget _ifSubs(Widget Function() button) => _live(() => StreamBuilder<Tracks>(stream: player.stream.tracks, builder: (_, _) => hasSubs ? button() : const SizedBox.shrink()));

  /// The movie's or show's logo, "" for none.
  String get logoUrl {
    final show = it['grandparentRatingKey'];
    if (it['type'] == 'episode') return show != null && widget.catchUp == null ? '/library/metadata/$show/logo' : '';
    return it['type'] == 'movie' ? '${it['clearLogo'] ?? ''}' : '';
  }

  String get barTitle => it['type'] == 'episode' ? '${widget.catchUp != null ? tr('Previously on ·') : ''}${it['grandparentTitle'] ?? ''} · S${it['parentIndex'] ?? 0}E${it['index'] ?? 0} · ${it['title']}' : '${it['title'] ?? widget.item['title'] ?? ''}';

  /// The top bar's title: the movie's or show's logo, when it has one, instead of its name (the episode after it);
  /// a show without one, or a logo that does not load: the name.
  Widget _titleBar(String title, {double logoHeight = 36}) {
    // (White whatever the app's colours are: a light theme's dark writing can't be read over the picture.)
    const style = TextStyle(fontSize: 16, color: Colors.white, shadows: playerShadow);
    final full = Text(tgNames.isEmpty ? title : '$title · $tgNames', maxLines: 1, overflow: TextOverflow.ellipsis, style: style);
    final ep = it['type'] == 'episode';
    final logo = logoUrl;
    if (logo.isEmpty) return full;
    final rest = [if (ep) 'S${it['parentIndex'] ?? 0}E${it['index'] ?? 0} · ${it['title']}', if (tgNames.isNotEmpty) tgNames].join(' · ');
    return _LogoTitle(key: ValueKey(logo), url: widget.api.img(logo), headers: widget.api.auth, name: ep ? '${it['grandparentTitle'] ?? ''}' : '${it['title'] ?? ''}',
        rest: rest.isEmpty ? null : Text(rest, maxLines: 1, overflow: TextOverflow.ellipsis, style: style), full: full, height: logoHeight);
  }

  @override
  Widget build(BuildContext context) {
    final touch = defaultTargetPlatform == TargetPlatform.iOS || defaultTargetPlatform == TargetPlatform.android;
    Widget tall(Widget child) => touch ? child : SizedBox(height: 56, child: OverflowBox(minHeight: 0, maxHeight: 100, alignment: Alignment.centerLeft, child: child));
    final top = <Widget>[
      MaterialDesktopCustomButton(icon: const Icon(Icons.arrow_back), onPressed: () => Navigator.maybePop(context)),
      // As in the web apps: under the title how it plays and when it ends ("Direct · ends at 21:47").
      Expanded(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8),
          // (Higher than the bar on a computer, whose height is also the lower bar's: it stands out over and under it.)
          child: tall(_live(() => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            _titleBar(barTitle, logoHeight: touch ? 36 : 72),
            if (!touch) const SizedBox(height: 4),
            Row(children: [
              if (method.isNotEmpty) Text({'direct': tr('Direct'), 'remux': tr('Remuxed'), 'transcode': tr('Converted')}[method] ?? method, style: const TextStyle(fontSize: 12, color: Colors.white60)),
              Flexible(child: PlayerClock(player: player, ends: true, lead: method.isNotEmpty ? ' · ' : '')),
            ]),
          ]))),
        ),
      ),
      // The cast button, once a Chromecast is found on the home network.
      if (canCast)
        ValueListenableBuilder<List<CastDevice>>(
          valueListenable: CastFinder.devices,
          builder: (_, list, _) => list.isEmpty ? const SizedBox.shrink() : IconButton(tooltip: tr('Play on a TV (Chromecast)'), color: Colors.white, icon: const Icon(Icons.cast), onPressed: pickTv),
        ),
      // (Listening itself: media_kit builds its bars once, so a setState here would not reach them.)
      ValueListenableBuilder<bool>(
        valueListenable: Pip.supported,
        builder: (_, ok, _) => ok && tv == null ? IconButton(tooltip: tr('Picture in picture'), color: Colors.white, icon: const Icon(Icons.picture_in_picture_alt), onPressed: enterPip) : const SizedBox.shrink(),
      ),
      PlayerClock(player: player),
    ];
    final theme = MaterialDesktopVideoControlsThemeData(
      topButtonBarMargin: const EdgeInsets.fromLTRB(20, 32, 20, 0),
      topButtonBar: top,
      bottomButtonBar: [
        const MaterialDesktopPlayOrPauseButton(),
        _live(() => next != null ? MaterialDesktopCustomButton(icon: const Icon(Icons.skip_next), onPressed: () => playNext()) : const SizedBox.shrink()),
        const MaterialDesktopVolumeButton(),
        const MaterialDesktopPositionIndicator(),
        StreamBuilder<Duration>(
            stream: player.stream.position,
            builder: (_, snap) {
              final ms = (snap.data ?? player.state.position).inMilliseconds;
              var name = '';
              for (final c in chapters) {
                if (((c['start'] ?? 0) as num) <= ms) name = '${c['title']}'.replaceFirstMapped(RegExp(r'^Chapter (\d+)$'), (m) => tr('Chapter {m}', {'m': m[1]}));
              }
              return name.isEmpty ? const SizedBox() : Padding(padding: const EdgeInsets.only(left: 12), child: Text('· $name', style: const TextStyle(fontSize: 12, color: Colors.white70)));
            },
          ),
        const Spacer(),
        _live(() => chapters.isNotEmpty ? MaterialDesktopCustomButton(icon: const Icon(Icons.list), onPressed: () => openMenu('chapters')) : const SizedBox.shrink()),
        _live(() => lyrics.isNotEmpty ? MaterialDesktopCustomButton(icon: Icon(lyricsOn ? Icons.lyrics : Icons.lyrics_outlined), onPressed: () => setState(() => lyricsOn = !lyricsOn)) : const SizedBox.shrink()),
        _ifSubs(() => MaterialDesktopCustomButton(icon: const Icon(Icons.closed_caption_outlined), onPressed: () => openMenu('subs'))),
        MaterialDesktopCustomButton(icon: const Icon(Icons.settings), onPressed: () => openMenu()),
        const MaterialDesktopFullscreenButton(),
      ],
      keyboardShortcuts: {
        const SingleActivator(LogicalKeyboardKey.space): () => player.playOrPause(),
        const SingleActivator(LogicalKeyboardKey.arrowLeft): () => player.seek(back10(player.state.position)),
        const SingleActivator(LogicalKeyboardKey.arrowRight): () => player.seek(player.state.position + const Duration(seconds: 30)),
        const SingleActivator(LogicalKeyboardKey.arrowUp): () => player.setVolume((player.state.volume + 5).clamp(0, 100)),
        const SingleActivator(LogicalKeyboardKey.arrowDown): () => player.setVolume((player.state.volume - 5).clamp(0, 100)),
        const SingleActivator(LogicalKeyboardKey.keyM): () => player.setVolume(player.state.volume > 0 ? 0 : 100),
        const SingleActivator(LogicalKeyboardKey.keyN): () => playNext(),
        const SingleActivator(LogicalKeyboardKey.keyC): () { if (hasSubs) openMenu('subs'); },
        const SingleActivator(LogicalKeyboardKey.keyF): () => toggleFullscreen(context),
        const SingleActivator(LogicalKeyboardKey.keyP): () => enterPip(),
        const SingleActivator(LogicalKeyboardKey.escape): () => isFullscreen(context) ? exitFullscreen(context) : Navigator.maybePop(context),
      },
    );
    // Phones and tablets: the desktop controls only appear for a mouse, so touch gets media_kit's
    // touch controls (tap shows them, double tap on the sides skips) with the same buttons.
    final mobile = MaterialVideoControlsThemeData(
      seekOnDoubleTap: true,
      seekOnDoubleTapForwardDuration: const Duration(seconds: 30),
      topButtonBar: [MaterialCustomButton(icon: const Icon(Icons.arrow_back), onPressed: () => Navigator.maybePop(context)), ...top.skip(1)],
      primaryButtonBar: [
        const Spacer(flex: 2),
        MaterialCustomButton(icon: const Icon(Icons.replay_10), iconSize: 36, onPressed: () => player.seek(back10(player.state.position))),
        const Spacer(),
        const MaterialPlayOrPauseButton(iconSize: 48),
        const Spacer(),
        MaterialCustomButton(icon: const Icon(Icons.forward_30), iconSize: 36, onPressed: () => player.seek(player.state.position + const Duration(seconds: 30))),
        const Spacer(flex: 2),
      ],
      bottomButtonBar: [
        _TimeLabel(player: player),
        const Spacer(),
        _TimeLabel(player: player, remaining: true),
        const SizedBox(width: 8),
        _live(() => next != null ? MaterialCustomButton(icon: const Icon(Icons.skip_next), onPressed: () => playNext()) : const SizedBox.shrink()),
        _live(() => chapters.isNotEmpty ? MaterialCustomButton(icon: const Icon(Icons.list), onPressed: () => openMenu('chapters')) : const SizedBox.shrink()),
        _live(() => lyrics.isNotEmpty ? MaterialCustomButton(icon: Icon(lyricsOn ? Icons.lyrics : Icons.lyrics_outlined), onPressed: () => setState(() => lyricsOn = !lyricsOn)) : const SizedBox.shrink()),
        _ifSubs(() => MaterialCustomButton(icon: const Icon(Icons.closed_caption_outlined), onPressed: () => openMenu('subs'))),
        MaterialCustomButton(icon: const Icon(Icons.settings), onPressed: () => openMenu()),
        const MaterialFullscreenButton(),
      ],
    );
    // Back while scanning goes back to where the scan began, and the player stays; on a TV it hides the controls.
    return PopScope(
      canPop: scan == 0 && !tvOn.value,
      onPopInvokedWithResult: (popped, _) {
        if (popped) return;
        scan != 0 ? endScan(false) : hideTv();
      },
      child: Scaffold(
      backgroundColor: Colors.black,
      body: error != null
          ? Center(
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                Text(tr('Playback failed:\n{error}', {'error': error}), textAlign: TextAlign.center, style: const TextStyle(color: Colors.white)),
                const SizedBox(height: 12),
                FilledButton(onPressed: () => Navigator.pop(context), child: Text(tr('Back'))),
              ]),
            )
          : inBreak
          ? breakView()
          : tv != null
          ? tvRemote()
          : Focus(
              focusNode: tvFocus,
              canRequestFocus: onTv,
              autofocus: onTv,
              onKeyEvent: onTv ? tvKey : null,
              child: MaterialVideoControlsTheme(
              normal: mobile,
              fullscreen: mobile,
              child: MaterialDesktopVideoControlsTheme(
                normal: theme,
                fullscreen: theme,
                child: PlayerScreen.debugNoVideo
                    // The app's own buttons and keys, without media_kit's (which need the picture).
                    ? CallbackShortcuts(
                        bindings: onTv ? const {} : theme.keyboardShortcuts!,
                        child: Focus(
                          autofocus: !onTv,
                          child: Listener(
                            // (Over the whole picture, as media_kit's controls are.)
                            behavior: HitTestBehavior.translucent,
                            onPointerHover:(e) { mouseMoved(); hoverPos.value = e.localPosition; },
                            onPointerDown: (_) => mouseMoved(),
                            child: Stack(children: [
                            if (!onTv) Column(children: [
                              Row(children: top),
                              const Spacer(),
                              Row(children: [for (final b in theme.bottomButtonBar) if (b is MaterialDesktopCustomButton || b is StreamBuilder || b is ValueListenableBuilder<int>) b]),
                            ]),
                            if (!touch) ...[chapterTicks(), seekTip()],
                            lyricsPanel(),
                            prerollButtons(),
                            overlay(),
                            scanBar(),
                            if (onTv) tvControls(),
                          ]),
                          ),
                        ),
                      )
                    : Video(
                  controller: controller,
                  subtitleViewConfiguration: SubtitleViewConfiguration(
                    style: TextStyle(fontSize: 32 * subSize / 100, color: Colors.white, backgroundColor: const Color(0x99000000), height: 1.3),
                  ),
                  // In the small window only the video (and its subtitles).
                  controls: (state) => ValueListenableBuilder<bool>(
                    valueListenable: Pip.active,
                    builder: (_, small, controls) => !small ? controls! : Pip.desktop ? _PipControls(player: player, onBack: Pip.leave, onClose: closePip) : const SizedBox.shrink(),
                    child: Listener(
                    onPointerHover: (e) { mouseMoved(); hoverPos.value = e.localPosition; },
                    onPointerDown: (_) => mouseMoved(),
                    // Nothing under the notch, the status bar or the home indicator.
                    child: SafeArea(
                      child: Stack(children: [
                        // The chapter marks and the still over the seek bar are placed for the desktop bar.
                        if (onTv) const SizedBox.expand() else if (touch) MaterialVideoControls(state) else ...[MaterialDesktopVideoControls(state), chapterTicks(), seekTip()],
                        lyricsPanel(),
                        prerollButtons(),
                        overlay(),
                        scanBar(),
                        if (onTv) tvControls(),
                      ]),
                    ),
                  ),
                  ),
                ),
              ),
            ),
            ),
    ),
    );
  }
}

/// The player's settings menu: quality, speed, audio, subtitles (+ size), chapters, "next episode by itself".
class _SettingsMenu extends StatefulWidget {
  final _PlayerScreenState state;
  final String page;
  const _SettingsMenu({required this.state, required this.page});
  @override
  State<_SettingsMenu> createState() => _SettingsMenuState();
}

class _SettingsMenuState extends State<_SettingsMenu> {
  late String page = widget.page;
  _PlayerScreenState get s => widget.state;
  Player get p => s.player;

  Widget choice(String label, bool on, VoidCallback pick) => ListTile(
        dense: true,
        autofocus: onTv && on,
        leading: SizedBox(width: 24, child: on ? const Icon(Icons.check, size: 18) : null),
        title: Text(label),
        onTap: pick,
      );

  Widget entry(String label, String value, String go) => ListTile(dense: true, autofocus: onTv && go == 'quality', title: Text(label), trailing: Text('$value  ›', style: const TextStyle(color: Colors.white60)), onTap: () => setState(() => page = go));

  Widget back(String title) => ListTile(dense: true, leading: const Icon(Icons.chevron_left), title: Text(title, style: const TextStyle(fontWeight: FontWeight.bold)), onTap: () => setState(() => page = 'main'));

  Widget head(String t) => Padding(padding: const EdgeInsets.fromLTRB(16, 10, 16, 2), child: Text(t, style: const TextStyle(fontWeight: FontWeight.bold, color: Colors.white70)));

  @override
  Widget build(BuildContext context) {
    final tracks = p.state.tracks;
    final audios = tracks.audio.where((t) => t.id != 'auto' && t.id != 'no').toList();
    // A converted stream carries one audio track: the others are asked from the server.
    final fileAudios = [
      for (final x in ((s.it['Media'] as List?)?.isNotEmpty ?? false ? (s.it['Media'][0]['streams'] as List? ?? const []) : const []))
        if (x['kind'] == 'audio') Map<String, dynamic>.from(x)
    ];
    final serverPick = s.converted && fileAudios.length > 1;
    final embedded = tracks.subtitle.where((t) => t.id != 'auto' && t.id != 'no' && t.title != 'external').toList();
    final cur = p.state.track.audio;
    // While the player is on "auto" it plays the preferred language, else the first track: show that one.
    final curAudio = audios.any((t) => t.id == cur.id)
        ? cur
        : (audios.where((t) => s.audioLang.isNotEmpty && _sameLang(t.language, s.audioLang)).firstOrNull ?? (audios.isNotEmpty ? audios.first : cur));
    final curSub = s.pickedSub ?? p.state.track.subtitle;
    final children = <Widget>[];
    switch (page) {
      case 'subs':
        children.addAll([
          head(tr('Subtitles')),
          choice(tr('Off'), curSub.id == 'no', () {
            s.pickSubtitle(SubtitleTrack.no());
            Navigator.pop(context);
          }),
          for (final t in embedded)
            choice(s.trackName(t), curSub.id == t.id || (s.served(t) != null && s.isServed(curSub, s.served(t)!)), () {
              s.pickSubtitle(s.timed(t), lang: t.language ?? '');
              Navigator.pop(context);
            }),
          for (final x in s.externalSubs)
            choice('${x['language'] != null ? langName('${x['language']}') : x['file'] ?? tr('File')}${x['title'] != null ? ' · ${x['title']}' : ''}', s.isServed(curSub, x), () {
              s.pickSubtitle(s.fromServer(x), lang: '${x['language'] ?? ''}');
              Navigator.pop(context);
            }),
          if (Poster.admin)
            for (final x in [...s.externalSubs, ...s.embeddedSubs])
              if (x['key'] != null && (s.isServed(curSub, x) || identical(s.served(curSub), x))) ...[
                head('${tr('Subtitle timing')}${((x['offsetMs'] ?? 0) as num) == 0 ? '' : ' · ${decimal(((x['offsetMs'] as num) / 1000).toStringAsFixed(1))} s'}'),
                ListTile(dense: true, title: Text(tr('Synchronize with the sound')), onTap: () { Navigator.pop(context); s.syncSub(x); }),
                ListTile(dense: true, title: Text(tr('0.5 s earlier')), onTap: () { Navigator.pop(context); s.nudgeSub(x, -500); }),
                ListTile(dense: true, title: Text(tr('0.5 s later')), onTap: () { Navigator.pop(context); s.nudgeSub(x, 500); }),
                ListTile(dense: true, title: Text(tr('Reset the timing')), onTap: () { Navigator.pop(context); s.nudgeSub(x, null); }),
              ],
          head(tr('Subtitle size')),
          for (final e in playerSubSizes.entries)
            choice(e.value, s.subSize == e.key, () {
              s.setSubSize(e.key);
              setState(() {});
            }),
        ]);
      case 'quality':
        children.addAll([
          back(tr('Quality')),
          for (final e in playerQualities.entries)
            choice(e.value, s.quality == e.key, () {
              Navigator.pop(context);
              s.setQuality(e.key);
            }),
        ]);
      case 'speed':
        children.addAll([
          back(tr('Playback speed')),
          for (final v in _speeds)
            choice(v == 1 ? tr('Normal') : '${decimal(v)}×', s.speed == v, () {
              s.setSpeed(v);
              setState(() {});
            }),
        ]);
      case 'audio':
        children.addAll([
          back(tr('Audio track')),
          if (serverPick)
            for (final a in fileAudios)
              choice(
                [a['language'] != null ? langName('${a['language']}') : tr('Sound'), '${a['codec'] ?? ''}'.toUpperCase(), if ((a['channels'] ?? 0) != 0) '${a['channels']}ch', a['title'] ?? ''].where((e) => '$e'.isNotEmpty).join(' · '),
                (s.audioIdx ?? fileAudios.first['index']) == a['index'],
                () {
                  Navigator.pop(context);
                  s.audioIdx = (a['index'] as num).toInt();
                  rememberTracks(s.widget.api, s.it, audio: audioCode(a));
                  s.load(s.player.state.position.inMilliseconds);
                },
              )
          else
          for (final t in audios)
            choice(s.trackName(t), curAudio.id == t.id, () {
              p.setAudioTrack(t);
              rememberTracks(s.widget.api, s.it, audio: lang2(t.language));
              Navigator.pop(context);
            }),
        ]);
      case 'sleep':
        void pick(int? m) {
          s.setSleep(m);
          Navigator.pop(context);
          if (m != null) s.tell(tr('Sleep timer: {s}', {'s': s.sleepLabel()}));
        }
        children.addAll([
          back(tr('Sleep timer')),
          choice(tr('Off'), PlayerScreen.sleepAt == null && !PlayerScreen.sleepEnd, () => pick(null)),
          choice(s.it['type'] == 'episode' ? tr('End of this episode') : tr('End of this movie'), PlayerScreen.sleepEnd, () => pick(0)),
          for (final m in _PlayerScreenState.sleepMinutes) choice(tr('{m} minutes', {'m': m}), false, () => pick(m)),
        ]);
      case 'chapters':
        children.addAll([
          back(tr('Chapters')),
          for (final c in s.chapters)
            ListTile(
              dense: true,
              selected: s.chapters.lastWhere((x) => ((x['start'] ?? 0) as num) <= p.state.position.inMilliseconds, orElse: () => s.chapters.first) == c,
              title: Text('${c['title']}'.replaceFirstMapped(RegExp(r'^Chapter (\d+)$'), (m) => tr('Chapter {m}', {'m': m[1]}))),
              trailing: Text(fmtClock((c['start'] ?? 0) as int), style: const TextStyle(color: Colors.white60)),
              onTap: () {
                p.seek(Duration(milliseconds: (c['start'] ?? 0) as int));
                Navigator.pop(context);
              },
            ),
        ]);
      default:
        children.addAll([
          entry(tr('Quality'), playerQualities[s.quality] ?? s.quality, 'quality'),
          entry(tr('Playback speed'), s.speed == 1 ? tr('Normal') : '${decimal(s.speed)}×', 'speed'),
          if (serverPick || audios.length > 1) entry(tr('Audio track'), serverPick ? tr('choose') : audios.where((t) => t.id == curAudio.id).map(s.trackName).firstOrNull ?? tr('Default'), 'audio'),
          if (s.chapters.isNotEmpty) entry(tr('Chapters'), '${s.chapters.length}', 'chapters'),
          choice(tr('Night mode'), s.night, () {
            s.setNight(!s.night);
            setState(() {});
          }),
          entry(tr('Sleep timer'), s.sleepLabel(), 'sleep'),
          if (s.it['type'] == 'episode' || s.queue.isNotEmpty)
            choice(tr('Play the next episode by itself'), s.autoNext, () {
              s.autoNext = !s.autoNext;
              s.savePref('autoNext', s.autoNext);
              setState(() {});
            }),
        ]);
    }
    final size = MediaQuery.of(context).size;
    return Dialog(
      alignment: Alignment.bottomRight,
      insetPadding: const EdgeInsets.fromLTRB(16, 16, 16, 80),
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: 260, maxHeight: (size.height - 100).clamp(160.0, 300.0)),
        child: ListTileTheme(
          data: const ListTileThemeData(dense: true, minVerticalPadding: 0, visualDensity: VisualDensity(vertical: -3), titleTextStyle: TextStyle(fontSize: 13, color: Colors.white), horizontalTitleGap: 6),
          child: ListView(shrinkWrap: true, padding: const EdgeInsets.symmetric(vertical: 4), children: children),
        ),
      ),
    );
  }
}

/// The controls of the small window on Windows and macOS: dragging it anywhere, double click back to the big
/// window; with the mouse over it play / pause, back to big and close (stops), as the browser's small window.
/// Under the seek bar on phones and TVs, as in Plex: the time played (left) or still to go (right, "-37:01").
class _TimeLabel extends StatelessWidget {
  const _TimeLabel({required this.player, this.remaining = false});
  final Player player;
  final bool remaining;

  @override
  Widget build(BuildContext context) => StreamBuilder<Duration>(
        stream: player.stream.position,
        builder: (_, snap) {
          final pos = (snap.data ?? player.state.position).inMilliseconds;
          final dur = player.state.duration.inMilliseconds;
          if (remaining && dur <= 0) return const SizedBox();
          return Text(remaining ? '-${fmtClock((dur - pos).clamp(0, dur))}' : fmtClock(pos),
              style: TextStyle(height: 1, fontSize: onTv ? 16 : 13, color: Colors.white));
        },
      );
}

class _PipControls extends StatefulWidget {
  final Player player;
  final VoidCallback onBack;
  final VoidCallback onClose;
  const _PipControls({required this.player, required this.onBack, required this.onClose});
  @override
  State<_PipControls> createState() => _PipControlsState();
}

class _PipControlsState extends State<_PipControls> {
  bool hover = false;

  Widget round(IconData icon, String tip, VoidCallback onTap, {double size = 20}) => Tooltip(
        message: tip,
        child: Material(
          color: Colors.black54,
          shape: const CircleBorder(),
          child: InkWell(customBorder: const CircleBorder(), onTap: onTap, child: Padding(padding: const EdgeInsets.all(6), child: Icon(icon, size: size, color: Colors.white))),
        ),
      );

  @override
  Widget build(BuildContext context) => MouseRegion(
        onEnter: (_) => setState(() => hover = true),
        onExit: (_) => setState(() => hover = false),
        child: Stack(fit: StackFit.expand, children: [
          DragToMoveArea(child: GestureDetector(onDoubleTap: widget.onBack, child: const ColoredBox(color: Colors.transparent))),
          if (hover) ...[
            Positioned(
              top: 6,
              right: 6,
              child: Row(children: [
                round(Icons.open_in_full, tr('Back to the big player'), widget.onBack, size: 18),
                const SizedBox(width: 6),
                round(Icons.close, tr('Close'), widget.onClose, size: 18),
              ]),
            ),
            Center(
              child: StreamBuilder<bool>(
                stream: widget.player.stream.playing,
                initialData: widget.player.state.playing,
                builder: (_, snap) => round(snap.data == true ? Icons.pause : Icons.play_arrow, snap.data == true ? tr('Pause') : tr('Play'), widget.player.playOrPause, size: 30),
              ),
            ),
          ],
        ]),
      );
}
