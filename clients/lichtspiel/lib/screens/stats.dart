import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../widgets/glass.dart';
import '../widgets/account.dart';
import '../theme.dart';
import 'dashboard.dart';
import 'home.dart';
import 'person.dart';
import '../i18n.dart';
import '../widgets/tv_rows.dart' show TvScroll;

/// Statistik, like the web page (#/stats): one's own viewing (an admin: everyone's or one person's)
/// over 30 or 90 days, a year or everything: totals (compared with the same time before), the longest
/// streak, the average per day, the longest marathon, per day, week or month, the times of day, the most
/// watched shows, movies, genres, actors, directors, decades and countries, what was watched more than
/// once, how far along the shows are and how much of the library was ever watched; for an admin also who
/// watches how much and the load on the server per hour of the day (from the hour averages of the last 30 days).
class StatsScreen extends StatefulWidget {
  final Api api;
  final bool admin;
  const StatsScreen({super.key, required this.api, required this.admin});
  @override
  State<StatsScreen> createState() => _StatsScreenState();
}

List<String> get _weekdays => [tr('Mon'), tr('Tue'), tr('Wed'), tr('Thu'), tr('Fri'), tr('Sat'), tr('Sun')];

/// The time span a statistic covers ([days] back, `span` days with viewing in them) splits into days,
/// weeks (beyond 90 days) or months (beyond 400), counted in local time.
List<ChartBucket> statBuckets(DateTime now, int days, int span) {
  final unit = span > 400 ? 'month' : span > 90 ? 'week' : 'day';
  final day0 = DateTime(now.year, now.month, now.day);
  var start = DateTime(day0.year, day0.month, day0.day - ((span < days ? span : days) - 1));
  if (unit == 'week') start = DateTime(start.year, start.month, start.day - (start.weekday - 1));
  if (unit == 'month') start = DateTime(start.year, start.month, 1);
  final out = <ChartBucket>[];
  for (var d = start; !d.isAfter(day0);) {
    final next = unit == 'month' ? DateTime(d.year, d.month + 1, 1) : DateTime(d.year, d.month, d.day + (unit == 'week' ? 7 : 1));
    out.add(ChartBucket(d.millisecondsSinceEpoch / 1000, next.millisecondsSinceEpoch / 1000, unit == 'month' ? '${d.month}/${d.year % 100}' : fmtDay(d, year: false)));
    d = next;
  }
  return out;
}

/// The day of a time (seconds) in local time, as days since 1970.
int dayNo(num at) {
  final d = DateTime.fromMillisecondsSinceEpoch((at * 1000).toInt());
  return DateTime.utc(d.year, d.month, d.day).millisecondsSinceEpoch ~/ 86400000;
}

/// The longest run of days one after the other with viewing (and its last day, see [dayNo]), and the run
/// up to today (or up to yesterday, while today has nothing yet).
({int best, int bestEnd, int cur}) streaks(Iterable<int> days, DateTime now) {
  final s = days.toSet().toList()..sort();
  final have = s.toSet();
  var best = 0, bestEnd = 0, run = 0;
  for (var i = 0; i < s.length; i++) {
    run = i > 0 && s[i] == s[i - 1] + 1 ? run + 1 : 1;
    if (run > best) {
      best = run;
      bestEnd = s[i];
    }
  }
  final today = dayNo(now.millisecondsSinceEpoch / 1000);
  var cur = 0;
  for (var d = have.contains(today) ? today : today - 1; have.contains(d); d--) {
    cur++;
  }
  return (best: best, bestEnd: bestEnd, cur: cur);
}

/// Viewings, minutes, movies, episodes and days with viewing of a list of viewings [[at, kind, minutes]].
Map<String, num> viewTotals(List list) {
  num minutes = 0;
  var movies = 0, episodes = 0;
  final days = <int>{};
  for (final p in list) {
    minutes += (p[2] ?? 0) as num;
    if (p[1] == 'movie') movies++;
    if (p[1] == 'episode') episodes++;
    days.add(dayNo(p[0] as num));
  }
  return {'size': list.length, 'minutes': minutes, 'movies': movies, 'episodes': episodes, 'days': days.length};
}

