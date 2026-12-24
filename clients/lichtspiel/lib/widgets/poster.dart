import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../screens/edit.dart';
import '../screens/player.dart';
import 'activity.dart';
import 'together.dart';
import 'tv_field.dart' show onTv;
import 'tv_focus.dart';
import 'tv_hero.dart';
import 'dart:async';
import 'item_extras.dart';
import 'states.dart';
import 'versions.dart';
import '../screens/playlists.dart' show addToPlaylistDialog;
import '../screens/downloads.dart';
import '../theme.dart';
import '../i18n.dart';
import 'kept_image.dart';

/// A season's title as the server has it ("Season 1", "Specials"), in the chosen language; any other title as it is.
String seasonTitle(Object? title) => '${title ?? ''}'.replaceFirstMapped(RegExp(r'^Season (\d+)$'), (m) => tr('Season {item}', {'item': m[1]}));

/// Black and white (the luminance weights CSS's grayscale(1) uses).
const _gray = ColorFilter.matrix([
  0.2126, 0.7152, 0.0722, 0, 0, //
  0.2126, 0.7152, 0.0722, 0, 0,
  0.2126, 0.7152, 0.0722, 0, 0,
  0, 0, 0, 1, 0,
]);

/// The episode up next of a show or season: the first not watched to the end (one started included, it goes
/// on where it stopped), specials only after the rest; all watched, the first again. Null without episodes.
Future<Map<String, dynamic>?> nextEpisodeOf(Api api, String id) async {
  final leaves = await api.allLeaves(id);
  if (leaves.isEmpty) return null;
  final ordered = [...leaves.where((e) => e['parentIndex'] != 0), ...leaves.where((e) => e['parentIndex'] == 0)];
  return ordered.firstWhere((x) => ((x['viewCount'] ?? 0) as num) == 0, orElse: () => ordered.first);
}

/// A poster card with title, subtitle, watched mark and progress bar. Focusable (D-pad / remote ready):
/// the focused poster grows a little and gets a frame in the accent colour.
/// With the mouse over it (or focused), a play button, (admins) an edit pencil and a "…" menu appear, as in the web app.
/// On a phone or tablet the picture stays clear: a tap opens the title, a long press opens the menu.
/// On a TV, where the remote reaches only the poster itself, it stays clear too (only its frame in focus):
/// OK opens the title, OK held down opens the menu (play, pick several, edit details … all of it there).
class Poster extends StatefulWidget {
  /// Set once the signed-in person is known to be the owner.
  static bool admin = false;
  /// Kids mode (set by an admin, from /api/me): a simpler app without settings and the grown-ups' pages.
  static bool kids = false;

  final Api api;
  final Map<String, dynamic> item;
  final VoidCallback onTap;
  final double width;
  /// Multiple selection (libraries, the start page): [onPick] toggles this poster, [picked] says whether it is chosen,
  /// [selecting] that something is chosen already, so a tap picks instead of opening.
  final VoidCallback? onPick;
  final bool picked;
  final bool selecting;
  /// Set in the "Continue Watching" row: the menu offers to take the title off it, then calls [onRemoved].
  final VoidCallback? onRemoved;
  /// Replaces the line under the title (the value a library is sorted by, like rating or length).
  final String? caption;
  /// Only the picture, without the lines under it (the start page on a TV, whose top shows the title in focus).
  final bool bare;
  const Poster({super.key, required this.api, required this.item, required this.onTap, this.width = 140, this.onPick, this.picked = false, this.selecting = false, this.onRemoved, this.caption, this.bare = false});

  @override
  State<Poster> createState() => _PosterState();
}

class _PosterState extends State<Poster> {
  bool hover = false;
  bool focused = false;
  Timer? _hold; // TV: OK is down; when it runs out, OK is being held
  bool _held = false;

  Map<String, dynamic> get item => widget.item;
  String get id => '${item['ratingKey'] ?? item['id']}';
  bool get playable => const {'movie', 'episode', 'track', 'clip'}.contains(item['type']);
  /// A show or season: ▶ plays its episode up next ([nextEpisodeOf]).
  bool get series => const {'show', 'season'}.contains(item['type']) && ((item['leafCount'] ?? 0) as num) > 0;
  bool get touch => defaultTargetPlatform == TargetPlatform.android || defaultTargetPlatform == TargetPlatform.iOS;

