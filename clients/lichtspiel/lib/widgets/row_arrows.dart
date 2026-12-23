import 'package:material_ui/material_ui.dart';
import '../i18n.dart';

/// On a computer every sideways row (posters, cast, chapters …) has arrows on the left and right under the mouse,
/// as in the web apps: a mouse has no other way along it than Shift and its wheel.
class RowArrowsBehavior extends MaterialScrollBehavior {
  const RowArrowsBehavior();

  @override
  Widget buildScrollbar(BuildContext context, Widget child, ScrollableDetails details) {
    final computer = switch (getPlatform(context)) {
      TargetPlatform.windows || TargetPlatform.macOS || TargetPlatform.linux => true,
      _ => false,
    };
    if (!computer || details.controller == null || axisDirectionToAxis(details.direction) != Axis.horizontal) {
      return super.buildScrollbar(context, child, details);
    }
    return _RowArrows(controller: details.controller!, child: child);
  }
}

class _RowArrows extends StatefulWidget {
  const _RowArrows({required this.controller, required this.child});
  final ScrollController controller;
  final Widget child;

  @override
  State<_RowArrows> createState() => _RowArrowsState();
}

class _RowArrowsState extends State<_RowArrows> {
  bool hover = false, left = false, right = false;

  bool look(ScrollMetrics m) {
    final l = m.extentBefore > 4, r = m.extentAfter > 4;
    if (l != left || r != right) setState(() { left = l; right = r; });
    return false;
  }

  void go(int by) {
    if (!widget.controller.hasClients) return;
    final p = widget.controller.position;
    p.animateTo((p.pixels + by * p.viewportDimension * .85).clamp(p.minScrollExtent, p.maxScrollExtent),
        duration: const Duration(milliseconds: 300), curve: Curves.easeOutCubic);
  }

  Widget arrow(IconData icon, String tip, int by, bool small) => Material(
        color: Colors.black.withValues(alpha: .7),
        shape: const CircleBorder(),
        clipBehavior: Clip.antiAlias,
        child: IconButton(
          tooltip: tip,
          color: Colors.white,
          iconSize: small ? 18 : 28,
          padding: EdgeInsets.zero,
          constraints: BoxConstraints.tightFor(width: small ? 28 : 44, height: small ? 28 : 44),
          style: IconButton.styleFrom(tapTargetSize: MaterialTapTargetSize.shrinkWrap),
          icon: Icon(icon),
          onPressed: () => go(by),
        ),
      );

  @override
  Widget build(BuildContext context) => MouseRegion(
        onEnter: (_) => setState(() => hover = true),
        onExit: (_) => setState(() => hover = false),
        child: NotificationListener<ScrollMetricsNotification>(
          onNotification: (n) => n.depth == 0 && look(n.metrics),
          child: NotificationListener<ScrollUpdateNotification>(
            onNotification: (n) => n.depth == 0 && look(n.metrics),
            child: Stack(fit: StackFit.passthrough, children: [
              widget.child,
              // (Not in the way of the keyboard, which moves the row by itself.)
              if (hover && (left || right))
                Positioned.fill(
                  child: ExcludeFocus(
                    child: LayoutBuilder(builder: (_, box) {
                      final small = box.maxHeight < 100;
                      return Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 6),
                        child: Row(children: [
                          if (left) arrow(Icons.chevron_left, tr('Back'), -1, small),
                          const Spacer(),
                          if (right) arrow(Icons.chevron_right, tr('More'), 1, small),
                        ]),
                      );
                    }),
                  ),
                ),
            ]),
          ),
        ),
      );
}
