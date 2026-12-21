import 'dart:async';

import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../theme.dart';
import 'player.dart';

/// Own channels (GET /api/channels): programmes that run on their own from a show, a collection or a genre,
/// like television. Each card shows what is on now (how far it is) and next; a tap joins it at its place and
/// the player goes on with what follows. Admins make channels (by hand or from the suggestions), change and
/// remove them here.
class ChannelsScreen extends StatefulWidget {
  final Api api;
  const ChannelsScreen({super.key, required this.api});
  @override
  State<ChannelsScreen> createState() => _ChannelsScreenState();
}

/// "20:15" for a time in ms since 1970 (this device's clock, put right by [skew]).
String hm(num ms, [int skew = 0]) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms.toInt() - skew);
  return '${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';
}

/// "Lost · S1E2 · Tabula Rasa", "Heat".
String slotTitle(Map item) => item['type'] == 'episode'
    ? [item['grandparentTitle'] ?? item['title'], 'S${item['parentIndex'] ?? 0}E${item['index'] ?? 0}', if (item['grandparentTitle'] != null) item['title']].join(' · ')
    : '${item['title']}';

class _ChannelsScreenState extends State<ChannelsScreen> {
  List<Map<String, dynamic>>? channels;
  bool canEdit = false;
  String? error;
  int skew = 0; // the server's clock against this one
  Timer? timer;

  Api get api => widget.api;

  @override
  void initState() {
    super.initState();
    load();
    // The bars move on; a title that is over brings what is on now.
    timer = Timer.periodic(const Duration(seconds: 15), (_) {
      if (!mounted) return;
      final now = DateTime.now().millisecondsSinceEpoch + skew;
      if ((channels ?? const []).any((c) => c['now'] is Map && ((c['now']['end'] ?? 0) as num) <= now)) {
        load();
      } else {
        setState(() {});
      }
    });
  }

  @override
  void dispose() {
    timer?.cancel();
    super.dispose();
  }

  Future<void> load() async {
    try {
      final r = await api.get('/api/channels');
      if (!mounted) return;
      setState(() {
        skew = ((r['now'] ?? 0) as num).toInt() - DateTime.now().millisecondsSinceEpoch;
        channels = [for (final c in (r['channels'] as List? ?? const [])) Map<String, dynamic>.from(c)];
        canEdit = r['can_edit'] == true;
        error = null;
      });
    } catch (e) {
      if (mounted) setState(() => error = '$e');
    }
  }

