import 'dart:async';
import 'dart:math';
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../theme.dart';
import 'page_tint.dart';
import 'pick.dart' show minutesText;
import 'kept_image.dart';

/// The start page on a TV, as Plex's: its top shows the title the remote is on, big, over its backdrop
/// (on the right, fading into the page) and the page in its colours ([PageTint]): the logo (or the name),
/// for an episode its title, the year (an episode's date), length, genres and age rating, two lines of the
/// plot and the first of the cast. The rows lie below it ([rows]), the one with the remote always right
/// under it (TvRows with pin): those above it go out of sight at the top, as in Plex. A clock in the
/// corner. A poster in focus tells it ([TvHome.focused]); what is not a poster leaves the last one shown.
///
/// With the banner ([banner]: the rows' first row holds it in a [TvHomeBanner]) the page starts as on a phone:
/// the banner turning at the very top, the rows under it, and no title at the top. With the remote down in the
/// rows the top shows the title it is on, as above, and the banner goes out of sight; ▲ back to it brings the
/// banner down again.
class TvHome extends StatefulWidget {
  final Api api;
  /// Shown before the remote is on a poster (the first row's first title).
  final Map<String, dynamic>? first;
  final Widget rows;
  /// The rows begin with the banner (in a [TvHomeBanner]).
  final bool banner;
  const TvHome({super.key, required this.api, required this.first, required this.rows, this.banner = false});

  /// A poster got the remote: the top shows its title (when the poster is on the start page).
  static void focused(BuildContext context, Map<String, dynamic> item) => context.findAncestorStateOfType<_TvHomeState>()?._want(item);

  @override
  State<TvHome> createState() => _TvHomeState();
}

class _TvHomeState extends State<TvHome> {
  Map<String, dynamic>? shown; // the title, with what its own page knows of it under 'hero'
  final known = <String, Map<String, dynamic>>{}; // a movie's or show's id → its logo, cast, genres …
  Timer? wait;
  int asked = 0;
  /// The rows, to tell the remote in them from the remote in the menu at the side.
  final rowsNode = FocusNode(canRequestFocus: false, skipTraversal: true, debugLabel: 'TvHome rows');
  /// The banner at the top instead of the title (the remote on the banner, or not in the rows yet).
  late bool onBanner = widget.banner;

  Api get api => widget.api;

