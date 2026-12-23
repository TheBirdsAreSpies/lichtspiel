import 'dart:convert';
import 'dart:math';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import '../api.dart';
import '../widgets/glass.dart';
import '../widgets/account.dart';
import '../widgets/bar.dart';
import '../widgets/fresh.dart';
import '../widgets/moving_row.dart';
import '../widgets/pick.dart';
import '../widgets/picking.dart';
import '../widgets/poster.dart';
import '../widgets/spotlight.dart';
import '../widgets/states.dart';
import '../widgets/tv_field.dart' show onTv;
import '../widgets/tv_hero.dart';
import '../widgets/tv_rows.dart';
import 'calendar.dart';
import 'detail.dart';
import 'search.dart';
import 'notices.dart';
import '../i18n.dart';

void openItem(BuildContext context, Api api, Map<String, dynamic> it) {
  Navigator.push(context, MaterialPageRoute(builder: (_) => DetailScreen(api: api, id: '${it['ratingKey']}')));
}

/// Bumped when the settings change the banner (Settings → Home page): the start screen loads again.
final homeLayoutChanged = ValueNotifier<int>(0);

/// On this device (a TV): the start page's top shows the title the remote is on, as Plex's ([TvHome]).
/// Off: the start page as on a phone. Settings → Home page.
const tvTopKey = 'tvHomeTop';

/// Bumped when Start is opened again from the menu (screens/shell.dart): its rows load anew, quietly (what is
/// shown stays until the new rows are there). On a TV there is no Refresh button for it.
final homeShownAgain = ValueNotifier<int>(0);

