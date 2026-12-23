import 'dart:ui' show ImageFilter;
import 'package:material_ui/material_ui.dart';
import 'tv_field.dart' show onTv;

/// A page whose top bar lets it show through, blurred, as in the web app: the page goes on behind the bar, and
/// behind [head] (a row of filters, say), which stays under the bar's title. [body] gets how high the two are:
/// what scrolls takes that as its padding at the top, so it starts below them; anything else stands below them.
/// On a TV the bar is plain (the blur is slow there, and what has the remote must not be hidden behind it).
class GlassPage extends StatelessWidget {
  final Widget? title, head, bottomNavigationBar;
  final List<Widget> actions;
  /// Without a bar (a TV's start page).
  final bool bar;
  final Widget Function(BuildContext context, double top) body;
  const GlassPage({super.key, this.title, this.actions = const [], this.head, this.bar = true, this.bottomNavigationBar, required this.body});

  @override
  Widget build(BuildContext context) => Scaffold(
        extendBodyBehindAppBar: bar && !onTv,
        appBar: bar ? _GlassBar(title: title, actions: actions, head: head) : null,
        bottomNavigationBar: bottomNavigationBar,
        body: Builder(builder: (context) {
          if (!bar || onTv) return body(context, 0);
          // (The Scaffold tells the height of its bar as the padding at the top.)
          final top = MediaQuery.paddingOf(context).top;
          return MediaQuery.removePadding(context: context, removeTop: true, child: Builder(builder: (context) => body(context, top)));
        }),
      );
}

class _GlassBar extends StatelessWidget implements PreferredSizeWidget {
  final Widget? title, head;
  final List<Widget> actions;
  const _GlassBar({this.title, required this.actions, this.head});

  /// At most so high; with [head] the bar is as high as its content.
  @override
  Size get preferredSize => Size.fromHeight(head == null ? kToolbarHeight : 600);

  @override
  Widget build(BuildContext context) {
    final bg = Theme.of(context).scaffoldBackgroundColor;
    final content = ColoredBox(
      color: onTv ? bg : bg.withValues(alpha: .88),
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        AppBar(backgroundColor: bg.withValues(alpha: 0), title: title, actions: actions),
        if (head != null) Material(type: MaterialType.transparency, child: Padding(padding: const EdgeInsets.only(bottom: 10), child: head)),
      ]),
    );
    return onTv ? content : ClipRect(child: BackdropFilter(filter: ImageFilter.blur(sigmaX: 12, sigmaY: 12), child: content));
  }
}