/// "▲ +12 % vs. the year before".
String compareText(num cur, num prev, int days) {
  final p = ((cur - prev) / prev * 100).round();
  final name = const {30: 'vs. the 30 days before', 90: 'vs. the 90 days before', 365: 'vs. the year before'}[days] ?? 'vs. the time before';
  return '${p > 0 ? '▲ +' : p < 0 ? '▼ ' : '± '}$p % ${tr(name)}';
}

class _StatsScreenState extends State<StatsScreen> {
  final _scroll = ScrollController();
  int days = 365;
  bool hours = true;
  String user = '';
  List<Map> people = [];
  Map<String, dynamic>? data;
  String? error;
  List<double>? cpu; // processor per hour of the day, % (admin)
  List<double> streams = [], converted = [];

  Api get api => widget.api;

  @override
  void initState() {
    super.initState();
    load();
    if (widget.admin) {
      api.get('/api/users').then((r) {
        if (mounted) setState(() => people = ((r is Map ? r['users'] : r) as List? ?? const []).cast<Map>());
      }).catchError((_) {});
      loadServer();
    }
  }

  Future<void> load() async {
    setState(() => error = null);
    try {
      final r = Map<String, dynamic>.from(await api.get('/api/stats/plays?days=$days${widget.admin && user.isNotEmpty ? '&user=$user' : ''}'));
      if (mounted) setState(() => data = r);
    } catch (e) {
      if (mounted) setState(() => error = '$e');
    }
  }

  Future<void> loadServer() async {
    try {
      final r = await api.get('/api/dashboard/stats?range=30d');
      final sum = List.filled(24, 0.0), n = List.filled(24, 0), st = List.filled(24, 0.0), tc = List.filled(24, 0.0), k = List.filled(24, 0);
      for (final s in (r['samples'] as List? ?? const [])) {
        if (s is! Map || s['streams'] == null) continue;
        final hh = DateTime.fromMillisecondsSinceEpoch(((s['at'] as num) * 1000).toInt()).hour;
        k[hh]++;
        st[hh] += (s['streams'] as num).toDouble();
        tc[hh] += ((s['transcodes'] ?? 0) as num).toDouble();
        if (s['cpu'] is num) {
          sum[hh] += (s['cpu'] as num).toDouble();
          n[hh]++;
        }
      }
      if (!mounted || !k.any((x) => x > 0)) return;
      setState(() {
        cpu = [for (var i = 0; i < 24; i++) n[i] > 0 ? sum[i] / n[i] : 0];
        streams = [for (var i = 0; i < 24; i++) k[i] > 0 ? st[i] / k[i] : 0];
        converted = [for (var i = 0; i < 24; i++) k[i] > 0 ? tc[i] / k[i] : 0];
      });
    } catch (_) {}
  }

  String dur(num mins) => mins >= 60 ? '${(mins / 60).floor()} h ${(mins % 60).round()} min' : '${mins.round()} min';
  String num1(num v) => v < 10 && v != v.roundToDouble() ? decimal(v.toStringAsFixed(1)) : v.round().toString();

