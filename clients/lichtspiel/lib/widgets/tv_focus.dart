import 'package:material_ui/material_ui.dart';
import '../theme.dart';
import 'tv_field.dart' show onTv;

/// A TV: a frame in the accent colour around what the remote is on (a button, a menu entry, a chip …), as
/// the posters have one. Material's own mark of focus is a faint grey shade, hard to find from the sofa, and
/// on the banner's buttons hardly there at all. The frame slides from one to the next, and stays on it while
/// the page scrolls. What shows its focus itself ([TvOwnFocus]: the posters) gets none.
/// Elsewhere than on a TV it only passes its child through.
class TvFocusRing extends StatefulWidget {
  final Widget child;
  const TvFocusRing({super.key, required this.child});
  @override
  State<TvFocusRing> createState() => _TvFocusRingState();
}

/// Around what shows its focus itself (a poster grows and gets its own frame): [TvFocusRing] leaves it out.
class TvOwnFocus extends StatelessWidget {
  final Widget child;
  const TvOwnFocus({super.key, required this.child});
  @override
  Widget build(BuildContext context) => child;
}

class _TvFocusRingState extends State<TvFocusRing> with SingleTickerProviderStateMixin {
  late final AnimationController slide = AnimationController(vsync: this, duration: const Duration(milliseconds: 140), value: 1);
  FocusNode? node;
  Rect? from; // where the frame was when the focus moved on
  Rect? to; // where the one in focus is now
  Rect? clip; // the part of the screen it may show in (a row scrolled under the menu does not show the frame over it)

  @override
  void initState() {
    super.initState();
    if (!onTv) return;
    FocusManager.instance.addListener(_look);
    _each();
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_look);
    slide.dispose();
    super.dispose();
  }

  /// After every frame: the one in focus may have moved (a page scrolling, the banner turning).
  void _each() => WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _look();
        _each();
      });

  Rect? get shown => to == null ? null : from == null ? to : Rect.lerp(from, to, Curves.easeOut.transform(slide.value));

  void _look() {
    final f = FocusManager.instance.primaryFocus;
    final ctx = f?.context;
    final me = context.findRenderObject();
    Rect? r, c;
    if (f != null && ctx != null && ctx.mounted && f is! FocusScopeNode && f.canRequestFocus && !f.skipTraversal && me is RenderBox && me.hasSize &&
        ctx.findAncestorWidgetOfExactType<TvOwnFocus>() == null) {
      final at = f.rect;
      if (at.isFinite && !at.isEmpty) {
        final o = me.localToGlobal(Offset.zero);
        r = at.shift(-o);
        // Within every list it lies in.
        c = Offset.zero & me.size;
        for (var s = Scrollable.maybeOf(ctx); s != null; s = Scrollable.maybeOf(s.context)) {
          final b = s.context.findRenderObject();
          if (b is RenderBox && b.hasSize) c = c!.intersect((b.localToGlobal(Offset.zero) - o) & b.size);
        }
        if (c!.isEmpty || !c.overlaps(r)) r = c = null;
      }
    }
    if (f != node) {
      // Another one: the frame slides there from where it is (it appears where nothing was framed).
      from = shown;
      node = f;
      to = r;
      clip = c;
      if (from != null && r != null) slide.forward(from: 0);
      setState(() {});
    } else if (r != to || c != clip) {
      setState(() {
        to = r;
        clip = c;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!onTv) return widget.child;
    return Stack(children: [
      widget.child,
      Positioned.fill(
        child: IgnorePointer(
          child: AnimatedBuilder(
            animation: slide,
            builder: (context, _) => CustomPaint(painter: _Ring(shown, clip, context.accent)),
          ),
        ),
      ),
    ]);
  }
}

class _Ring extends CustomPainter {
  final Rect? at, clip;
  final Color color;
  _Ring(this.at, this.clip, this.color);

  @override
  void paint(Canvas canvas, Size size) {
    final r = at, c = clip;
    if (r == null || c == null) return;
    canvas.save();
    // (Room for the frame itself at the list's edge.)
    canvas.clipRect(c.inflate(4));
    final box = r.inflate(2.5);
    // Round as the buttons (pill-shaped) when low, a little rounded when big (a card, a picture).
    final radius = box.height <= 64 ? box.height / 2 : 10.0;
    canvas.drawRRect(RRect.fromRectAndRadius(box, Radius.circular(radius)), Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3
      ..color = color);
    canvas.restore();
  }

  @override
  bool shouldRepaint(_Ring old) => old.at != at || old.clip != clip || old.color != color;
}
