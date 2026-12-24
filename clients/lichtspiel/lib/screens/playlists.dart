import 'dart:async';
import 'dart:math';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import '../api.dart';
import '../widgets/glass.dart';
import '../widgets/account.dart';
import '../widgets/bar.dart';
import '../widgets/pick.dart';
import '../widgets/poster.dart';
import '../widgets/tv_field.dart';
import 'detail.dart';
import 'library.dart';
import 'player.dart';
import 'smart.dart';
import '../theme.dart';
import '../widgets/states.dart';
import '../i18n.dart';
import 'search.dart';

String _dur(dynamic ms) {
  final m = ((ms is num ? ms : 0) / 60000).round();
  if (m <= 0) return '';
  return m >= 60 ? tr('{m} h {m2} min', {'m': m ~/ 60, 'm2': m % 60}) : tr('{m} min', {'m': m});
}

String plTitle(Map<String, dynamic> p) => '${p['title']}';

/// Picks a playlist (or a new one) and adds the item; used by the detail page.
/// With [item] (a movie or show) the owner can also put it into a collection of its library.
Future<void> addToPlaylistDialog(BuildContext context, Api api, String itemId, {List<String>? ids, Map<String, dynamic>? item}) async {
  final msg = ScaffoldMessenger.of(context);
  final List<Map<String, dynamic>> pls;
  try {
    pls = await api.playlists(kind: 'manual', owner: 'me', sort: 'title');
  } catch (e) {
    msg.showSnackBar(SnackBar(content: Text(errorText(e))));
    return;
  }
  var mine = <String>[];
  var cols = <String>[];
  final collectable = Poster.admin && item != null && ids == null && (item['type'] == 'movie' || item['type'] == 'show') && item['librarySectionID'] != null;
  if (collectable) {
    try {
      final full = await api.item(itemId);
      mine = [for (final c in (full['extra']?['collections'] as List? ?? const [])) '$c'];
      cols = [for (final c in await api.sectionGroups('${item['librarySectionID']}', 'collections')) '${c['title']}'].where((c) => !mine.contains(c)).toList();
    } catch (_) {}
  }
  if (!context.mounted) return;
  final choice = await showDialog<Object>(
    context: context,
    builder: (c) => SimpleDialog(title: Text(tr('Add to a playlist')), children: [
      SimpleDialogOption(onPressed: () => Navigator.pop(c, 'new'), child: Row(children: [Icon(Icons.add), SizedBox(width: 8), Text(tr('New playlist…'))])),
      for (final p in pls) SimpleDialogOption(onPressed: () => Navigator.pop(c, p), child: Text(plTitle(p))),
      if (collectable) ...[
        const Divider(),
        for (final name in cols) SimpleDialogOption(onPressed: () => Navigator.pop(c, 'coll:$name'), child: Text(tr('Collection: {name}', {'name': name}))),
        SimpleDialogOption(onPressed: () => Navigator.pop(c, 'newcoll'), child: Row(children: [Icon(Icons.add), SizedBox(width: 8), Text(tr('New collection…'))])),
      ],
    ]),
  );
  if (choice == null || !context.mounted) return;
  try {
    if (choice == 'newcoll' || (choice is String && choice.startsWith('coll:'))) {
      var name = choice is String && choice.startsWith('coll:') ? choice.substring(5) : '';
      if (choice == 'newcoll') {
        name = (await askText(context, tr('Name of the new collection'))) ?? '';
        if (name.isEmpty) return;
      }
      await api.put('/library/metadata/$itemId', {'collections': [...mine, name]});
      msg.showSnackBar(SnackBar(content: Text(tr('Added to “{name}”', {'name': name}))));
    } else if (choice == 'new') {
      final name = await askText(context, tr('Name of the new playlist'));
      if (name == null || name.isEmpty) return;
      await api.createPlaylist(name, ids: ids ?? [itemId]);
      msg.showSnackBar(SnackBar(content: Text(tr('Added to “{name}”', {'name': name}))));
    } else {
      final p = choice as Map<String, dynamic>;
      final added = await api.addToPlaylist('${p['id']}', itemId, ids: ids);
      msg.showSnackBar(SnackBar(content: Text(added ? tr('Added to “{plTitle}”', {'plTitle': plTitle(p)}) : tr('Already in this playlist'))));
    }
  } catch (e) {
    msg.showSnackBar(SnackBar(content: Text(errorText(e))));
  }
}

