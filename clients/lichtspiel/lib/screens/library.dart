import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';
import '../api.dart';
import '../widgets/fresh.dart';
import '../widgets/moving_row.dart' show MovingRow;
import '../widgets/pick.dart';
import '../widgets/poster.dart';
import 'edit.dart';
import 'downloads.dart';
import 'player.dart';
import 'home.dart';
import 'playlists.dart';
import 'recommended.dart';
import '../widgets/bar.dart';
import '../theme.dart';
import '../widgets/states.dart';
import '../widgets/tv_field.dart';
import '../widgets/tv_focus.dart';
import '../widgets/tv_rows.dart' show TvStart;
import '../i18n.dart';

Map<String, String> get _sortFields => {
  'title': tr('Title'),
  'year': tr('Year'),
  'release_date': tr('Release date'),
  'critic_rating': tr('Critic rating'),
  'audience_rating': tr('Audience rating'),
  'user_rating': tr('Your rating'),
  'content_rating': tr('Age rating'),
  'duration': tr('Length'),
  'progress': tr('Progress'),
  'view_count': tr('Plays'),
  'added_at': tr('Added'),
  'last_viewed_at': tr('Last seen'),
  'resolution': tr('Resolution'),
  'bitrate': tr('Bitrate'),
  'random': tr('Random'),
};
const _sortAsc = {'title', 'show', 'content_rating', 'random'};

Map<String, String> get _filterNames => {
  'genre': tr('Genre'),
  'year': tr('Year'),
  'decade': tr('Decade'),
  'content_rating': tr('Age rating'),
  'collection': tr('Collection'),
  'director': tr('Director'),
  'actor': tr('Actor'),
  'writer': tr('Writer'),
  'producer': tr('Producers'),
  'country': tr('Country'),
  'studio': 'Studio',
  'network': tr('Network'),
  'video_resolution': tr('Resolution'),
  'hdr': 'HDR',
  'dovi': tr('Dolby Vision'),
  'hdr10plus': 'HDR10+',
  'atmos': tr('Dolby Atmos'),
  'unwatched': tr('Unwatched'),
  'unwatched_leaves': tr('Unwatched'),
  'in_progress': tr('In progress'),
  'unmatched': tr('Unmatched'),
  'video_codec': tr('Video codec'),
  'audio_codec': tr('Audio codec'),
  'subtitle_codec': tr('Subtitle format'),
  'audio_layout': tr('Audio channels'),
  'audio_language': tr('Audio language'),
  'subtitle_language': tr('Subtitle language'),
  'edition': tr('Edition'),
  'label': tr('Label'),
  'folder': tr('Folder'),
  'duplicate': tr('Duplicates'),
};
const _groupState = ['unwatched', 'unwatched_leaves', 'in_progress', 'unmatched', 'duplicate'];
const _groupMain = ['genre', 'year', 'decade', 'content_rating', 'collection', 'director', 'actor', 'writer', 'producer', 'country', 'network', 'studio'];
const _resNames = {'4k': '4K', '1080': '1080p', '720': '720p', '480': '480p', 'sd': 'SD'};
const _containers = ['mkv', 'mp4', 'avi', 'mov', 'ts', 'm2ts', 'wmv', 'webm', 'mpg'];

String filterName(String f) => _filterNames[f] ?? f;
String valueName(String f, String v) => f == 'video_resolution' ? (_resNames[v] ?? v) : f == 'decade' ? '${v}er' : v;

class LibraryScreen extends StatefulWidget {
  final Api api;
  final Map<String, dynamic> section;
  final Map<String, String> initialFilters;
  /// A collection to show (as the web app's ?collection=…): its name as the title, a fixed filter rather than a
  /// chip, and a button that puts it on the home page.
  final String collection;
  const LibraryScreen({super.key, required this.api, required this.section, this.initialFilters = const {}, this.collection = ''});
  @override
  State<LibraryScreen> createState() => _LibraryScreenState();
}

class _LibraryScreenState extends State<LibraryScreen> with SingleTickerProviderStateMixin {
  static const page = 60;
  /// Every title's place from the first page on (null until its page is loaded), as the Vue app (paged.ts): the
  /// grid is as long as the library at once, and a letter scrolls straight to its place and loads only the page
  /// there. Before, it loaded every title up to it (to "O" half the library: half a minute on a TV).
  final slots = <Map<String, dynamic>?>[];
  final _have = <int>{}, _busy = <int>{}; // pages loaded, and being loaded
  Iterable<Map<String, dynamic>> get items => slots.whereType<Map<String, dynamic>>();
  final picked = <String>{}; // ids chosen with the circle on a poster (multiple selection)
  final scroll = ScrollController();
  final search = TextEditingController();
  final from = TextEditingController(), to = TextEditingController();

  // The state, like the web app's: type, sort field and direction, filters by name, year range, title text, file type.
  String type = '';
  String sortField = 'title';
  bool desc = false;
  final filters = <String, String>{};
  String container = '';

  int total = 0;
  int gen = 0; // bumped on every change so a slow answer to an old question is dropped
  bool loading = false;
  Object? error;
  /// The letters at the side: each with its first poster and the parts of the list it stands for.
  List<({String key, int offset, List<(int, int)> ranges})> letters = [];
  double gridWidth = 0;
  /// TV: the tabs and the bar over the posters, which scroll away with them as in Plex (the posters get the screen).
  final _head = GlobalKey();
  /// TV: the height of the title and the line under a poster, by the text size (set in build).
  double _textH = 50;
  String? scrubbing; // the letter under the finger while it runs down the bar (shown big in the middle)
  String? current; // the letter of the first poster on the screen
  String? _tvLetter; // TV: the letter the remote is on (▶ from the posters' right edge leads there, OK jumps)
  FilterSource? _filterSource; // the kinds of filter and their values, asked for soon after the library opens
  bool? onHome; // the open collection as a row on this person's home page (null until known)

  Future<void> toggleHome() async {
    final on = !(onHome ?? false);
    try {
      await widget.api.put('/library/sections/$sectionId/collections/home', {'title': widget.collection, 'on': on});
      if (mounted) setState(() => onHome = on);
    } catch (e) {
      say(errorText(e));
    }
  }

  /// The filters of this library and type, counted on what the filters on now leave.
  FilterSource get filterSource {
    final s = widget.api.libraryFilters(sectionId, q);
    if (_filterSource?.url != s.url) _filterSource = s;
    return _filterSource!;
  }

  // New titles come in while the library is open ([QuietRefresh]), the others slide aside: only near its top and with
  // nothing selected, so nothing moves under someone further down; there it waits until they are back up. Not in
  // random order (each answer has another one), nor with something typed that is not asked for yet.
  late final fresh = QuietRefresh(this, _renew, ready: () => _atTop);
  String _asked = ''; // what the list shown was asked with
  bool _shown = true; // this library's tab is the one shown (the menu keeps the others behind it)
  late final AnimationController _run;
  late final Animation<double> _eased = CurvedAnimation(parent: _run, curve: Curves.easeOutCubic);
  Map<String, int> _was = {}; // each title's place before the new ones came

