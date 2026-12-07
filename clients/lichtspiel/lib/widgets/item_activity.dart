import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../screens/dashboard.dart' show fmtAgo, fmtDateTime;
import '../screens/home.dart' show openItem;
import '../theme.dart';

/// Who watched, is watching, rated or put a title on their watchlist: the people's initials and a line, and on a
/// tap the list of it all (GET /api/items/{id}/activity; as in the web apps). Each person decides in
/// Settings → Your account whether others see theirs.
class ItemActivity extends StatefulWidget {
  const ItemActivity({super.key, required this.api, required this.id});
  final Api api;
  final String id;

  @override
  State<ItemActivity> createState() => _ItemActivityState();
}

class _ItemActivityState extends State<ItemActivity> {
  Map<String, dynamic>? data;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(ItemActivity old) {
    super.didUpdateWidget(old);
    if (old.id != widget.id) _load();
  }

  Future<void> _load() async {
    final id = widget.id;
    setState(() => data = null);
    try {
      final a = await widget.api.get('/api/items/$id/activity');
      if (mounted && id == widget.id && a is Map) setState(() => data = Map<String, dynamic>.from(a));
    } catch (_) {}
  }

  List<Map<String, dynamic>> get _people => [for (final p in (data?['people'] as List? ?? const [])) Map<String, dynamic>.from(p as Map)];
  List<Map<String, dynamic>> get _entries => [for (final e in (data?['entries'] as List? ?? const [])) Map<String, dynamic>.from(e as Map)];

  Map<String, dynamic> _person(dynamic id) => _people.firstWhere((p) => p['id'] == id, orElse: () => {'id': id ?? 0, 'name': '?', 'me': false});

  @override
  Widget build(BuildContext context) {
    final entries = _entries;
    if (entries.isEmpty) return const SizedBox.shrink();
    final people = _people;
    final others = [for (final p in people) if (p['me'] != true) '${p['name']}'];
    final names = others.length < 2 ? others.join() : '${others.sublist(0, others.length - 1).join(', ')} ${tr('and')} ${others.last}';
    final line = people.any((p) => p['me'] == true)
        ? (others.isEmpty ? tr('Activity from you') : tr('Activity from you and {names}', {'names': names}))
        : tr('Activity from {names}', {'names': names});
    final shown = people.take(5).toList();
    return Padding(
      padding: const EdgeInsets.only(top: 10),
      child: InkWell(
        borderRadius: BorderRadius.circular(999),
        onTap: () => _open(context),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(2, 3, 10, 3),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            SizedBox(
              width: 30 + 21.0 * (shown.length - 1),
              height: 30,
              child: Stack(children: [
                for (var i = 0; i < shown.length; i++) Positioned(left: 21.0 * i, child: _face(context, shown[i], 30, ring: true)),
              ]),
            ),
            const SizedBox(width: 10),
            Flexible(child: Text(line, style: TextStyle(color: context.dim, fontSize: 14))),
          ]),
        ),
      ),
    );
  }

  /// A round badge with the first letter of the name, in a colour of its own per person.
  Widget _face(BuildContext context, Map<String, dynamic> p, double size, {bool ring = false}) {
    final id = (p['id'] is num) ? (p['id'] as num).toInt() : 0;
    final name = '${p['name'] ?? '?'}'.trim();
    return Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: HSLColor.fromAHSL(1, ((id * 67) % 360).toDouble(), .38, .52).toColor(),
        border: ring ? Border.all(color: Theme.of(context).scaffoldBackgroundColor, width: 2) : null,
      ),
      child: Text(name.isEmpty ? '?' : name.characters.first.toUpperCase(), style: TextStyle(color: Colors.white, fontWeight: FontWeight.w600, fontSize: size * .45)),
    );
  }

  String _what(Map<String, dynamic> e) {
    final p = _person(e['user']);
    final me = p['me'] == true, name = '${p['name']}', pct = e['progress'] ?? 0;
    return switch (e['kind']) {
      'watched' => me ? tr('You watched it') : tr('{name} watched it', {'name': name}),
      'watching' => me ? tr('You are watching it ({p} %)', {'p': pct}) : tr('{name} is watching it ({p} %)', {'name': name, 'p': pct}),
      'rated' => me ? tr('You rated it') : tr('{name} rated it', {'name': name}),
      'watchlist' => me ? tr('You put it on your watchlist') : tr('{name} put it on their watchlist', {'name': name}),
      _ => '${e['kind']}',
    };
  }

  void _open(BuildContext context) {
    final now = DateTime.now().millisecondsSinceEpoch / 1000;
    showDialog<void>(
      context: context,
      builder: (d) => AlertDialog(
        title: Text(tr('Activity')),
        content: SizedBox(
          width: 480,
          child: ListView(shrinkWrap: true, children: [
            for (final e in _entries) _row(d, e, now),
          ]),
        ),
        actions: [TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Close')))],
      ),
    );
  }

  Widget _row(BuildContext d, Map<String, dynamic> e, num now) {
    final item = e['item'] is Map ? Map<String, dynamic>.from(e['item'] as Map) : null;
    final at = (e['at'] as num?) ?? 0;
    final r = ((e['rating'] as num?) ?? 0) / 2;
    final dim = TextStyle(color: d.dim, fontSize: 13);
    final part = item == null ? '' : item['type'] == 'episode' ? 'S${item['parentIndex'] ?? '?'} E${item['index'] ?? '?'} · ${item['title']}' : '${item['title']}';
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 7),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        _face(d, _person(e['user']), 36),
        const SizedBox(width: 12),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text.rich(TextSpan(children: [
              TextSpan(text: _what(e)),
              if (e['kind'] == 'rated') ...[
                TextSpan(text: '  ${'★' * r.round()}', style: TextStyle(color: d.accent)),
                TextSpan(text: '★' * (5 - r.round()), style: TextStyle(color: d.dim)),
              ],
            ])),
            if (item != null)
              InkWell(
                onTap: () {
                  Navigator.pop(d);
                  openItem(context, widget.api, {'ratingKey': '${item['id']}', 'type': item['type']});
                },
                child: Text(part, style: dim.copyWith(decoration: TextDecoration.underline)),
              ),
            Tooltip(message: at > 0 ? fmtDateTime(at) : '', child: Text(at > 0 ? fmtAgo(at, now) : tr('some time ago'), style: dim)),
          ]),
        ),
      ]),
    );
  }
}
