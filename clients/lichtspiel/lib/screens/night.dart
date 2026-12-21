import 'dart:async';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import '../api.dart';
import '../i18n.dart';
import '../theme.dart';
import 'detail.dart' show fmtMs;
import 'player.dart';

/// Movie night, as in the web apps: this device's person chooses the movies and starts it; the others on the
/// couch scan the QR code (or open the link) and take part in their browser with just a name, no account.
/// Everyone swipes through the same movies; the first one all like is the match, and it plays here.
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
  // The choices of a new night.
  bool unwatched = true;
  int count = 20;
  int maxMinutes = 0;
  final genre = TextEditingController();

  @override
  void dispose() {
    timer?.cancel();
    genre.dispose();
    super.dispose();
  }

  void tell(Object e) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(e is ApiError ? tr(e.message) : '$e')));

  Future<void> start() async {
    setState(() => busy = true);
    try {
      final r = Map<String, dynamic>.from(await widget.api.post('/api/night', {
        'unwatched': unwatched,
        'genre': genre.text.trim(),
        'count': count,
        if (maxMinutes > 0) 'max_minutes': maxMinutes,
      }));
      key = '${r['key'] ?? ''}';
      setState(() => night = r);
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
      final r = await widget.api.get('/api/night/${n['code']}?key=$key');
      if (mounted) setState(() => night = Map<String, dynamic>.from(r));
    } catch (_) {}
  }

  List<Map<String, dynamic>> get films => [for (final f in (night?['films'] as List? ?? const [])) Map<String, dynamic>.from(f as Map)];
  Map get votes => ((night?['me'] as Map?)?['votes'] as Map?) ?? const {};
  Map<String, dynamic>? get next => films.where((f) => !votes.containsKey('${f['id']}')).firstOrNull;

  Future<void> vote(bool like) async {
    final f = next, n = night;
    if (f == null || n == null) return;
    setState(() => ((n['me'] as Map)['votes'] as Map)['${f['id']}'] = like);
    try {
      final r = await widget.api.post('/api/night/${n['code']}/vote', {'key': key, 'id': '${f['id']}', 'like': like});
      if (mounted) setState(() => night = Map<String, dynamic>.from(r));
    } catch (e) {
      tell(e);
    }
  }

  Future<void> end() async {
    timer?.cancel();
    final n = night;
    if (n != null) {
      try {
        await widget.api.delete('/api/night/${n['code']}');
      } catch (_) {}
    }
    if (mounted) setState(() => night = null);
  }

  void play(Map f) {
    Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: {'ratingKey': '${f['id']}', 'title': f['title'], 'type': 'movie'})));
  }

  Widget poster(Map f, double w) => ClipRRect(
        borderRadius: BorderRadius.circular(10),
        child: Image.network(widget.api.abs('${f['poster']}?w=${(w * 2).round()}'), width: w, height: w * 1.5, fit: BoxFit.cover, errorBuilder: (_, _, _) => SizedBox(width: w, height: w * 1.5)),
      );

  @override
  Widget build(BuildContext context) {
    final n = night;
    return Scaffold(
      appBar: AppBar(title: Text(tr('Movie night')), actions: [
        if (n != null) TextButton(onPressed: end, child: Text(tr('End'))),
      ]),
      body: n == null ? _setup() : _night(n),
    );
  }

  Widget _setup() => ListView(padding: const EdgeInsets.all(16), children: [
        Text(tr('Everyone on the couch swipes through the same movies on their phone, thumbs up or down — with just a name, no account. The first movie everyone likes is the match.'),
            style: TextStyle(color: context.faint)),
        const SizedBox(height: 12),
        SwitchListTile(contentPadding: EdgeInsets.zero, value: unwatched, onChanged: (v) => setState(() => unwatched = v), title: Text(tr('Only movies I have not seen'))),
        TextField(controller: genre, decoration: InputDecoration(labelText: tr('Genre'), hintText: tr('any'))),
        const SizedBox(height: 12),
        Row(children: [
          Expanded(child: Text(tr('At most (minutes)'))),
          DropdownButton<int>(
            value: maxMinutes,
            onChanged: (v) => setState(() => maxMinutes = v ?? 0),
            items: [for (final m in const [0, 90, 105, 120, 150]) DropdownMenuItem(value: m, child: Text(m == 0 ? tr('any') : '$m'))],
          ),
        ]),
        Row(children: [
          Expanded(child: Text(tr('Movies'))),
          DropdownButton<int>(
            value: count,
            onChanged: (v) => setState(() => count = v ?? 20),
            items: [for (final c in const [10, 20, 30, 40]) DropdownMenuItem(value: c, child: Text('$c'))],
          ),
        ]),
        const SizedBox(height: 16),
        FilledButton(onPressed: busy ? null : start, child: Text(tr('Start the movie night'))),
      ]);

  Widget _night(Map<String, dynamic> n) {
    final people = [for (final p in (n['people'] as List? ?? const [])) p as Map];
    final matched = n['matched'] as Map?;
    final f = next;
    return ListView(padding: const EdgeInsets.all(16), children: [
      Wrap(spacing: 6, runSpacing: 6, children: [
        for (final p in people)
          Chip(
            label: Text('${p['name']} · ${p['voted']}/${films.length}'),
            labelStyle: TextStyle(color: p['done'] == true ? context.accent : null),
          ),
      ]),
      const SizedBox(height: 12),
      if (matched == null)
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
          FilledButton.icon(onPressed: () => play(matched), icon: const Icon(Icons.play_arrow), label: Text(tr('Play'))),
        ])
      else if (f != null)
        Column(children: [
          Dismissible(
            key: ValueKey('night${f['id']}'),
            onDismissed: (d) => vote(d == DismissDirection.startToEnd),
            child: Column(children: [
              poster(f, 240),
              const SizedBox(height: 8),
              Text('${f['title']}${f['year'] != null ? ' (${f['year']})' : ''}', style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600), textAlign: TextAlign.center),
              Text([fmtMs(((f['duration'] ?? 0) as num).toInt()), (f['genres'] as List? ?? const []).join(', ')].where((s) => s.isNotEmpty).join(' · '), style: TextStyle(color: context.faint)),
              const SizedBox(height: 6),
              Text('${f['summary'] ?? ''}', maxLines: 4, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center),
            ]),
          ),
          const SizedBox(height: 12),
          Row(mainAxisAlignment: MainAxisAlignment.center, children: [
            IconButton.filledTonal(iconSize: 32, tooltip: tr('Not today'), onPressed: () => vote(false), icon: const Icon(Icons.thumb_down_outlined)),
            Padding(padding: const EdgeInsets.symmetric(horizontal: 24), child: Text('${votes.length + 1} / ${films.length}', style: TextStyle(color: context.faint))),
            IconButton.filled(iconSize: 32, tooltip: tr('Yes, gladly'), onPressed: () => vote(true), icon: const Icon(Icons.thumb_up_outlined)),
          ]),
        ])
      else if (n['done'] == true)
        Column(children: [
          Text(tr('No movie everyone likes'), style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600)),
          if ((n['top'] as List? ?? const []).isNotEmpty) Padding(padding: const EdgeInsets.only(top: 6), child: Text(tr('The most liked:'), style: TextStyle(color: context.faint))),
          for (final t in (n['top'] as List? ?? const []))
            ListTile(
              title: Text('${(t as Map)['title']}'),
              subtitle: Text(tr('{n} 👍', {'n': t['likes'] ?? 0})),
              trailing: IconButton(tooltip: tr('Play'), onPressed: () => play(t), icon: const Icon(Icons.play_arrow)),
            ),
        ])
      else
        Column(children: [
          Text(tr('You are through!'), style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600)),
          Text(tr('Waiting for the others…'), style: TextStyle(color: context.faint)),
        ]),
    ]);
  }
}