  bool get _atTop => !loading && error == null && picked.isEmpty && _busy.isEmpty && sortField != 'random' && _asked == jsonEncode(q) &&
      (slots.isEmpty || (scroll.hasClients && scroll.position.pixels < 200));

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final now = Visibility.of(context);
    if (now && !_shown) fresh.opened();
    _shown = now;
  }

  /// The start of the list as the server has it now (the pages loaded there, at most three); the pages after it
  /// load again when they are near.
  Future<void> _renew() async {
    final my = gen;
    var k = 1;
    while (k < 3 && _have.contains(k)) {
      k++;
    }
    final r = await widget.api.list(sectionId, q, size: k * page);
    if (!mounted || my != gen) return;
    if (!_atTop) return fresh.soon();
    final n = max(r.total, r.items.length);
    if (n == total && jsonEncode(slots.take(r.items.length).toList()) == jsonEncode(r.items)) return;
    final calm = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    setState(() {
      gen++;
      _was = {for (final (i, it) in slots.indexed) if (it != null) _id(it): i};
      total = n;
      slots
        ..clear()
        ..addAll(List<Map<String, dynamic>?>.filled(n, null));
      _have.clear();
      for (var p = 0; p < k; p++) {
        _place(p, r.items.skip(p * page).take(page).toList());
      }
      if (n <= page ~/ 2) letters = [];
    });
    // (Nothing was there: the titles are simply there.)
    if (calm || _was.isEmpty) {
      _run.value = 1;
    } else {
      _run.forward(from: 0);
    }
    loadLetters(gen);
  }

  /// Poster [i] on its way from its old place; a new one fades in.
  Widget _moving(int i, String id, Widget child) => AnimatedBuilder(
        animation: _eased,
        builder: (_, child) {
          final left = 1 - _eased.value, was = _was[id];
          var by = Offset.zero;
          if (left > 0 && was != null && was != i) {
            final l = _layout;
            by = Offset((was % l.cols - i % l.cols) * l.colW, (was ~/ l.cols - i ~/ l.cols) * l.rowH) * left;
          }
          return Transform.translate(offset: by, child: Opacity(opacity: left > 0 && was == null ? _eased.value.clamp(0.0, 1.0) : 1, child: child));
        },
        child: child,
      );

  String get sectionId => '${widget.section['key']}';
  String get sectionType => '${widget.section['type']}';

  @override
  void initState() {
    super.initState();
    _run = AnimationController(vsync: this, duration: MovingRow.time, value: 1);
    filters.addAll(widget.initialFilters);
    if (widget.collection.isNotEmpty) {
      widget.api.sectionGroups(sectionId, 'collections').then((l) {
        if (mounted) setState(() => onHome = l.any((g) => g['title'] == widget.collection && g['onHome'] == true));
      }).catchError((_) {});
    }
    // (The pages load as their empty places come near the screen: _Pending.)
    scroll.addListener(_showCurrent);
    _restore();
  }

  /// A library opened from the menu keeps its sorting and filters on this device, as in the web apps (there
  /// "libstate:" and "vue-lib:" in the browser); a collection, or a list opened with filters of its own, does not.
  bool get _keeps => widget.collection.isEmpty && widget.initialFilters.isEmpty;
  String get _keptKey => 'library:$sectionId';

  Future<void> _restore() async {
    if (_keeps) {
      try {
        final m = jsonDecode((await SharedPreferences.getInstance()).getString(_keptKey) ?? '{}');
        if (m is Map) {
          type = '${m['type'] ?? ''}';
          sortField = '${m['sort'] ?? sortField}';
          desc = m['desc'] == true;
          container = '${m['container'] ?? ''}';
          from.text = '${m['from'] ?? ''}';
          to.text = '${m['to'] ?? ''}';
          if (m['filters'] is Map) filters.addAll({for (final e in (m['filters'] as Map).entries) '${e.key}': '${e.value}'});
        }
      } catch (_) {}
    }
    if (mounted) reload();
  }

  void _keep() {
    if (!_keeps) return;
    final m = {'type': type, 'sort': sortField, 'desc': desc, 'container': container, 'from': from.text.trim(), 'to': to.text.trim(), 'filters': filters};
    SharedPreferences.getInstance().then((p) => p.setString(_keptKey, jsonEncode(m))).catchError((_) => false);
  }

  String _id(Map<String, dynamic> i) => '${i['ratingKey'] ?? i['id']}';
  List<Map<String, dynamic>> get chosen => [for (final i in items) if (picked.contains(_id(i))) i];

  void say(String m) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m)));
  }

  void toggle(Map<String, dynamic> i) => setState(() {
        final id = _id(i);
        if (!picked.remove(id)) picked.add(id);
      });

  /// Everything playable in the chosen titles (the episodes of a show, ...), in library order.
  Future<List<Map<String, dynamic>>> leaves() async {
    const playable = {'movie', 'episode', 'track', 'clip'};
    final out = <Map<String, dynamic>>[];
    for (final i in chosen) {
      if (playable.contains(i['type'])) {
        out.add(i);
      } else {
        out.addAll(await widget.api.allLeaves(_id(i)));
      }
    }
    return out;
  }

  Future<void> playChosen({bool shuffle = false}) async {
    try {
      var list = await leaves();
      if (!mounted) return;
      if (list.isEmpty) return say(tr('Nothing to play'));
      if (shuffle) list = smartShuffle(list);
      await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: list.first, queue: list.sublist(1))));
    } catch (e) {
      say(errorText(e));
    }
  }

  /// Runs [f] for the chosen ones, then tells what happened; [keep] leaves the selection in place.
  /// With [undo] the message offers "Rückgängig", which runs it for the same titles.
  Future<void> doChosen(Future<void> Function(List<String> ids) f, String done, {bool keep = false, Future<void> Function()? undo}) async {
    final ids = picked.toList();
    try {
      await f(ids);
      if (undo != null && mounted) {
        undoSnack(context, done, () async {
          try {
            await undo();
            await refresh(ids);
          } catch (e) {
            say(errorText(e));
          }
        });
      } else {
        say(done);
      }
      await refresh(ids);
      if (!keep) picked.clear();
      if (mounted) setState(() {});
    } catch (e) {
      say(errorText(e));
    }
  }

  /// Fetches the titles again, so their posters show the change.
  Future<void> refresh(List<String> ids) async {
    for (final id in ids) {
      final at = items.where((i) => _id(i) == id).firstOrNull;
      if (at != null) at.addAll(await widget.api.item(id));
    }
    if (mounted) setState(() {});
  }

  /// Marks the chosen ones watched or not; undoing gives each one back the state it had, as long as
  /// none of them was half watched (a show with some episodes seen), which a single mark cannot restore.
  Future<void> markChosen(bool on) {
    num n(Map i, String k) => (i[k] ?? 0) as num;
    final list = chosen;
    final partial = list.any((i) => n(i, 'leafCount') > 0 && n(i, 'viewedLeafCount') > 0 && n(i, 'viewedLeafCount') < n(i, 'leafCount'));
    bool seen(Map i) => n(i, 'leafCount') > 0 ? n(i, 'viewedLeafCount') >= n(i, 'leafCount') : n(i, 'viewCount') > 0;
    final wasOn = [for (final i in list) if (seen(i)) _id(i)], wasOff = [for (final i in list) if (!seen(i)) _id(i)];
    return doChosen((ids) => widget.api.setWatchedAll(ids, on), on ? tr('Marked as watched') : tr('Marked as unwatched'), undo: partial ? null : () async {
      if (wasOn.isNotEmpty) await widget.api.setWatchedAll(wasOn, true);
      if (wasOff.isNotEmpty) await widget.api.setWatchedAll(wasOff, false);
    });
  }

  /// Several movies (or episodes) become one title with several versions; the chosen main one stays visible.
  Future<void> mergeChosen() async {
    final list = chosen;
    if (list.length < 2) return;
    var main = _id(list.first);
    String name(Map<String, dynamic> i) => i['type'] == 'episode' ? 'S${i['parentIndex'] ?? 0}E${i['index'] ?? 0} ${i['title']}' : '${i['title']}${i['year'] != null ? ' (${i['year']})' : ''}';
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, set) => AlertDialog(
          title: Text(tr('Merge into one title')),
          content: SizedBox(
            width: 420,
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(tr('The others then show up as versions of this title. Progress and “watched” count for the title.'), style: TextStyle(color: context.faint)),
              const SizedBox(height: 8),
              Text(tr('Main version:')),
              for (final i in list)
                ListTile(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  leading: Icon(main == _id(i) ? Icons.radio_button_checked : Icons.radio_button_off),
                  title: Text(name(i), maxLines: 1, overflow: TextOverflow.ellipsis),
                  onTap: () => set(() => main = _id(i)),
                ),
            ]),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(tr('Cancel'))),
            FilledButton(onPressed: () => Navigator.pop(ctx, true), child: Text(tr('Merge'))),
          ],
        ),
      ),
    );
    if (ok != true) return;
    final ids = [main, for (final i in list) if (_id(i) != main) _id(i)];
    try {
      await widget.api.post('/api/merge', {'ids': ids});
      say(tr('{length} merged into one title', {'length': ids.length}));
      picked.clear();
      await reload();
    } catch (e) {
      say(errorText(e));
    }
  }

  Widget? selectionBar() {
    if (picked.isEmpty) return null;
    final admin = Poster.admin;
    final one = picked.length == 1;
    return BottomAppBar(
      height: 64,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(children: [
          Text(one ? tr('1 selected') : tr('{length} selected', {'length': picked.length}), style: const TextStyle(fontWeight: FontWeight.w600)),
          const SizedBox(width: 8),
          TextButton(onPressed: () => setState(picked.clear), child: Text(tr('Clear selection'))),
          FilledButton.icon(onPressed: playChosen, icon: const Icon(Icons.play_arrow), label: Text(tr('Play'))),
          const SizedBox(width: 8),
          TextButton(
            onPressed: () {
              final added = [for (final i in chosen) if (i['watchlist'] != true) _id(i)];
              doChosen((ids) => widget.api.setWatchlistAll(ids, true), tr('Added to the watchlist'), undo: added.isEmpty ? null : () => widget.api.setWatchlistAll(added, false));
            },
            child: Text(tr('+ Watchlist')),
          ),
          TextButton(onPressed: () => markChosen(true), child: Text(tr('Watched'))),
          TextButton(onPressed: () => markChosen(false), child: Text(tr('Unwatched'))),
          TextButton(onPressed: () => addToPlaylistDialog(context, widget.api, picked.first, ids: picked.toList()), child: Text(tr('Add to playlist'))),
          if (admin && one) TextButton(onPressed: () async {
            final Map<String, dynamic> it;
            try {
              it = await widget.api.item(picked.first);
            } catch (e) {
              return say(errorText(e));
            }
            if (!mounted) return;
            await editDetailsDialog(context, widget.api, it);
            await doChosen((_) async {}, tr('Saved'), keep: true);
          }, child: Text(tr('Edit'))),
          PopupMenuButton<String>(
            tooltip: tr('More'),
            onSelected: (v) {
              switch (v) {
                case 'shuffle':
                  playChosen(shuffle: true);
                case 'refresh':
                  doChosen((ids) async { for (final id in ids) { await widget.api.post('/library/metadata/$id/refresh'); } }, tr('Downloading details'), keep: true);
                case 'analyze':
                  doChosen((ids) async { for (final id in ids) { await widget.api.post('/library/metadata/$id/analyze'); } }, tr('Being analysed'), keep: true);
                case 'download':
                  downloadDialog(context, widget.api, chosen);
                case 'merge':
                  mergeChosen();
                case 'all':
                  setState(() => picked.addAll(items.map(_id)));
              }
            },
            itemBuilder: (_) => [
              PopupMenuItem(value: 'shuffle', child: Text(tr('Shuffle play'))),
              if (admin) PopupMenuItem(value: 'refresh', child: Text(tr('Refresh metadata'))),
              if (admin) PopupMenuItem(value: 'analyze', child: Text(tr('Analyze'))),
              if (admin && picked.length > 1 && chosen.every((i) => i['type'] == chosen.first['type'] && (i['type'] == 'movie' || i['type'] == 'episode')))
                PopupMenuItem(value: 'merge', child: Text(tr('Merge into one title…'))),
              if (DownloadRights.allowed) PopupMenuItem(value: 'download', child: Text(tr('Download…'))),
              PopupMenuItem(value: 'all', child: Text(tr('Select all'))),
            ],
          ),
        ]),
      ),
    );
  }

  @override
  void dispose() {
    fresh.dispose();
    _run.dispose();
    scroll.dispose();
    search.dispose();
    from.dispose();
    to.dispose();
    super.dispose();
  }

  Map<String, String> get q => {
        if (type.isNotEmpty) 'type': type,
        if (from.text.trim().isNotEmpty) 'year>': from.text.trim(),
        if (to.text.trim().isNotEmpty) 'year<': to.text.trim(),
        if (search.text.trim().isNotEmpty) 'q': search.text.trim(),
        if (container.isNotEmpty) 'container': container,
        if (widget.collection.isNotEmpty) 'collection': widget.collection,
        ...filters,
        'sort': '${sortField == 'show' ? 'episode_order' : sortField}:${desc ? 'desc' : 'asc'}',
      };

  Future<void> reload() async {
    final my = ++gen;
    _keep();
    fresh.loaded();
    _asked = jsonEncode(q);
    filterSource.prefetch();
    setState(() {
      slots.clear();
      _have.clear();
      _busy.clear();
      total = 0;
      error = null;
      loading = true;
    });
    try {
      final r = await widget.api.list(sectionId, q, size: page);
      if (my != gen || !mounted) return;
      setState(() {
        total = max(r.total, r.items.length);
        slots.addAll(List<Map<String, dynamic>?>.filled(total, null));
        _place(0, r.items);
        loading = false;
        letters = [];
      });
      loadLetters(my);
    } catch (e) {
      if (my == gen && mounted) {
        setState(() {
        error = e;
        loading = false;
      });
      }
    }
  }

  /// The letters at the side (only when sorted by title): each with the position of its first poster.
  Future<void> loadLetters(int my) async {
    if (sortField != 'title' || total <= page ~/ 2) return;
    try {
      final dirs = await widget.api.firstCharacter(sectionId, q);
      if (my != gen || !mounted) return;
      // A letter can have several runs in the list (Ä/Ö/Ü sort behind Z, signs are scattered under "#"):
      // one letter in the bar for all its places, as in the web app.
      var sum = 0;
      final byKey = <String, List<(int, int)>>{};
      for (final d in dirs) {
        final from = d.start ?? sum, to = d.end ?? sum + d.size;
        sum += d.size;
        (byKey[d.key] ??= []).add(desc ? (max(0, total - to), total - from) : (from, to));
      }
      setState(() {
        letters = [for (final e in byKey.entries) (key: e.key, offset: e.value.map((r) => r.$1).reduce(min), ranges: e.value)];
        _showCurrent();
      });
    } catch (_) {}
  }

  /// The widest a poster in the grid gets. A TV (960 points across, the menu at the side only icons) gets six
  /// big ones in a row, as Plex shows, not five.
  double get _posterMax => onTv ? 140 : 170;

  /// How the grid is laid out: posters per row and the height of a row (as SliverGridDelegateWithMaxCrossAxisExtent does it).
  /// A TV: each cell as high as its poster and the two lines under it, no room to spare, so more rows fit (as Plex).
  ({int cols, double colW, double rowH, double? extent}) get _layout {
    const spacing = 12.0, aspect = 0.48;
    final maxExtent = _posterMax;
    final inner = gridWidth - 16 - (letters.isEmpty ? 16 : 32);
    final cols = (inner / (maxExtent + spacing)).ceil().clamp(1, 1000);
    final w = (inner - (cols - 1) * spacing) / cols;
    final extent = onTv ? w * 3 / 2 + _textH : null;
    return (cols: cols, colW: w + spacing, rowH: (extent ?? w / aspect) + spacing, extent: extent);
  }

  /// TV: how high the tabs and the bar are, which lie in the scrolling list before the posters.
  double get _headH => onTv ? ((_head.currentContext?.findRenderObject() as RenderBox?)?.size.height ?? 0) : 0;

  /// Lights the letter of the first poster on the screen.
  void _showCurrent() {
    if (letters.isEmpty || !scroll.hasClients || gridWidth <= 0) return;
    final l = _layout;
    final at = (max(0.0, scroll.position.pixels - _headH - 16) / l.rowH).round() * l.cols;
    final now = letters.where((x) => x.ranges.any((r) => at >= r.$1 && at < r.$2)).firstOrNull?.key;
    if (now != current && mounted) setState(() => current = now);
  }

  /// Scrolls to the letter's first poster at once; the page there loads as its empty places come in sight.
  Future<void> jumpTo(int offset, {bool animate = true}) async {
    if (!scroll.hasClients || gridWidth <= 0) return;
    final row = offset ~/ _layout.cols;
    final y = (row == 0 ? 0.0 : _headH + row * _layout.rowH).clamp(0.0, scroll.position.maxScrollExtent);
    if (animate) {
      await scroll.animateTo(y, duration: const Duration(milliseconds: 300), curve: Curves.easeOut);
    } else {
      scroll.jumpTo(y);
    }
  }

  /// The letter at [dy] on the bar of height [h] (the letters stand in its middle, [step] apart).
  void _scrubAt(double dy, double h, double step) {
    final top = (h - letters.length * step) / 2;
    final l = letters[((dy - top) / step).floor().clamp(0, letters.length - 1)];
    if (l.key == scrubbing) return;
    setState(() => scrubbing = l.key);
    HapticFeedback.selectionClick();
    jumpTo(l.offset, animate: false);
  }

  Widget _letterBar() => LayoutBuilder(builder: (context, box) {
        final step = min(20.0, box.maxHeight / letters.length);
        void end([_]) => setState(() => scrubbing = null);
        return GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTapUp: (d) {
            final top = (box.maxHeight - letters.length * step) / 2;
            jumpTo(letters[((d.localPosition.dy - top) / step).floor().clamp(0, letters.length - 1)].offset);
          },
          onVerticalDragStart: (d) => _scrubAt(d.localPosition.dy, box.maxHeight, step),
          onVerticalDragUpdate: (d) => _scrubAt(d.localPosition.dy, box.maxHeight, step),
          onVerticalDragEnd: end,
          onVerticalDragCancel: end,
          child: Column(mainAxisAlignment: MainAxisAlignment.center, children: [
            for (final l in letters)
              SizedBox(
                height: step,
                child: Center(
                  child: _tvKey(l, step, FittedBox(
                    child: Text(l.key,
                        style: TextStyle(
                          fontSize: 11,
                          color: l.key == _tvLetter ? context.onAccent : l.key == (scrubbing ?? current) ? context.accent : context.dim,
                          fontWeight: l.key == (scrubbing ?? current) || l.key == _tvLetter ? FontWeight.w700 : FontWeight.normal,
                        )),
                  )),
                ),
              ),
          ]),
        );
      });

  /// A TV: a letter the remote can reach (as Plex's bar): ▲ / ▼ go along the bar, OK jumps to the letter,
  /// ◀ back to the posters. The letter in focus stands in a circle. Elsewhere only the letter.
  Widget _tvKey(({String key, int offset, List<(int, int)> ranges}) l, double step, Widget child) {
    if (!onTv) return child;
    final on = l.key == _tvLetter;
    return TvOwnFocus(child: InkWell(
      customBorder: const CircleBorder(),
      focusColor: Colors.transparent,
      onFocusChange: (f) => setState(() => f ? _tvLetter = l.key : (_tvLetter == l.key ? _tvLetter = null : null)),
      onTap: () => jumpTo(l.offset),
      child: Container(
        width: step,
        height: step,
        padding: const EdgeInsets.all(3),
        decoration: on ? BoxDecoration(shape: BoxShape.circle, color: context.accent) : null,
        child: child,
      ),
    ));
  }

  /// Puts page [n]'s titles in their places.
  void _place(int n, List<Map<String, dynamic>> got) {
    for (var i = 0; i < got.length && n * page + i < slots.length; i++) {
      slots[n * page + i] = got[i];
    }
    _have.add(n);
  }

  /// Loads page [n] (once), for the empty places near the screen.
  Future<void> loadPage(int n) async {
    if (_have.contains(n) || _busy.contains(n)) return;
    _busy.add(n);
    final my = gen;
    try {
      final r = await widget.api.list(sectionId, q, start: n * page, size: page);
      if (my != gen || !mounted) return;
      setState(() => _place(n, r.items));
    } catch (e) {
      if (my == gen && mounted) say(errorText(e));
    } finally {
      if (my == gen) _busy.remove(n);
    }
  }

  void setType(String t) {
    type = t;
    sortField = t == 'season' || t == 'episode' ? 'show' : 'title';
    desc = false;
    filters.clear(); // the kinds of filter differ per type
    reload();
  }

  /// What a poster says under its title, by the way the library is sorted (like the web app).
  String? sortCaption(Map<String, dynamic> it) {
    String dur(num ms) {
      final m = (ms / 60000).round();
      if (m < 1) return '${(ms / 1000).round().clamp(1, 59)} s';
      return m >= 60 ? '${m ~/ 60} h ${m % 60} min' : '$m min';
    }

    String rel(num sec) {
      final d = ((DateTime.now().millisecondsSinceEpoch / 1000 - sec) / 86400).round();
      String n(int v, String one, String many) => v == 1 ? tr('1 {one} ago', {'one': one}) : tr('{v} {many} ago', {'v': v, 'many': many});
      if (d < 1) return tr('today');
      if (d < 14) return n(d, tr('day'), tr('days@@ago'));
      if (d < 60) return n((d / 7).round(), tr('week'), tr('weeks@@ago'));
      if (d < 730) return n((d / 30.4).round(), tr('month'), tr('months@@ago'));
      return n((d / 365).round(), tr('year'), tr('years@@ago'));
    }

    String num1(num v) => decimal(v.toStringAsFixed(1));
    final scores = it['scores'] is Map ? it['scores'] as Map : const {};
    final media = (it['Media'] is List && (it['Media'] as List).isNotEmpty && (it['Media'] as List).first is Map) ? (it['Media'] as List).first as Map : const {};
    const src = {'imdb': 'IMDb', 'tmdb': 'TMDB', 'rotten_tomatoes': 'RT', 'metacritic': 'MC'};
    String? score(List<String> keys) {
      for (final k in keys) {
        if (scores[k] != null && '${scores[k]}'.isNotEmpty) return '${src[k]} ${'${scores[k]}'.replaceAll('/10', '')}';
      }
      return null;
    }

    num? n(String k) => it[k] is num ? it[k] as num : null;
    switch (sortField) {
      case 'duration':
        return n('duration') != null && n('duration')! > 0 ? dur(n('duration')!) : null;
      case 'release_date':
        final d = DateTime.tryParse('${it['originallyAvailableAt'] ?? ''}');
        return d != null ? fmtDay(d, pad: true) : '${it['year'] ?? ''}';
      case 'audience_rating':
        return score(['imdb', 'tmdb']) ?? (n('rating') != null && n('rating')! > 0 ? num1(n('rating')!) : null);
      case 'critic_rating':
        return score(['rotten_tomatoes', 'metacritic']);
      case 'user_rating':
        return n('userRating') != null && n('userRating')! > 0 ? '★' * (n('userRating')! / 2).round() : null;
      case 'content_rating':
        return it['contentRating']?.toString();
      case 'progress':
        return n('viewOffset') != null && n('viewOffset')! > 0 && n('duration') != null && n('duration')! > 0 ? '${(100 * n('viewOffset')! / n('duration')!).round()} %' : null;
      case 'view_count':
        return n('viewCount') != null && n('viewCount')! > 0 ? tr('watched {n}×', {'n': n('viewCount')!.toInt()}) : null;
      case 'added_at':
        return n('addedAt') != null && n('addedAt')! > 0 ? rel(n('addedAt')!) : null;
      case 'last_viewed_at':
        return n('lastViewedAt') != null && n('lastViewedAt')! > 0 ? rel(n('lastViewedAt')!) : null;
      case 'resolution':
        final h = media['height'];
        return h is num && h > 0 ? (h >= 2000 ? '4K' : '${h.toInt()}p') : null;
      case 'bitrate':
        final b = media['bitrate'];
        return b is num && b > 0 ? tr('{num1} Mbit/s', {'num1': num1(b / 1000)}) : null;
    }
    return null;
  }

  /// The dice: one title at random from what the filters leave.
  Future<void> randomPick() async {
    if (total < 1) return;
    try {
      final r = await widget.api.list(sectionId, q, start: Random().nextInt(total), size: 1);
      if (!mounted || r.items.isEmpty) return;
      await randomDialog(context, widget.api, r.items.first, randomPick);
    } catch (e) {
      say(errorText(e));
    }
  }

  /// "Etwas Kurzes": what in this library is not watched yet and fits into the time there is, within the filters
  /// set here. A show library's filters are for its shows and it picks episodes: there only when it lists episodes.
  void shortPick() {
    final where = sectionType == 'movie' || type == 'episode' ? ({...q}..remove('sort')) : <String, String>{};
    shortDialog(context, widget.api, library: (id: sectionId, name: '${widget.section['title']}', type: sectionType), where: where);
  }
  bool get hasShort => sectionType == 'movie' || sectionType == 'show';

  void setSort(String f) {
    sortField = f;
    desc = !_sortAsc.contains(f);
    reload();
  }

  Future<void> openFilters() async {
    try {
      await filterSource.kinds();
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
      return;
    }
    if (!mounted) return;
    await showFilters(context, source: () => filterSource, filters: filters, onChanged: reload);
    if (mounted) setState(() {});
  }

  /// Phones: the year range and the file type, which have no room in the bar.
  Future<void> openMore() async {
    await showModalBottomSheet(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      showDragHandle: true,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, set) => Padding(
          padding: EdgeInsets.fromLTRB(16, 0, 16, 16 + MediaQuery.viewInsetsOf(ctx).bottom),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(tr('Year'), style: Theme.of(ctx).textTheme.titleSmall),
            const SizedBox(height: 8),
            Row(children: [
              Expanded(child: _field(from, tr('from'), number: true)),
              const SizedBox(width: 12),
              Expanded(child: _field(to, tr('to'), number: true)),
            ]),
            const SizedBox(height: 16),
            Text(tr('File type'), style: Theme.of(ctx).textTheme.titleSmall),
            const SizedBox(height: 8),
            Wrap(spacing: 8, runSpacing: 4, children: [
              for (final c in ['', ..._containers])
                ChoiceChip(
                  label: Text(c.isEmpty ? tr('All') : c.toUpperCase()),
                  selected: container == c,
                  onSelected: (_) => set(() => container = c),
                ),
            ]),
            const SizedBox(height: 16),
            Row(children: [
              TextButton(
                onPressed: () => set(() {
                  from.clear();
                  to.clear();
                  container = '';
                }),
                child: Text(tr('Reset')),
              ),
              const Spacer(),
              FilledButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('Apply'))),
            ]),
          ]),
        ),
      ),
    );
    if (mounted) reload();
  }

  @override
  Widget build(BuildContext context) {
    final sortFields = {if (type == 'season' || type == 'episode') 'show': tr('Show'), ..._sortFields};
    final types = switch (sectionType) {
      'show' => {'': tr('Shows'), 'season': tr('Seasons'), 'episode': tr('Episodes')},
      'music' || 'artist' => {'': tr('Artists'), 'album': tr('Albums'), 'track': tr('Title')},
      _ => null,
    };
    final nActive = filters.length;
    final narrow = isNarrow(context);
    final inColl = widget.collection.isNotEmpty;
    final nMore = (from.text.trim().isNotEmpty || to.text.trim().isNotEmpty ? 1 : 0) + (container.isNotEmpty ? 1 : 0);
    final countText = total == 1 ? tr('1 item') : tr('{total} items', {'total': total});
    final filterChips = [
      for (final e in filters.entries)
        InputChip(
          label: Text(e.value == 'true' ? filterName(e.key) : e.value == 'false' ? tr('{filterName}: no', {'filterName': filterName(e.key)}) : '${filterName(e.key)}: ${valueName(e.key, e.value)}'),
          onDeleted: () {
            filters.remove(e.key);
            reload();
          },
        ),
      if (nActive > 1)
        TextButton(
          onPressed: () {
            filters.clear();
            reload();
          },
          child: Text(tr('Clear filters')),
        ),
    ];
    final compact = Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 4, 0),
      child: Column(children: [
        if (types != null)
          SizedBox(
            width: double.infinity,
            child: SegmentedButton<String>(
              showSelectedIcon: false,
              segments: [for (final e in types.entries) ButtonSegment(value: e.key, label: Text(e.value))],
              selected: {type},
              onSelectionChanged: (s) => setType(s.first),
            ),
          ),
        if (types != null) const SizedBox(height: 8),
        Row(children: [
          // (A TV: one slim row, the search at its end; year and file type behind ⚙ as on a phone.)
          if (!onTv) Expanded(child: _field(search, tr('Filter by title'), icon: Icons.search)),
          IconButton(tooltip: 'Filter', onPressed: openFilters, icon: Badge(isLabelVisible: nActive > 0, label: Text('$nActive'), child: const Icon(Icons.filter_list))),
          PopupMenuButton<String>(
            tooltip: tr('Sort: {sortFields}', {'sortFields': sortFields[sortField] ?? sortField}),
            icon: const Icon(Icons.sort),
            onSelected: (v) {
              if (v == '<asc>' || v == '<desc>') {
                desc = v == '<desc>';
                reload();
              } else {
                setSort(v);
              }
            },
            itemBuilder: (_) => [
              for (final e in sortFields.entries) CheckedPopupMenuItem(value: e.key, checked: e.key == sortField, child: Text(e.value)),
              const PopupMenuDivider(),
              CheckedPopupMenuItem(value: '<asc>', checked: !desc, child: Text(tr('Ascending'))),
              CheckedPopupMenuItem(value: '<desc>', checked: desc, child: Text(tr('Descending'))),
            ],
          ),
          if (total > 1) IconButton(tooltip: tr('Pick one at random'), onPressed: randomPick, icon: const Icon(Icons.casino_outlined)),
          if (hasShort) IconButton(tooltip: tr('Something short'), onPressed: shortPick, icon: const Icon(Icons.timer_outlined)),
          IconButton(tooltip: tr('Year and file type'), onPressed: openMore,icon: Badge(isLabelVisible: nMore > 0, label: Text('$nMore'), child: const Icon(Icons.tune))),
          // (The filters on stand in the same row, as Plex's, not in one of their own.)
          if (onTv) ...[
            const SizedBox(width: 8),
            Expanded(
              child: Wrap(spacing: 8, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
                if (loading || total > 0 || error == null) Text('${sortFields[sortField] ?? sortField}${desc ? ' ↓' : ' ↑'} · $countText', style: TextStyle(color: context.dim)),
                ...filterChips,
              ]),
            ),
            SizedBox(width: 220, child: _field(search, tr('Filter by title'), icon: Icons.search)),
          ],
        ]),
      ]),
    );
    final bar = narrow || onTv ? compact : Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
      child: Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (types != null)
          SegmentedButton<String>(
            showSelectedIcon: false,
            segments: [for (final e in types.entries) ButtonSegment(value: e.key, label: Text(e.value))],
            selected: {type},
            onSelectionChanged: (s) => setType(s.first),
          ),
        OutlinedButton.icon(onPressed: openFilters, icon: const Icon(Icons.filter_list), label: Text(nActive > 0 ? tr('Filter ({nActive})', {'nActive': nActive}) : 'Filter')),
        MenuChip<String>(
          tooltip: tr('Sort'),
          onSelected: setSort,
          items: () => [for (final e in sortFields.entries) CheckedPopupMenuItem(value: e.key, checked: e.key == sortField, child: Text(e.value))],
          avatar: const Icon(Icons.sort, size: 18),
          label: Text(sortFields[sortField] ?? sortField),
        ),
        IconButton(
          tooltip: desc ? tr('Descending') : tr('Ascending'),
          onPressed: () {
            desc = !desc;
            reload();
          },
          icon: Icon(desc ? Icons.arrow_downward : Icons.arrow_upward),
        ),
        if (total > 1) IconButton(tooltip: tr('Pick one at random'), onPressed: randomPick, icon: const Icon(Icons.casino_outlined)),
        if (hasShort) IconButton(tooltip: tr('Something short'), onPressed: shortPick, icon: const Icon(Icons.timer_outlined)),
        SizedBox(width: 170, child: _field(search, tr('Filter by title'), icon: Icons.search)),
        SizedBox(width: 115, child: _field(from, tr('Year from'), number: true)),
        SizedBox(width: 115, child: _field(to, tr('Year to'), number: true)),
        MenuChip<String>(
          tooltip: tr('File type'),
          onSelected: (v) {
            container = v;
            reload();
          },
          items: () => [
            CheckedPopupMenuItem(value: '', checked: container.isEmpty, child: Text(tr('Any file type'))),
            for (final c in _containers) CheckedPopupMenuItem(value: c, checked: container == c, child: Text(c.toUpperCase())),
          ],
          avatar: const Icon(Icons.insert_drive_file_outlined, size: 18),
          label: Text(container.isEmpty ? tr('File type') : container.toUpperCase()),
        ),
        if (loading || total > 0 || error == null) Text(countText, style: TextStyle(color: context.dim)),
      ]),
    );
    final chips = nActive == 0 || onTv
        ? null
        : Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
            child: Wrap(spacing: 8, runSpacing: 4, children: filterChips),
          );
    final recommended = BarAction(Icons.auto_awesome_outlined, tr('Recommended'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => RecommendedScreen(api: widget.api, section: widget.section))));
    final places = [
      if (sectionType == 'movie' || sectionType == 'show') ...[
        BarAction(Icons.collections_bookmark_outlined, tr('Collections'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => GroupsScreen(api: widget.api, section: widget.section, kind: 'collections')))),
        BarAction(Icons.category_outlined, tr('Categories'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => GroupsScreen(api: widget.api, section: widget.section, kind: 'categories')))),
      ],
      BarAction(Icons.playlist_play, tr('Playlists'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => PlaylistsScreen(api: widget.api, section: '${widget.section['key']}')))),
    ];
    // A TV: no title bar (the menu at the side shows the library), the places as tabs over the posters, as Plex.
    final tabs = onTv && !inColl;
    // The title and the line under a poster: two lines of text, a gap over them, room for a poster in focus to grow.
    _textH = MediaQuery.textScalerOf(context).scale(26) * 1.45 + 14;
    // A TV: the tabs and the bar scroll away with the posters, as in Plex; elsewhere they stay over them.
    final head = Column(key: _head, children: [
      if (tabs) SafeArea(bottom: false, child: tvTabs(context, tr('Library'), before: [recommended], after: places)),
      Padding(padding: EdgeInsets.only(right: onTv && letters.isNotEmpty ? 24 : 0), child: bar),
      ?chips,
    ]);
    Widget poster(int i) {
      final it = slots[i];
      // (Not loaded yet: an empty card, which loads its page when it stays in sight a moment.)
      if (it == null) return _Pending(key: ValueKey('pending$gen-$i'), load: () => loadPage(i ~/ page));
      return _moving(i, _id(it), Poster(api: widget.api, item: it, width: _posterMax, caption: sortCaption(it), onTap: () => openItem(context, widget.api, it), onPick: () => toggle(it), picked: picked.contains(_id(it)), selecting: picked.isNotEmpty));
    }
    final showGrid = slots.isNotEmpty;
    return Scaffold(
      appBar: tabs ? null : AppBar(
          // In a collection, as in the web app: its name, the way back above it ("Movies · Collections ›").
          title: inColl
              ? Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text('${widget.section['title']} · ${tr('Collections')} ›', style: TextStyle(fontSize: 12, color: context.dim)),
                  // (On a phone the bar has no room for the count: it follows the name, as the library's sits under its.)
                  Text.rich(
                    TextSpan(children: [
                      TextSpan(text: widget.collection),
                      if (narrow && total > 0) TextSpan(text: ' · $countText', style: TextStyle(fontSize: 13, color: context.dim)),
                    ]),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ])
              : narrow && total > 0
              ? Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text('${widget.section['title']}'),
                  Text('${sortFields[sortField] ?? sortField} · $countText', style: TextStyle(fontSize: 12, color: context.dim)),
                ])
              : Text('${widget.section['title']}'),
          actions: inColl
              ? [
                  if (onHome != null)
                    IconButton(
                      tooltip: onHome! ? tr('Remove from home') : tr('Show on home'),
                      onPressed: toggleHome,
                      icon: Icon(onHome! ? Icons.home : Icons.add_home_outlined),
                    ),
                ]
              : barActions(context, labels: true, [recommended, ...places])),
      bottomNavigationBar: selectionBar(),
      body: Column(children: [
        if (!onTv || !showGrid) head,
        Expanded(
          // (A TV remote coming from the menu starts on the first poster; with the bar in the list, on its posters alone.)
          child: (onTv && showGrid ? (Widget c) => c : (Widget c) => TvStart(child: c))(error != null && slots.isEmpty
              ? ErrorView(error: error!, onRetry: reload)
              : slots.isEmpty && loading
                  ? const GridSkeleton()
              : slots.isEmpty && !loading
                  ? ErrorView(
                      error: inColl || nActive + nMore > 0 || search.text.trim().isNotEmpty ? tr('Nothing matches these filters.') : tr('This library is still empty.'),
                    )
                  : LayoutBuilder(builder: (context, box) {
                      gridWidth = box.maxWidth;
                      return Stack(children: [
                        onTv
                            ? CustomScrollView(controller: scroll, slivers: [
                                SliverToBoxAdapter(child: head),
                                TvStart(child: SliverPadding(
                                  padding: EdgeInsets.fromLTRB(16, 16, letters.isEmpty ? 16 : 32, 16),
                                  sliver: SliverGrid.builder(
                                    gridDelegate: SliverGridDelegateWithMaxCrossAxisExtent(maxCrossAxisExtent: _posterMax, mainAxisExtent: _layout.extent, crossAxisSpacing: 12, mainAxisSpacing: 12),
                                    itemCount: slots.length,
                                    itemBuilder: (_, i) => poster(i),
                                  ),
                                )),
                              ])
                            : GridView.builder(
                                controller: scroll,
                                padding: EdgeInsets.fromLTRB(16, 16, letters.isEmpty ? 16 : 32, 16),
                                gridDelegate: SliverGridDelegateWithMaxCrossAxisExtent(maxCrossAxisExtent: _posterMax, childAspectRatio: 0.48, crossAxisSpacing: 12, mainAxisSpacing: 12),
                                itemCount: slots.length,
                                itemBuilder: (_, i) => poster(i),
                              ),
                        if (letters.isNotEmpty) Positioned(right: 0, top: 8, bottom: 8, width: 28, child: _letterBar()),
                        if (scrubbing != null)
                          IgnorePointer(
                            child: Center(
                              child: Container(
                                width: 96,
                                height: 96,
                                alignment: Alignment.center,
                                decoration: BoxDecoration(color: Colors.black.withValues(alpha: .75), borderRadius: BorderRadius.circular(20)),
                                child: Text(scrubbing!, style: const TextStyle(fontSize: 52, fontWeight: FontWeight.w700, color: Colors.white)),
                              ),
                            ),
                          ),
                      ]);
                    })),
        ),
      ]),
    );
  }

  // (On a TV the remote passes a field; OK opens the keyboard.)
  Widget _field(TextEditingController c, String hint, {IconData? icon, bool number = false}) => TvField(builder: (focus, readOnly) => TextField(
        focusNode: focus,
        readOnly: readOnly,
        controller: c,
        keyboardType: number ? TextInputType.number : TextInputType.text,
        decoration: InputDecoration(isDense: true, hintText: hint, prefixIcon: icon == null ? null : Icon(icon, size: 18), border: const OutlineInputBorder()),
        onSubmitted: (_) => reload(),
        onTapOutside: (_) {
          FocusManager.instance.primaryFocus?.unfocus();
        },
      ));
}

