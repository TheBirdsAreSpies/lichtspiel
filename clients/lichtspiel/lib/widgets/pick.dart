import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import '../api.dart';
import '../screens/home.dart' show openItem;
import '../screens/player.dart';
import '../theme.dart';
import 'bar.dart';
import 'poster.dart';
import 'states.dart';
import 'versions.dart';
import '../i18n.dart';

/// "1 h 5 min", "25 min", like the web app.
String minutesText(num ms) {
  final m = (ms / 60000).round();
  if (m < 1) return '${(ms / 1000).round().clamp(1, 59)} s';
  return m >= 60 ? '${m ~/ 60} h ${m % 60} min' : '$m min';
}

/// Plays [it]; a show or season plays its next episode: one begun and not finished, else the first not
/// watched, else the first.
Future<void> playNext(BuildContext context, Api api, Map<String, dynamic> it) async {
  Map<String, dynamic> e = it;
  if (it['type'] == 'show' || it['type'] == 'season') {
    final List<Map<String, dynamic>> leaves;
    try {
      leaves = await api.allLeaves('${it['ratingKey']}');
    } catch (err) {
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(err))));
      return;
    }
    if (leaves.isEmpty) return;
    num n(Map x, String k) => (x[k] ?? 0) as num;
    e = leaves.firstWhere((x) => n(x, 'viewOffset') > 0 && n(x, 'viewCount') == 0, orElse: () => leaves.firstWhere((x) => n(x, 'viewCount') == 0, orElse: () => leaves.first));
  }
  if (!context.mounted) return;
  final chosen = await chooseVersion(context, e);
  if (chosen != null && context.mounted) await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: chosen)));
}

/// The dice of a library: the title picked at random, with its description, to play, to open, or to throw again.
Future<void> randomDialog(BuildContext context, Api api, Map<String, dynamic> it, VoidCallback again) {
  const playable = {'movie', 'episode', 'track', 'clip'};
  final type = '${it['type']}';
  final name = type == 'episode' ? '${it['grandparentTitle']} · ${it['title']}' : type == 'season' ? '${it['parentTitle']} · ${it['title']}' : '${it['title']}';
  final dur = ((it['duration'] ?? 0) as num), leaves = ((it['leafCount'] ?? 0) as num).toInt();
  final off = ((it['viewOffset'] ?? 0) as num);
  final genres = [for (final g in (it['genres'] as List? ?? const [])) '$g'].take(3);
  final facts = [
    if (it['year'] != null) '${it['year']}',
    if (type == 'show') tr('{leaves} episodes', {'leaves': leaves}) else if (dur > 0) minutesText(dur),
    ...genres,
  ].join(' · ');
  final canPlay = it['missing'] != true && (playable.contains(type) || ((type == 'show' || type == 'season') && leaves > 0));
  return showDialog<void>(
    context: context,
    builder: (ctx) {
      final narrow = isNarrow(ctx);
      final text = Column(crossAxisAlignment: narrow ? CrossAxisAlignment.center : CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        Text(name, style: Theme.of(ctx).textTheme.titleMedium, textAlign: narrow ? TextAlign.center : TextAlign.start),
        if (facts.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(facts, style: TextStyle(color: ctx.dim))),
        if ('${it['summary'] ?? ''}'.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 10), child: Text('${it['summary']}', maxLines: 7, overflow: TextOverflow.ellipsis)),
      ]);
      void open() {
        Navigator.pop(ctx);
        openItem(context, api, it);
      }

      final poster = Poster(api: api, item: it, width: 130, onTap: open);
      return AlertDialog(
        title: Text(tr('Picked at random')),
        content: SizedBox(
          width: 520,
          child: SingleChildScrollView(
            child: narrow
                ? Column(mainAxisSize: MainAxisSize.min, children: [poster, const SizedBox(height: 12), text])
                : Row(crossAxisAlignment: CrossAxisAlignment.start, children: [poster, const SizedBox(width: 18), Expanded(child: text)]),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('Close'))),
          TextButton(
            onPressed: () {
              Navigator.pop(ctx);
              again();
            },
            child: Text(tr('🎲 Once more')),
          ),
          TextButton(onPressed: open, child: Text(tr('More info'))),
          if (canPlay)
            FilledButton.icon(
              onPressed: () {
                Navigator.pop(ctx);
                playNext(context, api, it);
              },
              icon: const Icon(Icons.play_arrow),
              label: Text(type == 'show' || type == 'season' ? tr('Next episode') : off >= 1000 ? tr('Resume') : tr('Play')),
            ),
        ],
      );
    },
  );
}

const shortTimes = [20, 30, 45, 60, 90];

/// Under a poster of "Etwas Kurzes": how long it takes (an episode keeps its number).
String shortCaption(Map<String, dynamic> it) {
  final dur = (it['duration'] ?? 0) as num, off = (it['viewOffset'] ?? 0) as num;
  final time = off > 0 ? tr('{minutesText} left', {'minutesText': minutesText(dur - off)}) : minutesText(dur);
  return it['type'] == 'episode' ? 'S${it['parentIndex'] ?? '?'}E${it['index'] ?? '?'} · $time' : time;
}