Future<String?> askText(BuildContext context, String title, {String value = ''}) {
  final c = TextEditingController(text: value);
  return showDialog<String>(
    context: context,
    builder: (d) => AlertDialog(
      title: Text(title),
      content: TextField(controller: c, autofocus: true, onSubmitted: (v) => Navigator.pop(d, v.trim())),
      actions: [
        TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Cancel'))),
        FilledButton(onPressed: () => Navigator.pop(d, c.text.trim()), child: const Text('OK')),
      ],
    ),
  );
}

Future<bool> _sure(BuildContext context, String text) async =>
    await showDialog<bool>(
      context: context,
      builder: (d) => AlertDialog(
        content: Text(text),
        actions: [TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))), FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Yes')))],
      ),
    ) ??
    false;

/// Plays a playlist from the start; [shuffle] avoids the same show twice in a row while others are left.
Future<void> playPlaylist(BuildContext context, Api api, String id, {bool shuffle = false}) async {
  List<Map<String, dynamic>> items;
  try {
    items = await api.playlistItems(id);
  } catch (e) {
    if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    return;
  }
  if (!context.mounted) return;
  if (items.isEmpty) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(tr('This playlist is empty'))));
    return;
  }
  if (shuffle) items = smartShuffle(items);
  Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: items.first, queue: items.sublist(1))));
}

List<Map<String, dynamic>> smartShuffle(List<Map<String, dynamic>> src) {
  final left = [...src]..shuffle(Random());
  final out = <Map<String, dynamic>>[];
  while (left.isNotEmpty) {
    final last = out.isEmpty ? null : out.last['grandparentRatingKey'];
    var k = last == null ? 0 : left.indexWhere((e) => e['grandparentRatingKey'] != last);
    if (k < 0) k = 0;
    out.add(left.removeAt(k));
  }
  return out;
}

class PlaylistsScreen extends StatefulWidget {
  final Api api;
  final String section; // only playlists with something from this library
  const PlaylistsScreen({super.key, required this.api, this.section = ''});
  @override
  State<PlaylistsScreen> createState() => _PlaylistsScreenState();
}

class _PlaylistsScreenState extends State<PlaylistsScreen> {
  String kind = '', owner = '', sort = 'pinned:desc,title';
  List<Map<String, dynamic>>? list;
  String? error;

  static Map<String, String> get kinds => {'': tr('All kinds'), 'default': tr('Default'), 'smart': tr('Smart'), 'manual': tr('Normal')};
  static Map<String, String> get owners => {'': tr("Everyone's"), 'me': tr('Mine'), 'others': tr('Shared with me'), 'server': tr('From the server')};
  static Map<String, String> get sorts => {
    'pinned:desc,title': tr('Pinned first'),
    'title': tr('Name A–Z'),
    'title:desc': tr('Name Z–A'),
    'updated_at:desc': tr('Last changed'),
    'created_at:desc': tr('Newest'),
    'item_count:desc': tr('Most items'),
    'duration:desc': tr('Longest'),
  };

  /// The kind, whose and the order are kept on the device (as the web app keeps them in the browser,
  /// "playlistsFilter"); a library's playlists keep their own.
  String get _keptKey => 'playlists:${widget.section}';

  @override
  void initState() {
    super.initState();
    SharedPreferences.getInstance().then((p) {
      final k = p.getStringList(_keptKey);
      if (k != null && k.length == 3) {
        if (kinds.containsKey(k[0])) kind = k[0];
        if (owners.containsKey(k[1])) owner = k[1];
        if (sorts.containsKey(k[2])) sort = k[2];
      }
    }).catchError((_) {}).whenComplete(() {
      if (mounted) reload();
    });
  }

  Future<void> reload() async {
    SharedPreferences.getInstance().then((p) => p.setStringList(_keptKey, [kind, owner, sort])).catchError((_) => false);
    try {
      final r = await widget.api.playlists(kind: kind, owner: owner, sort: sort, section: widget.section);
      if (mounted) setState(() => list = r);
    } catch (e) {
      if (mounted) setState(() => error = errorText(e));
    }
  }

  Widget menu(Map<String, String> opts, String cur, void Function(String) on) => MenuChip<String>(
        onSelected: (v) {
          on(v);
          reload();
        },
        items: () => [for (final e in opts.entries) CheckedPopupMenuItem(value: e.key, checked: e.key == cur, child: Text(e.value))],
        label: Text(opts[cur] ?? cur),
      );

