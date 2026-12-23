import 'dart:math' show max;
import 'package:material_ui/material_ui.dart';

/// A page of settings: a list no wider than can be read comfortably, in the middle of a wide window (so that a
/// switch stays near its text). It scrolls with the mouse anywhere on the page.
class NarrowList extends StatelessWidget {
  final List<Widget> children;
  final double width;
  const NarrowList({super.key, required this.children, this.width = 760});

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, box) {
          final side = max(16.0, (box.maxWidth - width) / 2);
          return ListView(padding: EdgeInsets.fromLTRB(side, 16, side, 16), children: children);
        },
      );
}
