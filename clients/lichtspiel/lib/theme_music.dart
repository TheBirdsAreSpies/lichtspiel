import 'dart:async';
import 'package:flutter/widgets.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'api.dart';

/// A title's theme music, quietly while its page is open, as the web app (web/pages.js, startTheme) does:
/// a movie's or a show's own; a season's or an episode's page goes on with its show's, so it keeps playing
/// on the way down. It fades out when a video starts, on another kind of page and when the app goes to the
/// background. A page plays it once: after the player it does not start again; going back to a page from
/// another one does. Off, or only once instead of over and over: Settings → Playback (this device). While it plays,
/// the page has a button that mutes it ([sound], [mute]); muted stays for the next pages too, until it is unmuted.
///
/// It watches the app's navigator (MaterialApp.navigatorObservers); the pages say what they are:
/// [DetailScreen] with [pending] and [page], [PlayerScreen] with [player].
class ThemeMusic extends NavigatorObserver with WidgetsBindingObserver {
  ThemeMusic._();
  static final instance = ThemeMusic._();
  static const _volume = 50.0, _fade = Duration(seconds: 2);
  static const playKey = 'themeMusic', loopKey = 'themeLoop', mutedKey = 'themeMuted';

  /// Whether a theme plays, and whether it is muted: for the page's button.
  final sound = ValueNotifier<({bool playing, bool muted})>((playing: false, muted: false));
  bool _muted = false;

  // (Not at once: a page may be just being built.)
  void _tell(bool playing) => scheduleMicrotask(() => sound.value = (playing: playing && _p != null, muted: _muted));

  /// Mutes what plays, or unmutes it; it goes on meanwhile.
  Future<void> mute(bool on) async {
    _muted = on;
    _tell(true);
    _p?.setVolume(on ? 0 : _volume).catchError((_) {});
    await (await SharedPreferences.getInstance()).setBool(mutedKey, on);
  }

  /// The player for a theme (the tests put a stand-in for mpv here).
  @visibleForTesting
  static Player Function() makePlayer = Player.new;

  /// The title pages: their route → the item whose theme they play ('' none, null not known yet).
  final _pages = <Route<dynamic>, String?>{};
  final _players = <Route<dynamic>>{};
  String? _id; // the theme of the page on top: playing, or played already there (then not started again)
  Player? _p;
  Api? _api;
  bool _watching = false;

  /// Once, in main: also hears the app go to the background.
  void watchApp() {
    if (_watching) return;
    _watching = true;
    WidgetsBinding.instance.addObserver(this);
  }

  /// A title page, as soon as it is built (its theme not known yet: what plays now goes on meanwhile).
  void pending(Route<dynamic>? route) {
    if (route != null) _pages.putIfAbsent(route, () => null);
  }

  /// The title page's theme, once its item is loaded: [id] the item with the theme, '' none.
  void page(Route<dynamic>? route, Api api, String id) {
    if (route == null) return;
    _api = api;
    _pages[route] = id;
    if (route.isCurrent) _start(id);
  }

  /// The title page is gone.
  void gone(Route<dynamic>? route) => _pages.remove(route);

  /// The player opens: the music fades out (and its page has had its turn).
  void player(Route<dynamic>? route) {
    if (route != null) _players.add(route);
    _stop();
  }

  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) {
    if (route is! PageRoute) return; // a menu, a dialog: the music goes on
    // The new page says what it is while it is built, so the decision waits for the end of that frame.
    WidgetsBinding.instance.addPostFrameCallback((_) => _settle(route));
  }

  void _settle(Route<dynamic> route) {
    if (!route.isCurrent || _players.contains(route)) return;
    if (!_pages.containsKey(route)) return _stop(clear: true); // another kind of page
    final id = _pages[route];
    if (id != null) _start(id); // (null: it starts when the page knows its title)
  }

  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) {
    if (route is! PageRoute) return;
    _pages.remove(route);
    final fromPlayer = _players.remove(route);
    if (previousRoute == null || !_pages.containsKey(previousRoute)) return _stop(clear: true);
    final id = _pages[previousRoute];
    // Back from the player: the page has had its music. Back from another page: it plays again.
    if (!fromPlayer && id != null) _start(id);
  }

  @override
  void didRemove(Route<dynamic> route, Route<dynamic>? previousRoute) {
    _pages.remove(route);
    _players.remove(route);
  }

  @override
  void didReplace({Route<dynamic>? newRoute, Route<dynamic>? oldRoute}) {
    if (oldRoute != null) didRemove(oldRoute, null);
    if (newRoute != null) didPush(newRoute, null);
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused || state == AppLifecycleState.hidden) _stop();
  }

  Future<void> _start(String id) async {
    if (_id == id) return; // playing, or played on this page already
    _stop();
    _id = id;
    final api = _api;
    if (id.isEmpty || api == null) return;
    final prefs = await SharedPreferences.getInstance();
    if (prefs.getBool(playKey) == false || _id != id || _p != null) return;
    _muted = prefs.getBool(mutedKey) ?? false;
    final p = makePlayer();
    _p = p;
    // No theme (404) or it cannot be played: quietly nothing.
    p.stream.error.listen((_) => _drop(p));
    p.stream.completed.listen((done) {
      if (done) _drop(p);
    });
    try {
      await p.setVolume(_muted ? 0 : _volume);
      await p.setPlaylistMode(prefs.getBool(loopKey) == false ? PlaylistMode.none : PlaylistMode.single);
      if (_p != p) return;
      await p.open(Media(api.abs('/library/metadata/$id/theme'), httpHeaders: api.auth));
      _tell(true);
    } catch (_) {
      _drop(p);
    }
  }

  /// Done playing (or failed): let go of it, the page keeps its turn.
  void _drop(Player p) {
    if (_p == p) {
      _p = null;
      _tell(false);
    }
    p.dispose();
  }

  /// Fades out what plays; [clear]: the next page with this theme plays it again.
  void _stop({bool clear = false}) {
    if (clear) _id = null;
    final p = _p;
    _p = null;
    if (p == null) return;
    _tell(false);
    const step = Duration(milliseconds: 100);
    final from = p.state.volume;
    Timer.periodic(step, (t) {
      final v = from - from * t.tick * step.inMilliseconds / _fade.inMilliseconds;
      if (v > 0) {
        p.setVolume(v).catchError((_) {});
      } else {
        t.cancel();
        p.dispose();
      }
    });
  }
}