  @override
  Widget build(BuildContext context) {
    final l = list;
    return GlassPage(
      title: Text(tr('Playlists')), actions: [if (widget.section.isEmpty) searchButton(context, widget.api), ...barActions(context, labels: true, keep: 2, [
        BarAction(Icons.add, tr('New playlist'), () async {
          final name = await askText(context, tr('Name of the new playlist'));
          if (name == null || name.isEmpty) return;
          final Map<String, dynamic> p;
          try {
            p = await widget.api.createPlaylist(name);
          } catch (e) {
            if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
            return;
          }
          if (!context.mounted) return;
          await Navigator.push(context, MaterialPageRoute(builder: (_) => PlaylistScreen(api: widget.api, id: '${p['id']}')));
          reload();
        }),
        BarAction(Icons.auto_awesome_outlined, tr('New smart playlist'), () async {
          final id = await smartEditor(context, widget.api);
          if (id == null || !context.mounted) return;
          await Navigator.push(context, MaterialPageRoute(builder: (_) => PlaylistScreen(api: widget.api, id: id)));
          reload();
        }),
      ]), AccountButton(api: widget.api)],
      head: Align(
        alignment: Alignment.centerLeft,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
          child: Wrap(spacing: 8, runSpacing: 8, children: [
            menu(kinds, kind, (v) => kind = v),
            menu(owners, owner, (v) => owner = v),
            menu(sorts, sort, (v) => sort = v),
          ]),
        ),
      ),
      body: (context, top) => Column(children: [
        Expanded(
          child: error != null
              ? Center(child: Text(error!))
              : l == null
                  ? const Center(child: CircularProgressIndicator())
                  : l.isEmpty
                      ? Center(child: Text(tr('No matching playlists.')))
                      : ListView(padding: EdgeInsets.only(top: top, bottom: MediaQuery.paddingOf(context).bottom), children: [
                          for (final p in l)
                            ListTile(
                              leading: p['thumbs'] is List && (p['thumbs'] as List).isNotEmpty
                                  ? ClipRRect(borderRadius: BorderRadius.circular(4), child: Image.network(widget.api.img('${(p['thumbs'] as List).first}', px: 100), headers: widget.api.auth, width: 40, height: 60, fit: BoxFit.cover, cacheWidth: 100, errorBuilder: (_, _, _) => const Icon(Icons.playlist_play)))
                                  : const Icon(Icons.playlist_play, size: 36),
                              title: Text(plTitle(p)),
                              subtitle: Text([
                                {'manual': tr('regular'), 'smart': tr('smart'), 'default': tr('Default')}[p['kind']] ?? '${p['kind']}',
                                tr('{p} items', {'p': p['leafCount'] ?? 0}),
                                _dur(p['duration']),
                                if (p['shared'] == true && p['kind'] != 'default') tr('shared'),
                                if (p['pinned'] == true) tr('on the home page'),
                              ].where((e) => e.isNotEmpty).join(' · ')),
                              trailing: (p['leafCount'] ?? 0) > 0 ? IconButton(tooltip: tr('Play'), icon: const Icon(Icons.play_arrow), onPressed: () => playPlaylist(context, widget.api, '${p['id']}')) : null,
                              onTap: () async {
                                await Navigator.push(context, MaterialPageRoute(builder: (_) => PlaylistScreen(api: widget.api, id: '${p['id']}')));
                                reload();
                              },
                            ),
                        ]),
        ),
      ]),
    );
  }
}

class PlaylistScreen extends StatefulWidget {
  final Api api;
  final String id;
  const PlaylistScreen({super.key, required this.api, required this.id});
  @override
  State<PlaylistScreen> createState() => _PlaylistScreenState();
}

class _PlaylistScreenState extends State<PlaylistScreen> {
  Map<String, dynamic>? pl;
  /// The titles loaded so far, a page at a time as the list is scrolled (a big playlist, "Unwatched Movies",
  /// all at once took the server longer than the app waits); [total]: how many the filters leave in all.
  List<Map<String, dynamic>> items = [];
  int total = 0;
  bool loading = false;
  static const _page = 100;
  final scroll = ScrollController();
  final search = TextEditingController();
  Timer? _typing;
  /// Posters instead of the list (kept on this device, as the web app keeps it in the browser).
  bool posters = false;
  String? error;
  String watched = '', q = '';
  /// The library's filters (genre, actor, unwatched …), applied by the server; their values come from the playlist.
  final filters = <String, String>{};
  FilterSource? _filterSource; // the values counted on what the filters on now leave
  FilterSource get filterSource {
    final s = api.playlistFilters(widget.id, filters);
    if (_filterSource?.url != s.url) _filterSource = s;
    return _filterSource!;
  }
  int gen = 0;