/// Opens the filter menu: a dialog with two columns on a computer, a sheet from the bottom on a phone.
/// Opens the filter menu of [source] (its kinds of filter already asked for). [source] gives the filters for what
/// is chosen now: after a change the menu counts again on what the filters leave.
Future<void> showFilters(BuildContext context, {required FilterSource Function() source, required Map<String, String> filters, required VoidCallback onChanged}) async {
  final available = await source().kinds();
  if (!context.mounted) return;
  if (!isNarrow(context)) {
    return showDialog(context: context, builder: (_) => FilterDialog(available: available, source: source, filters: filters, onChanged: onChanged));
  }
  return showModalBottomSheet(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    showDragHandle: true,
    builder: (_) => FractionallySizedBox(heightFactor: .85, child: FilterDialog(available: available, source: source, filters: filters, onChanged: onChanged, sheet: true)),
  );
}

/// The filter menu: the kinds of filter on the left (states first, then the lists of values), the values of the
/// chosen one with a search box on the right. Every choice applies at once, like on the web. The values of a
/// kind come from [source] when it is chosen; after a change they are asked for again, counted on what the
/// filters on now leave.
class FilterDialog extends StatefulWidget {
  final List<Map<String, dynamic>> available;
  final FilterSource Function() source;
  final Map<String, String> filters;
  final VoidCallback onChanged;
  /// On a phone: one column, first the kinds of filter, then the values of the chosen one.
  final bool sheet;
  const FilterDialog({super.key, required this.available, required this.source, required this.filters, required this.onChanged, this.sheet = false});
  @override
  State<FilterDialog> createState() => FilterDialogState();
}