  Widget card(String title, List<Widget> kids, {String? note}) => Card(
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Row(children: [
              Expanded(child: Text(title, style: const TextStyle(fontWeight: FontWeight.w600))),
              // A long note shares the line with the title instead of pushing past the edge.
              if (note != null) Flexible(child: Text(note, textAlign: TextAlign.end, style: TextStyle(color: context.dim, fontSize: 12))),
            ]),
            const SizedBox(height: 8),
            ...kids,
          ]),
        ),
      );

  /// A tile; a wide one takes two (as far as the screen has room).
  Widget tile(String label, String value, [String? note, String? delta, bool wide = false]) => SizedBox(
        width: wide ? (MediaQuery.sizeOf(context).width - 24).clamp(190.0, 388.0) : 190,
        child: Card(
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(label, style: TextStyle(color: context.dim, fontSize: 13)),
              Text(value, style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w600)),
              if (note != null) Text(note, style: TextStyle(color: context.faint, fontSize: 12)),
              if (delta != null) Padding(padding: const EdgeInsets.only(top: 4), child: Text(delta, style: TextStyle(color: context.dim, fontSize: 12))),
            ]),
          ),
        ),
      );

  /// A bar under a name: how much of the most in the list (or of the whole).
  Widget meter(double frac) => Padding(
        padding: const EdgeInsets.only(top: 4),
        child: ClipRRect(borderRadius: BorderRadius.circular(3), child: LinearProgressIndicator(value: frac.clamp(0.0, 1.0), minHeight: 5, color: context.info, backgroundColor: context.hair)),
      );

  num val(Map x) => ((hours ? x['minutes'] : x['plays']) ?? 0) as num;

  /// Names with a bar each (decades, countries, directors); `tap` opens one, `people` also says in how many
  /// movies and shows each was.
  Widget bars(List<Map> l, String Function(Map) name, {void Function(Map)? tap, bool people = false}) {
    if (l.isEmpty) return none();
    final max = l.map(val).fold<num>(0, (a, v) => v > a ? v : a);
    return Column(children: [
      for (final x in l)
        ListTile(
          dense: true,
          contentPadding: EdgeInsets.zero,
          title: Text(name(x), maxLines: 1, overflow: TextOverflow.ellipsis),
          subtitle: meter(max > 0 ? val(x) / max : 0),
          trailing: amountText(x, people: people),
          onTap: tap == null ? null : () => tap(x),
        ),
    ]);
  }

  Widget poster(Map x) => SizedBox(width: 34, height: 50, child: Image.network(api.img(x['thumb'], px: 80), headers: api.auth, fit: BoxFit.cover, cacheWidth: 80, errorBuilder: (_, _, _) => Container(color: context.hair)));

  void openPerson(Map p) => Navigator.push(context, MaterialPageRoute(builder: (_) => PersonScreen(api: api, keyId: '${p['key'] ?? 'byname'}', name: '${p['name'] ?? ''}')));

  Widget none() => Padding(padding: const EdgeInsets.all(8), child: Text(tr('No plays in this time.'), style: TextStyle(color: context.faint)));

  List<Map> sorted(dynamic list) {
    final l = (list as List? ?? const []).cast<Map>().toList();
    l.sort((a, b) => hours ? ((b['minutes'] ?? 0) as num).compareTo((a['minutes'] ?? 0) as num) : ((b['plays'] ?? 0) as num).compareTo((a['plays'] ?? 0) as num));
    return l;
  }

  String amount(Map x) => hours ? dur((x['minutes'] ?? 0) as num) : '${x['plays']}×';

  /// A person: in how many movies and shows they were.
  String inTitles(Map x) {
    final m = (x['movies'] ?? 0) as num, s = (x['shows'] ?? 0) as num;
    return [
      if (m > 0) m == 1 ? tr('1 movie') : tr('{n} movies', {'n': m}),
      if (s > 0) s == 1 ? tr('1 show') : tr('{n} shows', {'n': s}),
    ].join(' · ');
  }

  /// The time (or viewings) at the end of a row; a day or more also in days around the clock when held.
  Widget amountText(Map x, {bool people = false}) {
    final style = TextStyle(fontSize: 12, color: context.dim);
    final titles = people ? inTitles(x) : '';
    Widget w = titles.isEmpty
        ? Text(amount(x), style: style)
        : Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.end, children: [
            Text(amount(x), style: style),
            // A tap on the movies and shows lists which they were.
            (x['titles'] as List? ?? const []).isEmpty
                ? Text(titles, style: style.copyWith(fontSize: 11))
                : InkWell(
                    onTap: () => showTitles(x),
                    child: Text('$titles ▾', style: style.copyWith(fontSize: 11, decoration: TextDecoration.underline, decorationStyle: TextDecorationStyle.dotted)),
                  ),
          ]);
    final mins = (x['minutes'] ?? 0) as num;
    if (mins >= 1440) w = Tooltip(message: tr('{n} days', {'n': decimal((mins / 1440).toStringAsFixed(1))}), triggerMode: TooltipTriggerMode.longPress, child: w);
    return w;
  }

  /// The movies and shows of a person, from below.
  void showTitles(Map x) => showModalBottomSheet(
        context: context,
        isScrollControlled: true,
        showDragHandle: true,
        builder: (_) => DraggableScrollableSheet(
          expand: false,
          initialChildSize: 0.6,
          builder: (_, sc) => ListView(controller: sc, padding: const EdgeInsets.fromLTRB(16, 0, 16, 16), children: [
            Text('${x['name'] ?? ''} · ${inTitles(x)}', style: const TextStyle(fontWeight: FontWeight.w600)),
            titleList(x['titles']),
          ]),
        ),
      );

  Widget titleList(dynamic list) {
    final l = sorted(list);
    if (l.isEmpty) return none();
    return Column(children: [
      for (final x in l)
        ListTile(
          dense: true,
          contentPadding: EdgeInsets.zero,
          leading: SizedBox(width: 34, child: Image.network(api.img(x['thumb'], px: 80), headers: api.auth, fit: BoxFit.cover, cacheWidth: 80, errorBuilder: (_, _, _) => Container(color: context.hair))),
          title: Text('${x['title'] ?? tr('(removed)')}', maxLines: 1, overflow: TextOverflow.ellipsis),
          subtitle: x['year'] == null ? null : Text('${x['year']}'),
          trailing: amountText(x),
          onTap: x['id'] == null ? null : () => openItem(context, api, {'ratingKey': x['id']}),
        ),
    ]);
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    // (A TV: ▼ scrolls through the charts, which have nothing to focus, instead of slipping into the menu.)
    return TvScroll(controller: _scroll, child: GlassPage(
      title: Text(tr('Statistics')),
      actions: [AccountButton(api: widget.api)],
      body: (_, top) => RefreshIndicator(
        onRefresh: load,
        edgeOffset: top,
        child: ListView(controller: _scroll, padding: EdgeInsets.fromLTRB(12, top + 12, 12, 12), children: [
          // On a phone the choices scroll sideways.
          SingleChildScrollView(scrollDirection: Axis.horizontal, child: Row(children: [
            SegmentedButton<int>(
              showSelectedIcon: false,
              segments: [for (final n in [30, 90]) ButtonSegment(value: n, label: Text(tr('{n} d', {'n': n}))), ButtonSegment(value: 365, label: Text(tr('1 y'))), ButtonSegment(value: 3660, label: Text(tr('Everything')))],
              selected: {days},
              onSelectionChanged: (s) {
                days = s.first;
                load();
              },
            ),
            SegmentedButton<bool>(
              showSelectedIcon: false,
              segments: [ButtonSegment(value: false, label: Text(tr('Plays'))), ButtonSegment(value: true, label: Text(tr('Hours')))],
              selected: {hours},
              onSelectionChanged: (s) => setState(() => hours = s.first),
            ),
            if (people.isNotEmpty)
              DropdownButton<String>(
                value: user,
                items: [DropdownMenuItem(value: '', child: Text(tr('All'))), for (final u in people) DropdownMenuItem(value: '${u['id']}', child: Text('${u['display_name'] ?? u['username']}'))],
                onChanged: (v) {
                  user = v ?? '';
                  load();
                },
              ),
          ].expand((w) => [w, const SizedBox(width: 8)]).toList())),
          const SizedBox(height: 12),
          if (error != null) Text(error!, style: TextStyle(color: context.bad)) else if (data == null) const Center(child: CircularProgressIndicator()) else ...body(data!),
        ]),
      ),
    ));
  }

  List<Widget> body(Map<String, dynamic> r) {
    final plays = (r['plays'] as List? ?? const []);
    double add(List p) => hours ? ((p[3] ?? 0) as num) / 60 : 1;
    String fmt(double v) => hours ? '${num1(v)} h' : num1(v);
    final first = plays.isNotEmpty ? (plays.first[0] as num) : ((r['from'] ?? 0) as num);
    final from = ((r['from'] ?? 0) as num) > first ? (r['from'] as num) : first;
    final span = ((DateTime.now().millisecondsSinceEpoch / 1000 - from) / 86400).ceil().clamp(1, 100000);
    final buckets = statBuckets(DateTime.now(), days, span);
    final unit = span > 400 ? tr('month') : span > 90 ? tr('week') : tr('day');
    final grid = List.generate(7, (_) => List.filled(24, 0.0));
    final perDay = <String, double>{};
    var movies = 0, episodes = 0;
    for (final p in plays) {
      final at = p[0] as num;
      final d = DateTime.fromMillisecondsSinceEpoch((at * 1000).toInt());
      final b = buckets.where((x) => at >= x.from && at < x.to).firstOrNull;
      if (b != null) b.parts['${p[2]}'] = (b.parts['${p[2]}'] ?? 0) + add(p);
      grid[d.weekday - 1][d.hour] += add(p);
      final key = fmtDay(d);
      perDay[key] = (perDay[key] ?? 0) + add(p);
      if (p[2] == 'movie') movies++;
      if (p[2] == 'episode') episodes++;
    }
    final best = perDay.entries.fold<MapEntry<String, double>?>(null, (m, e) => m == null || e.value > m.value ? e : m);
    final byHour = List.generate(24, (h) => grid.fold<double>(0, (a, row) => a + row[h]));
    final peak = byHour.indexOf(byHour.reduce((a, b) => a > b ? a : b));
    // Compared with the same length of time before; the streak of days one after the other.
    final prevList = (r['prev'] as List? ?? const []);
    final cur = viewTotals([for (final p in plays) [p[0], p[2], p[3]]]), prev = prevList.isEmpty ? null : viewTotals(prevList);
    String? vs(String k) => prev == null || prev[k] == 0 ? null : compareText(cur[k]!, prev[k]!, days);
    final st = streaks(plays.map((p) => dayNo(p[0] as num)), DateTime.now());
    final size = (r['size'] ?? 0) as num, minutes = ((r['minutes'] ?? 0) as num);
    final marathon = r['marathon'] as Map?;
    final progress = r['progress'] as Map?, library = r['library'] as Map?;
    final rewatched = (r['rewatched'] as List? ?? const []).cast<Map>().toList()
      ..sort((a, b) => ((b['plays'] ?? 0) as num).compareTo((a['plays'] ?? 0) as num) != 0 ? ((b['plays'] ?? 0) as num).compareTo((a['plays'] ?? 0) as num) : ((b['minutes'] ?? 0) as num).compareTo((a['minutes'] ?? 0) as num));
    String epName(Map x) => x['show'] != null ? '${x['show']} · S${x['season'] ?? 0} E${x['episode'] ?? 0}' : '${x['year'] ?? ''}';
    String hh(int h) => '${h.toString().padLeft(2, '0')}:00';
    final colors = {'movie': context.info, 'episode': context.warn};
    final wide = MediaQuery.sizeOf(context).width > 900;
    Widget pair(Widget a, Widget? b) => wide && b != null
        ? Row(crossAxisAlignment: CrossAxisAlignment.start, children: [Expanded(child: a), const SizedBox(width: 12), Expanded(child: b)])
        : Column(children: [a, ?b]);
    return [
      Wrap(spacing: 8, runSpacing: 8, children: [
        tile(tr('Watched'), dur(minutes), tr('{r} plays', {'r': size}) + (minutes >= 2880 ? ' · ${tr('{n} days nonstop', {'n': (minutes / 1440).round()})}' : ''), vs('minutes'), true),
        tile(tr('Movies'), '$movies', null, vs('movies')),
        tile(tr('Episodes'), '$episodes', null, vs('episodes')),
        tile(tr('Days with watching'), '${perDay.length}', best == null ? null : tr('Most on {key}: {fmt}', {'key': best.key, 'fmt': fmt(best.value)}), vs('days')),
        if (plays.isNotEmpty) tile(tr('Favourite time'), hh(peak), tr('{hh} to {hh2}', {'hh': hh(peak), 'hh2': hh((peak + 1) % 24)})),
        if (st.best > 0)
          tile(tr('Longest streak'), tr('{n} days', {'n': st.best}),
              st.cur > 1 ? tr('Now {n} days in a row', {'n': st.cur}) : tr('Up to {date}', {'date': fmtDay(DateTime.fromMillisecondsSinceEpoch(st.bestEnd * 86400000, isUtc: true))})),
        if (size > 0) tile(tr('Per day on average'), dur(minutes / span), tr('{v} per viewing', {'v': dur(minutes / size)})),
        if (marathon != null)
          tile(tr('Longest marathon'), dur((marathon['minutes'] ?? 0) as num),
              tr('{n} in a row on {date}', {'n': marathon['plays'], 'date': fmtDay(DateTime.fromMillisecondsSinceEpoch(((marathon['at'] as num) * 1000).toInt()))}) +
                  (widget.admin && user.isEmpty && marathon['user'] != null ? ' · ${marathon['user']}' : '')),
      ]),
      const SizedBox(height: 8),
      card(tr('{hours} per {unit}', {'hours': hours ? tr('Hours watched') : tr('Plays'), 'unit': unit}), [
        SizedBox(height: 180, width: double.infinity, child: CustomPaint(painter: StackedBarPainter(buckets, context.hair2, context.faint, colors))),
        const SizedBox(height: 6),
        // The legend goes on the next line when it does not fit (a narrow phone, longer words).
        Wrap(spacing: 12, runSpacing: 4, children: [
          for (final (c, l) in [(context.info, tr('Movies')), (context.warn, tr('Episodes')), (Colors.grey, tr('Other'))])
            Row(mainAxisSize: MainAxisSize.min, children: [Icon(Icons.circle, size: 10, color: c), const SizedBox(width: 4), Text(l, style: const TextStyle(fontSize: 12))]),
        ]),
      ]),
      card(tr('Times of day'), [
        SizedBox(height: 7 * 22 + 20, width: double.infinity, child: CustomPaint(painter: HeatPainter(grid, context.info, context.hair, context.faint))),
      ], note: hours ? tr('Hours watched') : tr('Plays')),
      pair(card(tr('Most watched shows'), [titleList(r['shows'])]), card(tr('Most watched movies'), [titleList(r['movies'])])),
      pair(
        card(tr('Genres'), [
          if (sorted(r['genres']).isEmpty) none(),
          for (final g in sorted(r['genres'])) ListTile(dense: true, contentPadding: EdgeInsets.zero, title: Text('${g['genre']}'), trailing: amountText(g)),
        ]),
        widget.admin && user.isEmpty
            ? card(tr('Who watches how much'), [
                if (sorted(r['users']).isEmpty) none(),
                for (final x in sorted(r['users']))
                  ListTile(dense: true, contentPadding: EdgeInsets.zero, title: Text('${x['display_name'] ?? x['username'] ?? '?'}'),
                      subtitle: Text(tr('{x} plays · {dur}', {'x': x['plays'], 'dur': dur((x['minutes'] ?? 0) as num)}), style: TextStyle(fontSize: 12, color: context.dim))),
              ])
            : null,
      ),
      pair(
        card(tr('Actors watched most'), [
          if (sorted(r['cast']).isEmpty) none(),
          for (final x in sorted(r['cast']).take(10))
            ListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              leading: SizedBox(
                width: 34,
                height: 50,
                child: Image.network(x['thumb'] != null ? api.img('${x['thumb']}', px: 80) : '${x['photo'] ?? ''}', headers: x['thumb'] != null ? api.auth : null, fit: BoxFit.cover, cacheWidth: 80,
                    errorBuilder: (_, _, _) => Container(color: context.hair, alignment: Alignment.center,
                        child: Text('${x['name'] ?? '?'}'.split(' ').where((w) => w.isNotEmpty).map((w) => w[0]).take(2).join(), style: TextStyle(fontSize: 12, color: context.dim)))),
              ),
              title: Text('${x['name'] ?? '?'}', maxLines: 1, overflow: TextOverflow.ellipsis),
              trailing: amountText(x, people: true),
              onTap: () => openPerson(x),
            ),
        ]),
        card(tr('Directors and creators'), [bars(sorted(r['directors']).take(10).toList(), (x) => '${x['name']}', tap: openPerson, people: true)]),
      ),
      pair(
        card(tr('Decades'), [bars(sorted(r['decades']), (x) => tr('{n}s', {'n': x['decade']}))]),
        card(tr('Countries'), [bars(sorted(r['countries']).take(10).toList(), (x) => '${x['name']}')]),
      ),
      pair(
        card(tr('Watched more than once'), [
          if (rewatched.isEmpty) none(),
          for (final x in rewatched.take(10))
            ListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              leading: poster(x),
              title: Text('${x['title'] ?? tr('(removed)')}', maxLines: 1, overflow: TextOverflow.ellipsis),
              subtitle: Text(epName(x), maxLines: 1, overflow: TextOverflow.ellipsis),
              trailing: Text('${x['plays']}×', style: TextStyle(fontSize: 12, color: context.dim)),
              onTap: () => openItem(context, api, {'ratingKey': x['id']}),
            ),
        ]),
        progress == null
            ? null
            : card(tr('Shows'), [
                Text(tr('{a} finished · {b} going · {c} given up', {'a': progress['done'], 'b': progress['going'], 'c': progress['dropped']}), style: TextStyle(fontSize: 12, color: context.dim)),
                if ((progress['shows'] as List? ?? const []).isEmpty)
                  Padding(padding: const EdgeInsets.all(8), child: Text(tr('No show is going at the moment.'), style: TextStyle(color: context.faint))),
                for (final x in (progress['shows'] as List? ?? const []).cast<Map>())
                  ListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    leading: poster(x),
                    title: Text('${x['title'] ?? tr('(removed)')}', maxLines: 1, overflow: TextOverflow.ellipsis),
                    subtitle: meter(((x['watched'] ?? 0) as num) / (((x['total'] ?? 1) as num) == 0 ? 1 : (x['total'] as num))),
                    trailing: ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 110),
                      child: Text(tr('{seen} of {all}', {'seen': x['watched'], 'all': x['total']}) + (x['user'] != null ? '\n${x['user']}' : ''),
                          textAlign: TextAlign.end, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: context.dim)),
                    ),
                    onTap: () => openItem(context, api, {'ratingKey': x['id']}),
                  ),
              ]),
      ),
      if (library != null)
        card(tr('The library'), [
          Wrap(spacing: 24, runSpacing: 12, children: [
            for (final (l, a, b) in [(tr('Movies'), library['movies_seen'], library['movies']), (tr('Episodes'), library['episodes_seen'], library['episodes']), (tr('Shows watched to the end'), library['shows_done'], library['shows'])])
              SizedBox(
                width: 220,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(l, style: TextStyle(color: context.dim, fontSize: 13)),
                  Text('${tr('{a} of {b}', {'a': a ?? 0, 'b': b ?? 0})} · ${((b ?? 0) as num) > 0 ? (((a ?? 0) as num) / (b as num) * 100).round() : 0} %', style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600)),
                  meter(((b ?? 0) as num) > 0 ? ((a ?? 0) as num) / (b as num) : 0),
                ]),
              ),
          ]),
          if ((library['never'] as List? ?? const []).isNotEmpty) ...[
            const SizedBox(height: 16),
            Text(tr('Longest in the library and never watched'), style: TextStyle(color: context.dim, fontSize: 13)),
            for (final x in (library['never'] as List).cast<Map>())
              ListTile(
                dense: true,
                contentPadding: EdgeInsets.zero,
                leading: poster(x),
                title: Text('${x['title'] ?? tr('(removed)')}', maxLines: 1, overflow: TextOverflow.ellipsis),
                subtitle: x['year'] == null ? null : Text('${x['year']}'),
                trailing: Text(tr('since {date}', {'date': fmtDay(DateTime.fromMillisecondsSinceEpoch((((x['added_at'] ?? 0) as num) * 1000).toInt()))}), style: TextStyle(fontSize: 12, color: context.dim)),
                onTap: () => openItem(context, api, {'ratingKey': x['id']}),
              ),
          ],
        ], note: widget.admin && user.isEmpty ? tr('Ever watched by anyone') : tr('Ever watched')),
      if (widget.admin)
        card(tr('Load on the server by time of day'), [
          if (cpu == null)
            Text(tr('Nothing measured yet.'), style: TextStyle(color: context.faint))
          else ...[
            SizedBox(
              height: 160,
              width: double.infinity,
              child: CustomPaint(painter: StackedBarPainter([for (var i = 0; i < 24; i++) ChartBucket(i.toDouble(), i + 1.0, '$i')..parts['cpu'] = cpu![i]], context.hair2, context.faint, {'cpu': context.good}, keys: const ['cpu'])),
            ),
            const SizedBox(height: 6),
            Text(tr('Processor in % · most streams at {hh} (on average {num1}, {num12} of them converted)', {'hh': hh(streams.indexOf(streams.reduce((a, b) => a > b ? a : b))), 'num1': num1(streams.reduce((a, b) => a > b ? a : b)), 'num12': num1(converted[streams.indexOf(streams.reduce((a, b) => a > b ? a : b))])}),
                style: TextStyle(fontSize: 12, color: context.dim)),
          ],
        ], note: tr('Average of the last 30 days')),
    ];
  }
}