  Api get api => widget.api;

  @override
  void initState() {
    super.initState();
    scroll.addListener(() {
      if (scroll.hasClients && scroll.position.extentAfter < 1200) more();
    });
    SharedPreferences.getInstance().then((p) {
      if (mounted && p.getString('playlistView') == 'grid') setState(() => posters = true);
    });
    reload();
    filterSource.prefetch();
  }

  @override
  void dispose() {
    scroll.dispose();
    search.dispose();
    _typing?.cancel();
    super.dispose();
  }

  void setPosters(bool on) {
    setState(() => posters = on);
    SharedPreferences.getInstance().then((p) => p.setString('playlistView', on ? 'grid' : 'list'));
  }

  /// The filters as the server takes them: the library's, seen or not, a word of the title.
  Map<String, String> get _query => {
        ...filters,
        if (watched.isNotEmpty) 'watched': watched == 'watched' ? 'true' : 'false',
        if (q.isNotEmpty) 'q': q,
      };

  /// The playlist and its first page anew.
  Future<void> reload() async {
    final my = ++gen;
    loading = true;
    try {
      final p = await api.playlist(widget.id);
      final r = await api.playlistPage(widget.id, _query, size: _page);
      if (my != gen) return;
      if (mounted) {
        setState(() {
          pl = p;
          items = r.items;
          total = r.total;
          error = null;
        });
      }
    } catch (e) {
      if (my == gen && mounted) setState(() => error = errorText(e));
    } finally {
      if (my == gen) loading = false;
    }
    // A screen not yet full: the next page at once.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && scroll.hasClients && scroll.position.extentAfter < 1200) more();
    });
  }

  /// The next page, while there is more.
  Future<void> more() async {
    if (loading || items.length >= total) return;
    final my = gen;
    setState(() => loading = true);
    try {
      final r = await api.playlistPage(widget.id, _query, start: items.length, size: _page);
      if (my != gen || !mounted) return;
      setState(() {
        items = [...items, ...r.items];
        total = r.total;
      });
    } catch (e) {
      if (my == gen && mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    } finally {
      if (my == gen && mounted) setState(() => loading = false);
    }
  }

  dynamic entryOf(Map<String, dynamic> it) => it['id'] ?? it['ratingKey'];

  Future<void> move(int i, int dir) async {
    final t = i + dir;
    if (t < 0 || t >= items.length) return;
    final after = dir < 0 ? (t == 0 ? 0 : entryOf(items[t - 1])) : entryOf(items[t]);
    try {
      await api.moveInPlaylist(widget.id, '${entryOf(items[i])}', after);
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
    reload();
  }

  String label(Map<String, dynamic> it) => it['type'] == 'episode'
      ? '${it['grandparentTitle']} · S${it['parentIndex']}E${it['index']} ${it['title']}'
      : it['type'] == 'track'
          ? '${it['grandparentTitle'] ?? ''} · ${it['title']}'
          : '${it['title']}';

  @override
  Widget build(BuildContext context) {
    final p = pl;
    if (error != null) return Scaffold(appBar: AppBar(), body: Center(child: Text(error!)));
    if (p == null) return Scaffold(appBar: AppBar(), body: const Center(child: CircularProgressIndicator()));
    final editable = p['editable'] == true, manual = p['kind'] == 'manual', isDefault = p['default'] == true;
    final shown = items;
    final reorder = manual && editable && q.isEmpty && watched.isEmpty && filters.isEmpty;
    return Scaffold(
      appBar: AppBar(title: Text(plTitle(p)), actions: [
        PopupMenuButton<String>(
          onSelected: (v) async {
            try {
              switch (v) {
                case 'rename':
                  final n = await askText(context, tr('New name'), value: plTitle(p));
                  if (n != null && n.isNotEmpty) await api.updatePlaylist(widget.id, {'title': n});
                case 'pin':
                  await api.updatePlaylist(widget.id, {'pinned': p['pinned'] != true});
                case 'share':
                  await api.updatePlaylist(widget.id, {'shared': p['shared'] != true});
                case 'rules':
                  await smartEditor(context, api, playlist: p);
                case 'copy':
                  final r = await api.post('/playlists/${widget.id}/copy', {});
                  if (context.mounted && r is Map) {
                    await Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => PlaylistScreen(api: api, id: '${r['id']}')));
                    return;
                  }
                case 'delete':
                  if (await _sure(context, tr('Delete the playlist “{plTitle}”?', {'plTitle': plTitle(p)}))) {
                    await api.deletePlaylist(widget.id);
                    if (context.mounted) Navigator.pop(context);
                    return;
                  }
              }
            } catch (e) {
              if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
            }
            reload();
          },
          itemBuilder: (_) => [
            if (editable) PopupMenuItem(value: 'rename', child: Text(tr('Rename'))),
            if (editable) PopupMenuItem(value: 'pin', child: Text(p['pinned'] == true ? tr('Remove from the home page') : tr('Show on the home page'))),
            if (editable && !isDefault) PopupMenuItem(value: 'share', child: Text(p['shared'] == true ? tr('Stop sharing') : tr('Share with everyone'))),
            if (p['smart'] == true && editable) PopupMenuItem(value: 'rules', child: Text(tr('Edit rules'))),
            if (p['smart'] == true) PopupMenuItem(value: 'copy', child: Text(tr('Save as a regular playlist'))),
            if (editable && !isDefault) PopupMenuItem(value: 'delete', child: Text(tr('Delete'))),
          ],
        ),
      ]),
      body: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
          child: Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
            FilledButton.icon(onPressed: () => playPlaylist(context, api, widget.id), icon: const Icon(Icons.play_arrow), label: Text(tr('Play all'))),
            OutlinedButton.icon(onPressed: () => playPlaylist(context, api, widget.id, shuffle: true), icon: const Icon(Icons.shuffle), label: Text(tr('Random'))),
            OutlinedButton.icon(
              onPressed: () => shortDialog(context, api, playlist: (id: widget.id, name: plTitle(p))),
              icon: const Icon(Icons.timer_outlined),
              label: Text(tr('Something short')),
            ),
            SegmentedButton<String>(
              showSelectedIcon: false,
              segments: [ButtonSegment(value: '', label: Text(tr('All'))), ButtonSegment(value: 'unwatched', label: Text(tr('Unwatched'))), ButtonSegment(value: 'watched', label: Text(tr('Watched')))],
              selected: {watched},
              onSelectionChanged: (s) {
                watched = s.first;
                reload();
              },
            ),
            OutlinedButton.icon(
              onPressed: () async {
                try {
                  await showFilters(context, source: () => filterSource, filters: filters, onChanged: reload);
                } catch (e) {
                  if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
                }
                if (mounted) setState(() {});
              },
              icon: const Icon(Icons.filter_list),
              label: Text(filters.isNotEmpty ? tr('Filter ({nActive})', {'nActive': filters.length}) : 'Filter'),
            ),
            SizedBox(
              width: 170,
              // (On a TV the remote passes the field; OK opens the keyboard.)
              child: TvField(
                builder: (focus, readOnly) => TextField(
                  focusNode: focus,
                  readOnly: readOnly,
                  controller: search,
                  decoration: InputDecoration(isDense: true, hintText: tr('Filter by title'), border: const OutlineInputBorder()),
                  onChanged: (v) {
                    _typing?.cancel();
                    _typing = Timer(const Duration(milliseconds: 300), () {
                      q = v.trim();
                      reload();
                    });
                  },
                ),
              ),
            ),
            IconButton(
              tooltip: posters ? tr('Show as a list') : tr('Show as posters'),
              onPressed: () => setPosters(!posters),
              icon: Icon(posters ? Icons.view_list_outlined : Icons.grid_view_outlined),
            ),
            Text(tr('{length} of {length2} items · {dur}', {'length': total, 'length2': p['leafCount'] ?? total, 'dur': _dur(p['duration'])}), style: TextStyle(color: context.dim)),
          ]),
        ),
        if (filters.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
            child: Wrap(spacing: 8, runSpacing: 4, children: [
              for (final e in filters.entries)
                InputChip(
                  label: Text(e.value == 'true' ? filterName(e.key) : e.value == 'false' ? tr('{filterName}: no', {'filterName': filterName(e.key)}) : '${filterName(e.key)}: ${valueName(e.key, e.value)}'),
                  onDeleted: () {
                    filters.remove(e.key);
                    reload();
                  },
                ),
              if (filters.length > 1)
                TextButton(
                  onPressed: () {
                    filters.clear();
                    reload();
                  },
                  child: Text(tr('Clear filters')),
                ),
            ]),
          ),
        if (p['summary'] != null && '${p['summary']}'.isNotEmpty) Padding(padding: const EdgeInsets.fromLTRB(16, 8, 16, 0), child: Text('${p['summary']}', style: TextStyle(color: context.dim))),
        const SizedBox(height: 8),
        Expanded(
          // (The rows' focus and touch shading is drawn on this layer, cut off at the list's edge; on the page's
          // own it showed over the buttons and the count above when a row was half scrolled away.)
          child: ClipRect(
            child: Material(
              type: MaterialType.transparency,
          child: shown.isEmpty
              ? Center(child: Text(manual && filters.isEmpty && watched.isEmpty && q.isEmpty ? tr('Empty. Open a movie or an episode and choose “Add to playlist”.') : tr('Nothing matches these rules at the moment.')))
              : posters
              ? GridView.builder(
                  controller: scroll,
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
                  gridDelegate: PosterGrid(context),
                  itemCount: shown.length + (loading ? 1 : 0),
                  itemBuilder: (_, n) => n >= shown.length
                      ? const Center(child: CircularProgressIndicator())
                      : Poster(api: api, item: shown[n], width: 170, onTap: () => Navigator.push(context, MaterialPageRoute(builder: (_) => DetailScreen(api: api, id: '${shown[n]['ratingKey']}')))),
                )
              : ListView.builder(
                  controller: scroll,
                  itemCount: shown.length + (loading ? 1 : 0),
                  itemBuilder: (_, n) {
                    if (n >= shown.length) return const Padding(padding: EdgeInsets.all(16), child: Center(child: CircularProgressIndicator()));
                    final it = shown[n];
                    final i = items.indexOf(it);
                    final thumb = '${it['squareThumb'] ?? (it['type'] == 'episode' && it['grandparentThumb'] != null ? it['grandparentThumb'] : it['thumb']) ?? ''}';
                    return ListTile(
                      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
                      leading: thumb.isEmpty ? const Icon(Icons.movie_outlined) : ClipRRect(borderRadius: BorderRadius.circular(4), child: Image.network(api.img(thumb, px: 100), headers: api.auth, width: 40, height: 60, fit: BoxFit.cover, cacheWidth: 100, errorBuilder: (_, _, _) => const Icon(Icons.movie_outlined))),
                      title: Text(label(it), maxLines: 1, overflow: TextOverflow.ellipsis),
                      subtitle: Text([if (it['year'] != null) '${it['year']}', _dur(it['duration']), if (((it['viewCount'] ?? 0) as num) > 0) tr('✓ watched')].where((e) => e.isNotEmpty).join(' · ')),
                      onTap: () => Navigator.push(context, MaterialPageRoute(builder: (_) => DetailScreen(api: api, id: '${it['ratingKey']}'))),
                      trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                        if (reorder) ...[
                          IconButton(tooltip: tr('Move up'), icon: const Icon(Icons.arrow_upward, size: 18), onPressed: () => move(i, -1)),
                          IconButton(tooltip: tr('Move down'), icon: const Icon(Icons.arrow_downward, size: 18), onPressed: () => move(i, 1)),
                        ],
                        if (manual && editable)
                          IconButton(
                            tooltip: tr('Remove'),
                            icon: const Icon(Icons.close, size: 18),
                            onPressed: () async {
                              if (!await _sure(context, tr('Remove “{it}” from this playlist?', {'it': it['title']}))) return;
                              try {
                                await api.removeFromPlaylist(widget.id, '${entryOf(it)}');
                              } catch (e) {
                                if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
                              }
                              reload();
                            },
                          ),
                        IconButton(
                          tooltip: tr('Play'),
                          icon: const Icon(Icons.play_arrow),
                          onPressed: () => Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: it, queue: items.sublist(i + 1)))),
                        ),
                      ]),
                    );
                  },
                ),
            ),
          ),
        ),
      ]),
    );
  }
}

