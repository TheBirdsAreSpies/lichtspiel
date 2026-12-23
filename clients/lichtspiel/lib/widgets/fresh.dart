import 'dart:async';
import 'package:material_ui/material_ui.dart';
import 'activity.dart';
import 'poster.dart';
import 'tv_field.dart' show onTv;

/// New titles come into a page that is open (the start page, a library), as in the Vue web app (fresh.ts): [load]
/// reads it again in place when the server finished something (the owner's [Activity] knows), when the app comes
/// back to the front, and every few minutes (for everyone else). At most every 8 seconds, and not while the app is
/// out of sight. It waits while the page is not the one shown, something lies on top of it, it is not [ready], or
/// a TV's remote is on a poster (another title would slip under it).
class QuietRefresh {
  static const pause = Duration(seconds: 8), again = Duration(seconds: 2), every = Duration(minutes: 3);

  final State state;
  final Future<void> Function() load;
  final bool Function()? ready;
  late final Timer _regularly;
  late final AppLifecycleListener _life;
  Timer? _waiting;
  DateTime _loadedAt = DateTime.now();

  QuietRefresh(this.state, this.load, {this.ready}) {
    Activity.finished.addListener(soon);
    _regularly = Timer.periodic(every, (_) => soon());
    _life = AppLifecycleListener(onShow: soon);
  }

  void dispose() {
    Activity.finished.removeListener(soon);
    _regularly.cancel();
    _waiting?.cancel();
    _life.dispose();
  }

  /// The page was loaded just now: what was waiting is done with it.
  void loaded() {
    _loadedAt = DateTime.now();
    _waiting?.cancel();
    _waiting = null;
  }

  void soon() {
    final left = _loadedAt.add(pause).difference(DateTime.now());
    _wait(left.isNegative ? Duration.zero : left);
  }

  /// The page is shown again (its tab was chosen): at once, also with a TV's remote on its way to a poster.
  void opened() {
    if (DateTime.now().difference(_loadedAt) < pause) return soon();
    _waiting?.cancel();
    _waiting = null;
    _wait(Duration.zero, opened: true);
  }

  void _wait(Duration d, {bool opened = false}) => _waiting ??= Timer(d, () => _run(opened));

  Future<void> _run(bool opened) async {
    _waiting = null;
    final app = WidgetsBinding.instance.lifecycleState;
    if (!state.mounted || app == AppLifecycleState.hidden || app == AppLifecycleState.paused) return;
    final context = state.context;
    final onPoster = onTv && !opened && FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<Poster>() != null;
    if (onPoster || !Visibility.of(context) || !(ModalRoute.of(context)?.isCurrent ?? true) || !(ready?.call() ?? true)) return _wait(again);
    loaded();
    try {
      await load();
    } catch (_) {/* the next round tries again */}
  }
}