  void say(String s) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(s)));
  }

  /// Switching on: what is on right now, from where it is.
  Future<void> watch(Map c) async {
    try {
      final r = await api.get('/api/channels/${c['id']}?hours=1');
      final now = r['channel']?['now'];
      if (now is! Map) return say(tr('Nothing is on here for you'));
      if (!mounted) return;
      final item = Map<String, dynamic>.from(now['item'] as Map);
      await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: {...item, 'viewOffset': now['offset']}, channel: '${c['id']}')));
      load();
    } catch (e) {
      say('$e');
    }
  }

  Future<void> guide(Map c) async {
    try {
      final r = await api.get('/api/channels/${c['id']}?hours=12');
      final list = (r['channel']?['guide'] as List? ?? const []).whereType<Map>().toList();
      if (!mounted) return;
      final go = await showDialog<bool>(
        context: context,
        builder: (d) => AlertDialog(
          title: Text(tr('Programme of {name}', {'name': c['name']})),
          content: SizedBox(
            width: 420,
            child: ListView(shrinkWrap: true, children: [
              for (var i = 0; i < list.length; i++)
                ListTile(
                  dense: true,
                  leading: Text(hm(list[i]['start'], skew), style: TextStyle(color: i == 0 ? context.accent : context.dim, fontFeatures: const [FontFeature.tabularFigures()])),
                  title: Text(slotTitle(list[i]['item'] as Map), style: i == 0 ? TextStyle(color: context.accent, fontWeight: FontWeight.w600) : null),
                  trailing: i == 0 ? Text(tr('Now'), style: TextStyle(color: context.accent)) : null,
                ),
            ]),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Close'))),
            FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Switch on'))),
          ],
        ),
      );
      if (go == true) watch(c);
    } catch (e) {
      say('$e');
    }
  }

  // ---- making and changing (admins)

  Future<void> edit([Map? c]) async {
    final body = await showDialog<Map<String, dynamic>>(context: context, builder: (_) => _ChannelDialog(api: api, channel: c));
    if (body == null) return;
    try {
      if (c == null) {
        await api.request('POST', '/api/channels', body);
        say(tr('“{name}” is on air', {'name': body['name']}));
      } else {
        await api.request('PATCH', '/api/channels/${c['id']}', body);
        say(tr('Saved'));
      }
    } catch (e) {
      say('$e');
    }
    load();
  }

  Future<void> remove(Map c) async {
    final yes = await showDialog<bool>(
      context: context,
      builder: (d) => AlertDialog(
        title: Text(tr('Remove “{name}”?', {'name': c['name']})),
        content: Text(tr('Only the channel goes; the movies and episodes stay.')),
        actions: [
          TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Cancel'))),
          FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Remove'))),
        ],
      ),
    );
    if (yes != true) return;
    try {
      await api.request('DELETE', '/api/channels/${c['id']}');
      say(tr('“{name}” was removed', {'name': c['name']}));
    } catch (e) {
      say('$e');
    }
    load();
  }

  /// Channels from what the library has most of, all ticked; one tap makes them.
  Future<void> suggest() async {
    List<Map<String, dynamic>> list;
    try {
      final r = await api.get('/api/channels/suggestions');
      list = [for (final s in (r['suggestions'] as List? ?? const [])) Map<String, dynamic>.from(s)];
    } catch (e) {
      return say('$e');
    }
    if (list.isEmpty) return say(tr('No more suggestions: the channels for what the library has most of are there already'));
    if (!mounted) return;
    final picked = {for (var i = 0; i < list.length; i++) i};
    String count(Map s) => s['source'] == 'show' ? tr('{n} episodes', {'n': s['count']}) : tr('{n} movies', {'n': s['count']});
    final ok = await showDialog<bool>(
      context: context,
      builder: (d) => StatefulBuilder(
        builder: (d, set) => AlertDialog(
          title: Text(tr('Suggested channels')),
          content: SizedBox(
            width: 440,
            child: ListView(shrinkWrap: true, children: [
              Text(tr('From what the library has most of. Untick what you do not want; each can be changed later.'), style: TextStyle(color: context.dim)),
              for (var i = 0; i < list.length; i++)
                CheckboxListTile(
                  value: picked.contains(i),
                  onChanged: (v) => set(() => v == true ? picked.add(i) : picked.remove(i)),
                  title: Text('${list[i]['name']}'),
                  subtitle: Text([_sourceName('${list[i]['source']}'), count(list[i]), if (list[i]['shuffle'] == true) tr('shuffled')].join(' · ')),
                ),
            ]),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Cancel'))),
            FilledButton(onPressed: picked.isEmpty ? null : () => Navigator.pop(d, true), child: Text(tr('Make {n}', {'n': picked.length}))),
          ],
        ),
      ),
    );
    if (ok != true) return;
    var made = 0;
    for (final i in picked.toList()..sort()) {
      final s = list[i];
      try {
        await api.request('POST', '/api/channels', {'name': s['name'], 'source': s['source'], 'value': s['value'], 'section': null, 'shuffle': s['shuffle']});
        made++;
      } catch (_) {}
    }
    say(tr('{n} channels are on air', {'n': made}));
    load();
  }

  Widget card(Map c) {
    final now = c['now'] is Map ? c['now'] as Map : null, next = c['next'] is Map ? c['next'] as Map : null;
    final item = now?['item'] as Map?;
    final thumb = item == null ? null : (item['type'] == 'episode' ? item['grandparentThumb'] ?? item['thumb'] : item['thumb']);
    final at = DateTime.now().millisecondsSinceEpoch + skew;
    final share = now == null ? 0.0 : ((at - (now['start'] as num)) / ((now['end'] as num) - (now['start'] as num))).clamp(0.0, 1.0).toDouble();
    return Card(
      key: ValueKey('channel-${c['id']}'),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: now == null ? null : () => watch(c),
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(6),
              child: SizedBox(
                width: 60,
                height: 90,
                child: thumb == null
                    ? Container(color: context.hair, child: Icon(Icons.live_tv_outlined, color: context.dim))
                    : Image.network(api.img('$thumb'), headers: api.auth, fit: BoxFit.cover, cacheWidth: 140, errorBuilder: (_, _, _) => Container(color: context.hair)),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text('${c['name']}'.toUpperCase(), style: TextStyle(color: context.accent, fontSize: 12, fontWeight: FontWeight.w700, letterSpacing: .5)),
                const SizedBox(height: 4),
                if (item == null)
                  Text(tr('Nothing is on here for you'), style: TextStyle(color: context.dim))
                else ...[
                  Text(slotTitle(item), maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600)),
                  const SizedBox(height: 8),
                  LinearProgressIndicator(value: share, minHeight: 4, borderRadius: BorderRadius.circular(2)),
                  const SizedBox(height: 4),
                  Text('${hm(now!['start'], skew)}–${hm(now['end'], skew)}', style: TextStyle(color: context.dim, fontSize: 12)),
                ],
                if (next != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 4),
                    child: Text(tr('Then {time}: {title}', {'time': hm(next['start'], skew), 'title': slotTitle(next['item'] as Map)}),
                        maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: context.dim, fontSize: 12)),
                  ),
              ]),
            ),
            PopupMenuButton<String>(
              tooltip: tr('More'),
              onSelected: (v) => v == 'guide' ? guide(c) : v == 'edit' ? edit(c) : remove(c),
              itemBuilder: (_) => [
                PopupMenuItem(value: 'guide', child: Text(tr('Programme'))),
                if (canEdit) PopupMenuItem(value: 'edit', child: Text(tr('Change'))),
                if (canEdit) PopupMenuItem(value: 'remove', child: Text(tr('Remove'))),
              ],
            ),
          ]),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(tr('TV channels')), actions: [
        if (canEdit) IconButton(tooltip: tr('Suggestions'), icon: const Icon(Icons.auto_awesome_outlined), onPressed: suggest),
        if (canEdit) IconButton(tooltip: tr('New channel'), icon: const Icon(Icons.add), onPressed: () => edit()),
      ]),
      body: error != null
          ? Center(child: Text(error!))
          : channels == null
              ? const Center(child: CircularProgressIndicator())
              : RefreshIndicator(
                  onRefresh: load,
                  child: ListView(padding: const EdgeInsets.all(12), children: [
                    Padding(
                      padding: const EdgeInsets.only(bottom: 8),
                      child: Text(tr('Programmes that run on their own, like television: switch on and you join what is on now. Watching here leaves no resume point and marks nothing as watched.'),
                          style: TextStyle(color: context.dim)),
                    ),
                    if (channels!.isEmpty)
                      Padding(
                        padding: const EdgeInsets.symmetric(vertical: 24),
                        child: Column(children: [
                          Text(canEdit ? tr('No channels yet. Make one from a show, a collection or a genre, or take the suggestions.') : tr('No channels yet.'), textAlign: TextAlign.center),
                          if (canEdit) Padding(padding: const EdgeInsets.only(top: 12), child: FilledButton(onPressed: suggest, child: Text(tr('Suggestions')))),
                        ]),
                      ),
                    for (final c in channels!) card(c),
                  ]),
                ),
    );
  }
}

