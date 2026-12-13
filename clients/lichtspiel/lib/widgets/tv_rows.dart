import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'tv_field.dart' show onTv;

/// ▲ / ▼ on a TV remote row by row, as in Plex: a page of [TvRow]s (the banner, "Continue watching", "Coming
/// soon" …) inside [TvRows]. ▼ goes to the next row, to what in it is nearest across from where the focus is
/// (what is on the screen first); a row's own buttons above or below its posters (its title's "Something
/// short", "Calendar ›") come between. ▲ in the first row stays there (it does not slip into the menu at the
/// side). ◀ / ▶ are left as they are: along the row, and from its start into the menu. ▼ into a row lands on
/// its posters; its title's button is reached with ▲ from them.
///
/// Flutter's own choice goes by distance alone and, inside a scrolling page, prefers what lies directly in
/// the page over the posters of a sideways row in it: ▼ from the banner landed on "Calendar ›" two rows down.
/// With [pin] (the start page on a TV, as Plex's) the row with the remote always lies at the top of the list,
/// the rows above it out of sight.
/// Elsewhere than on a TV both widgets only pass their child through.
class TvRows extends StatefulWidget {
  final Widget child;
  final bool pin;
  const TvRows({super.key, required this.child, this.pin = false});
  @override
  State<TvRows> createState() => _TvRowsState();
}

class _TvRowsState extends State<TvRows> {
  final page = FocusNode(canRequestFocus: false, skipTraversal: true, debugLabel: 'TvRows');

