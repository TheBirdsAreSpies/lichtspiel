import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../offline.dart';
import '../theme.dart';
import 'detail.dart' show fmtSize;
import 'downloads.dart' show dlQualities, DownloadRights;
import 'player.dart';

/// "Für unterwegs…" on a show's page: how many of its next unwatched episodes stay on this device, and in
/// which quality (or no longer).
Future<void> keepOfflineDialog(BuildContext context, Api api, Map<String, dynamic> show) async {
  final store = Offline.of(api);
  await store.load();
  if (!context.mounted) return;
  final id = '${show['ratingKey'] ?? show['id']}';
  final had = store.shows[id] as Map?;
  var count = ((had?['count'] ?? 3) as num).toInt();
  var quality = '${had?['quality'] ?? (DownloadRights.convert ? '720p-3' : 'original')}';
  final go = await showDialog<String>(
    context: context,
    builder: (d) => StatefulBuilder(
      builder: (d, set) => AlertDialog(
        title: Text(tr('“{title}” on the go', {'title': '${show['title']}'})),
        content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(tr('The next unwatched episodes stay on this device, to watch without a connection. Watched ones are deleted, the next ones come over Wi-Fi.'), style: TextStyle(color: context.faint)),
          const SizedBox(height: 12),
          Text(tr('Episodes')),
          DropdownButton<int>(
            value: count,
            isExpanded: true,
            onChanged: (v) => set(() => count = v ?? 3),
            items: [for (final n in const [1, 2, 3, 5, 10]) DropdownMenuItem(value: n, child: Text(tr('The next {n}', {'n': n})))],
          ),
          const SizedBox(height: 8),
          Text(tr('Quality')),
          DropdownButton<String>(
            value: quality,
            isExpanded: true,
            onChanged: (v) => set(() => quality = v ?? 'original'),
            items: [for (final e in dlQualities.entries) DropdownMenuItem(value: e.key, enabled: e.key == 'original' || DownloadRights.convert, child: Text(e.value))],
          ),
        ]),
        actions: [
          if (had != null) TextButton(onPressed: () => Navigator.pop(d, 'forget'), child: Text(tr('No longer keep'), style: TextStyle(color: d.bad))),
          TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Cancel'))),
          FilledButton(onPressed: () => Navigator.pop(d, 'keep'), child: Text(tr('Keep'))),
        ],
      ),
    ),
  );
  if (go == 'forget') await store.forget(id);
  if (go == 'keep') await store.keep(show, count, quality);
  if (go != null && context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(
      content: Text(go == 'keep' ? tr('Kept on the go: the episodes are loaded over Wi-Fi.') : tr('The episodes on this device were deleted.')),
      action: go == 'keep' ? SnackBarAction(label: tr('Open'), onPressed: () => Navigator.push(context, MaterialPageRoute(builder: (_) => OfflineScreen(api: api)))) : null,
    ));
  }
}

/// "Unterwegs": the shows kept on this device, their episodes (played from the device), and how the sync stands.
class OfflineScreen extends StatefulWidget {
  final Api api;
  const OfflineScreen({super.key, required this.api});
  @override
  State<OfflineScreen> createState() => _OfflineScreenState();
}

class _OfflineScreenState extends State<OfflineScreen> {
  late final store = Offline.of(widget.api);

  @override
  void initState() {
    super.initState();
    store.load();
  }

  void play(List<Map<String, dynamic>> eps, int i) {
    Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: widget.api, item: eps[i], queue: eps.sublist(i + 1))));
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: store,
      builder: (context, _) {
        final shows = store.shows.entries.toList()..sort((a, b) => '${(a.value as Map)['title']}'.compareTo('${(b.value as Map)['title']}'));
        return Scaffold(
          appBar: AppBar(title: Text(tr('On the go')), actions: [
            IconButton(tooltip: tr('Check now'), onPressed: store.syncing ? null : store.sync, icon: const Icon(Icons.sync)),
          ]),
          body: ListView(padding: const EdgeInsets.all(16), children: [
            Text(tr('On a show’s page, “On the go…” keeps its next unwatched episodes on this device. They play without a connection; what you watch is passed on to the server later.'),
                style: TextStyle(color: context.faint)),
            const SizedBox(height: 8),
            Row(children: [
              if (store.syncing) const Padding(padding: EdgeInsets.only(right: 8), child: SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2))),
              Expanded(child: Text([if (store.status.isNotEmpty) store.status, if (store.size > 0) tr('{size} on this device', {'size': fmtSize(store.size)})].join(' · '))),
            ]),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              value: store.mobile,
              onChanged: store.setMobile,
              title: Text(tr('Also over mobile data')),
            ),
            if (!store.enabled && !store.isEmpty)
              Padding(padding: const EdgeInsets.only(bottom: 8), child: Text(tr('New episodes are not loaded right now (no connection, or switched off on the server).'), style: TextStyle(color: context.faint))),
            if (shows.isEmpty) Padding(padding: const EdgeInsets.all(32), child: Center(child: Text(tr('Nothing kept on this device yet.')))),
            for (final s in shows) ..._show(s.key, Map<String, dynamic>.from(s.value as Map)),
          ]),
        );
      },
    );
  }

  List<Widget> _show(String id, Map<String, dynamic> conf) {
    final eps = store.episodes(id);
    return [
      const SizedBox(height: 12),
      Row(children: [
        Expanded(child: Text('${conf['title']}', style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w600))),
        TextButton(
          onPressed: () => keepOfflineDialog(context, widget.api, {...conf, 'ratingKey': id}),
          child: Text(tr('{n} of the next {count}', {'n': eps.length, 'count': conf['count'] ?? 3})),
        ),
      ]),
      if (eps.isEmpty) Text(tr('No episode here yet.'), style: TextStyle(color: context.faint)),
      for (var i = 0; i < eps.length; i++)
        ListTile(
          contentPadding: EdgeInsets.zero,
          leading: store.thumbFor('${eps[i]['ratingKey']}') != null
              ? ClipRRect(borderRadius: BorderRadius.circular(4), child: Image.file(store.thumbFor('${eps[i]['ratingKey']}')!, width: 40, height: 60, fit: BoxFit.cover, cacheWidth: 100))
              : const Icon(Icons.movie_outlined),
          title: Text('S${eps[i]['parentIndex'] ?? 0}E${eps[i]['index'] ?? 0} · ${eps[i]['title']}', maxLines: 2, overflow: TextOverflow.ellipsis),
          subtitle: Text([dlQualities['${eps[i]['quality']}'] ?? '${eps[i]['quality']}', fmtSize((eps[i]['size'] ?? 0) as num)].join(' · '), style: TextStyle(color: context.faint, fontSize: 12)),
          trailing: const Icon(Icons.play_arrow),
          onTap: () => play(eps, i),
        ),
    ];
  }
}