/// Collections or categories of a library as tiles; a tap opens the library filtered by it.
class GroupsScreen extends StatefulWidget {
  final Api api;
  final Map<String, dynamic> section;
  final String kind; // collections | categories
  const GroupsScreen({super.key, required this.api, required this.section, required this.kind});
  @override
  State<GroupsScreen> createState() => _GroupsScreenState();
}

class _GroupsScreenState extends State<GroupsScreen> {
  late Future<List<Map<String, dynamic>>> data = widget.api.sectionGroups('${widget.section['key']}', widget.kind);
  // "Hide watched" (kept with the account, as in the web app): each collection counts what is left, and fully
  // seen ones go to the end.
  bool hideSeen = false;

  @override
  void initState() {
    super.initState();
    if (widget.kind == 'collections') {
      widget.api.get('/api/me').then((m) {
        final p = m is Map ? m['prefs'] : null;
        if (mounted && p is Map) setState(() => hideSeen = '${p['colHideWatched']}' == '1');
      }).catchError((_) {});
    }
  }

  void _setHideSeen(bool on) {
    setState(() => hideSeen = on);
    widget.api.post('/api/me/prefs', {'colHideWatched': on ? '1' : '0'}).catchError((_) => null);
  }

  /// Opens a collection (or category) as the library filtered by it; afterwards the tiles are asked for again
  /// (for what was watched there, or put on the home page).
  Future<void> _open(Map<String, dynamic> d) async {
    final coll = widget.kind == 'collections';
    await Navigator.push(
      context,
      MaterialPageRoute(
        builder: (_) => coll ? LibraryScreen(api: widget.api, section: widget.section, collection: '${d['title']}') : LibraryScreen(api: widget.api, section: widget.section, initialFilters: {'genre': '${d['title']}'}),
      ),
    );
    if (coll && mounted) setState(() { data = widget.api.sectionGroups('${widget.section['key']}', widget.kind); });
  }