/// "Etwas Kurzes": how much time there is, and what fits into it from what you are watching (a title begun
/// counts with the time left) and from your watchlist. With [playlist] (its id and name) what fits comes from
/// it instead: not watched yet, in random order; with [library] (its key, name and type) the same from that
/// library (a show library: its episodes), within [where] (the library's filters, as it asks for its list).
Future<void> shortDialog(BuildContext context, Api api, {({String id, String name})? playlist, ({String id, String name, String type})? library, Map<String, String> where = const {}}) async {
  final prefs = await SharedPreferences.getInstance();
  var minutes = prefs.getInt('shortMinutes') ?? 30;
  Future<List<Map<String, dynamic>>> load(int m) {
    if (playlist != null) {
      return api.playlistPage(playlist.id, {'watched': 'false', 'duration>': '1', 'duration<': '$m', 'sort': 'random'}, size: 30).then((r) => r.items);
    }
    if (library != null) {
      return api.list(library.id, {...where, 'unwatched': 'true', 'duration>': '1', 'duration<': '$m', 'sort': 'random:asc', if (library.type == 'show') 'type': 'episode'}, size: 30)
          .then((r) => r.items);
    }
    return api.short(m);
  }
  // Where it picks from, by name (a playlist or a library); none: home.
  final from = playlist?.name ?? library?.name;
  // Filters of the library on (more than its kind of title): said in the text, so a short list is understood.
  final filtered = where.keys.any((k) => k != 'type');
  // (..ignore(): a list that fails is shown by the FutureBuilder, not reported as an error nobody caught.)
  var data = load(minutes)..ignore();
  final own = TextEditingController(text: shortTimes.contains(minutes) ? '' : '$minutes');
  if (!context.mounted) return;
  await showDialog<void>(
    context: context,
    builder: (ctx) => StatefulBuilder(builder: (ctx, set) {
      void choose(int m) {
        m = m.clamp(1, 600);
        prefs.setInt('shortMinutes', m);
        set(() {
          minutes = m;
          data = load(m)..ignore();
          if (shortTimes.contains(m)) own.clear();
        });
      }

      return AlertDialog(
        title: Text(tr('Something short')),
        content: SizedBox(
          width: 640,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(
                from == null
                    ? tr('How much time do you have? What fits comes from what you are watching and from your watchlist.')
                    : filtered
                        ? tr('How much time do you have? What fits comes from “{name}” within the filters set there, not watched yet, in random order.', {'name': from})
                        : tr('How much time do you have? What fits comes from “{name}”, not watched yet, in random order.', {'name': from}),
                style: TextStyle(color: ctx.dim)),
            const SizedBox(height: 12),
            Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
              for (final m in shortTimes) ChoiceChip(label: Text('$m min'), selected: m == minutes, onSelected: (_) => choose(m)),
              SizedBox(
                width: 90,
                child: TextField(
                  controller: own,
                  keyboardType: TextInputType.number,
                  decoration: InputDecoration(hintText: tr('custom'), suffixText: 'min', isDense: true),
                  onSubmitted: (v) {
                    final m = int.tryParse(v.trim());
                    if (m != null && m > 0) choose(m);
                  },
                ),
              ),
            ]),
            const SizedBox(height: 16),
            Flexible(
              child: FutureBuilder<List<Map<String, dynamic>>>(
                future: data,
                builder: (ctx, snap) {
                  if (snap.hasError) return Text(errorText(snap.error!));
                  if (!snap.hasData) return const Padding(padding: EdgeInsets.all(16), child: Center(child: CircularProgressIndicator()));
                  final items = snap.data!;
                  if (items.isEmpty) {
                    return Text(
                        from == null
                            ? tr('Nothing you are watching or have on your watchlist fits into {minutes} minutes.', {'minutes': minutes})
                            : filtered
                                ? tr('Nothing in “{name}” that you have not watched fits these filters and {minutes} minutes.', {'name': from, 'minutes': minutes})
                                : tr('Nothing in “{name}” that you have not watched fits into {minutes} minutes.', {'name': from, 'minutes': minutes}),
                        style: TextStyle(color: ctx.dim));
                  }
                  // As big as a whole row fits in the room left: on a TV (540 high) the posters were cut off under
                  // the time chips, their names and times out of sight.
                  return LayoutBuilder(
                    builder: (ctx, c) => SingleChildScrollView(
                    child: Wrap(spacing: 12, runSpacing: 16, children: [
                      for (final it in items)
                        Poster(
                          api: api,
                          item: it,
                          width: c.maxHeight.isFinite ? ((c.maxHeight - 64) / 1.5).clamp(80.0, 130.0) : 130,
                          caption: shortCaption(it),
                          onTap: () {
                            Navigator.pop(ctx);
                            openItem(context, api, it);
                          },
                        ),
                    ]),
                  ));
                },
              ),
            ),
          ]),
        ),
        actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('Close')))],
      );
    }),
  );
  disposeAfterDialog(own);
}