  @override
  void initState() {
    super.initState();
    final f = widget.first;
    if (f != null) _want(f, now: true);
    FocusManager.instance.addListener(_moved);
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_moved);
    rowsNode.dispose();
    wait?.cancel();
    super.dispose();
  }

  /// The remote moved: on the banner it shows the banner, anywhere else in the rows the title at the top. (In
  /// the menu at the side the page stays as it is.)
  void _moved() {
    final now = FocusManager.instance.primaryFocus;
    if (!widget.banner || now == null || !now.ancestors.contains(rowsNode)) return;
    final banner = now.ancestors.any((n) => n is _BannerNode);
    if (banner != onBanner && mounted) setState(() => onBanner = banner);
  }

  static String _id(Map<String, dynamic> it) => '${it['ratingKey'] ?? it['id']}';

  /// The movie or show a title belongs to (an episode's or season's show): its logo, cast and backdrop.
  static String _top(Map<String, dynamic> it) => '${switch (it['type']) {
        'episode' => it['grandparentRatingKey'],
        'season' => it['parentRatingKey'],
        _ => null,
      } ?? it['ratingKey'] ?? it['id']}';

  String _art(Map<String, dynamic> it) => api.img('/library/metadata/${_top(it)}/art?v=${it['updatedAt'] ?? 0}');

  /// The remote moved to [it]. Shown once its logo and backdrop are loaded (at most two seconds), and only
  /// when the remote stays a moment: going quickly along a row does not load every title on the way.
  void _want(Map<String, dynamic> it, {bool now = false}) {
    wait?.cancel();
    final n = ++asked;
    if (shown != null && _id(shown!) == _id(it)) return;
    wait = Timer(now ? Duration.zero : const Duration(milliseconds: 180), () async {
      Map<String, dynamic>? d;
      try {
        final art = precacheImage(ResizeImage(keptPicture(_art(it), headers: api.auth), width: 1600), context, onError: (_, _) {});
        final r = await Future.wait<Object?>([_details(_top(it)), art]).timeout(const Duration(seconds: 2));
        d = r[0] as Map<String, dynamic>;
      } catch (_) {
        d = known[_top(it)];
      }
      if (!mounted || n != asked) return;
      setState(() => shown = {...it, 'hero': d ?? const <String, dynamic>{}});
    });
  }

  Future<Map<String, dynamic>> _details(String id) async {
    final had = known[id];
    if (had != null) return had;
    final full = await api.item(id);
    final logo = '${full['clearLogo'] ?? ''}';
    final x = full['extra'] is Map ? full['extra'] as Map : const {};
    final d = <String, dynamic>{
      'logo': logo.isEmpty ? '' : api.img(logo),
      'cast': [for (final p in (x['cast'] as List? ?? const [])) if (p is Map && p['name'] != null) '${p['name']}'],
      'genres': full['genres'],
      'contentRating': full['contentRating'],
      'duration': full['duration'],
    };
    if (logo.isNotEmpty && mounted) await precacheImage(keptPicture(d['logo'], headers: api.auth), context, onError: (_, _) {});
    return known[id] = d;
  }

  @override
  Widget build(BuildContext context) {
    final it = shown;
    return LayoutBuilder(builder: (context, box) {
      final w = box.maxWidth, h = box.maxHeight;
      final top = h * .44;
      final textWidth = min(560.0, w * .6);
      final art = it == null || onBanner ? null : _art(it);
      const slide = Duration(milliseconds: 300);
      // (Each part with its key: the backdrop coming in front of the rows would otherwise build them anew, and
      // the remote on a poster lost its place.)
      return Stack(fit: StackFit.expand, children: [
        if (art != null) PageTint(key: const ValueKey('tint'), urls: [art], headers: api.auth),
        if (art != null)
          Positioned(
            key: const ValueKey('art'),
            right: 0,
            top: 0,
            width: w * .7,
            height: h * .8,
            child: IgnorePointer(
              child: AnimatedSwitcher(
                duration: const Duration(milliseconds: 600),
                child: _faded(
                  ValueKey(art),
                  keptImage(art, headers: api.auth, fit: BoxFit.cover, alignment: const Alignment(0, -.5), cacheWidth: 1600, gaplessPlayback: true, errorBuilder: (_, _, _) => const SizedBox.shrink()),
                ),
              ),
            ),
          ),
        AnimatedPositioned(
          key: const ValueKey('rows'),
          duration: slide,
          curve: Curves.easeOut,
          left: 0,
          right: 0,
          top: onBanner ? 0 : top,
          bottom: 0,
          child: Focus(focusNode: rowsNode, child: widget.rows),
        ),
        if (it != null && !onBanner)
          Positioned(
            key: const ValueKey('text'),
            left: 32,
            top: 20,
            width: textWidth,
            height: top - 28,
            child: IgnorePointer(
              child: AnimatedSwitcher(
                duration: const Duration(milliseconds: 300),
                layoutBuilder: (cur, prev) => Stack(alignment: Alignment.bottomLeft, children: [...prev, ?cur]),
                // Should it still be too tall, the text shrinks a little rather than losing its top.
                child: FittedBox(
                  key: ValueKey(_id(it)),
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.bottomLeft,
                  child: SizedBox(width: textWidth, child: _text(it)),
                ),
              ),
            ),
          ),
        if (!onBanner) const Positioned(key: ValueKey('clock'), top: 14, right: 18, child: _Clock()),
      ]);
    });
  }

  /// The backdrop fades into the page to the left and at the bottom.
  static Widget _faded(Key key, Widget child) => ShaderMask(
        key: key,
        blendMode: BlendMode.dstIn,
        shaderCallback: (r) => const LinearGradient(colors: [Color(0x00000000), Color(0xFF000000)], stops: [0, .45]).createShader(r),
        child: ShaderMask(
          blendMode: BlendMode.dstIn,
          shaderCallback: (r) => const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0xFF000000), Color(0x00000000)], stops: [.5, 1]).createShader(r),
          child: child,
        ),
      );

  /// "29. Nov. 2026" (in English "Nov 29, 2026"): the day an episode first ran, with its year.
  String _day(DateTime d) {
    final md = MaterialLocalizations.of(context).formatShortMonthDay(d);
    return '$md${md.endsWith('.') ? '' : ','} ${d.year}';
  }

  Widget _text(Map<String, dynamic> it) {
    final d = it['hero'] as Map<String, dynamic>;
    final type = '${it['type']}';
    final name = '${type == 'episode' ? it['grandparentTitle'] : type == 'season' ? it['parentTitle'] : it['title']}';
    final logo = '${d['logo'] ?? ''}';
    final on = Theme.of(context).colorScheme.onSurface;
    final bg = Theme.of(context).scaffoldBackgroundColor;
    final shadow = [Shadow(color: bg.withValues(alpha: .6), blurRadius: 12, offset: const Offset(0, 1))];
    final heading = Text(name, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: on, fontSize: 34, fontWeight: FontWeight.w800, height: 1.05, letterSpacing: -.3, shadows: shadow));
    final dur = (it['duration'] ?? d['duration'] ?? 0) as num;
    final date = DateTime.tryParse('${it['originallyAvailableAt'] ?? ''}');
    final genres = (it['genres'] ?? d['genres']) as List? ?? const [];
    final rating = '${it['contentRating'] ?? d['contentRating'] ?? ''}';
    final facts = [
      if (type == 'episode') 'S${it['parentIndex'] ?? 0} • E${it['index'] ?? 0}',
      if (type == 'episode' && date != null) _day(date) else if (it['year'] != null) '${it['year']}',
      if (dur > 0) minutesText(dur),
      if (genres.isNotEmpty) genres.take(2).join(', '),
    ];
    final cast = (d['cast'] as List? ?? const []).take(4).join(', ');
    final small = TextStyle(color: on, fontSize: 13, fontWeight: FontWeight.w600, shadows: shadow);
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      logo.isNotEmpty
          ? ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 96, maxWidth: 340),
              child: keptImage(logo, headers: api.auth, fit: BoxFit.contain, alignment: Alignment.bottomLeft, semanticLabel: name, errorBuilder: (_, _, _) => heading),
            )
          : heading,
      if (type == 'episode' || type == 'season')
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text('${it['title']}', maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: on, fontSize: 20, fontWeight: FontWeight.w700, shadows: shadow)),
        ),
      const SizedBox(height: 8),
      Wrap(spacing: 16, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
        for (final f in facts) Text(f, style: small),
        if (rating.isNotEmpty)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 5),
            decoration: BoxDecoration(border: Border.all(color: on.withValues(alpha: .8)), borderRadius: BorderRadius.circular(4)),
            child: Text(rating, style: small.copyWith(fontSize: 12, fontWeight: FontWeight.w700)),
          ),
      ]),
      if ('${it['summary'] ?? ''}'.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 10),
          child: Text('${it['summary']}', maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: on, fontSize: 14, height: 1.4, shadows: shadow)),
        ),
      if (cast.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text(cast, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: context.dim, fontSize: 13, shadows: shadow)),
        ),
    ]);
  }
}