  Future<void> _homeMenu(Map<String, dynamic> d) async {
    final on = d['onHome'] == true;
    final pick = await showModalBottomSheet<bool>(
      context: context,
      builder: (c) => SafeArea(
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          ListTile(title: Text('${d['title']}', style: Theme.of(c).textTheme.titleMedium)),
          ListTile(
            leading: Icon(on ? Icons.home_outlined : Icons.add_home_outlined),
            title: Text(on ? tr('Remove from the home page') : tr('Show on the home page')),
            onTap: () => Navigator.pop(c, true),
          ),
        ]),
      ),
    );
    if (pick != true || !mounted) return;
    final msg = ScaffoldMessenger.of(context);
    try {
      await widget.api.put('/library/sections/${widget.section['key']}/collections/home', {'title': '${d['title']}', 'on': !on});
      setState(() => d['onHome'] = !on);
    } catch (e) {
      msg.showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  }

  @override
  Widget build(BuildContext context) {
    final coll = widget.kind == 'collections';
    return Scaffold(
      appBar: AppBar(title: Text(coll ? tr('Collections') : tr('Categories'))),
      body: FutureBuilder<List<Map<String, dynamic>>>(
        future: data,
        builder: (context, snap) {
          if (snap.hasError) return Center(child: Text('${snap.error}'));
          if (!snap.hasData) return const Center(child: CircularProgressIndicator());
          final l = snap.data!;
          if (l.isEmpty) {
            return Center(
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Text(
                  coll ? tr('No collections yet. Film series are added when details are downloaded; add your own under Edit details → Collections.') : tr('No categories yet. They come from the genres.'),
                  textAlign: TextAlign.center,
                ),
              ),
            );
          }
          final grid = SliverGridDelegateWithMaxCrossAxisExtent(maxCrossAxisExtent: coll ? 170 : 260, childAspectRatio: coll ? 0.55 : 1.8, crossAxisSpacing: 12, mainAxisSpacing: 12);
          int count(Map d) => ((d['childCount'] ?? 0) as num).toInt();
          int seen(Map d) => ((d['viewedLeafCount'] ?? 0) as num).toInt();
          int left(Map d) => count(d) - seen(d);
          String items(int n) => n == 1 ? tr('1 item') : tr('{n} items', {'n': n});
          Widget tile(Map<String, dynamic> d) {
            final pic = '${(coll ? d['thumb'] : d['art'] ?? d['thumb']) ?? ''}';
            final n = count(d);
            // As in the web app: all of it watched a tick (as a watched title), some of it a bar with how much,
            // and else the number of titles (with "Hide watched" the ones left) as the badge.
            final all = coll && n > 0 && left(d) <= 0;
            final sub = !coll
                ? items(n)
                : all
                    ? tr('All seen')
                    : hideSeen
                        ? tr('{n} of {total} not seen', {'n': left(d), 'total': n})
                        : seen(d) > 0
                            ? tr('{n} of {total} seen', {'n': seen(d), 'total': n})
                            : items(n);
            return Opacity(
              opacity: hideSeen && all ? .45 : 1,
              child: InkWell(
                onTap: () => _open(d),
                // A long press puts a collection on the home page as a row (or takes it off).
                onLongPress: coll ? () => _homeMenu(d) : null,
                borderRadius: BorderRadius.circular(6),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Expanded(
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(6),
                      child: Stack(fit: StackFit.expand, children: [
                        pic.isEmpty ? ColoredBox(color: context.hair, child: Icon(Icons.collections_bookmark_outlined)) : Image.network(widget.api.img(pic, px: 600), headers: widget.api.auth, fit: BoxFit.cover, cacheWidth: 600, errorBuilder: (_, _, _) => ColoredBox(color: context.hair)),
                        if (all)
                          Positioned(
                            top: 6,
                            right: 6,
                            child: Tooltip(
                              message: tr('Watched'),
                              child: Container(
                                width: 28,
                                height: 28,
                                decoration: const BoxDecoration(shape: BoxShape.circle, color: Color(0xB80E1013)),
                                child: const Icon(Icons.check, size: 20, color: Colors.white),
                              ),
                            ),
                          )
                        else if (coll && n > 0)
                          Positioned(
                            top: 6,
                            right: 6,
                            child: Container(
                              height: 28,
                              constraints: const BoxConstraints(minWidth: 28),
                              padding: const EdgeInsets.symmetric(horizontal: 9),
                              decoration: BoxDecoration(color: const Color(0xB80E1013), borderRadius: BorderRadius.circular(14)),
                              child: Center(widthFactor: 1, child: Text('${hideSeen ? left(d) : n}', style: const TextStyle(color: Colors.white, fontSize: 14, fontWeight: FontWeight.w600))),
                            ),
                          ),
                        if (coll && !all && seen(d) > 0) Positioned(left: 0, right: 0, bottom: 0, child: LinearProgressIndicator(value: (seen(d) / n).clamp(0, 1).toDouble(), minHeight: 3)),
                        if (d['onHome'] == true)
                          Positioned(
                            top: 6,
                            left: 6,
                            child: Tooltip(
                              message: tr('on the home page'),
                              child: CircleAvatar(radius: 13, backgroundColor: Colors.black54, child: Icon(Icons.home, size: 16, color: Colors.white)),
                            ),
                          ),
                      ]),
                    ),
                  ),
                  const SizedBox(height: 4),
                  Text('${d['title']}', maxLines: 1, overflow: TextOverflow.ellipsis),
                  Text(sub, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: context.dim)),
                ]),
              ),
            );
          }

          List<Map<String, dynamic>> ordered(Iterable<Map<String, dynamic>> all) => hideSeen ? [...all.where((d) => left(d) > 0), ...all.where((d) => left(d) <= 0)] : all.toList();
          // The collections a plugin fills from lists (IMDb Top 250 …) first, under a heading of their own:
          // among the many film series they were hard to find.
          final smart = ordered(l.where((d) => d['smart'] == true)), rest = ordered(l.where((d) => d['smart'] != true));
          final sets = smart.isEmpty ? [('', rest)] : [(tr('From lists'), smart), if (rest.isNotEmpty) (tr('Film series and your own'), rest)];
          return CustomScrollView(slivers: [
            if (coll)
              SliverPadding(
                padding: const EdgeInsets.fromLTRB(4, 8, 16, 0),
                sliver: SliverToBoxAdapter(
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: InkWell(
                      onTap: () => _setHideSeen(!hideSeen),
                      borderRadius: BorderRadius.circular(6),
                      child: Row(mainAxisSize: MainAxisSize.min, children: [Checkbox(value: hideSeen, onChanged: (v) => _setHideSeen(v == true)), Text(tr('Hide watched')), const SizedBox(width: 8)]),
                    ),
                  ),
                ),
              ),
            for (final (title, list) in sets) ...[
              if (title.isNotEmpty) SliverPadding(padding: const EdgeInsets.fromLTRB(16, 16, 16, 0), sliver: SliverToBoxAdapter(child: Text(title, style: Theme.of(context).textTheme.titleMedium))),
              SliverPadding(
                padding: const EdgeInsets.all(16),
                sliver: SliverGrid(gridDelegate: grid, delegate: SliverChildBuilderDelegate((_, i) => tile(list[i]), childCount: list.length)),
              ),
            ],
          ]);
        },
      ),
    );
  }
}