  bool get watched {
    final leaves = (item['leafCount'] ?? 0) as num;
    if (leaves > 0) return ((item['viewedLeafCount'] ?? 0) as num) >= leaves;
    return ((item['viewCount'] ?? 0) as num) > 0;
  }

  void say(String m) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m)));
  }

  /// Fetch what the server has now, so the card shows the change.
  Future<void> reload() async {
    try {
      final fresh = await widget.api.item(id);
      item.addAll(fresh);
      if (mounted) setState(() {});
    } catch (_) {}
  }

  Future<void> play() async {
    var what = item;
    if (series) {
      try {
        final next = await nextEpisodeOf(widget.api, id);
        if (next == null || !mounted) return;
        what = next;
      } catch (e) {
        say(errorText(e));
        return;
      }
    }
    final chosen = await chooseVersion(context, what);
    if (chosen == null || !mounted) return;
    await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: chosen)));
    reload();
  }

  Future<void> menu(Offset at) async {
    final matchable = item['type'] == 'movie' || item['type'] == 'show';
    final matched = item['extra']?['metadata_source'] != null;
    final size = MediaQuery.of(context).size;
    final v = await showMenu<String>(
      context: context,
      position: RelativeRect.fromLTRB(at.dx, at.dy, size.width - at.dx, size.height - at.dy),
      items: [
        if (touch && playable && item['missing'] != true) PopupMenuItem(value: 'play', child: Text(tr('Play'))),
        if (series && item['missing'] != true) PopupMenuItem(value: 'play', child: Text(tr('Next episode'))),
        if (widget.onPick != null && !widget.picked) PopupMenuItem(value: 'pick', child: Text(tr('Pick'))),
        if (playable && !(item['missing'] == true)) PopupMenuItem(value: 'queue', child: Text(tr('Add to queue'))),
        if (widget.onRemoved != null) PopupMenuItem(value: 'unresume', child: Text(tr('Remove from “Continue watching”'))),
        if (playable && item['missing'] != true && item['type'] != 'track') PopupMenuItem(value: 'together', child: Text(tr('Watch together…'))),
        if (DownloadRights.allowed && (playable || const {'show', 'season'}.contains(item['type'])) && item['missing'] != true) PopupMenuItem(value: 'download', child: Text(tr('Download…'))),
        if (const {'movie', 'show', 'episode', 'track'}.contains(item['type'])) PopupMenuItem(value: 'playlist', child: Text(tr('Add to playlist…'))),
        if (const {'movie', 'show', 'season', 'episode'}.contains(item['type'])) PopupMenuItem(value: 'share', child: Text(tr('Copy the link'))),
        if (item['type'] != 'clip' && item['type'] != 'collection') PopupMenuItem(value: 'history', child: Text(tr('History'))),
        if (playable) PopupMenuItem(value: 'report', child: Text(tr('Report a problem…'))),
        PopupMenuItem(value: 'watched', child: Text(watched ? tr('Mark as unwatched') : tr('Mark as watched'))),
        if (Poster.admin && matchable) PopupMenuItem(value: 'refresh', child: Text(tr('Refresh metadata'))),
        if (Poster.admin) PopupMenuItem(value: 'edit', child: Text(tr('Edit details'))),
        if (Poster.admin && matchable) PopupMenuItem(value: 'match', child: Text(matched ? tr('Fix match…') : tr('Match…'))),
      ],
    );
    if (v == null || !mounted) return;
    try {
      switch (v) {
        case 'play':
          await play();
          return;
        case 'pick':
          widget.onPick?.call();
          return;
        case 'queue':
          PlayerScreen.userQueue.add(item);
          say(tr('Added to the queue – it plays after the current video'));
          return;
        case 'playlist':
          await addToPlaylistDialog(context, widget.api, id, item: item);
          return;
        case 'share':
          await Clipboard.setData(ClipboardData(text: '${widget.api.base}/#/item/$id'));
          say(tr('Link copied – anyone with an account here who may see the library can open it'));
          return;
        case 'history':
          await historyDialog(context, widget.api, item);
          return;
        case 'report':
          await reportDialog(context, widget.api, item);
          return;
        case 'download':
          await downloadDialog(context, widget.api, [item]);
          return;
        case 'together':
          await watchTogether(context, widget.api, item);
          return;
        case 'unresume':
          await widget.api.post('/api/continue/remove', {'ids': [id]});
          say(tr('Removed from “Continue watching”'));
          widget.onRemoved?.call();
          return;
        case 'watched':
          final was = watched;
          await widget.api.setWatched(id, !was);
          if (mounted) {
            undoSnack(context, was ? tr('Marked as unwatched') : tr('Marked as watched'), () async {
              try {
                await widget.api.setWatched(id, was);
              } catch (e) {
                say(errorText(e));
              }
              await reload();
            });
          }
        case 'refresh':
          say(tr('Loading details…'));
          final r = await widget.api.post('/library/metadata/$id/refresh');
          if (r is Map && r['message'] != null) say('${r['message']}');
        case 'edit':
          await edit();
          return;
        case 'match':
          final item = await widget.api.item(id);
          if (!mounted) return;
          await matchDialog(context, widget.api, item);
      }
    } catch (e) {
      say(errorText(e));
    }
    await reload();
  }

  /// Long press: the menu on a phone (at the poster), choosing while several are being chosen.
  void longPress() {
    if (widget.onPick != null && (widget.selecting || !touch)) return widget.onPick!();
    final b = context.findRenderObject() as RenderBox?;
    if (b == null) return;
    menu(b.localToGlobal(b.size.center(Offset.zero)));
  }

  static bool _isOk(LogicalKeyboardKey k) =>
      k == LogicalKeyboardKey.select || k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter || k == LogicalKeyboardKey.gameButtonA;

  /// TV: OK opens the title when it comes up again; held down half a second, the menu opens instead (at the poster).
  /// Only an OK pressed here: OK on an entry of the menu at the side takes the remote to the first poster at
  /// once, and its coming up there opened that title.
  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (!_isOk(e.logicalKey)) return KeyEventResult.ignored;
    if (e is KeyUpEvent && _hold == null && !_held) return KeyEventResult.handled;
    if (e is KeyDownEvent) {
      _held = false;
      _hold?.cancel();
      _hold = Timer(const Duration(milliseconds: 500), () {
        _held = true;
        final b = context.findRenderObject() as RenderBox?;
        if (mounted && b != null) menu(b.localToGlobal(b.size.center(Offset.zero)));
      });
    } else if (e is KeyUpEvent) {
      _hold?.cancel();
      _hold = null;
      if (!_held) tap();
      _held = false;
    }
    return KeyEventResult.handled;
  }

  @override
  void dispose() {
    _hold?.cancel();
    super.dispose();
  }

  void tap() {
    final pick = widget.onPick;
    if (pick != null && (widget.selecting || HardwareKeyboard.instance.isControlPressed || HardwareKeyboard.instance.isShiftPressed)) {
      pick();
    } else {
      widget.onTap();
    }
  }

  Future<void> edit() async {
    final item = await widget.api.item(id);
    if (!mounted) return;
    await editDetailsDialog(context, widget.api, item);
    await reload();
  }

  Widget round(IconData icon, String tip, VoidCallback onTap, {double size = 18, double pad = 6}) => Tooltip(
        message: tip,
        child: Material(
          color: Colors.black54,
          shape: const CircleBorder(),
          child: InkWell(customBorder: const CircleBorder(), onTap: onTap, child: Padding(padding: EdgeInsets.all(pad), child: Icon(icon, size: size, color: Colors.white))),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final isEp = item['type'] == 'episode';
    final title = isEp ? (item['grandparentTitle'] ?? item['title']) : seasonTitle(item['title']);
    final sub = isEp ? 'S${item['parentIndex'] ?? '?'}E${item['index'] ?? '?'} · ${item['title']}' : ([item['year']?.toString(), item['editionTitle']?.toString()].whereType<String>().where((e) => e.isNotEmpty).join(' · '));
    final dur = ((item['duration'] ?? 0) as num).toInt();
    final off = ((item['viewOffset'] ?? 0) as num).toInt();
    final thumb = isEp && item['grandparentThumb'] != null ? item['grandparentThumb'] : item['thumb'];
    final missing = item['missing'] == true;
    final leaves = ((item['leafCount'] ?? 0) as num).toInt();
    final unseen = leaves > 0 ? leaves - ((item['viewedLeafCount'] ?? 0) as num).toInt() : 0;
    // Of a show or season: episodes whose files are gone, not counted among the others.
    final goneEps = ((item['missingLeafCount'] ?? 0) as num).toInt();
    // The buttons over the picture: for a mouse (or in focus by keyboard); a TV remote reaches only the poster.
    final lit = hover || focused;
    final show = lit && !onTv;
    final cache = (widget.width * MediaQuery.devicePixelRatioOf(context)).round();
    // (It grows and gets its own frame in focus: no TV frame around it as well.)
    // (As high as the poster and its lines, also in a row or a grid with more room: a tap below them is none on it.)
    return TvOwnFocus(child: Align(alignment: Alignment.topLeft, widthFactor: 1, heightFactor: 1, child: SizedBox(
      width: widget.width,
      child: MouseRegion(
        onEnter: (_) => setState(() => hover = true),
        onExit: (_) => setState(() => hover = false),
        child: Focus(
          canRequestFocus: false,
          skipTraversal: true,
          onKeyEvent: onTv ? _key : null,
          child: GestureDetector(
          onSecondaryTapUp: (d) => menu(d.globalPosition),
          child: InkWell(
            onFocusChange: (f) {
              setState(() => focused = f);
              if (f && onTv) TvHome.focused(context, item);
            },
            // In focus the poster grows and gets its frame (below): no grey box over the whole card as well.
            focusColor: Colors.transparent,
            // (Under the mouse the poster gets its frame, as in the web apps.)
            hoverColor: Colors.transparent,
            onTap: tap,
            // (Not while scrolling; its page is asked for while the finger is still on it.)
            onTapDown: widget.selecting ? null : (_) => widget.api.askAhead(item),
            onLongPress: longPress,
            borderRadius: BorderRadius.circular(6),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              AnimatedScale(
                scale: focused ? 1.05 : 1,
                duration: const Duration(milliseconds: 120),
                child: AspectRatio(
                aspectRatio: 2 / 3,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(6),
                  child: Stack(fit: StackFit.expand, children: [
                    Container(color: context.hair),
                    // A watched one darker and/or in black and white (Settings → Appearance), as in the web apps;
                    // under the mouse or in focus it shows as it is.
                    ListenableBuilder(
                      listenable: AppTheme.watchedLook,
                      builder: (context, _) {
                        final look = watched && !missing && !lit;
                        Widget img = keptImage(widget.api.img(thumb, px: cache), headers: widget.api.auth, fit: BoxFit.cover, cacheWidth: cache, errorBuilder: (_, _, _) => Center(child: Text('$title', textAlign: TextAlign.center)));
                        if (look && AppTheme.watchedGray.value) img = ColorFiltered(colorFilter: _gray, child: img);
                        return Stack(fit: StackFit.expand, children: [
                          img,
                          if (look && AppTheme.watchedDim.value)
                            const DecoratedBox(
                              decoration: BoxDecoration(
                                gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x73000000), Color(0x33000000), Color(0x33000000)], stops: [0, .4, 1]),
                              ),
                            ),
                        ]);
                      },
                    ),
                    if (missing) Container(color: Colors.black54),
                    BusyOverlay(item: item),
                    if (missing) Center(child: Tooltip(message: tr("File missing – in the library's trash"), child: Icon(Icons.delete, size: 56, color: Colors.redAccent, shadows: [Shadow(blurRadius: 6, color: Colors.black87)]))),
                    if (goneEps > 0 && !missing && !show)
                      Semantics(
                        label: tr('{n} unavailable', {'n': goneEps}),
                        child: DecoratedBox(
                          decoration: const BoxDecoration(gradient: RadialGradient(radius: .9, colors: [Color(0xB8000000), Color(0x59000000)])),
                          child: Column(mainAxisAlignment: MainAxisAlignment.center, children: [
                            const Icon(Icons.delete, size: 56, color: Colors.redAccent, shadows: [Shadow(blurRadius: 6, color: Colors.black87)]),
                            Text('$goneEps', style: const TextStyle(color: Colors.redAccent, fontSize: 20, fontWeight: FontWeight.w700)),
                          ]),
                        ),
                      ),
                    if (unseen > 0)
                      // Dark like the tick of a watched one, so it does not outshine the picture.
                      Positioned(
                        top: 6,
                        right: 6,
                        child: Container(
                          height: 28,
                          constraints: const BoxConstraints(minWidth: 28),
                          padding: const EdgeInsets.symmetric(horizontal: 9),
                          decoration: BoxDecoration(color: const Color(0xB80E1013), borderRadius: BorderRadius.circular(14)),
                          child: Center(widthFactor: 1, child: Text('$unseen', style: const TextStyle(color: Colors.white, fontSize: 14, fontWeight: FontWeight.w600))),
                        ),
                      )
                    else if (watched)
                      Positioned(
                        top: 6,
                        right: 6,
                        child: Container(
                          width: 28,
                          height: 28,
                          decoration: const BoxDecoration(shape: BoxShape.circle, color: Color(0xB80E1013)),
                          child: const Icon(Icons.check, size: 20, color: Colors.white),
                        ),
                      ),
                    if (lit && !widget.picked) Positioned.fill(child: IgnorePointer(child: DecoratedBox(decoration: BoxDecoration(border: Border.all(color: context.accent, width: focused ? 3 : 2), borderRadius: BorderRadius.circular(6))))),
                    if (widget.picked) Positioned.fill(child: DecoratedBox(decoration: BoxDecoration(border: Border.all(color: context.accent, width: 3), borderRadius: BorderRadius.circular(6), color: context.accent.withValues(alpha: .2)))),
                    if (widget.onPick != null && (widget.picked || widget.selecting || show))
                      Positioned(
                        top: 6,
                        left: 6,
                        child: GestureDetector(
                          onTap: widget.onPick,
                          child: Container(
                            width: 28,
                            height: 28,
                            decoration: BoxDecoration(shape: BoxShape.circle, color: widget.picked ? context.accent : Colors.black54, border: Border.all(color: widget.picked ? context.accent : Colors.white70, width: 1.5)),
                            child: widget.picked ? Icon(Icons.check, size: 19, color: context.onAccent) : null,
                          ),
                        ),
                      ),
                    if (off > 0 && dur > 0)
                      Positioned(left: 0, right: 0, bottom: 0, child: LinearProgressIndicator(value: (off / dur).clamp(0, 1).toDouble(), minHeight: 3)),
                    if (show && (playable || series) && !missing) Center(child: round(Icons.play_arrow, series ? tr('Next episode') : tr('Play'), play, size: 30, pad: 10)),
                    if (show && Poster.admin && item['type'] != 'clip') Positioned(left: 6, bottom: 10, child: round(Icons.edit_outlined, tr('Edit details'), edit)),
                    if (show && item['type'] != 'clip')
                      Positioned(
                        right: 6,
                        bottom: 10,
                        child: Builder(builder: (c) => round(Icons.more_vert, tr('More'), () {
                              final b = c.findRenderObject() as RenderBox;
                              menu(b.localToGlobal(Offset.zero));
                            })),
                      ),
                  ]),
                ),
              ),
              ),
              if (!widget.bare) ...[
              const SizedBox(height: 6),
              Text('$title', maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w500)),
              Text(widget.caption != null && widget.caption!.isNotEmpty ? widget.caption! : sub, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: context.faint)),
              ],
            ]),
          ),
        ),
        ),
      ),
    )));
  }
}
