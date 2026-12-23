import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../screens/downloads.dart';
import '../screens/edit.dart';
import '../screens/player.dart';
import '../screens/playlists.dart';
import '../theme.dart';
import 'poster.dart';
import 'states.dart';

/// Several titles chosen on a page (a library, the start page) with the circle on their posters, and the bar at
/// the bottom that acts on them ([selectionBar], for the Scaffold's bottomNavigationBar).
mixin Picking<T extends StatefulWidget> on State<T> {
  Api get api;

  /// The page's titles, in order, each once.
  Iterable<Map<String, dynamic>> get items;

  /// What "Select all" takes.
  Iterable<Map<String, dynamic>> get toPickAll => items;

  /// The page anew.
  Future<void> reload();

  final picked = <String>{}; // their ids

  static String idOf(Map<String, dynamic> i) => '${i['ratingKey'] ?? i['id']}';
  List<Map<String, dynamic>> get chosen => [for (final i in items) if (picked.contains(idOf(i))) i];

  void say(String m) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m)));
  }

  void toggle(Map<String, dynamic> i) => setState(() {
        final id = idOf(i);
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
        out.addAll(await api.allLeaves(idOf(i)));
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
      await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: list.first, queue: list.sublist(1))));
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
      final at = items.where((i) => idOf(i) == id).firstOrNull;
      if (at != null) at.addAll(await api.item(id));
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
    final wasOn = [for (final i in list) if (seen(i)) idOf(i)], wasOff = [for (final i in list) if (!seen(i)) idOf(i)];
    return doChosen((ids) => api.setWatchedAll(ids, on), on ? tr('Marked as watched') : tr('Marked as unwatched'), undo: partial ? null : () async {
      if (wasOn.isNotEmpty) await api.setWatchedAll(wasOn, true);
      if (wasOff.isNotEmpty) await api.setWatchedAll(wasOff, false);
    });
  }

  /// Several movies (or episodes) become one title with several versions; the chosen main one stays visible.
  Future<void> mergeChosen() async {
    final list = chosen;
    if (list.length < 2) return;
    var main = idOf(list.first);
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
                  leading: Icon(main == idOf(i) ? Icons.radio_button_checked : Icons.radio_button_off),
                  title: Text(name(i), maxLines: 1, overflow: TextOverflow.ellipsis),
                  onTap: () => set(() => main = idOf(i)),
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
    final ids = [main, for (final i in list) if (idOf(i) != main) idOf(i)];
    try {
      await api.post('/api/merge', {'ids': ids});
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
              final added = [for (final i in chosen) if (i['watchlist'] != true) idOf(i)];
              doChosen((ids) => api.setWatchlistAll(ids, true), tr('Added to the watchlist'), undo: added.isEmpty ? null : () => api.setWatchlistAll(added, false));
            },
            child: Text(tr('+ Watchlist')),
          ),
          TextButton(onPressed: () => markChosen(true), child: Text(tr('Watched'))),
          TextButton(onPressed: () => markChosen(false), child: Text(tr('Unwatched'))),
          TextButton(onPressed: () => addToPlaylistDialog(context, api, picked.first, ids: picked.toList()), child: Text(tr('Add to playlist'))),
          if (admin && one) TextButton(onPressed: () async {
            final Map<String, dynamic> it;
            try {
              it = await api.item(picked.first);
            } catch (e) {
              return say(errorText(e));
            }
            if (!mounted) return;
            await editDetailsDialog(context, api, it);
            await doChosen((_) async {}, tr('Saved'), keep: true);
          }, child: Text(tr('Edit'))),
          PopupMenuButton<String>(
            tooltip: tr('More'),
            onSelected: (v) {
              switch (v) {
                case 'shuffle':
                  playChosen(shuffle: true);
                case 'refresh':
                  doChosen((ids) async { for (final id in ids) { await api.post('/library/metadata/$id/refresh'); } }, tr('Downloading details'), keep: true);
                case 'analyze':
                  doChosen((ids) async { for (final id in ids) { await api.post('/library/metadata/$id/analyze'); } }, tr('Being analysed'), keep: true);
                case 'download':
                  downloadDialog(context, api, chosen);
                case 'merge':
                  mergeChosen();
                case 'all':
                  setState(() => picked.addAll(toPickAll.map(idOf)));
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
}