class _BannerNode extends FocusNode {
  _BannerNode() : super(canRequestFocus: false, skipTraversal: true, debugLabel: 'TvHome banner');
}

/// The banner on a [TvHome] (in its rows' first row): with the remote on it, the banner is at the top.
class TvHomeBanner extends StatefulWidget {
  final Widget child;
  const TvHomeBanner({super.key, required this.child});
  @override
  State<TvHomeBanner> createState() => _TvHomeBannerState();
}

class _TvHomeBannerState extends State<TvHomeBanner> {
  final node = _BannerNode();

  @override
  void dispose() {
    node.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Focus(focusNode: node, includeSemantics: false, child: widget.child);
}

/// The time of day in a pill, as in Plex's top right corner.
class _Clock extends StatefulWidget {
  const _Clock();
  @override
  State<_Clock> createState() => _ClockState();
}

class _ClockState extends State<_Clock> {
  late final Timer timer;

  @override
  void initState() {
    super.initState();
    timer = Timer.periodic(const Duration(seconds: 10), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = MaterialLocalizations.of(context).formatTimeOfDay(TimeOfDay.now(), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context));
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
      decoration: BoxDecoration(color: Theme.of(context).colorScheme.surfaceContainerHighest.withValues(alpha: .6), borderRadius: BorderRadius.circular(999)),
      child: Text(t, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
    );
  }
}
