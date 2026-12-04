import 'package:flutter/material.dart';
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
/// Elsewhere than on a TV both widgets only pass their child through.
class TvRows extends StatefulWidget {
  final Widget child;
  const TvRows({super.key, required this.child});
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
    final along = Scrollable.maybeOf(ctx, axis: Axis.horizontal)?.position;
    if (along == null || along.pixels <= 0 || along.pixels > 40) return;
    // Only the first one: it lies at the row's start (a later one there would mean the row is scrolled further).
    final box = along.context.notificationContext?.findRenderObject();
    if (box is! RenderBox || !box.hasSize || now.rect.left > box.localToGlobal(Offset.zero).dx + 40) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (along.hasPixels && along.pixels > 0 && along.pixels <= 40) along.animateTo(0, duration: const Duration(milliseconds: 200), curve: Curves.easeOut);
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
    final rows = page.descendants.whereType<_RowNode>().toList();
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
    final ctx = to.context;
    if (ctx != null) {
      if (row == 0 && !down) {
        // The first row whole, with the page at its top.
        Scrollable.maybeOf(ctx, axis: Axis.vertical)?.position.animateTo(0, duration: const Duration(milliseconds: 250), curve: Curves.easeOut);
      } else {
        Scrollable.ensureVisible(ctx,
            duration: const Duration(milliseconds: 250),
            curve: Curves.easeOut,
            alignmentPolicy: down ? ScrollPositionAlignmentPolicy.keepVisibleAtEnd : ScrollPositionAlignmentPolicy.keepVisibleAtStart);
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
  Widget build(BuildContext context) => onTv ? Focus(focusNode: node, child: widget.child) : widget.child;
}
