import 'dart:async';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import '../api.dart';
import '../i18n.dart';
import '../theme.dart';
import 'detail.dart' show DetailScreen, fmtMs;
import 'player.dart';

/// Movie night, as in the web apps: this device's person chooses what to pick from (movies, shows or both, a
/// genre from the ones there are, at most so long) and starts it; the others on the couch scan the QR code (or
/// open the link) and take part in their browser with just a name, no account. Everyone swipes through the
/// same titles (a thumb can be taken back, a title skipped for later); the first one all like is the match,
/// and it plays here (a show opens on its page).
class NightScreen extends StatefulWidget {
  final Api api;
  const NightScreen({super.key, required this.api});
  @override
  State<NightScreen> createState() => _NightScreenState();
}

class _NightScreenState extends State<NightScreen> {
  Map<String, dynamic>? night;
  String key = '';
  bool busy = false;
  Timer? timer;
  // The choices of a new night, and what there is to choose from with them (GET /api/night).
  String kind = 'movie';
  bool unwatched = true;
  int count = 20;
  String genre = '';
  int? maxAge;
  final minutes = TextEditingController(), from = TextEditingController(), to = TextEditingController();
  Map<String, dynamic>? choices;
  // The QR code and link: open until someone joined or the first card is done, then folded away (and
  // open again by hand).
  bool inviteOpen = true;
  bool begun = false;
  // The whole plot and the cast under the thumbs; stays open from one title to the next.
  bool more = false;
  // My thumbs in the order given (for the back button), the titles skipped for later, one taken back.
  final history = <String>[];
  final skipped = <String>[];
  String front = '';

  static const minuteChoices = [90, 105, 120, 150];
  /// When it was released: quick choices (name, from, to), or two years typed (one of them is enough).
  static final yearChoices = <(String, int, int)>[
    (tr('any'), 0, 0),
    (tr('This year'), DateTime.now().year, DateTime.now().year),
    for (final y in const [2020, 2010, 2000, 1990, 1980]) (tr('{n}s', {'n': y}), y, y + 9),
    (tr('Before {y}', {'y': 1980}), 0, 1979),
  ];
  static int _year(TextEditingController c) {
    final y = int.tryParse(c.text.trim()) ?? 0;
    return y >= 1870 && y < 2200 ? y : 0; // not while it is being typed
  }

  int get yearFrom => _year(from);
  int get yearTo => _year(to);

  /// The night this device started, to come back to after leaving the page.
  static (Api, String, String)? running;

  int get maxMinutes => int.tryParse(minutes.text.trim()) ?? 0;

  @override
  void initState() {
    super.initState();
    loadChoices();
    if (running case (final a, final code, final k) when identical(a, widget.api)) comeBack(code, k);
  }

  @override
  void dispose() {
    timer?.cancel();
    minutes.dispose();
    from.dispose();
    to.dispose();
    super.dispose();
  }

  Future<void> comeBack(String code, String k) async {
    try {
      final r = Map<String, dynamic>.from(await widget.api.get('/api/night/$code?key=$k'));
      if (!mounted || night != null) return;
      key = k;
      setState(() {
        night = r;
        inviteOpen = (r['people'] as List? ?? const []).length <= 1;
      });
      timer = Timer.periodic(const Duration(milliseconds: 2500), (_) => load());
    } catch (_) {
      running = null; // over
    }
  }

  void setYears(int a, int b) {
    setState(() {
      from.text = a == 0 ? '' : '$a';
      to.text = b == 0 ? '' : '$b';
    });
    loadChoices();
  }

  Future<void> loadChoices() async {
    try {
      final r = Map<String, dynamic>.from(await widget.api.get('/api/night?kind=$kind&unwatched=${unwatched ? 1 : 0}${maxAge == null ? '' : '&max_age=$maxAge'}${yearFrom == 0 ? '' : '&year_from=$yearFrom'}${yearTo == 0 ? '' : '&year_to=$yearTo'}'));
      if (!mounted) return;
      setState(() {
        choices = r;
        if (!genres.any((g) => g['name'] == genre)) genre = '';
      });
    } catch (_) {}
  }

  List<Map> get genres => [for (final g in (choices?['genres'] as List? ?? const [])) g as Map];

