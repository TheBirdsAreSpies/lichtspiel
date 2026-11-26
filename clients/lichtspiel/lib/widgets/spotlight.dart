import 'dart:async';
import 'package:flutter/material.dart';
import '../api.dart';
import '../clock.dart';
import '../screens/home.dart' show openItem;
import '../screens/player.dart';
import '../theme.dart';
import 'bar.dart';
import 'pick.dart' show minutesText, playNext;
import '../i18n.dart';

/// One title of the banner and the row it comes from ("Weiterschauen", "Neu hinzugefügt" …).
typedef Spot = ({Map<String, dynamic> it, String label});

/// The banner's titles, as in the web app: where you left off first, then what is new; one title per
/// show; at most five. Nothing new and nothing started: whatever the other rows hold.
List<Spot> spotsOf(List<Map<String, dynamic>> hubs) {
  List<(Map<String, dynamic>, String)> of(String id, int n) {
    final h = hubs.where((h) => h['hubIdentifier'] == id).firstOrNull;
    return [for (final m in ((h?['Metadata'] as List?) ?? const []).take(n)) (Map<String, dynamic>.from(m), tr('${h!['title']}'))];
  }

  final pool = [...of('continueWatching', 2), ...of('recentlyAddedMovies', 4), ...of('recentlyAddedEpisodes', 3)];
  if (pool.isEmpty) {
    for (final h in hubs) {
      for (final m in ((h['Metadata'] as List?) ?? const []).take(3)) {
        pool.add((Map<String, dynamic>.from(m), tr('${h['title']}')));
      }
    }
  }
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

class _SpotlightState extends State<Spotlight> with SingleTickerProviderStateMixin {
  static const stay = Duration(seconds: 9);
  final page = PageController();
  late final AnimationController run = AnimationController(vsync: this, duration: stay)..addStatusListener(_ran);
  int cur = 0;
  final logos = <String, String>{}; // title id → its logo ('' while asked for or when it has none)

  Api get api => widget.api;
  bool get calm => MediaQuery.maybeDisableAnimationsOf(context) ?? false;

  bool? wasCalm;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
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
      if (page.hasClients) page.jumpToPage(0);
      _turn();
    }
  }

  @override
  void dispose() {
    run.dispose();
    page.dispose();
    super.dispose();
  }

  void _logo(Map<String, dynamic> it) {
    final id = '${it['ratingKey']}';
    if (it['type'] == 'episode' || it['type'] == 'season' || logos.containsKey(id)) return;
    logos[id] = '';
    api.item(id).then((d) {
      final l = '${d['clearLogo'] ?? ''}';
      if (l.isNotEmpty && mounted) setState(() => logos[id] = api.img(l));
    }).catchError((_) {});
  }

  /// Starts the bar of the shown title again (or keeps it still when nothing should turn).
  void _turn() {
    if (widget.spots.isEmpty) return;
    _logo(widget.spots[cur % widget.spots.length].it);
    run.value = 0;
    if (widget.spots.length > 1 && !calm) run.forward();
  }

  void _ran(AnimationStatus s) {
    if (s == AnimationStatus.completed && mounted) go(cur + 1);
  }

  void go(int i) {
    final n = widget.spots.length;
    if (n == 0 || !page.hasClients) return;
    // From the last to the first it jumps back instead of running through all of them.
    if (i >= n) return page.jumpToPage(0);
    page.animateToPage(i, duration: const Duration(milliseconds: 450), curve: Curves.easeOutCubic);
  }

  Future<void> play(Map<String, dynamic> it) async {
    if (it['type'] == 'show' || it['type'] == 'season') return playNext(context, api, it);
    await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: it)));
  }

  @override
  Widget build(BuildContext context) {
    final narrow = isNarrow(context);
    final height = narrow ? 440.0 : 420.0;
    return SizedBox(
      height: height,
      child: Listener(
        // A finger on the banner holds it; letting go runs on.
        onPointerDown: (_) => run.stop(),
        onPointerUp: (_) => widget.spots.length > 1 && !calm ? run.forward() : null,
        onPointerCancel: (_) => widget.spots.length > 1 && !calm ? run.forward() : null,
        child: Stack(children: [
          PageView.builder(
            controller: page,
            itemCount: widget.spots.length,
            onPageChanged: (i) => setState(() {
              cur = i;
              _turn();
            }),
            itemBuilder: (_, i) => _slide(widget.spots[i], narrow),
          ),
          if (widget.spots.length > 1)
            Positioned(
              right: 12,
              bottom: 8,
              child: Row(children: [
                for (var k = 0; k < widget.spots.length; k++)
                  Tooltip(
                    message: '${widget.spots[k].it['grandparentTitle'] ?? widget.spots[k].it['title']}',
                    child: InkWell(
                      onTap: () => go(k),
                      customBorder: const StadiumBorder(),
                      // A bigger place to tap than the dot.
                      child: Padding(padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 12), child: _dot(k)),
                    ),
                  ),
              ]),
            ),
        ]),
      ),
    );
  }

  Widget _dot(int k) {
    final on = k == cur;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 250),
      width: on ? 26 : 8,
      height: 8,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(color: Colors.white.withValues(alpha: .35), borderRadius: BorderRadius.circular(4)),
      child: on
          ? AnimatedBuilder(
              animation: run,
              builder: (_, _) => FractionallySizedBox(
                alignment: Alignment.centerLeft,
                widthFactor: widget.spots.length > 1 && !calm ? run.value : 1,
                child: const ColoredBox(color: Colors.white),
              ),
            )
          : null,
    );
  }

  Widget _slide(Spot s, bool narrow) {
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
    final art = api.img('/library/metadata/${_artId(it)}/art?v=${it['updatedAt'] ?? 0}');
    const white = Colors.white;
    final heading = Text(title, maxLines: 2, overflow: TextOverflow.ellipsis, style: Theme.of(context).textTheme.headlineMedium?.copyWith(color: white, fontWeight: FontWeight.w700));
    return GestureDetector(
      onTap: () => openItem(context, api, it),
      child: Stack(fit: StackFit.expand, children: [
        const ColoredBox(color: Colors.black),
        Image.network(art, headers: api.auth, fit: BoxFit.cover, alignment: Alignment.topCenter, cacheWidth: 1600, gaplessPlayback: true, errorBuilder: (_, _, _) => const SizedBox.shrink()),
        // Dark towards the text (bottom, and on a computer also the left), so white reads on any picture.
        DecoratedBox(
          decoration: BoxDecoration(
            gradient: narrow
                ? const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x11000000), Color(0x66000000), Color(0xEE000000)], stops: [0, .4, 1])
                : const LinearGradient(begin: Alignment.centerLeft, end: Alignment.centerRight, colors: [Color(0xDD000000), Color(0x88000000), Color(0x00000000)], stops: [0, .45, .8]),
          ),
        ),
        if (!narrow) const DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x00000000), Color(0x99000000)], stops: [.6, 1]))),
        Positioned(
          left: narrow ? 16 : 32,
          right: narrow ? 16 : null,
          bottom: narrow ? 36 : 40,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 560),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              if (s.label.isNotEmpty) Text(s.label.toUpperCase(), style: TextStyle(color: context.accent, fontWeight: FontWeight.w700, letterSpacing: 1.2, fontSize: 12)),
              const SizedBox(height: 6),
              logo.isNotEmpty
                  ? ConstrainedBox(
                      constraints: BoxConstraints(maxHeight: narrow ? 70 : 100, maxWidth: narrow ? 260 : 380),
                      child: Image.network(logo, headers: api.auth, fit: BoxFit.contain, alignment: Alignment.centerLeft, semanticLabel: title, errorBuilder: (_, _, _) => heading),
                    )
                  : heading,
              if (facts.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 8), child: Text(facts, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(color: Colors.white70))),
              if ('${it['summary'] ?? ''}'.isNotEmpty)
                Padding(padding: const EdgeInsets.only(top: 8), child: Text('${it['summary']}', maxLines: narrow ? 2 : 3, overflow: TextOverflow.ellipsis, style: const TextStyle(color: white))),
              const SizedBox(height: 14),
              Wrap(spacing: 10, runSpacing: 8, children: [
                if (playable)
                  FilledButton.icon(
                    onPressed: () => play(it),
                    icon: const Icon(Icons.play_arrow),
                    label: Text(off >= 1000 ? tr('Resume at {fmtClock}', {'fmtClock': fmtClock(off)}) : tr('Play')),
                  )
                else if ((type == 'show' || type == 'season') && leaves)
                  FilledButton.icon(onPressed: () => play(it), icon: const Icon(Icons.play_arrow), label: Text(tr('Next episode'))),
                OutlinedButton(
                  style: OutlinedButton.styleFrom(foregroundColor: white, side: const BorderSide(color: Colors.white54)),
                  onPressed: () => openItem(context, api, it),
                  child: Text(tr('More info')),
                ),
              ]),
            ]),
          ),
        ),
      ]),
    );
  }
}