String _sourceName(String s) => s == 'show' ? tr('Show') : s == 'collection' ? tr('Collection') : tr('Genre');

/// A new channel or a change: what it shows (a show, a collection or a genre, perhaps from one library),
/// its name and whether it is shuffled. Pops the request's body.
class _ChannelDialog extends StatefulWidget {
  final Api api;
  final Map? channel;
  const _ChannelDialog({required this.api, this.channel});
  @override
  State<_ChannelDialog> createState() => _ChannelDialogState();
}

class _ChannelDialogState extends State<_ChannelDialog> {
  late String source = '${widget.channel?['source'] ?? 'show'}';
  late String value = '${widget.channel?['value'] ?? ''}';
  late String section = widget.channel?['section'] == null ? '' : '${widget.channel!['section']}';
  late bool shuffle = widget.channel?['shuffle'] == true;
  late final name = TextEditingController(text: '${widget.channel?['name'] ?? ''}');
  Map<String, dynamic>? sources;
  List<Map<String, dynamic>> libraries = [];
  String? problem;

  @override
  void initState() {
    super.initState();
    loadSources();
    widget.api.sections().then((s) {
      if (mounted) setState(() => libraries = s.where((x) => ['movie', 'show', 'other'].contains(x['type'])).toList());
    }).catchError((_) {});
  }