/// The start screen: the libraries as chips, the rows (continue watching, recently added, ...) and the search.
class HomeScreen extends StatefulWidget {
  final Api api;
  const HomeScreen({super.key, required this.api});
  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> with Picking<HomeScreen> {
  @override
  Api get api => widget.api;
  late Future<List<dynamic>> data = load();
  final search = TextEditingController(); // (wider screens) typing here opens the search with it

  @override
  void initState() {
    super.initState();
    homeLayoutChanged.addListener(_layoutChanged);
    homeShownAgain.addListener(_layoutChanged);
  }

  // New titles come in while the page is open ([QuietRefresh]).
  // (With titles selected the rows stay as they are.)
  late final fresh = QuietRefresh(this, _quietly, ready: () => picked.isEmpty);
  List<dynamic>? shown; // what [load] brought last

  Future<void> _quietly() async {
    final before = data, old = shown;
    // (The banner's random titles stay, else it would start over each time.)
    final r = await load(random: old?[4] as List<Spot>?);
    // Loaded anew meanwhile, or nothing new: what is there stays.
    if (!mounted || !identical(before, data)) return;
    if (old != null && jsonEncode(old.sublist(0, 4)) == jsonEncode(r.sublist(0, 4))) return;
    setState(() { data = Future.value(r); });
  }

  // Selecting titles, as in a library: a title in two rows is selected in both, "Select all" takes the row
  // something was selected in last.
  String? _pickedIn;
  static List<Map<String, dynamic>> _of(dynamic hub) => [for (final e in (hub['Metadata'] as List?) ?? const []) Map<String, dynamic>.from(e)];

  @override
  Iterable<Map<String, dynamic>> get items {
    final seen = <String>{};
    return [for (final h in (shown?[0] as List?) ?? const []) for (final it in _of(h)) if (seen.add(Picking.idOf(it))) it];
  }

  @override
  Iterable<Map<String, dynamic>> get toPickAll => [for (final h in (shown?[0] as List?) ?? const []) if ('${h['hubIdentifier']}' == _pickedIn) ..._of(h)];

  /// After a change the rows anew: a watched title leaves "Continue watching".
  @override
  Future<void> refresh(List<String> ids) => reload();

  void _layoutChanged() {
    if (mounted) reload();
  }

  @override
  void dispose() {
    homeLayoutChanged.removeListener(_layoutChanged);
    homeShownAgain.removeListener(_layoutChanged);
    fresh.dispose();
    search.dispose();
    super.dispose();
  }

  // "Coming soon" from its own address; an older server without it gives an empty row. The account's
  // settings say whether the banner is wanted and what it shows (the web app's "Customize home"); for
  // "at random" a few titles not seen yet come from each movie and TV library.
  Future<List<dynamic>> load({List<Spot>? random}) async {
    fresh.loaded();
    final secs = widget.api.sections();
    final from = widget.api.get('/api/me').then(_bannerFrom).catchError((_) => 'mixed');
    final r = await Future.wait<dynamic>([
      widget.api.hubs(),
      secs,
      // (Kids mode: no coming soon.)
      Poster.kids ? Future.value(<Map<String, dynamic>>[]) : widget.api.upcoming().catchError((_) => <Map<String, dynamic>>[]),
      from,
      Future.wait([from, secs]).then((r) => r[0] == 'random' ? (random != null && random.isNotEmpty ? random : _random(r[1] as List<Map<String, dynamic>>)) : <Spot>[]).catchError((_) => <Spot>[]),
      if (onTv) SharedPreferences.getInstance().then((p) => p.getBool(tvTopKey) ?? true).catchError((_) => true) else Future.value(false),
    ]);
    shown = r;
    return r;
  }

  /// What the banner shows: null for no banner, else "mixed", "new", "watchlist" or "random".
  static String? _bannerFrom(dynamic me) {
    final v = me is Map && me['prefs'] is Map ? me['prefs']['homeLayout'] : null;
    try {
      final m = v is String ? jsonDecode(v) : v;
      if (m is Map && m['banner'] == false) return null;
      final f = m is Map ? '${m['bannerFrom'] ?? ''}' : '';
      return const {'new', 'watchlist', 'random'}.contains(f) ? f : 'mixed';
    } catch (_) {
      return 'mixed';
    }
  }

  /// Up to four titles not seen yet from each movie and TV library, in turn (so one big library does not fill it alone).
  Future<List<Spot>> _random(List<Map<String, dynamic>> secs) async {
    final got = await Future.wait([
      for (final s in secs.where((s) => s['type'] == 'movie' || s['type'] == 'show'))
        widget.api
            .list('${s['key']}', {'sort': 'random:asc', s['type'] == 'show' ? 'unwatched_leaves' : 'unwatched': '1'}, size: 4)
            .then((r) => [for (final it in r.items) (it: it, label: '${s['title']}')])
            .catchError((_) => <Spot>[]),
    ]);
    return [for (var i = 0; i < 4; i++) for (final g in got) if (i < g.length) g[i]];
  }

  @override
  Future<void> reload() async {
    setState(() { data = load(); });
    await data;
    // (What is no longer on the page is not selected either.)
    if (mounted && picked.isNotEmpty) {
      final here = items.map(Picking.idOf).toSet();
      setState(() => picked.retainAll(here));
    }
  }

  /// The first letter typed in the bar's field opens the search page with it (as the web apps' top bar).
  void typed(String q) {
    if (q.trim().isEmpty) return;
    search.clear();
    openSearch(context, widget.api, q);
  }

  @override
  Widget build(BuildContext context) {
    final api = widget.api;
    final narrow = isNarrow(context);
    final field = TextField(
      controller: search,
      textInputAction: TextInputAction.search,
      onChanged: typed,
      decoration: InputDecoration(hintText: tr('Search…'), prefixIcon: const Icon(Icons.search), border: InputBorder.none),
    );
    return GlassPage(
      bottomNavigationBar: selectionBar(),
      // A TV, as Plex: no bar, the banner at the very top. The search is in the menu at the side, and the
      // page loads anew when it is opened again from there.
      bar: !onTv,
      title: const Text('Lichtspiel'),
      actions: [
        // The search is a page of its own (screens/search.dart); on a phone its button opens it.
        NoticeBell(api: api),
        if (narrow) searchButton(context, api) else SizedBox(width: 300, child: field),
        if (!narrow) IconButton(tooltip: tr('Refresh'), icon: const Icon(Icons.refresh), onPressed: reload),
        AccountButton(api: api),
      ],
      body: (_, top) => FutureBuilder<List<dynamic>>(
              future: data,
              builder: (context, snap) {
                if (snap.hasError) return ErrorView(error: snap.error!, onRetry: reload);
                if (!snap.hasData) return Padding(padding: EdgeInsets.only(top: top), child: const RowsSkeleton());
                final hubs = snap.data![0] as List<Map<String, dynamic>>;
                final coming = snap.data![2] as List<Map<String, dynamic>>;
                final spots = snap.data![3] == null ? const <Spot>[] : spotsOf(hubs, from: snap.data![3] as String, random: snap.data![4] as List<Spot>);
                // After continue watching and the watchlist, like in the web app.
                final comingAt = hubs.indexWhere((h) => !['continueWatching', 'watchlist'].contains(h['hubIdentifier']));
                final before = comingAt < 0 ? hubs : hubs.sublist(0, comingAt), after = comingAt < 0 ? const <Map<String, dynamic>>[] : hubs.sublist(comingAt);
                // "Etwas Kurzes" sits on the first row it picks from (continue watching, else the watchlist).
                final shortOn = hubs.where((h) => ['continueWatching', 'watchlist'].contains(h['hubIdentifier']) && ((h['Metadata'] as List?) ?? const []).isNotEmpty).firstOrNull;
                if (onTv && snap.data![5] == true) return _tv(context, api, hubs, coming, before, after, shortOn, spots);
                return RefreshIndicator(
                  onRefresh: reload,
                  edgeOffset: top,
                  // (A TV remote goes row by row with ▲ / ▼.)
                  child: TvRows(child: ListView(padding: EdgeInsets.only(top: top + (spots.isEmpty ? 12 : 0), bottom: 12), children: [
                    // (The remote starts on the banner's buttons.)
                    if (spots.isNotEmpty) TvRow(child: Padding(padding: const EdgeInsets.only(bottom: 12), child: TvStart(child: Spotlight(api: api, spots: spots)))),
                    // (No buttons for the libraries here: they are in the menu at the side, or under Libraries on a phone, as in the web apps.)
                    for (final hub in before) TvRow(child: _row(context, api, hub, short: hub == shortOn)),
                    if (coming.isNotEmpty) TvRow(child: ComingRow(api: api, entries: coming)),
                    for (final hub in after) TvRow(child: _row(context, api, hub, short: hub == shortOn)),
                    if (hubs.isEmpty) Padding(padding: EdgeInsets.all(32), child: Center(child: Text(tr('Nothing here yet. The libraries may still be being scanned.')))),
                  ])),
                );
              },
            ),
    );
  }

  /// A TV, as Plex: the top shows the title the remote is on ([TvHome]), the rows below it with bigger posters
  /// without their lines, the row with the remote always right under the top. The banner (when it is wanted)
  /// turns at the very top above the rows, with the remote on it at the start; down in the rows the title at
  /// the top takes its place.
  Widget _tv(BuildContext context, Api api, List<Map<String, dynamic>> hubs, List<Map<String, dynamic>> coming, List<Map<String, dynamic>> before,
      List<Map<String, dynamic>> after, Map<String, dynamic>? shortOn, List<Spot> spots) {
    final first = hubs.expand((h) => (h['Metadata'] as List?) ?? const []).firstOrNull;
    final tall = (MediaQuery.sizeOf(context).height * .34).clamp(150.0, 420.0);
    return TvHome(
      api: api,
      first: first is Map ? Map<String, dynamic>.from(first) : null,
      banner: spots.isNotEmpty,
      rows: LayoutBuilder(builder: (context, box) {
        // The remote starts on the banner's buttons, without it on the first row's first poster.
        var started = spots.isNotEmpty;
        Widget start(Widget w) {
          if (started) return w;
          started = true;
          return TvStart(child: w);
        }

        return TvRows(
          pin: true,
          // (Room at the end, so the last row too comes up to the top; the rows above kept built, for ▲.)
          child: ListView(scrollCacheExtent: const ScrollCacheExtent.pixels(800), padding: EdgeInsets.only(bottom: max(12.0, box.maxHeight - tall - 60)), children: [
            if (spots.isNotEmpty) TvRow(child: Padding(padding: const EdgeInsets.only(bottom: 12), child: TvStart(child: TvHomeBanner(child: Spotlight(api: api, spots: spots))))),
            for (final hub in before) TvRow(child: _tvRow(context, api, hub, tall, start, short: hub == shortOn)),
            if (coming.isNotEmpty) TvRow(child: start(ComingRow(api: api, entries: coming))),
            for (final hub in after) TvRow(child: _tvRow(context, api, hub, tall, start, short: hub == shortOn)),
            if (hubs.isEmpty) Padding(padding: const EdgeInsets.all(32), child: Center(child: Text(tr('Nothing here yet. The libraries may still be being scanned.')))),
          ]),
        );
      }),
    );
  }

  Widget _tvRow(BuildContext context, Api api, Map<String, dynamic> hub, double tall, Widget Function(Widget) start, {bool short = false}) {
    final items = ((hub['Metadata'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();
    if (items.isEmpty) return const SizedBox.shrink();
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(32, 6, 16, 0),
        child: Row(children: [
          Flexible(child: Text(tr('${hub['title']}'), maxLines: 1, overflow: TextOverflow.ellipsis, style: Theme.of(context).textTheme.titleMedium?.copyWith(fontWeight: FontWeight.w700))),
          if (short) ...[
            const SizedBox(width: 8),
            TextButton.icon(onPressed: () => shortDialog(context, api), icon: const Icon(Icons.timer_outlined, size: 18), label: Text(tr('Something short'))),
          ],
        ]),
      ),
      SizedBox(
        height: tall + 20,
        child: start(MovingRow(
          key: ValueKey(hub['hubIdentifier']),
          ids: [for (final it in items) '${it['ratingKey'] ?? it['id']}'],
          width: tall * 2 / 3,
          gap: 14,
          // (Room around for the poster that grows in focus.)
          padding: const EdgeInsets.fromLTRB(32, 10, 32, 10),
          builder: (_, i) => Poster(
            api: api,
            item: items[i],
            width: tall * 2 / 3,
            bare: true,
            onTap: () => openItem(context, api, items[i]),
            onRemoved: hub['hubIdentifier'] == 'continueWatching' ? reload : null,
          ),
        )),
      ),
    ]);
  }

  Widget _row(BuildContext context, Api api, Map<String, dynamic> hub, {bool short = false}) {
    final items = ((hub['Metadata'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();
    if (items.isEmpty) return const SizedBox.shrink();
    final title = Text(tr('${hub['title']}'), style: Theme.of(context).textTheme.titleMedium);
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      short
          ? Padding(
              padding: const EdgeInsets.fromLTRB(16, 12, 8, 0),
              child: Row(children: [
                Expanded(child: title),
                TextButton.icon(onPressed: () => shortDialog(context, api), icon: const Icon(Icons.timer_outlined, size: 18), label: Text(tr('Something short'))),
              ]),
            )
          : Padding(padding: const EdgeInsets.fromLTRB(16, 20, 16, 8), child: title),
      SizedBox(
        height: 280,
        child: MovingRow(
          key: ValueKey(hub['hubIdentifier']),
          ids: [for (final it in items) '${it['ratingKey'] ?? it['id']}'],
          width: 140,
          gap: 12,
          // (Room above for the poster that grows in focus.)
          padding: const EdgeInsets.fromLTRB(16, 6, 16, 0),
          builder: (_, i) => Poster(
            api: api,
            item: items[i],
            onTap: () => openItem(context, api, items[i]),
            // (Not with a TV remote, which has the menu.)
            onPick: onTv ? null : () {
              _pickedIn = '${hub['hubIdentifier']}';
              toggle(items[i]);
            },
            picked: picked.contains(Picking.idOf(items[i])),
            selecting: picked.isNotEmpty,
            onRemoved: hub['hubIdentifier'] == 'continueWatching' ? reload : null,
          ),
        ),
      ),
    ]);
  }
}