class FilterDialogState extends State<FilterDialog> {
  String cur = '';
  final needle = TextEditingController();
  final loaded = <String, List<Map>>{}; // the values of the kinds chosen so far
  final failed = <String, String>{};

  /// The values of [name]: from the list when it has them, else asked for (null while they come).
  List<Map>? valuesOf(String name) {
    final given = byName[name]?['values'];
    if (given is List) return given.cast<Map>();
    if (loaded[name] != null || failed[name] != null) return loaded[name] ?? const [];
    final src = widget.source();
    src.values(name).then((v) {
      if (mounted && widget.source() == src) setState(() => loaded[name] = v);
    }, onError: (Object e) {
      if (mounted) setState(() => failed[name] = errorText(e));
    });
    return null;
  }

  late var available = widget.available;
  Map<String, Map<String, dynamic>> get byName => {for (final f in available) '${f['filter']}': f};
  List<Map<String, dynamic>> get states => [for (final k in _groupState) if (byName[k] != null) byName[k]!];
  List<Map<String, dynamic>> get main => [for (final k in _groupMain) if (byName[k] != null) byName[k]!];
  List<Map<String, dynamic>> get more {
    final taken = {..._groupState, ..._groupMain};
    return [for (final f in available) if (!taken.contains(f['filter'])) f];
  }