  @override
  void initState() {
    super.initState();
    if (onTv) FocusManager.instance.addListener(_moved);
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_moved);
    page.dispose();
    super.dispose();
  }

  /// A row's first poster in focus: the row all the way at its start, with its margin (Flutter's own step
  /// back along a row leaves the poster at the very edge, its margin scrolled away).
  void _moved() {
    final now = FocusManager.instance.primaryFocus;
    final ctx = now?.context;
    if (now == null || ctx == null || !now.ancestors.contains(page)) return;
    if (widget.pin) _pin(now);
    final along = Scrollable.maybeOf(ctx, axis: Axis.horizontal)?.position;
    if (along == null || along.pixels <= 0 || along.pixels > 40) return;
    // Only the first one: it lies at the row's start (a later one there would mean the row is scrolled further).
    final box = along.context.notificationContext?.findRenderObject();
    if (box is! RenderBox || !box.hasSize || now.rect.left > box.localToGlobal(Offset.zero).dx + 40) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (along.hasPixels && along.pixels > 0 && along.pixels <= 40) along.animateTo(0, duration: const Duration(milliseconds: 200), curve: Curves.easeOut);
    });
  }

  /// [pin]: the row of [now] to the top of the list.
  void _pin(FocusNode now) {
    final row = now.ancestors.whereType<_RowNode>().firstOrNull;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final ctx = row?.context;
      if (!mounted || ctx == null || !ctx.mounted) return;
      final pos = Scrollable.maybeOf(ctx, axis: Axis.vertical)?.position;
      final view = pos?.context.notificationContext?.findRenderObject();
      final box = ctx.findRenderObject();
      if (pos == null || !pos.hasPixels || view is! RenderBox || box is! RenderBox || !view.hasSize || !box.attached || !box.hasSize) return;
      final to = (pos.pixels + box.localToGlobal(Offset.zero, ancestor: view).dy).clamp(pos.minScrollExtent, pos.maxScrollExtent);
      if ((to - pos.pixels).abs() > .5) pos.animateTo(to, duration: const Duration(milliseconds: 250), curve: Curves.easeOut);
    });
  }

  @override
  Widget build(BuildContext context) {
    if (!onTv) return widget.child;
    return Focus(focusNode: page, onKeyEvent: _key, child: widget.child);
  }

  KeyEventResult _key(FocusNode page, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    final down = e.logicalKey == LogicalKeyboardKey.arrowDown;
    if (!down && e.logicalKey != LogicalKeyboardKey.arrowUp) return KeyEventResult.ignored;
    final now = FocusManager.instance.primaryFocus;
    if (now == null || now.context == null) return KeyEventResult.ignored;
    // In their order on the screen: the focus tree keeps them in the order they joined it, and rows built
    // anew (Start loading again) joined later than the ones around them, so ▼ skipped over a row and came back.
    // (Scrolled away, the banner is kept, and its place is NaN: it sorted last, and ▼ from the last row went to it.)
    final rows = page.descendants.whereType<_RowNode>().where((r) => r.context != null && r.context!.mounted && r.rect.isFinite).toList()
      ..sort((a, b) => a.rect.top.compareTo(b.rect.top));
    final at = rows.indexWhere((r) => now.ancestors.contains(r));
    if (at < 0) return KeyEventResult.ignored;
    final from = now.rect;
    final screen = MediaQuery.sizeOf(now.context!).width;

    // Within the row first: a button above or below the focused one (and clear of it).
    final inRow = _focusable(rows[at]).where((n) => n != now && (down ? n.rect.top >= from.bottom - 1 : n.rect.bottom <= from.top + 1)).toList();
    FocusNode? to = _nearest(inRow, from, screen);
    var row = at;
    while (to == null) {
      row += down ? 1 : -1;
      // Past the first or last row (a row further down not built yet: Flutter's own step).
      if (row < 0) return KeyEventResult.handled;
      if (row >= rows.length) return KeyEventResult.ignored;
      final all = _focusable(rows[row]).toList();
      // Into the row's posters, not the button by its title (▲ from the posters goes there).
      final top = all.isEmpty ? 0.0 : all.map((n) => n.rect.top).reduce((a, b) => a < b ? a : b);
      final line = all.where((n) => n.rect.top > top + 24).toList();
      to = _nearest(line.isEmpty ? all : line, from, screen);
    }
    to.requestFocus();
    // (Pinned: the focus moving puts its row at the top, in [_moved].)
    final ctx = widget.pin ? null : to.context;
    if (ctx != null) {
      final pos = Scrollable.maybeOf(ctx, axis: Axis.vertical)?.position;
      final view = pos?.context.notificationContext?.findRenderObject();
      // The page's first row, not only the first of the rows built: the list builds only those near the screen,
      // and further down ▲ to the one above went to the page's top, with the focus left in the middle of it.
      final first = row == 0 && !down && pos != null && view is RenderBox && view.hasSize &&
          pos.pixels + rows[0].rect.top - view.localToGlobal(Offset.zero).dy <= 24;
      if (first) {
        // The first row whole, with the page at its top.
        pos.animateTo(0, duration: const Duration(milliseconds: 250), curve: Curves.easeOut);
      } else if (!down && pos != null) {
        // The whole row, with its title over the posters (the poster alone left the title above the screen's edge).
        Future<void> show(ScrollPosition p, BuildContext c) => p.ensureVisible(c.findRenderObject()!,
            duration: const Duration(milliseconds: 250), curve: Curves.easeOut, alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtStart);
        show(pos, rows[row].context!);
        final along = Scrollable.maybeOf(ctx, axis: Axis.horizontal)?.position;
        if (along != null) show(along, ctx);
      } else {
        Scrollable.ensureVisible(ctx, duration: const Duration(milliseconds: 250), curve: Curves.easeOut, alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtEnd);
      }
    }
    return KeyEventResult.handled;
  }

  static Iterable<FocusNode> _focusable(FocusNode row) =>
      row.descendants.where((n) => n.canRequestFocus && !n.skipTraversal && n.context != null && n.context!.mounted && n is! FocusScopeNode);

  /// The one nearest across from [from], what lies on the screen before what lies beside it.
  static FocusNode? _nearest(List<FocusNode> nodes, Rect from, double screen) {
    if (nodes.isEmpty) return null;
    final seen = nodes.where((n) => n.rect.left >= -1 && n.rect.right <= screen + 1).toList();
    final pick = seen.isEmpty ? nodes : seen;
    double d(FocusNode n) => (n.rect.center.dx - from.center.dx).abs();
    return pick.reduce((a, b) => d(b) < d(a) ? b : a);
  }
}

class _RowNode extends FocusNode {
  _RowNode() : super(canRequestFocus: false, skipTraversal: true, debugLabel: 'TvRow');
}

/// One row of a [TvRows] page.
class TvRow extends StatefulWidget {
  final Widget child;
  const TvRow({super.key, required this.child});
  @override
  State<TvRow> createState() => _TvRowState();
}

class _TvRowState extends State<TvRow> {
  final node = _RowNode();

  @override
  void dispose() {
    node.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => onTv ? Focus(focusNode: node, child: widget.child) : widget.child;
}

/// ▲ / ▼ on a TV remote on a page that scrolls as a whole (a title's page, the statistics): to the nearest
/// thing to focus above or below, within this page; where there is none within a screen (text, charts), the
/// page scrolls by most of a screen instead, and at its end the remote stays where it is. Flutter's own choice
/// takes whatever lies lower on the screen, the menu at the side too: ▼ under the last button opened the menu,
/// and the rest of the page could not be reached. [controller] is the page's vertical scrolling.
/// Elsewhere than on a TV it only passes its child through.
class TvScroll extends StatefulWidget {
  final ScrollController controller;
  final Widget child;
  const TvScroll({super.key, required this.controller, required this.child});
  @override
  State<TvScroll> createState() => _TvScrollState();
}

class _TvScrollState extends State<TvScroll> {
  /// Holds the remote while what was in focus has been scrolled out of sight (the list lets go of it there,
  /// and with it the focus): ▲ / ▼ then go on from the screen's edge.
  final page = FocusNode(skipTraversal: true, debugLabel: 'TvScroll');