  Future<void> loadSources() async {
    setState(() => sources = null);
    try {
      final r = await widget.api.get('/api/channels/sources${section.isNotEmpty && source != 'show' ? '?section=$section' : ''}');
      if (mounted) setState(() => sources = Map<String, dynamic>.from(r));
    } catch (e) {
      if (mounted) setState(() => problem = '$e');
    }
  }

  List<(String, String)> get choices {
    final s = sources;
    if (s == null) return const [];
    if (source == 'show') return [for (final x in (s['shows'] as List? ?? const [])) ('${x['id']}', x['year'] != null ? '${x['title']} (${x['year']})' : '${x['title']}')];
    return [for (final x in (s[source == 'collection' ? 'collections' : 'genres'] as List? ?? const [])) ('$x', '$x')];
  }

  String plain(String label) => label.replaceAll(RegExp(r' \(\d{4}\)$'), '');

  @override
  Widget build(BuildContext context) {
    final list = choices;
    return AlertDialog(
      title: Text(widget.channel == null ? tr('New channel') : tr('Change channel')),
      content: SizedBox(
        width: 420,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            DropdownButtonFormField<String>(
              initialValue: source,
              decoration: InputDecoration(labelText: tr('Shows')),
              items: [
                DropdownMenuItem(value: 'show', child: Text(tr('A show: its episodes'))),
                DropdownMenuItem(value: 'collection', child: Text(tr('A collection'))),
                DropdownMenuItem(value: 'genre', child: Text(tr('A genre'))),
              ],
              onChanged: (v) {
                setState(() {
                  source = v ?? 'show';
                  value = '';
                });
                loadSources();
              },
            ),
            if (source != 'show')
              DropdownButtonFormField<String>(
                initialValue: section,
                decoration: InputDecoration(labelText: tr('Library')),
                items: [
                  DropdownMenuItem(value: '', child: Text(tr('All libraries'))),
                  for (final l in libraries) DropdownMenuItem(value: '${l['key']}', child: Text('${l['title']}')),
                ],
                onChanged: (v) {
                  setState(() => section = v ?? '');
                  loadSources();
                },
              ),
            if (sources == null)
              const Padding(padding: EdgeInsets.all(12), child: LinearProgressIndicator())
            else
              DropdownButtonFormField<String>(
                key: ValueKey('value-$source-$section'),
                initialValue: list.any((c) => c.$1 == value) ? value : null,
                isExpanded: true,
                decoration: InputDecoration(labelText: _sourceName(source)),
                items: [for (final c in list) DropdownMenuItem(value: c.$1, child: Text(c.$2, overflow: TextOverflow.ellipsis))],
                onChanged: (v) {
                  // A new channel is named after what it shows, until a name is typed.
                  final old = list.where((c) => c.$1 == value).map((c) => plain(c.$2)).firstOrNull;
                  setState(() {
                    if (name.text.isEmpty || name.text == old) name.text = plain(list.firstWhere((c) => c.$1 == v).$2);
                    value = v ?? '';
                  });
                },
              ),
            TextField(controller: name, maxLength: 60, decoration: InputDecoration(labelText: tr('Name'))),
            SwitchListTile(contentPadding: EdgeInsets.zero, value: shuffle, onChanged: (v) => setState(() => shuffle = v), title: Text(tr('Shuffle: a new order each time round'))),
            if (problem != null) Text(problem!, style: TextStyle(color: context.bad)),
          ]),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(tr('Cancel'))),
        FilledButton(
          onPressed: () {
            if (value.isEmpty) return setState(() => problem = tr('Choose what it shows'));
            Navigator.pop(context, {'name': name.text.trim(), 'source': source, 'value': value, 'section': source != 'show' && section.isNotEmpty ? int.tryParse(section) : null, 'shuffle': shuffle});
          },
          child: Text(tr('Save')),
        ),
      ],
    );
  }
}