/// Weekdays (rows) by hours (columns): the stronger the colour, the more.
class HeatPainter extends CustomPainter {
  final List<List<double>> grid;
  final Color color, empty, text;
  HeatPainter(this.grid, this.color, this.empty, this.text);

  @override
  void paint(Canvas canvas, Size size) {
    const left = 28.0, bottom = 18.0;
    final cw = (size.width - left) / 24, ch = (size.height - bottom) / 7;
    final max = grid.expand((r) => r).fold<double>(0, (a, v) => v > a ? v : a);
    for (var d = 0; d < 7; d++) {
      final tp = TextPainter(text: TextSpan(text: _weekdays[d], style: TextStyle(color: text, fontSize: 11)), textDirection: TextDirection.ltr)..layout();
      tp.paint(canvas, Offset(0, ch * d + ch / 2 - tp.height / 2));
      for (var h = 0; h < 24; h++) {
        final v = grid[d][h];
        final paint = Paint()..color = v > 0 ? color.withValues(alpha: 0.18 + 0.82 * v / max) : empty;
        canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(left + cw * h + 1, ch * d + 1, cw - 2, ch - 2), const Radius.circular(3)), paint);
      }
    }
    for (var h = 0; h < 24; h += cw < 22 ? 3 : 2) {
      final tp = TextPainter(text: TextSpan(text: '$h', style: TextStyle(color: text, fontSize: 11)), textDirection: TextDirection.ltr)..layout();
      tp.paint(canvas, Offset(left + cw * h + cw / 2 - tp.width / 2, size.height - bottom + 3));
    }
  }

  @override
  bool shouldRepaint(HeatPainter old) => true;
}
