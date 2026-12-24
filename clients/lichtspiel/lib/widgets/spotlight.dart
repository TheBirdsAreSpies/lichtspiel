import 'dart:async';
import 'dart:math';
import 'dart:ui' show ImageFilter;
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../clock.dart';
import '../screens/home.dart' show openItem;
import '../screens/player.dart';
import '../theme.dart';
import 'bar.dart';
import 'pick.dart' show minutesText, playNext;
import 'tv_field.dart' show onTv;
import 'versions.dart';
import '../i18n.dart';
import 'kept_image.dart';

/// One title of the banner and the row it comes from ("Weiterschauen", "Neu hinzugefügt" …).
typedef Spot = ({Map<String, dynamic> it, String label});

/// A title not seen yet: a movie or episode not watched, a show or season with an episode not watched.
bool unseen(Map<String, dynamic> it) {
  num n(String k) => (it[k] ?? 0) as num;
  return it['type'] == 'show' || it['type'] == 'season' ? n('leafCount') == 0 || n('viewedLeafCount') < n('leafCount') : n('viewCount') == 0;
}

/// The banner's titles, as in the web app, by what "Customize home" chose there ([from]): "mixed" (where
/// you left off first, then what is new), "new", "watchlist" or "random" (the titles in [random]). Nothing
/// seen already, except what you are in the middle of; one title per show; at most five. A choice with
/// nothing to show falls back to "mixed"; nothing new and nothing started: whatever the other rows hold.
List<Spot> spotsOf(List<Map<String, dynamic>> hubs, {String from = 'mixed', List<Spot> random = const []}) {
  List<(Map<String, dynamic>, String)> of(String id, int n, {bool all = false}) {
    final h = hubs.where((h) => h['hubIdentifier'] == id).firstOrNull;
    return [
      for (final m in ((h?['Metadata'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).where((m) => all || unseen(m)).take(n)) (m, tr('${h!['title']}')),
    ];
  }

  List<(Map<String, dynamic>, String)> fresh() => [...of('recentlyAddedMovies', 4), ...of('recentlyAddedEpisodes', 3)];
  List<(Map<String, dynamic>, String)> mixed() {
    final p = [...of('continueWatching', 2, all: true), ...fresh()];
    if (p.isEmpty) {
      for (final h in hubs) {
        for (final m in ((h['Metadata'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).where(unseen).take(3)) {
          p.add((m, tr('${h['title']}')));
        }
      }
    }
    return p;
  }

  var pool = switch (from) {
    'new' => fresh(),
    'watchlist' => of('watchlist', 8),
    'random' => [for (final s in random) (s.it, s.label)],
    _ => mixed(),
  };
  if (pool.isEmpty) pool = mixed();
  final seen = <String>{};
  final out = <Spot>[];
  for (final (it, label) in pool) {
    if (it['missing'] == true || !const {'movie', 'show', 'season', 'episode'}.contains(it['type'])) continue;
    if (!seen.add(_artId(it))) continue;
    out.add((it: it, label: label));
    if (out.length >= 5) break;
  }
  return out;
}

String _artId(Map<String, dynamic> it) => '${it['grandparentRatingKey'] ?? (it['type'] == 'season' ? it['parentRatingKey'] : null) ?? it['ratingKey'] ?? it['id']}';

/// The home screen's banner: a few titles in turn, big, over their backdrop. Each stays about nine
/// seconds (the bar in its dot shows how long), a swipe or a dot picks another; a finger on it holds it.
/// Nothing turns by itself when the system asks for less motion.
class Spotlight extends StatefulWidget {
  final Api api;
  final List<Spot> spots;
  const Spotlight({super.key, required this.api, required this.spots});
  @override
  State<Spotlight> createState() => _SpotlightState();
}

class _SpotlightState extends State<Spotlight> with SingleTickerProviderStateMixin, AutomaticKeepAliveClientMixin {
  // Kept while the start page scrolls it out of sight: back up, it is where it was, with its logos loaded.
  @override
  bool get wantKeepAlive => true;

  static const stay = Duration(seconds: 9);
  late final AnimationController run = AnimationController(vsync: this, duration: stay)..addStatusListener(_ran);
  int cur = 0;
  bool quick = false; // the last change was by hand (a swipe, a dot): the picture fades in faster
  int shown = 0; // counts each change, so the picture's zoom and the text's rise start again
  final seen = <int>{0}; // the pictures asked for so far (each only once it is shown)
  final zoomed = <int, int>{}; // picture → the change that showed it last (its zoom runs from there, also while it fades out)
  final logos = <String, String>{}; // title id → its logo ('' while asked for or when it has none)
  final pending = <String>{}; // titles whose logo is still being looked for: their name waits unseen meanwhile
  final later = <String, String>{}; // logos that came after the wait: they show from the next change on
  // Around the text's buttons: a remote on them goes along to the next title's (they are new ones at each change).
  final area = FocusNode(canRequestFocus: false, skipTraversal: true, debugLabel: 'Spotlight');
  int? refocus; // the button (0 the first) the remote was on before the change, until the next title's are there

  Api get api => widget.api;
  bool get calm => MediaQuery.maybeDisableAnimationsOf(context) ?? false;

  bool? wasCalm;
  bool away = false; // the page is scrolled so far down that the banner is out of sight: nothing moves meanwhile
  ScrollPosition? _page;

  void _scrolled() {
    final box = context.findRenderObject() as RenderBox?, p = _page;
    if (p == null || box == null || !box.hasSize) return;
    // (It is the first on the page, below the bar at most.)
    final out = p.pixels > box.size.height + 120;
    if (out == away) return;
    setState(() => away = out);
    if (out) {
      run.stop();
    } else if (widget.spots.length > 1 && !calm) {
      run.forward();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final page = Scrollable.maybeOf(context, axis: Axis.vertical)?.position;
    if (page != _page) {
      _page?.removeListener(_scrolled);
      _page = page?..addListener(_scrolled);
    }
    // At the start, and when the system's wish for less motion changes (not on every resize).
    if (wasCalm != calm) {
      wasCalm = calm;
      _turn();
    }
  }

  @override
  void didUpdateWidget(Spotlight old) {
    super.didUpdateWidget(old);
    String ids(List<Spot> s) => s.map((x) => '${x.it['ratingKey']}').join(',');
    // A new list (a scan brought new titles) starts at the first; the same keeps its place.
    if (ids(old.spots) != ids(widget.spots)) {
      cur = 0;
      shown++;
      seen
        ..clear()
        ..add(0);
      _turn();
    }
  }

  @override
  void dispose() {
    _page?.removeListener(_scrolled);
    run.dispose();
    area.dispose();
    super.dispose();
  }

  /// Looks for a title's logo once; done when it is loaded, when there is none, or after the wait below.
  Future<void> _logo(Map<String, dynamic> it) {
    final id = '${it['ratingKey']}';
    if (it['type'] == 'episode' || it['type'] == 'season' || logos.containsKey(id)) return Future.value();
    logos[id] = '';
    pending.add(id);
    var waited = false;
    // The name does not show as text first and then turn into the logo: the text waits until the logo is loaded,
    // or it is clear there is none, at most 3 seconds (a slow server shows the name then).
    Future<void> look() async {
      final d = await api.item(id);
      final l = '${d['clearLogo'] ?? ''}';
      if (l.isEmpty || !mounted) return;
      final url = api.img(l);
      await precacheImage(keptPicture(url, headers: api.auth), context, onError: (_, _) {});
      // Too late for this showing: it is kept for the next change, so it does not pop in under the name.
      (waited ? later : logos)[id] = url;
    }
    return look().timeout(const Duration(seconds: 3)).catchError((_) {}).whenComplete(() {
      waited = true;
      if (mounted) setState(() => pending.remove(id));
    });
  }

  /// The next title's picture, asked for while this one shows, so it comes up whole; then the one before, for a swipe back.
  Future<void> _ahead() async {
    final n = widget.spots.length, at = cur;
    for (final i in {(at + 1) % n, (at + n - 1) % n}) {
      if (i == at || !mounted || at != cur || n != widget.spots.length) return;
      await precacheImage(ResizeImage(keptPicture(_art(widget.spots[i].it), headers: api.auth), width: 1600), context, onError: (_, _) {});
    }
  }

  /// Starts the bar of the shown title again (or keeps it still when nothing should turn).
  void _turn() {
    if (widget.spots.isEmpty) return;
    // All titles' logos (at most five, each looked for only once), so none comes up late, also when a dot or a
    // swipe jumps ahead; the shown one first and alone, so the others do not hold it up on a cold start.
    final n = widget.spots.length;
    _logo(widget.spots[cur % n].it).whenComplete(() {
      if (!mounted || n != widget.spots.length) return;
      for (var k = 1; k < n; k++) {
        _logo(widget.spots[(cur + k) % n].it);
      }
    });
    _ahead();
    run.value = 0;
    if (widget.spots.length > 1 && !calm && !away) run.forward();
  }

  void _ran(AnimationStatus s) {
    if (s == AnimationStatus.completed && mounted) go(cur + 1);
  }

  void go(int i, {bool byHand = false}) {
    final n = widget.spots.length;
    if (n == 0 || !mounted) return;
    // The remote on a button stays on the same one of the next title (or its last, if it has fewer).
    final buttons = area.traversalDescendants.toList();
    final at = buttons.indexWhere((b) => b.hasPrimaryFocus);
    if (at >= 0) refocus = at;
    // As in the web app the next one fades in over the shown one (after the last comes the first again).
    setState(() {
      logos.addAll(later);
      later.clear();
      cur = i % n;
      quick = byHand;
      shown++;
      seen.add(cur);
      zoomed[cur] = shown;
    });
    _turn();
  }

  Future<void> play(Map<String, dynamic> it) async {
    if (it['type'] == 'show' || it['type'] == 'season') return playNext(context, api, it);
    final chosen = await chooseVersion(context, it);
    if (chosen == null || !mounted) return;
    await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: chosen)));
  }

  /// Puts the remote back on the next title's buttons once they are there (its text may still wait for the logo);
  /// not when it went elsewhere meanwhile.
  void _refocus() {
    final i = refocus;
    if (i == null || !mounted) return;
    final p = FocusManager.instance.primaryFocus;
    if (p != null && p is! FocusScopeNode && !area.hasFocus) {
      refocus = null;
      return;
    }
    final buttons = area.traversalDescendants.toList();
    if (buttons.isEmpty) return;
    refocus = null;
    if (!area.hasFocus) buttons[min(i, buttons.length - 1)].requestFocus();
  }

  String _art(Map<String, dynamic> it) => api.img('/library/metadata/${_artId(it)}/art?v=${it['updatedAt'] ?? 0}');

  @override
  Widget build(BuildContext context) {
    super.build(context); // (keep alive)
    final narrow = isNarrow(context);
    final size = MediaQuery.sizeOf(context);
    final low = size.height < 640; // a TV (960 × 540) or a low window: less text, so the logo is not cut off at the top
    // As tall as in the web app: with the window (58 % of it, 340 to 580 px; on a phone up to 66 %, at most 520),
    // so a big screen shows more of the picture instead of a strip of it.
    final height = narrow ? (size.height * .66).clamp(400.0, 520.0) : (size.height * .58).clamp(340.0, 580.0);
    final n = widget.spots.length;
    final bg = Theme.of(context).scaffoldBackgroundColor;
    if (refocus != null) WidgetsBinding.instance.addPostFrameCallback((_) => _refocus());
    return TickerMode(enabled: !away, child: SizedBox(
      height: height,
      child: Listener(
        // A finger on the banner holds it; letting go runs on.
        onPointerDown: (_) => run.stop(),
        onPointerUp: (_) => n > 1 && !calm ? run.forward() : null,
        onPointerCancel: (_) => n > 1 && !calm ? run.forward() : null,
        child: GestureDetector(
          // A swipe sideways goes to the next or the one before, as in the web app.
          onHorizontalDragEnd: (d) {
            final v = d.primaryVelocity ?? 0;
            if (n > 1 && v.abs() > 200) go(cur + (v < 0 ? 1 : n - 1), byHand: true);
          },
          child: ClipRect(
            child: Stack(fit: StackFit.expand, children: [
              ColoredBox(color: context.hair),
              // The pictures lie on each other and the shown one fades in (1.1 s) while it slowly comes closer (14 s).
              // (Each on a layer of its own: its slow zoom does not draw the text over it anew in every frame.)
              for (var i = 0; i < n; i++)
                if (seen.contains(i))
                  IgnorePointer(
                    child: RepaintBoundary(child: AnimatedOpacity(
                      opacity: i == cur ? 1 : 0,
                      duration: calm ? Duration.zero : Duration(milliseconds: quick ? 350 : 1100),
                      child: TweenAnimationBuilder<double>(
                        key: ValueKey('zoom$i-${zoomed[i] ?? 0}'),
                        tween: Tween(begin: calm ? 1 : 1.07, end: 1),
                        duration: const Duration(seconds: 14),
                        curve: Curves.easeOut,
                        builder: (_, s, child) => Transform.scale(scale: s, child: child),
                        // The web app's "center 25%": a little below the top, where faces are seldom cut off.
                        child: keptImage(_art(widget.spots[i].it), headers: api.auth, fit: BoxFit.cover, alignment: const Alignment(0, -.5), cacheWidth: 1600, gaplessPlayback: true, errorBuilder: (_, _, _) => const SizedBox.shrink()),
                      ),
                    )),
                  ),
              // Into the page's own colour towards the text: from the left and from below on a computer, from below on a phone.
              IgnorePointer(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: narrow
                        ? LinearGradient(begin: Alignment.bottomCenter, end: Alignment.topCenter, colors: [bg, bg.withValues(alpha: .85), bg.withValues(alpha: 0)], stops: const [0, .38, .75])
                        : LinearGradient(colors: [bg, bg.withValues(alpha: .75), bg.withValues(alpha: 0)], stops: const [0, .32, .68]),
                  ),
                ),
              ),
              if (!narrow)
                IgnorePointer(
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      gradient: LinearGradient(begin: Alignment.bottomCenter, end: Alignment.topCenter, colors: [bg, bg.withValues(alpha: .4), bg.withValues(alpha: 0)], stops: const [0, .3, .6]),
                    ),
                  ),
                ),
              if (n > 0)
                Positioned(
                  left: narrow ? 14 : 32,
                  right: narrow ? 14 : null,
                  top: 12,
                  bottom: narrow ? 44 : low ? 40 : 56,
                  // Should it still be too tall, the text shrinks a little rather than losing its top.
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    alignment: Alignment.bottomLeft,
                    child: ConstrainedBox(
                      // The web app's width: min(580 px, 58 %).
                      constraints: BoxConstraints(maxWidth: narrow ? size.width - 28 : min(580.0, size.width * .58)),
                      // A remote on its buttons does not hold it (on a TV it starts there): it goes along to the next title's.
                      child: Focus(focusNode: area, child: _body(widget.spots[cur], narrow, low)),
                    ),
                  ),
                ),
              if (n > 1)
                Positioned(
                  left: narrow ? 0 : null,
                  right: narrow ? 0 : 22,
                  bottom: narrow ? 6 : 18,
                  child: RepaintBoundary(child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, children: [
                    for (var k = 0; k < n; k++)
                      Tooltip(
                        message: '${widget.spots[k].it['grandparentTitle'] ?? widget.spots[k].it['title']}',
                        child: InkWell(
                          onTap: () => go(k, byHand: true),
                          canRequestFocus: !onTv, // (a remote goes from the buttons to the rows below, not to the dots)
                          customBorder: const StadiumBorder(),
                          // A bigger place to tap than the dot.
                          child: Padding(padding: EdgeInsets.symmetric(horizontal: narrow ? 6 : 4, vertical: narrow ? 14 : 10), child: _dot(k)),
                        ),
                      ),
                  ])),
                ),
            ]),
          ),
        ),
      ),
    ));
  }

  /// As in the web app: a pale dot, the shown one long with the accent colour running through it.
  Widget _dot(int k) {
    final on = k == cur;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 350),
      curve: const Cubic(.2, .8, .2, 1),
      width: on ? 34 : 8,
      height: 8,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(color: context.soft.withValues(alpha: .35), borderRadius: BorderRadius.circular(4)),
      child: on
          ? AnimatedBuilder(
              animation: run,
              builder: (_, _) => FractionallySizedBox(
                alignment: Alignment.centerLeft,
                widthFactor: widget.spots.length > 1 && !calm ? run.value : 1,
                child: ColoredBox(color: context.accent),
              ),
            )
          : null,
    );
  }

  /// The text of a title: it rises into place (0.7 s, one part after the other) each time another is shown.
  Widget _body(Spot s, bool narrow, bool low) {
    final it = s.it;
    final type = '${it['type']}';
    final show = type == 'episode' || type == 'season';
    final title = '${type == 'episode' ? it['grandparentTitle'] : type == 'season' ? it['parentTitle'] : it['title']}';
    final dur = (it['duration'] ?? 0) as num, off = (it['viewOffset'] ?? 0) as num;
    final sub = type == 'episode' ? 'S${it['parentIndex'] ?? 0} E${it['index'] ?? 0} · ${it['title']}' : type == 'season' ? '${it['title']}' : '';
    final rest = [
      if (it['year'] != null) '${it['year']}',
      if (dur > 0 && type != 'show') minutesText(dur),
      for (final g in (it['genres'] as List? ?? const []).take(2)) '$g',
    ].join(' · ');
    final facts = [sub, rest].where((x) => x.isNotEmpty).join(' · ');
    final playable = it['missing'] != true && (type == 'movie' || type == 'episode');
    final leaves = ((it['leafCount'] ?? 0) as num) > 0;
    final logo = show ? '' : logos['${it['ratingKey']}'] ?? '';
    final text = Theme.of(context).colorScheme.onSurface;
    final bg = Theme.of(context).scaffoldBackgroundColor;
    final width = MediaQuery.sizeOf(context).width;
    final heading = Text(title,
        maxLines: 2,
        overflow: TextOverflow.ellipsis,
        style: TextStyle(
          color: text,
          fontSize: (width * .042).clamp(28.0, 50.0),
          fontWeight: FontWeight.w800,
          height: 1.05,
          letterSpacing: -.3,
          shadows: [Shadow(color: bg.withValues(alpha: .6), blurRadius: 16, offset: const Offset(0, 2))],
        ));
    const pill = StadiumBorder();
    const pad = EdgeInsets.symmetric(horizontal: 22, vertical: 14);
    // In the accent colour, as the web app's: a drawn play icon (the ▶ character is a coloured emoji on Android).
    Widget playButton(String label) => FilledButton.icon(
          style: FilledButton.styleFrom(
            shape: pill,
            padding: const EdgeInsets.fromLTRB(16, 14, 22, 14),
            backgroundColor: context.accent,
            foregroundColor: context.onAccent,
            textStyle: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
          ),
          onPressed: () => play(it),
          icon: const Icon(Icons.play_arrow_rounded, size: 26),
          label: Text(label),
        );
    final parts = <Widget>[
      if (s.label.isNotEmpty) Padding(padding: const EdgeInsets.only(bottom: 10), child: Text(s.label.toUpperCase(), style: TextStyle(color: context.accent, fontWeight: FontWeight.w700, letterSpacing: 1.7, fontSize: 12))),
      Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: logo.isNotEmpty
            ? ConstrainedBox(
                constraints: BoxConstraints(maxHeight: narrow ? 90 : low ? 84 : 130, maxWidth: min(440.0, width - 28)),
                child: keptImage(logo, headers: api.auth, fit: BoxFit.contain, alignment: Alignment.bottomLeft, semanticLabel: title, errorBuilder: (_, _, _) => heading),
              )
            : heading,
      ),
      if (facts.isNotEmpty) Padding(padding: const EdgeInsets.only(bottom: 12), child: Text(facts, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: context.dim, fontSize: 14))),
      if ('${it['summary'] ?? ''}'.isNotEmpty)
        Padding(
          padding: EdgeInsets.only(bottom: narrow || low ? 14 : 20),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 520),
            child: Text('${it['summary']}', maxLines: narrow || low ? 2 : 3, overflow: TextOverflow.ellipsis, style: TextStyle(color: text, height: 1.55, fontSize: narrow ? 14 : 15)),
          ),
        ),
      Wrap(spacing: 10, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (playable)
          playButton(off >= 1000 ? tr('Resume from {time}', {'time': fmtClock(off)}) : tr('Play'))
        else if ((type == 'show' || type == 'season') && leaves)
          playButton(tr('Play next episode')),
        // "More info" on a frosted, half see-through pill, as in the web app. (Not frosted on a phone: the picture has
        // all but faded there, and the blur is worked out anew in every frame of a scroll.)
        ClipRRect(
          borderRadius: BorderRadius.circular(999),
          child: BackdropFilter(
            enabled: !narrow,
            filter: ImageFilter.blur(sigmaX: 8, sigmaY: 8),
            child: OutlinedButton(
              style: OutlinedButton.styleFrom(
                shape: pill,
                padding: pad,
                foregroundColor: text,
                backgroundColor: Theme.of(context).colorScheme.surfaceContainerHighest.withValues(alpha: .65),
                side: BorderSide(color: context.hair2),
                textStyle: const TextStyle(fontSize: 16),
              ),
              onPressed: () => openItem(context, api, it),
              child: Text(tr('More info')),
            ),
          ),
        ),
      ]),
    ];
    // While the logo is still looked for the whole text waits unseen, and then rises with the logo already in it:
    // nothing pops in afterwards and nothing moves when the name turns into the logo.
    if (pending.contains('${it['ratingKey']}')) return const SizedBox.shrink();
    return Column(
      key: ValueKey('body$cur-$shown'),
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        for (var i = 0; i < parts.length; i++)
          calm
              ? parts[i]
              : TweenAnimationBuilder<double>(
                  tween: Tween(begin: 0, end: 1),
                  duration: Duration(milliseconds: 700 + i * 60),
                  curve: Interval(i * 60 / (700 + i * 60), 1, curve: const Cubic(.2, .8, .2, 1)),
                  builder: (_, v, child) => Opacity(opacity: v, child: Transform.translate(offset: Offset(0, 16 * (1 - v)), child: child)),
                  child: parts[i],
                ),
      ],
    );
  }
}
