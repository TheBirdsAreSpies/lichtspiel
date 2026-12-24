import 'package:material_ui/material_ui.dart';

/// A row of posters that scrolls sideways. When its titles change while it is shown (a new one comes in, one is
/// taken off), those that stay slide to their new place and new ones fade in, as in the Vue web app
/// (rowMotion() in web-vue/src/motion.ts). At once when the system asks for less motion.
class MovingRow extends StatefulWidget {
  final List<String> ids; // one per poster, in order
  final double width; // of each poster
  final double gap;
  final EdgeInsets padding;
  final IndexedWidgetBuilder builder;
  const MovingRow({super.key, required this.ids, required this.width, required this.gap, required this.padding, required this.builder});

  static const time = Duration(milliseconds: 320);

  @override
  State<MovingRow> createState() => _MovingRowState();
}

class _MovingRowState extends State<MovingRow> with SingleTickerProviderStateMixin {
  late final AnimationController run = AnimationController(vsync: this, duration: MovingRow.time, value: 1);
  late final Animation<double> eased = CurvedAnimation(parent: run, curve: Curves.easeOutCubic);
  late Map<String, int> places = _places(widget.ids);
  Map<String, double> from = {}; // how far from its new place each poster starts
  Set<String> fresh = {}; // the new ones

  /// Each poster's place by its id; one that is there twice gets a key of its own.
  static Map<String, int> _places(List<String> ids) {
    final out = <String, int>{};
    for (var i = 0; i < ids.length; i++) {
      var k = ids[i];
      while (out.containsKey(k)) {
        k = '$k+';
      }
      out[k] = i;
    }
    return out;
  }

  @override
  void didUpdateWidget(MovingRow old) {
    super.didUpdateWidget(old);
    final was = places;
    places = _places(widget.ids);
    if (was.length == places.length && places.entries.every((e) => was[e.key] == e.value)) return;
    // (Changed again on the way: on from where each one is now.)
    final left = 1 - eased.value, step = widget.width + widget.gap;
    from = {for (final e in places.entries) if (was[e.key] != null) e.key: (was[e.key]! - e.value) * step + (from[e.key] ?? 0) * left};
    fresh = {for (final k in places.keys) if (!was.containsKey(k)) k};
    // (Nothing stays: another list, simply there.)
    if (from.isEmpty || (MediaQuery.maybeDisableAnimationsOf(context) ?? false)) {
      run.value = 1;
    } else {
      run.forward(from: 0);
    }
  }

  @override
  void dispose() {
    run.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final keys = places.keys.toList();
    return ListView.builder(
      scrollDirection: Axis.horizontal,
      // (The posters a swipe brings in are asked for before they are in view.)
      scrollCacheExtent: const ScrollCacheExtent.pixels(600),
      padding: widget.padding,
      itemCount: keys.length,
      // (A poster keeps its state, such as the focus, when its place changes.)
      findChildIndexCallback: (key) => places[(key as ValueKey<String>).value],
      itemBuilder: (context, i) => AnimatedBuilder(
        key: ValueKey(keys[i]),
        animation: eased,
        builder: (_, child) => Transform.translate(
          offset: Offset((from[keys[i]] ?? 0) * (1 - eased.value), 0),
          child: Opacity(opacity: fresh.contains(keys[i]) ? eased.value.clamp(0.0, 1.0) : 1, child: child),
        ),
        child: Padding(padding: EdgeInsets.only(right: i < keys.length - 1 ? widget.gap : 0), child: widget.builder(context, i)),
      ),
    );
  }
}