  /// After a change: the list is asked for again, and the menu counts on what the filters leave now.
  void changed() {
    widget.onChanged();
    final src = widget.source();
    setState(() {
      loaded.clear();
      failed.clear();
    });
    src.kinds().then((a) {
      if (mounted && widget.source() == src && a.isNotEmpty) setState(() => available = a);
    }, onError: (Object _) {});
  }

  @override
  void initState() {
    super.initState();
    final first = [...main, ...more].where((f) => f['type'] != 'boolean').firstOrNull;
    cur = first == null || widget.sheet ? '' : '${first['filter']}';
  }

  @override
  void dispose() {
    needle.dispose();
    super.dispose();
  }

  void set(String f, String? v) {
    setState(() {
      if (v == null || v.isEmpty) {
        widget.filters.remove(f);
      } else {
        widget.filters[f] = v;
      }
    });
    changed();
  }

  Widget entry(Map<String, dynamic> f) {
    final name = '${f['filter']}';
    final val = widget.filters[name] ?? '';
    if (f['type'] == 'boolean') {
      return ListTile(
        dense: true,
        selected: val.isNotEmpty,
        title: Text(filterName(name)),
        trailing: val.isNotEmpty ? const Icon(Icons.check, size: 18) : (f['count'] != null ? Text('${f['count']}', style: TextStyle(color: context.faint)) : null),
        onTap: () => set(name, val.isNotEmpty ? null : 'true'),
      );
    }
    return ListTile(
      dense: true,
      selected: name == cur,
      title: Text(filterName(name), style: TextStyle(fontWeight: val.isNotEmpty ? FontWeight.bold : null)),
      trailing: val.isNotEmpty ? Text(valueName(name, val), style: TextStyle(fontSize: 12, color: context.faint)) : const Icon(Icons.chevron_right, size: 18),
      onTap: () => setState(() {
        cur = name;
        needle.clear();
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    final f = byName[cur];
    final on = widget.filters[cur] ?? '';
    final n = needle.text.trim().toLowerCase();
    final all = f == null ? const <Map>[] : valuesOf(cur);
    final values = (all ?? const <Map>[]).where((v) => n.isEmpty || valueName(cur, '${v['value']}').toLowerCase().contains(n)).toList();
    final waiting = f != null && all == null;
    final kinds = ListView(children: [
      for (final g in [states, main, more])
        if (g.isNotEmpty) ...[...g.map(entry), const Divider(height: 1)],
    ]);
    if (widget.sheet) {
      return Column(children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(4, 0, 12, 4),
          child: Row(children: [
            if (f != null) IconButton(tooltip: tr('Back'), icon: const Icon(Icons.arrow_back), onPressed: () => setState(() => cur = '')) else const SizedBox(width: 12),
            Expanded(child: Text(f != null ? filterName(cur) : 'Filter', style: Theme.of(context).textTheme.titleMedium)),
            if (widget.filters.isNotEmpty && f == null)
              TextButton(
                onPressed: () {
                  setState(widget.filters.clear);
                  changed();
                },
                child: Text(tr('Clear all')),
              ),
            TextButton(onPressed: () => Navigator.pop(context), child: Text(tr('Done'))),
          ]),
        ),
        const Divider(height: 1),
        Expanded(child: f == null ? kinds : valueList(f, on, values, waiting)),
      ]);
    }
    final size = MediaQuery.of(context).size;
    return Dialog(
      child: SizedBox(
        width: size.width < 680 ? size.width - 48 : 620,
        height: size.height < 560 ? size.height - 48 : 480,
        child: Row(children: [
          SizedBox(width: 210, child: kinds),
          const VerticalDivider(width: 1),
          Expanded(
            child: f == null
                ? Center(child: Text(tr('None found.')))
                : valueList(f, on, values, waiting),
          ),
        ]),
      ),
    );
  }

  /// The values of the chosen kind of filter, with a search box.
  Widget valueList(Map<String, dynamic> f, String on, List<Map> values, bool waiting) => Column(children: [
                    Padding(
                      padding: const EdgeInsets.all(8),
                      child: TextField(
                        controller: needle,
                        onChanged: (_) => setState(() {}),
                        decoration: InputDecoration(isDense: true, hintText: tr('Search {filterName} …', {'filterName': filterName(cur)}), prefixIcon: const Icon(Icons.search, size: 18), border: const OutlineInputBorder()),
                      ),
                    ),
                    Expanded(
                      child: waiting
                          ? const Center(child: CircularProgressIndicator())
                          : values.isEmpty
                          ? Center(child: Text(failed[cur] ?? tr('None found.')))
                          : ListView.builder(
                              itemCount: values.length,
                              itemBuilder: (_, i) {
                                final v = '${values[i]['value']}';
                                return ListTile(
                                  dense: true,
                                  selected: v == on,
                                  title: Text(valueName(cur, v)),
                                  trailing: Text('${values[i]['count'] ?? ''}', style: TextStyle(color: context.faint)),
                                  onTap: () => set(cur, v == on ? null : v),
                                );
                              },
                            ),
                    ),
                  ]);
}

/// A title's place before its page is loaded: an empty card. Staying in sight 150 ms it asks for its page, so
/// the pages a letter or a fling only passes over are not loaded (as the Vue app's v-pending).
class _Pending extends StatefulWidget {
  final VoidCallback load;
  const _Pending({super.key, required this.load});
  @override
  State<_Pending> createState() => _PendingState();
}

class _PendingState extends State<_Pending> {
  Timer? wait;

  @override
  void initState() {
    super.initState();
    wait = Timer(const Duration(milliseconds: 150), widget.load);
  }

  @override
  void dispose() {
    wait?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        AspectRatio(aspectRatio: 2 / 3, child: DecoratedBox(decoration: BoxDecoration(color: context.hair, borderRadius: BorderRadius.circular(6)))),
      ]);
}
