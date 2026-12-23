import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../languages.dart';
import '../theme.dart';
import 'dashboard.dart' show fmtBytes;

/// Admin: the movies and episodes that are in a library more than once (GET /api/duplicates), their copies
/// side by side with what their files have, the best one marked. "Keep this one" deletes the other copies'
/// files; their watched state, ratings and playlist places go to the one kept. "Keep them all": they are no
/// duplicates. [section] for one library (from its buttons under Libraries).
class DuplicatesScreen extends StatefulWidget {
  final Api api;
  final String? section;
  final String? sectionTitle;
  const DuplicatesScreen({super.key, required this.api, this.section, this.sectionTitle});
  @override
  State<DuplicatesScreen> createState() => _DuplicatesScreenState();
}

const _res = {'4k': '4K', '1080': '1080p', '720': '720p', '480': '480p', 'sd': 'SD'};
String _channels(dynamic n) => const {1: 'Mono', 2: 'Stereo', 3: '2.1', 6: '5.1', 7: '6.1', 8: '7.1'}[n] ?? (n == null ? '' : tr('{n} channels', {'n': n}));

/// "4K · Dolby Vision · 10-bit · HEVC".
String pictureOf(Map c) => [
      _res['${c['resolution'] ?? ''}'] ?? '${c['resolution'] ?? ''}',
      '${c['hdr'] ?? ''}',
      if (((c['bitDepth'] ?? 0) as num) > 8) tr('{n}-bit', {'n': c['bitDepth']}),
      '${c['videoCodec'] ?? ''}'.toUpperCase(),
    ].where((s) => s.isNotEmpty).join(' · ');

/// Every sound track on a line of its own: "Deutsch · AC3 · 5.1".
String soundOf(Map c) => ((c['audio'] as List?) ?? const []).whereType<Map>().map((a) => [
      langName('${a['language'] ?? ''}'),
      '${a['codec'] ?? ''}'.toUpperCase(),
      _channels(a['channels']),
      if (a['atmos'] == true) 'Atmos',
    ].where((s) => s.isNotEmpty).join(' · ')).join('\n');

class _DuplicatesScreenState extends State<DuplicatesScreen> {
  List<Map<String, dynamic>>? groups;
  String? error;
  bool busy = false;
  String progress = '';

  Api get api => widget.api;

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> load() async {
    try {
      final r = await api.get('/api/duplicates${widget.section == null ? '' : '?section=${widget.section}'}');
      final g = ((r?['groups'] as List?) ?? const []).whereType<Map>().map((e) => Map<String, dynamic>.from(e)).toList();
      if (mounted) setState(() { groups = g; error = null; });
    } catch (e) {
      if (mounted) setState(() { groups = []; error = '$e'; });
    }
  }