  void tell(Object e) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(e is ApiError ? tr(e.message) : '$e')));

  Future<void> start() async {
    setState(() => busy = true);
    try {
      final r = Map<String, dynamic>.from(await widget.api.post('/api/night', {
        'kind': kind,
        'unwatched': unwatched,
        'genre': genre,
        'count': count,
        'max_age': ?maxAge,
        if (yearFrom > 0) 'year_from': yearFrom,
        if (yearTo > 0) 'year_to': yearTo,
        if (maxMinutes > 0) 'max_minutes': maxMinutes,
      }));
      key = '${r['key'] ?? ''}';
      running = (widget.api, '${r['code']}', key);
      history.clear();
      skipped.clear();
      front = '';
      begun = false;
      setState(() {
        night = r;
        inviteOpen = (r['people'] as List? ?? const []).length <= 1;
      });
      timer = Timer.periodic(const Duration(milliseconds: 2500), (_) => load());
    } catch (e) {
      tell(e);
    }
    if (mounted) setState(() => busy = false);
  }

  Future<void> load() async {
    final n = night;
    if (n == null || n['matched'] != null) return;
    try {
      final r = Map<String, dynamic>.from(await widget.api.get('/api/night/${n['code']}?key=$key'));
      if (!mounted) return;
      final before = (n['people'] as List? ?? const []).length, now = (r['people'] as List? ?? const []).length;
      setState(() {
        if (now > 1 && before <= 1) inviteOpen = false;
        night = r;
      });
    } catch (_) {}
  }

  List<Map<String, dynamic>> get films => [for (final f in (night?['films'] as List? ?? const [])) Map<String, dynamic>.from(f as Map)];
  Map get votes => ((night?['me'] as Map?)?['votes'] as Map?) ?? const {};
  /// The next title without my thumb: one taken back first, then in the night's order, the skipped ones last.
  Map<String, dynamic>? get next {
    final open = films.where((f) => !votes.containsKey('${f['id']}')).toList();
    return open.where((f) => '${f['id']}' == front).firstOrNull ??
        open.where((f) => !skipped.contains('${f['id']}')).firstOrNull ??
        [for (final id in skipped) ...open.where((f) => '${f['id']}' == id)].firstOrNull;
  }

  /// The last thumb given (after a restart of the screen: the last of the night's order with one).
  String get last =>
      history.reversed.where(votes.containsKey).firstOrNull ?? films.reversed.map((f) => '${f['id']}').where(votes.containsKey).firstOrNull ?? '';

  /// The first card is done: the QR code folds away.
  void begin() {
    if (!begun) inviteOpen = false;
    begun = true;
  }

  Future<void> vote(bool like) async {
    final f = next, n = night;
    if (f == null || n == null) return;
    final id = '${f['id']}';
    setState(() {
      begin();
      ((n['me'] as Map)['votes'] as Map)[id] = like;
      history
        ..remove(id)
        ..add(id);
      skipped.remove(id);
      front = '';
    });
    try {
      final r = await widget.api.post('/api/night/${n['code']}/vote', {'key': key, 'id': id, 'like': like});
      if (mounted) setState(() => night = Map<String, dynamic>.from(r));
    } catch (e) {
      tell(e);
    }
  }

  void skip() {
    final f = next;
    if (f == null) return;
    setState(() {
      begin();
      skipped
        ..remove('${f['id']}')
        ..add('${f['id']}');
      front = '';
    });
  }

  Future<void> back() async {
    final id = last, n = night;
    if (id.isEmpty || n == null || n['matched'] != null) return;
    setState(() {
      ((n['me'] as Map)['votes'] as Map).remove(id);
      history.remove(id);
      front = id;
    });
    try {
      final r = await widget.api.post('/api/night/${n['code']}/vote', {'key': key, 'id': id, 'undo': true});
      if (mounted) setState(() => night = Map<String, dynamic>.from(r));
    } catch (e) {
      tell(e);
    }
  }

  Future<void> end() async {
    timer?.cancel();
    running = null;
    final n = night;
    if (n != null) {
      try {
        await widget.api.delete('/api/night/${n['code']}');
      } catch (_) {}
    }
    if (mounted) setState(() => night = null);
  }

  void play(Map f) {
    Navigator.push(
        context,
        MaterialPageRoute(
            builder: (_) => f['type'] == 'show'
                ? DetailScreen(api: widget.api, id: '${f['id']}')
                : PlayerScreen(api: widget.api, item: {'ratingKey': '${f['id']}', 'title': f['title'], 'type': 'movie'})));
  }

  String playText(Map f) => f['type'] == 'show' ? tr('Open the show') : tr('Play');

  /// What the card says under the title: a movie's length, a show's episodes and their length.
  String facts(Map f) {
    final show = f['type'] == 'show';
    final d = ((f['duration'] ?? 0) as num).toInt();
    return [
      if (show) tr('TV show'),
      if (show && f['episodes'] != null) tr('{n} episodes', {'n': f['episodes']}),
      if (d > 0) show ? tr('{d} per episode', {'d': fmtMs(d)}) : fmtMs(d),
      (f['genres'] as List? ?? const []).join(', '),
    ].where((s) => s.isNotEmpty).join(' · ');
  }

  Widget poster(Map f, double w) => ClipRRect(
        borderRadius: BorderRadius.circular(10),
        child: Image.network(widget.api.abs('${f['poster']}?w=${(w * 2).round()}'), width: w, height: w * 1.5, fit: BoxFit.cover, errorBuilder: (_, _, _) => SizedBox(width: w, height: w * 1.5)),
      );

  Widget _details(Map f) {
    final faint = TextStyle(color: context.faint);
    final directors = (f['directors'] as List? ?? const []).join(', ');
    final cast = [for (final c in (f['cast'] as List? ?? const [])) c as Map];
    final rating = f['rating'] as num?;
    Widget line(Widget child) => Padding(padding: const EdgeInsets.only(bottom: 10), child: child);
    return SizedBox(
      width: 480,
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        if ('${f['tagline'] ?? ''}'.isNotEmpty) line(Text('${f['tagline']}', style: faint.copyWith(fontStyle: FontStyle.italic))),
        line(Text([facts(f), if (rating != null && rating > 0) '★ ${rating.toStringAsFixed(1)}'].where((s) => s.isNotEmpty).join(' · '), style: faint)),
        if ('${f['summary'] ?? ''}'.isNotEmpty) line(Text('${f['summary']}', style: const TextStyle(height: 1.4))),
        if (directors.isNotEmpty) line(Text('${f['type'] == 'show' ? tr('Created by') : tr('Directed by')}: $directors')),
        if (cast.isNotEmpty) Text(tr('Cast'), style: const TextStyle(fontWeight: FontWeight.w600)),
        for (final c in cast) Text(['${c['name']}', '${c['role'] ?? ''}'].where((s) => s.isNotEmpty).join(' · ')),
      ]),
    );
  }

  @override
  Widget build(BuildContext context) {
    final n = night;
    return Scaffold(
      appBar: AppBar(title: Text(tr('Movie night')), actions: [
        if (n != null && n['matched'] == null)
          IconButton(
            tooltip: inviteOpen ? tr('Fold away') : tr('Invite others'),
            isSelected: inviteOpen,
            onPressed: () => setState(() => inviteOpen = !inviteOpen),
            icon: const Icon(Icons.qr_code_2),
          ),
        if (n != null) TextButton(onPressed: end, child: Text(tr('End'))),
      ]),
      body: n == null ? _setup() : _night(n),
    );
  }

  Widget _setup() {
    final label = TextStyle(color: context.faint, fontSize: 13);
    return ListView(padding: const EdgeInsets.all(16), children: [
      Text(tr('Everyone on the couch swipes through the same movies on their phone, thumbs up or down — with just a name, no account. The first movie everyone likes is the match.'),
          style: TextStyle(color: context.faint)),
      const SizedBox(height: 16),
      Text(tr('Choose from'), style: label),
      const SizedBox(height: 6),
      SegmentedButton<String>(
        showSelectedIcon: false,
        segments: [
          ButtonSegment(value: 'movie', label: Text(tr('Movies'))),
          ButtonSegment(value: 'show', label: Text(tr('Shows'))),
          ButtonSegment(value: 'both', label: Text(tr('Movies & shows'))),
        ],
        selected: {kind},
        onSelectionChanged: (v) {
          setState(() => kind = v.first);
          loadChoices();
        },
      ),
      SwitchListTile(
        contentPadding: EdgeInsets.zero,
        value: unwatched,
        onChanged: (v) {
          setState(() => unwatched = v);
          loadChoices();
        },
        title: Text(tr('Only what I have not seen yet')),
      ),
      DropdownButtonFormField<String>(
        key: ValueKey('genre$kind$unwatched$maxAge${genres.length}'),
        initialValue: genre,
        isExpanded: true,
        decoration: InputDecoration(labelText: tr('Genre')),
        onChanged: (v) => setState(() => genre = v ?? ''),
        items: [
          DropdownMenuItem(value: '', child: Text(tr('any'))),
          for (final g in genres) DropdownMenuItem(value: '${g['name']}', child: Text('${g['name']} (${g['count']})')),
        ],
      ),
      const SizedBox(height: 16),
      Text(tr('Released'), style: label),
      const SizedBox(height: 6),
      Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        for (final (name, a, b) in yearChoices)
          ChoiceChip(label: Text(name), selected: yearFrom == a && yearTo == b, onSelected: (_) => setYears(a, b)),
        for (final (c, hint) in [(from, tr('from')), (to, tr('to'))])
          SizedBox(
            width: 90,
            child: TextField(
              controller: c,
              keyboardType: TextInputType.number,
              inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(4)],
              decoration: InputDecoration(hintText: hint, isDense: true),
              onChanged: (_) {
                setState(() {});
                loadChoices();
              },
            ),
          ),
      ]),
      const SizedBox(height: 16),
      Text(tr('Age rating up to (titles without one are left out)'), style: label),
      const SizedBox(height: 6),
      Wrap(spacing: 8, runSpacing: 8, children: [
        for (final a in const [null, 0, 6, 12, 16])
          ChoiceChip(
            label: Text(a == null ? tr('any') : '$a'),
            selected: maxAge == a,
            onSelected: (_) {
              setState(() => maxAge = a);
              loadChoices();
            },
          ),
      ]),
      const SizedBox(height: 16),
      Text(kind == 'movie' ? tr('At most (minutes)') : tr('At most (minutes, a show: per episode)'), style: label),
      const SizedBox(height: 6),
      Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        ChoiceChip(label: Text(tr('any')), selected: maxMinutes == 0, onSelected: (_) => setState(() => minutes.text = '')),
        for (final m in minuteChoices) ChoiceChip(label: Text('$m'), selected: maxMinutes == m, onSelected: (_) => setState(() => minutes.text = '$m')),
        SizedBox(
          width: 90,
          child: TextField(
            controller: minutes,
            keyboardType: TextInputType.number,
            inputFormatters: [FilteringTextInputFormatter.digitsOnly],
            decoration: InputDecoration(hintText: tr('other'), isDense: true),
            onChanged: (_) => setState(() {}),
          ),
        ),
      ]),
      const SizedBox(height: 8),
      Row(children: [
        Expanded(child: Text(tr('Titles in the vote'))),
        DropdownButton<int>(
          value: count,
          onChanged: (v) => setState(() => count = v ?? 20),
          items: [for (final c in const [10, 20, 30, 40]) DropdownMenuItem(value: c, child: Text('$c'))],
        ),
      ]),
      if (choices != null) Text(tr('{n} titles to choose from', {'n': choices!['count']}), style: TextStyle(color: context.faint)),
      const SizedBox(height: 16),
      FilledButton(onPressed: busy ? null : start, child: Text(tr('Start the movie night'))),
    ]);
  }

  Widget _night(Map<String, dynamic> n) {
    final people = [for (final p in (n['people'] as List? ?? const [])) p as Map];
    final matched = n['matched'] as Map?;
    final f = next;
    return ListView(padding: const EdgeInsets.all(16), children: [
      Wrap(spacing: 6, runSpacing: 6, children: [
        for (final p in people)
          Chip(
            // Their page is closed: not waited for until they are back.
            label: Text('${p['name']} · ${p['away'] == true ? tr('away') : '${p['voted']}/${films.length}'}'),
            labelStyle: TextStyle(color: p['away'] == true ? context.faint : p['done'] == true ? context.accent : null),
          ),
      ]),
      const SizedBox(height: 12),
      if (matched == null && inviteOpen)
        Card(
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Wrap(spacing: 16, runSpacing: 12, crossAxisAlignment: WrapCrossAlignment.center, children: [
              QrImageView(data: '${n['link']}', size: 160, backgroundColor: Colors.white),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 320),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(tr('The others scan the code with their phone camera, or open the link:')),
                  const SizedBox(height: 6),
                  SelectableText('${n['link']}', style: const TextStyle(fontWeight: FontWeight.w600)),
                  Text(tr('Code: {code}', {'code': n['code']}), style: TextStyle(color: context.faint)),
                  TextButton(
                    onPressed: () async {
                      await Clipboard.setData(ClipboardData(text: '${n['link']}'));
                      if (mounted) tell(tr('Link copied'));
                    },
                    child: Text(tr('Copy the link')),
                  ),
                  TextButton(onPressed: () => setState(() => inviteOpen = false), child: Text(tr('Fold away'))),
                ]),
              ),
            ]),
          ),
        ),
      const SizedBox(height: 12),
      if (matched != null)
        Column(children: [
          Text(tr('It’s a match!'), style: TextStyle(fontSize: 28, fontWeight: FontWeight.w700, color: context.accent)),
          const SizedBox(height: 12),
          poster(matched, 220),
          const SizedBox(height: 8),
          Text('${matched['title']}${matched['year'] != null ? ' (${matched['year']})' : ''}', style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600)),
          const SizedBox(height: 12),
          FilledButton.icon(onPressed: () => play(matched), icon: Icon(matched['type'] == 'show' ? Icons.tv : Icons.play_arrow), label: Text(playText(matched))),
        ])
      else if (f != null)
        Column(children: [
          Dismissible(
            key: ValueKey('night${f['id']}'),
            onDismissed: (d) => vote(d == DismissDirection.startToEnd),
            // Always the same height (one line of title and facts, four of summary), so that the buttons
            // below stay where they are from one title to the next.
            child: Column(children: [
              poster(f, 240),
              const SizedBox(height: 8),
              Text('${f['title']}${f['year'] != null ? ' (${f['year']})' : ''}',
                  style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600), textAlign: TextAlign.center, maxLines: 1, overflow: TextOverflow.ellipsis),
              Text(facts(f), style: TextStyle(color: context.faint), maxLines: 1, overflow: TextOverflow.ellipsis),
              const SizedBox(height: 6),
              SizedBox(
                height: 4 * 14 * 1.4,
                width: 480,
                child: Text('${f['summary'] ?? ''}',
                    maxLines: 4, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center, style: const TextStyle(fontSize: 14, height: 1.4)),
              ),
            ]),
          ),
          const SizedBox(height: 12),
          Row(mainAxisAlignment: MainAxisAlignment.center, children: [
            IconButton.outlined(tooltip: tr('Back'), onPressed: last.isEmpty ? null : back, icon: const Icon(Icons.undo)),
            const SizedBox(width: 12),
            IconButton.filledTonal(iconSize: 32, tooltip: tr('Not today'), onPressed: () => vote(false), icon: const Icon(Icons.thumb_down_outlined)),
            SizedBox(width: 72, child: Text('${votes.length + 1} / ${films.length}', style: TextStyle(color: context.faint), textAlign: TextAlign.center)),
            IconButton.filled(iconSize: 32, tooltip: tr('Yes, gladly'), onPressed: () => vote(true), icon: const Icon(Icons.thumb_up_outlined)),
            const SizedBox(width: 12),
            IconButton.outlined(tooltip: tr('Skip'), onPressed: skip, icon: const Icon(Icons.skip_next)),
          ]),
          // Below the buttons, so that they stay where they are when it opens.
          TextButton.icon(
            onPressed: () => setState(() => more = !more),
            icon: Icon(more ? Icons.expand_less : Icons.expand_more),
            label: Text(more ? tr('Less') : tr('More')),
          ),
          if (more) _details(f),
        ])
      else if (n['done'] == true)
        Column(children: [
          Text(tr('No movie everyone likes'), style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600)),
          if ((n['top'] as List? ?? const []).isNotEmpty) Padding(padding: const EdgeInsets.only(top: 6), child: Text(tr('The most liked:'), style: TextStyle(color: context.faint))),
          for (final t in (n['top'] as List? ?? const []))
            ListTile(
              title: Text('${(t as Map)['title']}'),
              subtitle: Text(tr('{n} 👍', {'n': t['likes'] ?? 0})),
              trailing: IconButton(tooltip: playText(t), onPressed: () => play(t), icon: Icon(t['type'] == 'show' ? Icons.tv : Icons.play_arrow)),
            ),
        ])
      else
        Column(children: [
          Text(tr('You are through!'), style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600)),
          Text(tr('Waiting for the others…'), style: TextStyle(color: context.faint)),
          if (last.isNotEmpty) TextButton.icon(onPressed: back, icon: const Icon(Icons.undo), label: Text(tr('Back'))),
        ]),
    ]);
  }
}