  @override
  void dispose() {
    page.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (!onTv) return widget.child;
    return Focus(focusNode: page, onKeyEvent: _key, child: widget.child);
  }

  KeyEventResult _key(FocusNode page, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    final down = e.logicalKey == LogicalKeyboardKey.arrowDown;
    if (!down && e.logicalKey != LogicalKeyboardKey.arrowUp) return KeyEventResult.ignored;
    final now = FocusManager.instance.primaryFocus;
    final c = widget.controller;
    if (now == null || now.context == null || !c.hasClients) return KeyEventResult.ignored;
    final pos = c.position;
    final screen = MediaQuery.sizeOf(now.context!);
    // The page on the screen.
    final box = pos.context.notificationContext?.findRenderObject();
    final view = box is RenderBox && box.hasSize ? box.localToGlobal(Offset.zero) & box.size : Offset.zero & screen;
    // (Scrolled away, a kept one's place is NaN, which overlaps everything.)
    bool inView(Rect r) => r.isFinite && r.overlaps(view);
    // From the focus, or with nothing in sight in focus, from the screen's edge.
    final from = now != page && inView(now.rect)
        ? now.rect
        : Rect.fromLTWH(view.left, down ? view.top : view.bottom, view.width, 0);
    // What lies clear below (above) it, the nearest line of it first.
    double gap(FocusNode n) => down ? n.rect.top - from.bottom : from.top - n.rect.bottom;
    final next = _TvRowsState._focusable(page).where((n) => n != now && (now == page || !n.ancestors.contains(now)) && n.rect.isFinite && gap(n) >= -1).toList();
    if (next.isNotEmpty) {
      final near = next.map(gap).reduce((a, b) => a < b ? a : b);
      final closest = next.where((n) => gap(n) <= near + 1).first.rect;
      final seen = down ? closest.top < view.bottom : closest.bottom > view.top;
      // Further than a screen away and not in sight yet: the page in between is seen first.
      if (seen || near < pos.viewportDimension * .8) {
        final to = _TvRowsState._nearest(next.where((n) => gap(n) <= near + 24).toList(), from, screen.width)!;
        to.requestFocus();
        final ctx = to.context;
        if (ctx != null) {
          Scrollable.ensureVisible(ctx,
              duration: const Duration(milliseconds: 250),
              curve: Curves.easeOut,
              alignmentPolicy: down ? ScrollPositionAlignmentPolicy.keepVisibleAtEnd : ScrollPositionAlignmentPolicy.keepVisibleAtStart);
        }
        return KeyEventResult.handled;
      }
    }
    final to = (pos.pixels + (down ? 1 : -1) * pos.viewportDimension * .6).clamp(pos.minScrollExtent, pos.maxScrollExtent);
    if (to != pos.pixels) {
      pos.animateTo(to, duration: const Duration(milliseconds: 250), curve: Curves.easeOut).then((_) {
        final f = FocusManager.instance.primaryFocus;
        if (mounted && f != null && f != page && f.ancestors.contains(page) && !inView(f.rect)) page.requestFocus();
      });
    }
    return KeyEventResult.handled;
  }
}

/// Marks where a TV remote starts on a page reached from the menu at the side (screens/shell.dart): a
/// library's posters rather than the buttons over them. Only a mark: it changes nothing else.
class TvStart extends StatefulWidget {
  final Widget child;
  const TvStart({super.key, required this.child});
  @override
  State<TvStart> createState() => _TvStartState();
}

class TvStartNode extends FocusNode {
  TvStartNode() : super(canRequestFocus: false, skipTraversal: true, debugLabel: 'TvStart');
}

class _TvStartState extends State<TvStart> {
  final node = TvStartNode();

  @override
  void dispose() {
    node.dispose();
    super.dispose();
  }

  @override
  // (No semantics of its own: those are a box, and the child may be a sliver, as a library's posters on a TV;
  // with them the whole library was a grey page.)
  Widget build(BuildContext context) => onTv ? Focus(focusNode: node, includeSemantics: false, child: widget.child) : widget.child;
}
