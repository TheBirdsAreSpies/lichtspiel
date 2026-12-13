import 'package:material_ui/material_ui.dart';
import 'tv_field.dart' show onTv;
import 'tv_rows.dart';

/// On a TV, what the remote moves to is scrolled into sight with room around it, on every page.
///
/// Flutter (and our own ▲ / ▼ in [TvRows] and [TvScroll]) scroll it only just inside the list's edge. On a TV
/// that is not enough: many TVs cut off the picture's edges (overscan), and on a page whose bar lies over it
/// (the detail page) the edge is under the bar, so the cast's pictures or the play button lay hidden behind it.
/// After each move this scrolls every list around the focus once more, so it keeps [_marginV] / [_marginH] to
/// the edges and stays clear of a bar above (the MediaQuery padding the Scaffold gives a body behind its bar).
void watchTvReveal() {
  if (!onTv) return;
  FocusManager.instance.addListener(_focusMoved);
}

const _marginV = 48.0;
const _marginH = 64.0;

FocusNode? _last;

void _focusMoved() {
  final now = FocusManager.instance.primaryFocus;
  if (now == null || now == _last) return;
  _last = now;
  // After the frame: the move's own scrolling has started, and the new focus is laid out.
  WidgetsBinding.instance.addPostFrameCallback((_) {
    if (FocusManager.instance.primaryFocus == now) _reveal(now);
  });
}

void _reveal(FocusNode node) {
  final ctx = node.context;
  if (ctx == null || !ctx.mounted) return;
  final target = ctx.findRenderObject();
  if (target is! RenderBox || !target.attached || !target.hasSize) return;
  var s = Scrollable.maybeOf(ctx);
  while (s != null) {
    final pos = s.position;
    final box = s.context.findRenderObject();
    // (A PageView turns page by page: a margin would leave it between two.)
    // (Nor the start page's rows, which put the row with the remote at their top: TvRows with pin.)
    final pinned = pos.axis == Axis.vertical && s.context.findAncestorWidgetOfExactType<TvRows>()?.pin == true;
    if (box is RenderBox && box.hasSize && pos is! PageMetrics && pos.hasContentDimensions && pos.hasPixels && !pinned) {
      final r = MatrixUtils.transformRect(target.getTransformTo(box), Offset.zero & target.size);
      final vertical = pos.axis == Axis.vertical;
      final inset = vertical ? MediaQuery.paddingOf(s.context) : EdgeInsets.zero;
      final m = vertical ? _marginV : _marginH;
      final lo = vertical ? r.top : r.left;
      final hi = vertical ? r.bottom : r.right;
      final start = (vertical ? inset.top : 0) + m;
      final end = (vertical ? box.size.height - inset.bottom : box.size.width) - m;
      double delta = 0;
      if (lo < start) {
        delta = lo - start;
      } else if (hi > end) {
        delta = hi - end;
        if (lo - delta < start) delta = lo - start; // taller than the room: its start in sight
      }
      if (pos.axisDirection == AxisDirection.up || pos.axisDirection == AxisDirection.left) delta = -delta;
      final to = (pos.pixels + delta).clamp(pos.minScrollExtent, pos.maxScrollExtent);
      if ((to - pos.pixels).abs() > .5) {
        pos.animateTo(to, duration: const Duration(milliseconds: 200), curve: Curves.easeOut);
      }
    }
    s = Scrollable.maybeOf(s.context);
  }
}