  void say(String s) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(s)));

  List<Map> copiesOf(Map g) => ((g['copies'] as List?) ?? const []).whereType<Map>().toList();
  List<Map> othersOf(Map g, Map keep) => copiesOf(g).where((c) => c['id'] != keep['id']).toList();
  bool blocked(Map g, Map keep) => othersOf(g, keep).any((c) => c['sharedFile'] == true);
  Map bestOf(Map g) => copiesOf(g).firstWhere((c) => c['best'] == true, orElse: () => copiesOf(g).first);

  String what(Map g) => g['episode'] != null
      ? [tr('S{n}', {'n': g['season'] ?? 0}) + tr('E{n}', {'n': g['episode']}), if ('${g['episodeTitle'] ?? ''}'.isNotEmpty) '${g['episodeTitle']}'].join(' · ')
      : '${g['year'] ?? ''}';

  Future<void> keepOne(Map g, Map keep) async {
    final others = othersOf(g, keep);
    final ok = await showDialog<bool>(
      context: context,
      builder: (d) => AlertDialog(
        title: Text(tr('Keep this copy and delete the others?')),
        content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(tr('These files are deleted from disk. Watched state, ratings and playlist places go to the copy kept.')),
          const SizedBox(height: 10),
          for (final c in others) Padding(padding: const EdgeInsets.only(top: 4), child: SelectableText('${c['path']}', style: TextStyle(color: context.dim, fontSize: 13))),
        ]),
        actions: [
          TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: context.bad), onPressed: () => Navigator.pop(d, true), child: Text(tr('Delete {n}', {'n': others.length}))),
        ],
      ),
    );
    if (ok != true) return;
    setState(() => busy = true);
    try {
      await api.post('/api/duplicates/resolve', {'keep': keep['id'], 'remove': [for (final c in others) c['id']]});
      say(tr('Kept one copy of “{title}”, deleted {n}', {'title': g['title'], 'n': others.length}));
    } catch (e) {
      say('$e');
    }
    if (mounted) setState(() => busy = false);
    await load();
  }

  Future<void> keepAll(Map g) async {
    try {
      await api.post('/api/duplicates/keep', {'ids': [for (final c in copiesOf(g)) c['id']]});
      say(tr('“{title}” is no longer shown here', {'title': g['title']}));
    } catch (e) {
      say('$e');
    }
    await load();
  }

  Future<void> keepBest() async {
    final doable = (groups ?? const []).where((g) => !blocked(g, bestOf(g))).toList();
    final files = doable.fold<int>(0, (n, g) => n + copiesOf(g).length - 1);
    final ok = await showDialog<bool>(
      context: context,
      builder: (d) => AlertDialog(
        title: Text(tr('Keep the best everywhere')),
        content: Text(tr('In {g} titles the best copy is kept and {n} files are deleted from disk. Watched state, ratings and playlist places go to the copies kept.', {'g': doable.length, 'n': files})),
        actions: [
          TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))),
          FilledButton(style: FilledButton.styleFrom(backgroundColor: context.bad), onPressed: () => Navigator.pop(d, true), child: Text(tr('Delete {n}', {'n': files}))),
        ],
      ),
    );
    if (ok != true) return;
    setState(() => busy = true);
    var done = 0, failed = 0;
    for (final g in doable) {
      if (mounted) setState(() => progress = tr('Cleaning up {a} of {b}…', {'a': done + failed + 1, 'b': doable.length}));
      final keep = bestOf(g);
      try {
        await api.post('/api/duplicates/resolve', {'keep': keep['id'], 'remove': [for (final c in othersOf(g, keep)) c['id']]});
        done++;
      } catch (_) {
        failed++;
      }
    }
    if (!mounted) return;
    setState(() { busy = false; progress = ''; });
    say(failed > 0 ? tr('{n} cleaned up, {m} could not be', {'n': done, 'm': failed}) : tr('{n} cleaned up', {'n': done}));
    await load();
  }

  Widget fact(String label, String value) => Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(label, style: TextStyle(color: context.faint, fontSize: 12)),
          Text(value.isEmpty ? '–' : value),
        ]),
      );

  Widget copyCard(Map g, Map c, int i) {
    final best = c['best'] == true;
    final subs = ((c['subtitles'] as List?) ?? const []).map((l) => l == '?' ? tr('unknown') : langName('$l')).join(', ');
    final bitrate = ((c['bitrate'] ?? 0) as num);
    final people = [
      ((c['watchedBy'] ?? 0) as num) > 0 ? tr('watched by {n}', {'n': c['watchedBy']}) : tr('not watched'),
      if (((c['playlists'] ?? 0) as num) > 0) tr('in {n} playlists', {'n': c['playlists']}),
    ].join(' · ');
    final path = '${c['path'] ?? ''}';
    return Container(
      width: 260,
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: best ? context.accent.withValues(alpha: .09) : null,
        border: Border.all(color: best ? context.accent : context.hair2),
        borderRadius: BorderRadius.circular(10),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Text(tr('Copy {n}', {'n': i + 1}), style: const TextStyle(fontWeight: FontWeight.w600)),
          if (best) ...[
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 1),
              decoration: BoxDecoration(color: context.accent, borderRadius: BorderRadius.circular(99)),
              child: Text(tr('Best'), style: TextStyle(color: context.onAccent, fontSize: 11, fontWeight: FontWeight.w700)),
            ),
          ],
        ]),
        const SizedBox(height: 8),
        fact(tr('Picture'), pictureOf(c) + (c['probed'] == false ? '\n${tr('not analyzed yet')}' : '')),
        fact(tr('Sound'), soundOf(c)),
        fact(tr('Subtitles'), subs),
        fact(tr('Size'), [fmtBytes((c['size'] ?? 0) as num), if (bitrate > 0) tr('{n} Mbit/s', {'n': (bitrate / 1000).toStringAsFixed(1)})].join(' · ')),
        fact(tr('File'), [path.split(RegExp(r'[\\/]')).last, if (c['versionOf'] != null) tr('merged version')].join('\n')),
        fact(tr('Folder'), path.contains(RegExp(r'[\\/]')) ? path.substring(0, path.lastIndexOf(RegExp(r'[\\/]'))) : '–'),
        fact(tr('Watched'), people),
        const SizedBox(height: 4),
        Tooltip(
          message: blocked(g, c) ? tr('Another copy shares its file with other episodes; delete it from its own page') : '',
          child: best
              ? FilledButton(onPressed: busy || blocked(g, c) ? null : () => keepOne(g, c), child: Text(tr('Keep this one')))
              : OutlinedButton(onPressed: busy || blocked(g, c) ? null : () => keepOne(g, c), child: Text(tr('Keep this one'))),
        ),
      ]),
    );
  }

  Widget groupCard(Map g) {
    final copies = copiesOf(g);
    final sub = [what(g), tr('{n} copies', {'n': copies.length})].where((s) => s.isNotEmpty).join(' · ');
    return Card(
      margin: const EdgeInsets.only(bottom: 14),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Row(children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(6),
              child: SizedBox(width: 40, height: 60, child: Image.network(api.img('${g['thumb']}'), headers: api.auth, fit: BoxFit.cover, cacheWidth: 100, errorBuilder: (_, _, _) => Container(color: context.hair))),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text('${g['title']}', style: Theme.of(context).textTheme.titleMedium),
                Text(sub, style: TextStyle(color: context.dim)),
              ]),
            ),
            Tooltip(
              message: tr('They are no duplicates (another cut, 3D …): leave them as they are and no longer show them here'),
              child: TextButton(onPressed: busy ? null : () => keepAll(g), child: Text(tr('Keep them all'))),
            ),
          ]),
          const SizedBox(height: 12),
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              for (var i = 0; i < copies.length; i++) Padding(padding: const EdgeInsets.only(right: 10), child: copyCard(g, copies[i], i)),
            ]),
          ),
        ]),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final g = groups;
    final doable = (g ?? const []).where((x) => !blocked(x, bestOf(x))).length;
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.sectionTitle == null ? tr('Duplicates') : '${tr('Duplicates')} · ${widget.sectionTitle}'),
        actions: [
          if (doable > 1) TextButton(onPressed: busy ? null : keepBest, child: Text(tr('Keep the best everywhere'))),
        ],
      ),
      body: g == null
          ? const Center(child: CircularProgressIndicator())
          : RefreshIndicator(
              onRefresh: load,
              child: ListView(padding: const EdgeInsets.all(16), children: [
                Text(tr('Movies and episodes that are in a library more than once, their copies side by side. “Keep this one” deletes the other files; their watched state, ratings and playlist places go to the copy kept.'), style: TextStyle(color: context.dim)),
                const SizedBox(height: 14),
                if (progress.isNotEmpty) Padding(padding: const EdgeInsets.only(bottom: 10), child: Text(progress, style: TextStyle(color: context.dim))),
                if (error != null) Text(error!, style: TextStyle(color: context.bad)),
                if (error == null && g.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Center(child: Text(tr('No duplicates.'), style: TextStyle(color: context.dim)))),
                for (final x in g) groupCard(x),
              ]),
            ),
    );
  }
}
