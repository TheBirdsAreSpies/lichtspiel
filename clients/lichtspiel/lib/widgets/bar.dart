import 'package:material_ui/material_ui.dart';
import '../i18n.dart';

/// One button of a screen's top bar.
class BarAction {
  final IconData icon;
  final String label;
  final VoidCallback onPressed;
  const BarAction(this.icon, this.label, this.onPressed);
}

/// A chip that opens a menu of choices (a sort order, a kind). The chip is the button itself, so its focus
/// (a TV remote, the keyboard) shows in the chip's own rounded shape; a [PopupMenuButton] around a [Chip]
/// lit a plain rectangle larger than the chip, off to one side.
class MenuChip<T> extends StatelessWidget {
  final Widget label;
  final Widget? avatar;
  final String? tooltip;
  final List<PopupMenuEntry<T>> Function() items;
  final void Function(T) onSelected;
  const MenuChip({super.key, required this.label, this.avatar, this.tooltip, required this.items, required this.onSelected});

  @override
  Widget build(BuildContext context) => Builder(
        builder: (c) => ActionChip(
          avatar: avatar,
          label: label,
          tooltip: tooltip,
          onPressed: () async {
            // The menu opens over the chip, as PopupMenuButton's does.
            final box = c.findRenderObject() as RenderBox;
            final overlay = Overlay.of(c).context.findRenderObject() as RenderBox;
            final at = Rect.fromPoints(box.localToGlobal(Offset.zero, ancestor: overlay), box.localToGlobal(box.size.bottomRight(Offset.zero), ancestor: overlay));
            final v = await showMenu<T>(context: c, position: RelativeRect.fromRect(at, Offset.zero & overlay.size), items: items());
            if (v != null) onSelected(v);
          },
        ),
      );
}

/// Phones (and narrow windows) don't have room for a row of buttons in the top bar.
bool isNarrow(BuildContext context) => MediaQuery.sizeOf(context).width < 700;

/// The top bar's buttons: side by side when there is room ([labels] shows their names too),
/// otherwise the first [keep] as icons and the rest in a "⋮" menu.
List<Widget> barActions(BuildContext context, List<BarAction> actions, {bool labels = false, int keep = 0}) {
  if (!isNarrow(context)) {
    return [
      for (final a in actions)
        labels ? TextButton.icon(icon: Icon(a.icon), label: Text(a.label), onPressed: a.onPressed) : IconButton(tooltip: a.label, icon: Icon(a.icon), onPressed: a.onPressed),
    ];
  }
  final shown = actions.take(keep).toList();
  final rest = actions.skip(keep).toList();
  return [
    for (final a in shown) IconButton(tooltip: a.label, icon: Icon(a.icon), onPressed: a.onPressed),
    if (rest.isNotEmpty)
      PopupMenuButton<int>(
        tooltip: tr('More'),
        onSelected: (i) => rest[i].onPressed(),
        itemBuilder: (_) => [
          for (var i = 0; i < rest.length; i++) PopupMenuItem(value: i, child: ListTile(contentPadding: EdgeInsets.zero, leading: Icon(rest[i].icon), title: Text(rest[i].label))),
        ],
      ),
  ];
}

/// A TV's top bar, as Plex shows it: the page's places as tabs in one slim pill-shaped row ([current] is the
/// page shown, marked), in place of a title bar with buttons. A tab opens its page as the bar's button did.
Widget tvTabs(BuildContext context, String current, {List<BarAction> before = const [], List<BarAction> after = const []}) {
  final scheme = Theme.of(context).colorScheme;
  Widget tab(String label, VoidCallback? onPressed, {bool on = false}) => TextButton(
        onPressed: onPressed ?? () {},
        style: TextButton.styleFrom(
          shape: const StadiumBorder(),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          minimumSize: const Size(0, 36),
          foregroundColor: scheme.onSurface,
          backgroundColor: on ? scheme.onSurface.withValues(alpha: .14) : null,
          side: on ? BorderSide(color: scheme.onSurface.withValues(alpha: .6)) : null,
          textStyle: TextStyle(fontSize: 15, fontWeight: on ? FontWeight.w600 : FontWeight.w400),
        ),
        child: Text(label),
      );
  return Padding(
    padding: const EdgeInsets.fromLTRB(16, 12, 16, 0),
    child: Align(
      alignment: Alignment.centerLeft,
      // (Wider than the screen, with large text on the TV: the row scrolls, and the remote brings the tab it goes to in sight.)
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Container(
          padding: const EdgeInsets.all(4),
          decoration: BoxDecoration(color: scheme.onSurface.withValues(alpha: .07), borderRadius: BorderRadius.circular(999)),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            for (final a in before) tab(a.label, a.onPressed),
            tab(current, null, on: true),
            for (final a in after) tab(a.label, a.onPressed),
          ]),
        ),
      ),
    ),
  );
}
