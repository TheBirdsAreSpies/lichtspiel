import 'dart:ui' show ImageFilter;
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../clock.dart';
import '../widgets/activity.dart';
import '../widgets/poster.dart';
import 'home.dart';
import 'library.dart';
import 'person.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'edit.dart';
import 'downloads.dart';
import '../widgets/guest_link.dart';
import '../widgets/item_extras.dart';
import '../widgets/item_activity.dart';
import '../widgets/online_video.dart';
import '../widgets/page_tint.dart';
import 'player.dart';
import 'playlists.dart';
import '../theme.dart';
import '../theme_music.dart';
import '../widgets/bar.dart';
import '../widgets/states.dart';
import '../widgets/versions.dart';
import '../widgets/tv_field.dart' show onTv;
import '../widgets/tv_rows.dart' show TvScroll;
import '../i18n.dart';
import '../remote.dart';
import '../tracks.dart';
import '../languages.dart';
import '../offline.dart';
import 'offline.dart' show keepOfflineDialog;
import '../widgets/kept_image.dart';


String fmtMs(int ms) {
  final m = ms ~/ 60000;
  return m >= 60 ? '${m ~/ 60} h ${m % 60} min' : '$m min';
}

String fmtSize(num b) => b > 1e9 ? '${(b / 1e9).toStringAsFixed(1)} GB' : '${(b / 1e6).toStringAsFixed(0)} MB';

const _containers = {'matroska': 'MKV', 'mov': 'MP4', 'mp4': 'MP4', 'mpegts': 'TS', 'avi': 'AVI', 'webm': 'WebM'};
String _container(Map m) => _containers['${m['container'] ?? ''}'.toLowerCase()] ?? '${m['container'] ?? ''}'.toUpperCase();

String _langName(String code) => langName(code);

/// Every audio track on its own line: "Deutsch · AC3 · 5.1".
String _audioTracks(Map media) {
  final auds = ((media['streams'] as List?) ?? const []).whereType<Map>().where((s) => s['kind'] == 'audio').toList();
  if (auds.isEmpty) return media['audioCodec'] == null ? '–' : ['${media['audioCodec']}'.toUpperCase(), _channels(media['audioChannels'])].where((s) => s.isNotEmpty).join(' · ');
  return auds.map((a) {
    final lang = '${a['language'] ?? ''}';
    final title = '${a['title'] ?? ''}';
    return [if (lang.isNotEmpty) _langName(lang), '${a['codec'] ?? ''}'.toUpperCase(), _channels(a['channels']), if (title.isNotEmpty && title != lang) title].where((s) => s.isNotEmpty).join(' · ');
  }).join('\n');
}

/// One audio track's name, as in the file info ("Deutsch · AC3 · 5.1").
String _audioName(Map a) {
  final lang = '${a['language'] ?? ''}';
  final title = '${a['title'] ?? ''}';
  return [if (lang.isNotEmpty) _langName(lang), '${a['codec'] ?? ''}'.toUpperCase(), _channels(a['channels']), if (title.isNotEmpty && title != lang) title].where((s) => s.isNotEmpty).join(' · ');
}

/// One subtitle's name ("English · forced", "Deutsch · SDH").
String _subName(Map s, int i) {
  final lang = '${s['language'] ?? ''}';
  final parts = [if (lang.isNotEmpty) _langName(lang), '${s['title'] ?? ''}', if (s['forced'] == true) tr('forced'), if (s['sdh'] == true) 'SDH', if (lang.isEmpty) '${s['file'] ?? ''}'];
  final name = parts.where((p) => p.isNotEmpty).join(' · ');
  return name.isEmpty ? tr('Subtitles {n}', {'n': i + 1}) : name;
}

String _channels(dynamic n) => const {1: 'Mono', 2: 'Stereo', 3: '2.1', 6: '5.1', 7: '6.1', 8: '7.1'}[n] ?? (n == null ? '' : tr('{n} channels', {'n': n}));

Map<String, String> get _scoreNames => {
  'imdb': 'IMDb',
  'rotten_tomatoes': 'Rotten Tomatoes',
  'rotten_tomatoes_audience': tr('RT audience'),
  'metacritic': 'Metacritic',
  'tmdb': 'TMDB',
};

List<String> _strings(dynamic v) => v is List ? v.map((e) => '$e').where((e) => e.isNotEmpty).toList() : const [];

/// Movie, show, season or episode: the same details as the web app (scores, credits, cast, file info,
/// seasons / episodes, chapters, extras, related rows) and the same buttons (play, watched, favorite,
/// watchlist, your rating).
class DetailScreen extends StatefulWidget {
  final Api api;
  final String id;
  const DetailScreen({super.key, required this.api, required this.id});
  @override
  State<DetailScreen> createState() => _DetailScreenState();
}

class _DetailScreenState extends State<DetailScreen> {
  Map<String, dynamic>? it;
  Map<String, dynamic> topExtra = {}; // seasons and episodes borrow the show's cast, scores, ...
  List<Map<String, dynamic>> kids = [];
  List<Map<String, dynamic>> chapters = [];
  List<Map<String, dynamic>> related = [];
  // An episode: the one before and after it (across seasons; specials among themselves).
  Map<String, dynamic>? prevEp, nextEp;
  List<Map<String, dynamic>> seasonEps = [];
  Object? error;
  bool admin = false;

  Api get api => widget.api;
  Route<dynamic>? _route; // this page's, for its theme music
  final _scroll = ScrollController();

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_route == null) {
      _route = ModalRoute.of(context);
      ThemeMusic.instance.pending(_route);
    }
  }

  @override
  void dispose() {
    ThemeMusic.instance.gone(_route);
    _scroll.dispose();
    super.dispose();
  }

  @override
  void initState() {
    super.initState();
    api.get('/api/me').then((m) {
      if (mounted && m is Map) setState(() => admin = m['admin'] == true);
    }).catchError((_) {});
    SharedPreferences.getInstance().then((p) {
      final v = p.getDouble('castSize');
      if (mounted) {
        setState(() {
          if (v != null) castSize = v.clamp(.7, 1.6);
          final m = p.getString('artMode');
          artMode = m == 'top' || m == 'off' ? m! : m == null && p.getBool('artBg') == false ? 'off' : 'page';
          devAudioLang = p.getString('audioLang') ?? '';
          devSubLang = p.getString('subLang') ?? '';
        });
      }
    });
    load();
  }

  Future<void> load() async {
    try {
      final item = await api.itemAhead(widget.id);
      final type = item['type'];
      final top = item['grandparentRatingKey'] ?? (type == 'season' ? item['parentRatingKey'] : null);
      if (!mounted) return;
      // The title shows as soon as it is here; the rest (seasons, chapters, the rows of related titles) fills in
      // as it arrives, instead of the page waiting for the slowest of them.
      setState(() => it = item);
      // Its theme music: a movie's or show's own, on a season's or episode's page its show's.
      ThemeMusic.instance.page(_route, api, switch (type) {
        'movie' || 'show' => widget.id,
        'season' => '${item['parentRatingKey'] ?? ''}',
        'episode' => '${item['grandparentRatingKey'] ?? ''}',
        _ => '',
      });
      void later<T>(Future<T> f, void Function(T) put) => f.then((v) {
            if (mounted && identical(it, item)) setState(() => put(v));
          }).catchError((_) {});
      if (top != null) later(api.item('$top'), (Map<String, dynamic> t) => topExtra = Map<String, dynamic>.from(t['extra'] ?? const {}));
      if (type == 'show' || type == 'season') later(api.childrenAhead(widget.id), (List<Map<String, dynamic>> v) => kids = v);
      if ((item['Media'] as List?)?.isNotEmpty ?? false) later(api.chapters(widget.id), (List<Map<String, dynamic>> v) => chapters = v);
      if ((type == 'movie' || type == 'show') && item['extra']?['metadata_source'] != null) {
        later(api.related(widget.id), (List<Map<String, dynamic>> v) => related = v);
      }
      if (type == 'episode' && item['grandparentRatingKey'] != null) {
        api.allLeaves('${item['grandparentRatingKey']}').then((all) {
          final n = episodeNeighbours(item, all);
          if (mounted) setState(() { prevEp = n.$1; nextEp = n.$2; });
        }).catchError((_) {});
        if (item['parentRatingKey'] != null) {
          api.children('${item['parentRatingKey']}').then((eps) {
            if (mounted) setState(() => seasonEps = eps);
          }).catchError((_) {});
        }
      }
    } catch (e) {
      if (mounted) setState(() => error = e);
    }
  }

  /// An episode's neighbours among all of its show's (in order): across seasons, the specials (season 0) only
  /// among themselves, without missing ones and without the other episodes of the same file (S01E04E05).
  static (Map<String, dynamic>?, Map<String, dynamic>?) episodeNeighbours(Map<String, dynamic> it, List<Map<String, dynamic>> all) {
    bool special(Map e) => !(((e['parentIndex'] ?? 0) as num) > 0);
    bool same(Map e) => '${e['ratingKey'] ?? e['id']}' == '${it['ratingKey'] ?? it['id']}';
    bool sameFile(Map e) => e['sharedFile'] is Map && it['sharedFile'] is Map && '${e['sharedFile']['id']}' == '${it['sharedFile']['id']}';
    final eps = all.where((e) => same(e) || (e['missing'] != true && special(e) == special(it))).toList();
    final i = eps.indexWhere(same);
    if (i < 0) return (null, null);
    final before = eps.sublist(0, i).reversed.where((e) => !sameFile(e));
    final after = eps.sublist(i + 1).where((e) => !sameFile(e));
    return (before.isEmpty ? null : before.first, after.isEmpty ? null : after.first);
  }

  static String _epCode(Map e) => '${tr('S{n}', {'n': e['parentIndex'] ?? 0})} · ${tr('E{n}', {'n': e['index'] ?? 0})}';

  /// Another episode in place of this page (back still leads to where this one was opened from).
  void _openEp(Map<String, dynamic> e) {
    if ('${e['ratingKey'] ?? e['id']}' == key) return;
    Navigator.pushReplacement(context, MaterialPageRoute(builder: (_) => DetailScreen(api: api, id: '${e['ratingKey'] ?? e['id']}')));
  }

  /// The background, as in the web apps: the picture dimmed behind the whole page (as in Plex, 'page'), at the top
  /// fading into the page ('top'), or only its colours (as Plex when the picture is off, 'off'). The button in the
  /// bar steps through them, kept on this device.
  String artMode = 'page';
  static const _artLabels = {'page': 'Background: whole page', 'top': 'Background: at the top', 'off': 'Background: colours only'};
  Future<void> nextArtMode() async {
    final m = const {'page': 'top', 'top': 'off', 'off': 'page'}[artMode]!;
    setState(() => artMode = m);
    (await SharedPreferences.getInstance()).setString('artMode', m);
  }

  /// How big the cast's pictures are (the slider in the bar), kept on this device.
  double castSize = 1;
  // The player's last choices on this device, for what a title without its own choice plays with.
  String devAudioLang = '', devSubLang = '';
  Future<void> setCastSize(double v) async {
    setState(() => castSize = v.clamp(.7, 1.6));
    (await SharedPreferences.getInstance()).setDouble('castSize', castSize);
  }

  String get key => '${it!['ratingKey'] ?? it!['id'] ?? widget.id}';

  /// Which of several merged versions (1080p, 4K ...) plays; 0 = the item's own file.
  int ver = 0;

  Map<String, dynamic> versioned(Map<String, dynamic> item) =>
      '${item['ratingKey']}' != '${it?['ratingKey']}' ? item : asVersion(item, ver);

  Future<void> play(Map<String, dynamic> item) async {
    item = versioned(item);
    await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: item)));
    if (mounted) load(); // refresh resume position and watched marks
  }

  /// "Was bisher geschah": the last minutes of the episode before up to its credits, then this one.
  Widget catchUpButton(Map<String, dynamic> item, Map<String, dynamic> c) {
    return Tooltip(
      message: tr('The last minutes of S{c}E{c2} before the credits, then this episode', {'c': c['parentIndex'] ?? 0, 'c2': c['index'] ?? 0}),
      child: OutlinedButton.icon(
        icon: const Icon(Icons.history),
        label: Text(tr('Previously on')),
        onPressed: () async {
          final then = versioned(item);
          await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: {'id': c['id'], 'ratingKey': '${c['id']}', 'viewOffset': c['from']}, catchUp: {'until': c['to'], 'then': then})));
          if (mounted) load();
        },
      ),
    );
  }

  /// All songs of an artist or album, one after the other; shuffled, the same artist does not come twice in a row while others are left.
  Future<void> playMusic(bool shuffle) async {
    List<Map<String, dynamic>> songs;
    try {
      songs = await api.allLeaves(widget.id);
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
      return;
    }
    if (songs.isEmpty) return;
    if (shuffle) {
      songs.shuffle();
      final out = <Map<String, dynamic>>[];
      while (songs.isNotEmpty) {
        final last = out.isEmpty ? null : out.last['grandparentTitle'];
        final i = songs.indexWhere((x) => x['grandparentTitle'] != last);
        out.add(songs.removeAt(i < 0 ? 0 : i));
      }
      songs = out;
    }
    if (!mounted) return;
    await Navigator.push(context, MaterialPageRoute(builder: (_) => PlayerScreen(api: api, item: songs.first, queue: songs.sublist(1))));
    if (mounted) load();
  }

  Future<void> playNextEpisode() async {
    final Map<String, dynamic>? e;
    try {
      e = await nextEpisodeOf(api, widget.id);
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
      return;
    }
    if (e != null) play(e);
  }

  /// Runs a change and shows the page again; false when it failed (the error is shown).
  Future<bool> act(Future<void> Function() f) async {
    try {
      await f();
      await load();
      return true;
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
      return false;
    }
  }

  /// Your stars at once (they do not wait for the server and the page to load again); back as they were when it fails.
  Future<void> rate(int value) async {
    final item = it;
    if (item == null) return;
    final was = item['userRating'];
    setState(() => item['userRating'] = value < 0 ? null : value);
    try {
      await api.rate(key, value);
    } catch (e) {
      if (!mounted) return;
      setState(() => item['userRating'] = was);
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
      return;
    }
    if (mounted) load();
  }

  /// Watched or not, for [id] (the page's title or one episode), with "Rückgängig".
  Future<void> setWatched(String id, bool was) async {
    if (await act(() => api.setWatched(id, !was)) && mounted) {
      undoSnack(context, was ? tr('Marked as unwatched') : tr('Marked as watched'), () => act(() => api.setWatched(id, was)));
    }
  }

  @override
  Widget build(BuildContext context) {
    if (error != null) {
      return Scaffold(
        appBar: AppBar(),
        body: ErrorView(
          error: error!,
          onRetry: () {
            setState(() => error = null);
            load();
          },
        ),
      );
    }
    final item = it;
    if (item == null) return Scaffold(appBar: AppBar(), body: const Center(child: CircularProgressIndicator()));
    final type = '${item['type']}';
    final x = Map<String, dynamic>.from(item['extra'] ?? const {});
    final media = (item['Media'] as List?)?.isNotEmpty ?? false ? Map<String, dynamic>.from((item['Media'] as List).first) : null;
    final playable = (type == 'movie' || type == 'episode') && item['missing'] != true && media != null;
    final off = (item['viewOffset'] ?? 0) as int;
    final leafCount = (item['leafCount'] ?? 0) as int;
    final watched = leafCount > 0 ? item['viewedLeafCount'] == leafCount : ((item['viewCount'] ?? 0) as int) > 0;
    final ratings = Map<String, dynamic>.from(x['ratings'] ?? (type == 'season' ? topExtra['ratings'] : null) ?? const {});
    final cast = ((x['cast'] ?? (type != 'movie' ? topExtra['cast'] : null)) as List? ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();
    final crew = <List<String>>[
      [tr('Director'), ..._strings(x['directors'])],
      [tr('Writer'), ..._strings(x['writers'])],
      [tr('Created by'), ..._strings(x['creators'] ?? (type != 'show' ? topExtra['creators'] : null))],
    ].where((r) => r.length > 1).toList();
    final genres = _strings(item['genres']);
    final collections = item['librarySectionID'] == null ? const <String>[] : _strings(x['collections']).where((c) => c.isNotEmpty).toList();
    final ids = Map<String, dynamic>.from(x['ids'] ?? topExtra['ids'] ?? const {});
    // A site whose score above already links to it is left out (IMDb, TMDB); Rotten Tomatoes without its score
    // (its page is known only with the score) gets a search for the title.
    bool linked(String k) => ratings[k] is Map && (ratings[k] as Map)['url'] != null;
    final showTitle = item['grandparentTitle'] ?? (type == 'season' ? item['parentTitle'] : null);
    final rtTitle = type == 'movie' || type == 'show' || showTitle != null ? '${showTitle ?? item['title'] ?? ''}' : '';
    final links = <List<String>>[
      if (ids['imdb'] != null && !linked('imdb')) ['IMDb', 'https://www.imdb.com/title/${ids['imdb']}'],
      if (ids['tmdb'] != null && !linked('tmdb')) ['TMDB', 'https://www.themoviedb.org/${type == 'movie' ? 'movie' : 'tv'}/${ids['tmdb']}'],
      if (rtTitle.isNotEmpty && !linked('rotten_tomatoes') && !linked('rotten_tomatoes_audience'))
        ['Rotten Tomatoes', 'https://www.rottentomatoes.com/search?search=${Uri.encodeQueryComponent(rtTitle)}'],
      if (type == 'movie' && (ids['tmdb'] != null || ids['imdb'] != null)) ['Letterboxd', ids['tmdb'] != null ? 'https://letterboxd.com/tmdb/${ids['tmdb']}' : 'https://letterboxd.com/imdb/${ids['imdb']}'],
      if (ids['tvmaze'] != null) ['TVmaze', 'https://www.tvmaze.com/shows/${ids['tvmaze']}'],
      if (ids['wikipedia'] != null) ['Wikipedia', '${ids['wikipedia']}'],
      if (ids['wikidata'] != null) ['Wikidata', 'https://www.wikidata.org/wiki/${ids['wikidata']}'],
    ];
    final online = (type == 'movie' || type == 'show' ? (x['trailers'] as List? ?? const []) : const [])
        .where((v) => v is Map && v['key'] != null)
        .map((v) => Map<String, dynamic>.from(v as Map))
        .toList();
    final released = '${x['originally_available'] ?? ''}';
    final extras = (item['Extras'] as List? ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();
    final trailer = extras.where((e) => e['extraType'] == 'trailer').firstOrNull;
    final dur = (item['duration'] ?? 0) as int;
    final meta = [
      if (item['year'] != null) '${item['year']}',
      if ((item['editionTitle'] ?? '').toString().isNotEmpty) '${item['editionTitle']}',
      if (type == 'episode') tr('Season {item}', {'item': item['parentIndex']}),
      if (dur > 0) fmtMs(dur),
      if (item['sharedFile'] is Map) tr('Episodes {a}–{b} in one file', {'a': item['sharedFile']['first'], 'b': item['sharedFile']['last']}),
      if (item['rating'] != null && ratings.isEmpty) '★ ${item['rating']}',
      if (leafCount > 0) tr('{a}/{b} watched', {'a': item['viewedLeafCount'] ?? 0, 'b': leafCount}),
      if (((item['missingLeafCount'] ?? 0) as num) > 0) tr('{n} unavailable', {'n': item['missingLeafCount']}),
    ].join('  ·  ');
    final dim = TextStyle(color: context.dim);

    final title = type == 'episode' ? '${item['index']}. ${item['title']}' : seasonTitle(item['title']);
    final crumbs = [
      if (item['grandparentTitle'] != null) '${item['grandparentTitle']}',
      if (item['parentTitle'] != null) '${item['parentTitle']}',
    ].join(' › ');

    final rest = <Widget>[
      if ('${item['tagline'] ?? ''}'.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 10), child: Text('${item['tagline']}', style: const TextStyle(fontStyle: FontStyle.italic))),
      if ('${item['summary'] ?? ''}'.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 10), child: _Plot('${item['summary']}', key: ValueKey(item['ratingKey']))),
      if (genres.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 10), child: Wrap(spacing: 6, runSpacing: 6, children: [for (final g in genres) _tag(g)])),
      if (crew.isNotEmpty || item['studio'] != null || collections.isNotEmpty || released.isNotEmpty || (x['original_title'] != null && x['original_title'] != item['title']))
        Padding(
          padding: const EdgeInsets.only(top: 12),
          child: _kv([
            for (final r in crew) [r.first, r.skip(1).join(', ')],
            if (item['studio'] != null) [type == 'show' ? tr('Network') : 'Studio', '${item['studio']}'],
            // The collections it is in, each a link to its library filtered to it.
            if (collections.isNotEmpty)
              [
                tr('Collections'),
                Wrap(crossAxisAlignment: WrapCrossAlignment.center, children: [
                  for (var i = 0; i < collections.length; i++) ...[
                    if (i > 0) const Text(', '),
                    _Link(collections[i], () => _openCollection(collections[i], '${item['librarySectionID']}')),
                  ],
                ]),
              ],
            if (x['original_title'] != null && x['original_title'] != item['title']) [tr('Original title'), '${x['original_title']}'],
            if (released.isNotEmpty) [type == 'movie' ? tr('Released') : tr('First aired'), released.split('T').first],
          ]),
        ),
      // As in the web apps: "More: IMDb · TMDB · Letterboxd" as a line of links under the facts.
      if (links.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 8),
          child: Wrap(crossAxisAlignment: WrapCrossAlignment.center, children: [
            Text(tr('More: '), style: TextStyle(color: context.faint)),
            for (var i = 0; i < links.length; i++) ...[
              if (i > 0) Text(' · ', style: TextStyle(color: context.faint)),
              _Link(links[i][0], () => _open(links[i][1]), mark: _linkMark(links[i][0])),
            ],
          ]),
        ),
      const SizedBox(height: 16),
      Wrap(spacing: 10, runSpacing: 10, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (playable && off > 0) FilledButton.icon(onPressed: () => play(item), icon: const Icon(Icons.play_arrow), label: Text(tr('Resume at {fmtClock}', {'fmtClock': fmtClock(off)}))),
        if (playable && off > 0) _round(Icons.replay, tr('From the start'), () => play({...item, 'viewOffset': 0})),
        if (playable && off == 0) FilledButton.icon(onPressed: () => play(item), icon: const Icon(Icons.play_arrow), label: Text(tr('Play'))),
        // After a long break: the last minutes of the episode before, then this one.
        if (playable && item['catchUp'] is Map) catchUpButton(item, Map<String, dynamic>.from(item['catchUp'] as Map)),
        if (playable && (item['Media'] as List? ?? const []).length > 1)
          DropdownButton<int>(
            value: ver.clamp(0, (item['Media'] as List).length - 1),
            onChanged: (v) => setState(() => ver = v ?? 0),
            items: [for (var i = 0; i < (item['Media'] as List).length; i++) DropdownMenuItem(value: i, child: Text(versionName(item['Media'][i])))],
          ),
        if (trailer != null) OutlinedButton.icon(onPressed: () => play(trailer), icon: const Icon(Icons.movie_outlined), label: Text(tr('Trailer')))
        else if (online.isNotEmpty) OutlinedButton.icon(onPressed: () => playOnlineVideo(context, online.first), icon: const Icon(Icons.movie_outlined), label: Text(tr('Trailer (online)'))),
        if (leafCount > 0 && (type == 'artist' || type == 'album')) ...[
          FilledButton.icon(onPressed: () => playMusic(false), icon: const Icon(Icons.play_arrow), label: Text(tr('Play'))),
          OutlinedButton.icon(onPressed: () => playMusic(true), icon: const Icon(Icons.shuffle), label: Text(tr('Shuffle'))),
        ],
        if (!playable && leafCount > 0 && (type == 'show' || type == 'season'))
          FilledButton.icon(onPressed: playNextEpisode, icon: const Icon(Icons.play_arrow), label: Text(tr('Next episode'))),
        _toggle(Icons.check, watched, watched ? tr('Mark as unwatched') : tr('Mark as watched'), () => setWatched(key, watched)),
        _toggle(item['favorite'] == true ? Icons.favorite : Icons.favorite_border, item['favorite'] == true, item['favorite'] == true ? tr('Remove from favourites') : tr('Add to favourites'), () => act(() => api.setFavorite(key, item['favorite'] != true))),
        if (type != 'clip') _toggle(item['watchlist'] == true ? Icons.bookmark : Icons.bookmark_border, item['watchlist'] == true, item['watchlist'] == true ? tr('Remove from watchlist') : tr('Add to watchlist'), () => act(() => api.setWatchlist(key, item['watchlist'] != true))),
        if (admin && type != 'clip') _round(Icons.edit, tr('Edit details'), () async {
          if (await editDetailsDialog(context, api, item)) load();
        }),
        if (type != 'clip') _moreMenu(item, playable),
      ]),
      if (playable && type != 'track') _trackPicker(item),
      if (media != null) Padding(padding: const EdgeInsets.only(top: 16), child: _fileInfo(item, media)),
    ];

    final narrow = isNarrow(context);
    final pad = narrow ? 16.0 : 24.0;
    // As in the web apps: the review sites' scores and your own stars side by side, under the title.
    // Under it, who watched, rated or put it on their watchlist (a tap shows it all).
    final rateRow = Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Wrap(spacing: 16, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (ratings.isNotEmpty) _scores(ratings),
        _stars(item),
      ]),
      if (const ['movie', 'show', 'season', 'episode'].contains(type)) ItemActivity(api: api, id: key),
    ]);

    final bg = Theme.of(context).scaffoldBackgroundColor;
    // (A TV: ▲ / ▼ through the page and over what has nothing to focus, never into the menu at the side.)
    return TvScroll(controller: _scroll, child: Scaffold(
      // As in the web apps: the bar lets the page show through, blurred, and the background lies behind it too.
      extendBodyBehindAppBar: true,
      appBar: AppBar(
        backgroundColor: bg.withValues(alpha: .88),
        surfaceTintColor: Colors.transparent,
        scrolledUnderElevation: 0,
        flexibleSpace: ClipRect(child: BackdropFilter(filter: ImageFilter.blur(sigmaX: 12, sigmaY: 12), child: const SizedBox.expand())),
        actions: [
        // While its theme music plays: mutes it and unmutes it again.
        ValueListenableBuilder(
          valueListenable: ThemeMusic.instance.sound,
          builder: (_, s, _) => !s.playing
              ? const SizedBox.shrink()
              : IconButton(
                  tooltip: s.muted ? tr('Theme music on') : tr('Mute theme music'),
                  icon: Icon(s.muted ? Icons.volume_off_outlined : Icons.volume_up_outlined),
                  onPressed: () => ThemeMusic.instance.mute(!s.muted),
                ),
        ),
        // As in the web apps: the background on or off, the size of the cast, an episode's steps and its season's list.
        if (const {'movie', 'show', 'season', 'episode'}.contains(type))
          IconButton(
            tooltip: tr(_artLabels[artMode]!),
            isSelected: artMode != 'off',
            icon: const Icon(Icons.image_outlined),
            selectedIcon: Icon(artMode == 'top' ? Icons.vertical_align_top : Icons.image),
            onPressed: nextArtMode,
          ),
        // (Not on a TV: the slider keeps ▲ / ▼ for itself, and the remote could not leave it.)
        if (cast.isNotEmpty && !narrow && !onTv)
          SizedBox(
            width: 120,
            child: Tooltip(
              message: tr('Size of the cast'),
              child: Slider(value: castSize, min: .7, max: 1.6, onChanged: setCastSize),
            ),
          ),
        if (type == 'episode') ...[
          IconButton(
            tooltip: prevEp == null ? tr('Previous episode') : '${tr('Previous episode')}: ${_epCode(prevEp!)} · ${prevEp!['title'] ?? ''}',
            icon: const Icon(Icons.chevron_left),
            onPressed: prevEp == null ? null : () => _openEp(prevEp!),
          ),
          if (seasonEps.isNotEmpty)
            PopupMenuButton<Map<String, dynamic>>(
              tooltip: tr('Episodes of this season'),
              icon: const Icon(Icons.format_list_bulleted),
              initialValue: seasonEps.where((e) => '${e['ratingKey'] ?? e['id']}' == key).firstOrNull,
              onSelected: _openEp,
              itemBuilder: (_) => [
                for (final e in seasonEps)
                  CheckedPopupMenuItem(
                    value: e,
                    checked: '${e['ratingKey'] ?? e['id']}' == key,
                    child: Text('${tr('E{n}', {'n': e['index'] ?? 0})} — ${e['title'] ?? ''}', overflow: TextOverflow.ellipsis),
                  ),
              ],
            ),
          IconButton(
            tooltip: nextEp == null ? tr('Next episode') : '${tr('Next episode')}: ${_epCode(nextEp!)} · ${nextEp!['title'] ?? ''}',
            icon: const Icon(Icons.chevron_right),
            onPressed: nextEp == null ? null : () => _openEp(nextEp!),
          ),
        ],
        if (admin) _adminMenu(item),
      ]),
      body: Stack(children: [
        if (artMode == 'page') Positioned.fill(child: _backdrop(item)),
        if (artMode == 'off') Positioned.fill(child: _tint(item)),
        // The body reaches under the bar: the page starts below it and scrolls under it.
        ListView(controller: _scroll, padding: EdgeInsets.only(top: MediaQuery.paddingOf(context).top), children: [
        Stack(clipBehavior: Clip.none, children: [
          if (artMode == 'top') _banner(item),
          SizedBox(height: narrow ? 230 : 380, width: double.infinity),
          Padding(
            padding: EdgeInsets.fromLTRB(pad, narrow ? 120 : 90, pad, 0),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (crumbs.isNotEmpty) Padding(padding: const EdgeInsets.only(bottom: 10), child: Text(crumbs, style: dim)),
              Row(crossAxisAlignment: narrow ? CrossAxisAlignment.end : CrossAxisAlignment.start, children: [
                SizedBox(
                  width: narrow ? 110 : 180,
                  child: Column(mainAxisSize: MainAxisSize.min, children: [
                    AspectRatio(
                      aspectRatio: 2 / 3,
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(8),
                        child: Stack(fit: StackFit.expand, children: [
                          Container(color: context.hair),
                          keptImage(api.img(item['thumb'], px: 400), headers: api.auth, fit: BoxFit.cover, cacheWidth: 400, errorBuilder: (_, _, _) => const SizedBox.shrink()),
                          BusyOverlay(item: item),
                        ]),
                      ),
                    ),
                    // Seen already: said under the poster, as the web apps.
                    if (watched)
                      Padding(
                        padding: const EdgeInsets.only(top: 8),
                        child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                          const Icon(Icons.check, size: 18),
                          const SizedBox(width: 6),
                          Flexible(child: Text(tr('Watched'), maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600))),
                        ]),
                      ),
                  ]),
                ),
                SizedBox(width: narrow ? 14 : 24),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    _titleOrLogo(context, item, title, narrow),
                    if (item['missing'] == true) Text(tr('Not available: the file is missing from the disk.'), style: TextStyle(color: context.bad)),
                    const SizedBox(height: 6),
                    // The age rating stands first, framed: it is the one fact people check before they press play.
                    Text.rich(TextSpan(style: dim, children: [
                      if ('${item['contentRating'] ?? ''}'.isNotEmpty)
                        WidgetSpan(
                          alignment: PlaceholderAlignment.middle,
                          child: Container(
                            margin: const EdgeInsets.only(right: 10),
                            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                            decoration: BoxDecoration(border: Border.all(color: context.dim), borderRadius: BorderRadius.circular(4)),
                            child: Text('${item['contentRating']}', style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13)),
                          ),
                        ),
                      TextSpan(text: meta),
                    ])),
                    if (!narrow) Padding(padding: const EdgeInsets.only(top: 8), child: rateRow),
                    if (!narrow) ...rest,
                  ]),
                ),
              ]),
              if (narrow) Padding(padding: const EdgeInsets.only(top: 12), child: rateRow),
              if (narrow) ...rest,
            ]),
          ),
        ]),
        Padding(
          padding: EdgeInsets.fromLTRB(pad, 0, pad, 24),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        if (cast.isNotEmpty) ...[_h(tr('Cast')), SizedBox(height: 150 + 76 * (castSize - 1), child: ListView(scrollDirection: Axis.horizontal, children: [for (final p in cast) _person(p)]))],
        if (kids.isNotEmpty) ...[
          _h(type == 'show' ? tr('Seasons') : tr('Episodes')),
          if (type == 'show')
            Wrap(spacing: 12, runSpacing: 16, children: [for (final k in kids) Poster(api: api, item: k, onTap: () => openItem(context, api, k))])
          else
            for (var i = 0; i < kids.length; i++) _episode(kids[i]),
        ],
        if (chapters.isNotEmpty) ...[
          _h(tr('Chapters')),
          SizedBox(
            height: 170,
            child: ListView(scrollDirection: Axis.horizontal, children: [
              for (final c in chapters)
                InkWell(
                  onTap: () => play({...item, 'viewOffset': (c['start'] ?? 0) as int}),
                  child: Container(
                    width: 170,
                    margin: const EdgeInsets.only(right: 12),
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      AspectRatio(
                        aspectRatio: 16 / 9,
                        child: ClipRRect(borderRadius: BorderRadius.circular(6), child: Image.network(api.img(c['thumb'], px: 360), headers: api.auth, fit: BoxFit.cover, cacheWidth: 360, errorBuilder: (_, _, _) => Container(color: context.hair))),
                      ),
                      Text('${c['title']}'.replaceFirstMapped(RegExp(r'^Chapter (\d+)$'), (m) => tr('Chapter {m}', {'m': m[1]})), maxLines: 1, overflow: TextOverflow.ellipsis),
                      Text(fmtClock((c['start'] ?? 0) as int), style: TextStyle(fontSize: 12, color: context.faint)),
                    ]),
                  ),
                ),
            ]),
          ),
        ],
        if (extras.isNotEmpty || online.isNotEmpty) ...[
          _h('Extras'),
          SizedBox(
            height: 170,
            child: ListView(scrollDirection: Axis.horizontal, children: [
              for (final e in extras)
                InkWell(
                  onTap: () => play(e),
                  child: Container(
                    width: 170,
                    margin: const EdgeInsets.only(right: 12),
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      AspectRatio(
                        aspectRatio: 16 / 9,
                        child: ClipRRect(borderRadius: BorderRadius.circular(6), child: keptImage(api.img(e['thumb'], px: 360), headers: api.auth, fit: BoxFit.cover, cacheWidth: 360, errorBuilder: (_, _, _) => Container(color: context.hair, child: const Icon(Icons.play_circle_outline)))),
                      ),
                      Text('${e['title']}', maxLines: 1, overflow: TextOverflow.ellipsis),
                      Text(fmtMs((e['duration'] ?? 0) as int), style: TextStyle(fontSize: 12, color: context.faint)),
                    ]),
                  ),
                ),
              for (final v in online)
                InkWell(
                  onTap: () => playOnlineVideo(context, v),
                  child: Container(
                    width: 170,
                    margin: const EdgeInsets.only(right: 12),
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      AspectRatio(
                        aspectRatio: 16 / 9,
                        child: ClipRRect(borderRadius: BorderRadius.circular(6), child: Image.network('https://i.ytimg.com/vi/${v['key']}/mqdefault.jpg', fit: BoxFit.cover, cacheWidth: 360, errorBuilder: (_, _, _) => Container(color: context.hair, child: const Icon(Icons.play_circle_outline)))),
                      ),
                      Text('${v['name'] ?? tr('Trailer')}', maxLines: 1, overflow: TextOverflow.ellipsis),
                      Text(tr('online · YouTube'), style: TextStyle(fontSize: 12, color: context.faint)),
                    ]),
                  ),
                ),
            ]),
          ),
        ],
        for (final hub in related)
          if ((hub['Metadata'] as List?)?.isNotEmpty ?? false) ...[
            _h(tr('${hub['title']}')),
            SizedBox(
              height: 280,
              child: ListView.separated(
                scrollDirection: Axis.horizontal,
                itemCount: (hub['Metadata'] as List).length,
                separatorBuilder: (_, _) => const SizedBox(width: 12),
                itemBuilder: (_, i) {
                  final m = Map<String, dynamic>.from((hub['Metadata'] as List)[i]);
                  return Poster(api: api, item: m, onTap: () => openItem(context, api, m));
                },
              ),
            ),
          ],
          ]),
        ),
      ]),
      ]),
    ));
  }

  Widget _h(String t) => Padding(padding: const EdgeInsets.only(top: 24, bottom: 8), child: Text(t, style: Theme.of(context).textTheme.titleMedium));

  /// The background picture at the top of the page (from under the bar), scrolling with it and fading into it.
  Widget _banner(Map<String, dynamic> item) {
    final id = '${item['ratingKey'] ?? item['id'] ?? widget.id}';
    if (!const {'movie', 'show', 'season', 'episode'}.contains(item['type'])) return const SizedBox.shrink();
    final above = MediaQuery.paddingOf(context).top;
    return Positioned(
      top: -above,
      left: 0,
      right: 0,
      height: 520 + above,
      child: IgnorePointer(
        child: ShaderMask(
          blendMode: BlendMode.dstIn,
          shaderCallback: (r) => LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [Colors.black.withValues(alpha: .45), Colors.black.withValues(alpha: .2), Colors.transparent],
            stops: const [0, .55, 1],
          ).createShader(r),
          child: keptImage(api.img('/library/metadata/$id/art?v=${item['updatedAt'] ?? 0}'), headers: api.auth, fit: BoxFit.cover, cacheWidth: 1920, errorBuilder: (_, _, _) => const SizedBox.shrink()),
        ),
      ),
    );
  }

  /// With the picture off, its colours behind the whole page (from the poster if there is no picture).
  Widget _tint(Map<String, dynamic> item) {
    final id = '${item['ratingKey'] ?? item['id'] ?? widget.id}';
    if (!const {'movie', 'show', 'season', 'episode'}.contains(item['type'])) return const SizedBox.shrink();
    return PageTint(headers: api.auth, urls: [api.img('/library/metadata/$id/art'), if (item['thumb'] != null) api.img('${item['thumb']}')]);
  }

  /// The background picture behind the whole page, still while it scrolls, dimmed so the page reads over it.
  Widget _backdrop(Map<String, dynamic> item) {
    final id = '${item['ratingKey'] ?? item['id'] ?? widget.id}';
    if (!const {'movie', 'show', 'season', 'episode'}.contains(item['type'])) return const SizedBox.shrink();
    final img = keptImage(api.img('/library/metadata/$id/art?v=${item['updatedAt'] ?? 0}'), headers: api.auth, fit: BoxFit.cover, cacheWidth: 1920, errorBuilder: (_, _, _) => const SizedBox.shrink());
    // Calm behind the text at the left, stronger towards the right; on a phone evenly faint (as the web apps).
    return IgnorePointer(
      child: isNarrow(context)
          ? Opacity(opacity: .2, child: img)
          : ShaderMask(
              blendMode: BlendMode.dstIn,
              shaderCallback: (r) => LinearGradient(
                colors: [Colors.black.withValues(alpha: .16), Colors.black.withValues(alpha: .16), Colors.black.withValues(alpha: .4)],
                stops: const [0, .55, 1],
              ).createShader(r),
              child: SizedBox.expand(child: img),
            ),
    );
  }

  Widget _adminMenu(Map<String, dynamic> item) {
    final type = '${item['type']}';
    final matchable = type == 'movie' || type == 'show';
    final matched = item['extra']?['metadata_source'] != null;
    void say(String m) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m)));
    return PopupMenuButton<String>(
      tooltip: tr('Manage'),
      onSelected: (v) async {
        try {
          switch (v) {
            case 'edit':
              if (await editDetailsDialog(context, api, item)) load();
            case 'match':
              if (await matchDialog(context, api, item)) load();
            case 'unmatch':
              final ok = await showDialog<bool>(
                context: context,
                builder: (d) => AlertDialog(
                  content: Text(tr('Remove the online details of “{item}”? The title falls back to the file name and is only matched again automatically when you pick a match.', {'item': item['title']})),
                  actions: [TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))), FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Unmatch')))],
                ),
              );
              if (ok == true) {
                final r = await api.delete('/library/metadata/$key/match');
                if (r is Map && r['message'] != null) say('${r['message']}');
                load();
              }
            case 'refresh':
              say(tr('Loading details…'));
              final r = await api.post('/library/metadata/$key/refresh');
              if (r is Map && r['message'] != null) say('${r['message']}');
              load();
            case 'analyze':
              await api.post('/library/metadata/$key/analyze');
              say(tr('Analysing…'));
            case 'theme':
              say(tr('Cutting the theme music…'));
              final r = await api.post('/library/metadata/$key/theme');
              final folder = r is Map ? r['folder_theme'] : null;
              say(folder != null ? tr("Theme music cut. But the file in the show's folder is played: {folder}", {'folder': folder}) : tr('Theme music cut'));
            case 'credits':
              await creditsDialog(context, api, item);
              load();
            case 'split':
              await api.post('/library/metadata/$key/split');
              say(tr('The versions are separate titles again'));
              ver = 0;
              load();
          }
        } catch (e) {
          say(errorText(e));
        }
      },
      itemBuilder: (_) => [
        if (matchable) _entry('refresh', Icons.refresh, tr('Refresh metadata')),
        if (item['Media'] != null) _entry('analyze', Icons.analytics_outlined, tr('Analyze')),
        _entry('edit', Icons.edit, tr('Edit details')),
        if (type == 'movie' || type == 'episode') _entry('credits', Icons.timer_outlined, tr('Credits…')),
        if (matchable) _entry('match', Icons.manage_search, matched ? tr('Fix match…') : tr('Match…')),
        if (matchable && matched) _entry('unmatch', Icons.link_off, tr('Unmatch')),
        if (item['Media'] is List && (item['Media'] as List).length > 1) _entry('split', Icons.call_split, tr('Split the merged versions')),
        if (type == 'show') _entry('theme', Icons.music_note_outlined, tr('Cut theme music')),
      ],
    );
  }

  /// A menu entry with its icon in front.
  PopupMenuItem<String> _entry(String value, IconData icon, String text) =>
      PopupMenuItem(value: value, child: Row(children: [Icon(icon, size: 20), const SizedBox(width: 12), Flexible(child: Text(text))]));

  Future<void> _open(String url) async {
    if (!await launchUrl(Uri.parse(url), mode: LaunchMode.externalApplication) && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(tr('The link could not be opened'))));
    }
  }

  Widget _tag(String t) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        decoration: BoxDecoration(color: context.hair, borderRadius: BorderRadius.circular(12)),
        child: Text(t, style: const TextStyle(fontSize: 12)),
      );

  /// The sound and subtitles it plays with, to choose (as in the web apps); the choice holds for its whole movie
  /// or show and is kept on the server, so every app uses it.
  Widget _trackPicker(Map<String, dynamic> item) {
    final m = (item['Media'] as List?)?.isNotEmpty == true ? (item['Media'] as List).first as Map : const {};
    if (m['streams'] == null) return const SizedBox.shrink();
    final auds = ((m['streams'] as List?) ?? const []).whereType<Map>().where((s) => s['kind'] == 'audio').toList();
    final subs = ((m['subtitles'] as List?) ?? const []).whereType<Map>().toList();
    if (auds.isEmpty && subs.isEmpty) return const SizedBox.shrink();
    final (a, sub) = chooseTracks(item, audioLang: devAudioLang, subLang: devSubLang);
    Widget pick(String now, List<(String, bool, bool, VoidCallback)> rows) => PopupMenuButton<int>(
          tooltip: '',
          position: PopupMenuPosition.under,
          onSelected: (i) {
            rows[i].$4();
            setState(() {});
          },
          itemBuilder: (_) => [for (var i = 0; i < rows.length; i++) CheckedPopupMenuItem(value: i, checked: rows[i].$2, enabled: rows[i].$3, child: Text(rows[i].$1))],
          // A grey pill like the scores', in the accent colour (as in the web apps).
          child: Container(
            margin: const EdgeInsets.symmetric(vertical: 3),
            padding: const EdgeInsets.fromLTRB(10, 3, 4, 3),
            decoration: BoxDecoration(color: context.hair, borderRadius: BorderRadius.circular(6)),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Flexible(child: Text(now, style: TextStyle(color: context.accent))),
              Icon(Icons.arrow_drop_down, color: context.accent),
            ]),
          ),
        );
    final faint = TextStyle(color: context.faint);
    return Padding(
      padding: const EdgeInsets.only(top: 14),
      child: Table(columnWidths: const {0: IntrinsicColumnWidth()}, defaultVerticalAlignment: TableCellVerticalAlignment.middle, children: [
        if (auds.isNotEmpty)
          TableRow(children: [
            Padding(padding: const EdgeInsets.only(right: 16), child: Text(tr('Audio'), style: faint)),
            Align(alignment: Alignment.centerLeft, child: pick(a >= 0 ? _audioName(auds[a]) : '–', [
              for (var i = 0; i < auds.length; i++) (_audioName(auds[i]), i == a, audioCode(auds[i]).isNotEmpty, () => rememberTracks(api, item, audio: audioCode(auds[i]))),
            ])),
          ]),
        TableRow(children: [
          Padding(padding: const EdgeInsets.only(right: 16), child: Text(tr('Subtitles'), style: faint)),
          Align(alignment: Alignment.centerLeft, child: pick(sub >= 0 ? _subName(subs[sub], sub) : tr('none'), [
            (tr('None'), sub < 0, true, () => rememberTracks(api, item, subtitle: 'off')),
            for (var i = 0; i < subs.length; i++) (_subName(subs[i], i), i == sub, lang2('${subs[i]['language'] ?? ''}').isNotEmpty, () => rememberTracks(api, item, subtitle: subCode(subs[i]))),
          ])),
        ]),
      ]),
    );
  }

  /// Name and value in rows; a value is a text or a widget (the collections' links).
  Widget _kv(List<List<Object>> rows) => Table(
        columnWidths: const {0: IntrinsicColumnWidth()},
        defaultVerticalAlignment: TableCellVerticalAlignment.top,
        children: [
          for (final r in rows)
            TableRow(children: [
              Padding(padding: const EdgeInsets.only(right: 16, bottom: 3), child: Text('${r[0]}', style: TextStyle(color: context.faint))),
              Padding(padding: const EdgeInsets.only(bottom: 3), child: r[1] is Widget ? r[1] as Widget : Text('${r[1]}')),
            ]),
        ],
      );

  /// Opens a collection the title is in: its library filtered to it, as in the web app.
  Future<void> _openCollection(String name, String sectionId) async {
    try {
      final s = (await api.sections()).where((s) => '${s['key']}' == sectionId).firstOrNull;
      if (s == null || !mounted) return;
      await Navigator.push(context, MaterialPageRoute(builder: (_) => LibraryScreen(api: api, section: s, collection: name)));
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  }

  /// The mark of a review site in front of its score (drawn in code, like the web app's).
  /// The small logo in front of a link, in the manner of the scores' marks.
  Widget? _linkMark(String site) {
    Widget dot(Color c) => Container(width: 7, height: 7, margin: const EdgeInsets.symmetric(horizontal: .5), decoration: BoxDecoration(color: c, shape: BoxShape.circle));
    Widget box(String t, Color bg, Color fg) => Container(
          height: 16,
          padding: const EdgeInsets.symmetric(horizontal: 4),
          alignment: Alignment.center,
          decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(3)),
          child: Text(t, style: TextStyle(color: fg, fontWeight: FontWeight.w900, fontSize: 10, height: 1)),
        );
    switch (site) {
      case 'IMDb':
      case 'TMDB':
        return SizedBox(height: 16, child: FittedBox(child: _mark(site.toLowerCase(), '')));
      case 'Rotten Tomatoes':
        return SizedBox(height: 16, child: FittedBox(child: _mark('rotten_tomatoes', '100')));
      case 'Letterboxd':
        return Row(mainAxisSize: MainAxisSize.min, children: [dot(const Color(0xFFFF8000)), dot(const Color(0xFF00E054)), dot(const Color(0xFF40BCF4))]);
      case 'TVmaze':
        return box('TV', const Color(0xFF3C948B), Colors.white);
      case 'Wikipedia':
        return Container(
          width: 16,
          height: 16,
          alignment: Alignment.center,
          decoration: const BoxDecoration(color: Colors.white, shape: BoxShape.circle),
          child: const Text('W', style: TextStyle(color: Colors.black, fontFamily: 'serif', fontWeight: FontWeight.w600, fontSize: 11, height: 1)),
        );
      case 'Wikidata':
        return Row(mainAxisSize: MainAxisSize.min, children: [
          for (final (c, w) in const [(Color(0xFF990000), 2.0), (Color(0xFF339966), 3.0), (Color(0xFF006699), 2.0), (Color(0xFF990000), 3.0), (Color(0xFF339966), 2.0)])
            Container(width: w, height: 12, margin: const EdgeInsets.only(right: 1), color: c),
        ]);
    }
    return null;
  }

  Widget _mark(String key, String score) {
    final n = double.tryParse(RegExp(r'[\d.]+').stringMatch(score) ?? '') ?? 0;
    Widget box(String t, Color bg, Color fg, {double w = 38, double r = 4}) => Container(
          width: w,
          height: 24,
          alignment: Alignment.center,
          decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(r)),
          child: Text(t, style: TextStyle(color: fg, fontWeight: FontWeight.w900, fontSize: 13)),
        );
    switch (key) {
      case 'imdb':
        return box('IMDb', const Color(0xFFF5C518), Colors.black, w: 44);
      case 'rotten_tomatoes':
        return n >= 60
            ? Stack(alignment: Alignment.center, children: const [
                Icon(Icons.circle, size: 26, color: Color(0xFFFA320A)),
                Positioned(top: 0, child: Icon(Icons.eco, size: 12, color: Color(0xFF00912D))),
              ])
            : const Icon(Icons.star, size: 26, color: Color(0xFF0AC855));
      case 'rotten_tomatoes_audience':
        final pct = score.contains('/5') ? n * 20 : (score.contains('/10') ? n * 10 : n);
        // (Below 60 % tipped over, as Rotten Tomatoes shows it.)
        const corn = Text('🍿', style: TextStyle(fontSize: 22));
        return pct >= 60 ? corn : Transform.rotate(angle: 1.75, child: const Opacity(opacity: .6, child: corn));
      case 'metacritic':
        return box('M', n >= 61 ? const Color(0xFF00CE7A) : (n >= 40 ? const Color(0xFFFFBD3F) : const Color(0xFFFF6874)), const Color(0xFF1A1A1A), w: 26, r: 5);
      default:
        return Container(
          width: 46,
          height: 24,
          alignment: Alignment.center,
          decoration: BoxDecoration(gradient: const LinearGradient(colors: [Color(0xFF90CEA1), Color(0xFF3CBEC9), Color(0xFF00B3E5)]), borderRadius: BorderRadius.circular(12)),
          child: const Text('TMDB', style: TextStyle(color: Color(0xFF032541), fontWeight: FontWeight.w900, fontSize: 11)),
        );
    }
  }

  /// The title's logo (movie or show), when it has one, instead of its name; the name when it does not load.
  Widget _titleOrLogo(BuildContext context, Map<String, dynamic> item, String title, bool narrow) {
    final text = Text(title, style: narrow ? Theme.of(context).textTheme.titleLarge : Theme.of(context).textTheme.headlineMedium);
    final logo = '${item['clearLogo'] ?? ''}';
    if (logo.isEmpty || item['type'] == 'episode' || item['type'] == 'season') return text;
    return keptImage(api.img(logo), headers: api.auth, fit: BoxFit.contain, alignment: Alignment.centerLeft, semanticLabel: title,
        errorBuilder: (_, _, _) => text,
        frameBuilder: (_, child, _, _) => Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: ConstrainedBox(constraints: BoxConstraints(maxHeight: narrow ? 52 : 80, maxWidth: 420), child: child),
            ));
  }

  Widget _scores(Map<String, dynamic> r) {
    final chips = <Widget>[];
    for (final e in _scoreNames.entries) {
      final s = r[e.key];
      if (s is! Map || s['score'] == null || '${s['score']}'.isEmpty) continue;
      final count = s['count'] ?? s['votes'];
      chips.add(Tooltip(
        message: count != null ? '${e.value}: ${s['score']} · $count ${s['count_label'] == 'reviews' ? tr('reviews') : tr('votes')}' : '${e.value}: ${s['score']}',
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
          decoration: BoxDecoration(color: context.hair, borderRadius: BorderRadius.circular(6)),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            _mark(e.key, '${s['score']}'),
            const SizedBox(width: 8),
            Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text('${s['score']}', style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 16, height: 1.1)),
              Text(count != null ? '$count ${s['count_label'] == 'reviews' ? tr('reviews') : tr('votes')}' : e.value, style: TextStyle(fontSize: 11, color: context.faint)),
            ]),
          ]),
        ),
      ));
    }
    return Wrap(spacing: 8, runSpacing: 8, children: chips);
  }

  Widget _toggle(IconData icon, bool on, String tip, VoidCallback onTap) =>
      IconButton(tooltip: tip, onPressed: onTap, icon: Icon(icon, color: on ? context.accent : null), style: IconButton.styleFrom(backgroundColor: context.hair));

  /// A round icon button like the toggles, for a plain action.
  Widget _round(IconData icon, String tip, VoidCallback onTap) => _toggle(icon, false, tip, onTap);

  /// "…" at the end of the button row, as in the web app: what is used less often.
  Widget _moreMenu(Map<String, dynamic> item, bool playable) {
    final type = '${item['type']}';
    final present = item['missing'] != true;
    return PopupMenuButton<String>(
      tooltip: tr('More'),
      style: IconButton.styleFrom(backgroundColor: context.hair),
      icon: const Icon(Icons.more_horiz),
      onSelected: (v) {
        switch (v) {
          // On another device of yours (the TV): it resumes there where you left off.
          case 'playon': playOnDialog(context, api, versioned(item));
          case 'download': downloadDialog(context, api, [item]);
          case 'guest': guestLinkDialog(context, api, item);
          case 'offline': keepOfflineDialog(context, api, item);
          case 'playlist': addToPlaylistDialog(context, api, key, item: item);
          case 'history': historyDialog(context, api, item);
          case 'report': reportDialog(context, api, item);
        }
      },
      itemBuilder: (_) => [
        if (playable && present) PopupMenuItem(value: 'playon', child: Text(tr('Play on …'))),
        if (DownloadRights.allowed && (playable || type == 'show' || type == 'season') && present) PopupMenuItem(value: 'download', child: Text(tr('Download'))),
        if (Offline.of(api).enabled && type == 'show' && present) PopupMenuItem(value: 'offline', child: Text(tr('On the go…'))),
        if (GuestLinks.allowed && (type == 'movie' || type == 'episode') && present) PopupMenuItem(value: 'guest', child: Text(tr('Guest link…'))),
        if (playable || type == 'episode') PopupMenuItem(value: 'playlist', child: Text(tr('Add to playlist'))),
        PopupMenuItem(value: 'history', child: Text(tr('History'))),
        if (playable) PopupMenuItem(value: 'report', child: Text(tr('Report a problem…'))),
      ],
    );
  }

  /// Five stars on the server's 0-10 scale (each star is worth 2); "löschen" removes the rating.
  /// Each star is a 40-point target, big enough for a finger.
  Widget _stars(Map<String, dynamic> item) {
    final cur = ((item['userRating'] ?? 0) as num).round();
    const box = 40.0;
    return Row(mainAxisSize: MainAxisSize.min, children: [
      for (var i = 1; i <= 5; i++)
        // Left half of a star = half a star, right half = the whole star (as in the web app).
        Tooltip(
          message: tr('{i}.5 or {i2} {i3}', {'i': i - 1, 'i2': i, 'i3': i == 1 ? tr('star') : tr('stars')}),
          waitDuration: const Duration(milliseconds: 600),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTapUp: (d) => rate(d.localPosition.dx < box / 2 ? i * 2 - 1 : i * 2),
            child: SizedBox(
              width: box,
              height: box,
              child: Icon(cur >= i * 2 ? Icons.star : (cur == i * 2 - 1 ? Icons.star_half : Icons.star_border), color: cur >= i * 2 - 1 ? context.accent : context.ghost, size: 32),
            ),
          ),
        ),
      if (cur > 0) TextButton(onPressed: () => rate(-1), child: Text(tr('clear'))),
    ]);
  }

  Widget _fileInfo(Map<String, dynamic> item, Map media) {
    final type = item['type'];
    final parts = (media['Part'] as List?) ?? const [];
    // Languages by name, as in the web apps ("English, French", not "eng, fre").
    String subLabel(dynamic s) {
      if (s is! Map) return '${s ?? ''}';
      final lang = '${s['language'] ?? ''}';
      return lang.isNotEmpty ? _langName(lang) : '${s['file'] ?? s['codec'] ?? ''}';
    }
    final subs = ((media['subtitles'] as List?) ?? const []).map(subLabel).where((s) => s.isNotEmpty).toSet().join(', ');
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(color: context.hair, borderRadius: BorderRadius.circular(8)),
      child: _kv([
        [tr('File type'), '${_container(media)}${media['size'] != null ? ' · ${fmtSize(media['size'])}' : ''}'],
        if (type != 'track')
          [
            tr('Video'),
            media['videoCodec'] == null
                ? tr('unknown')
                : ['${media['videoCodec']}'.toUpperCase(), '${media['width']}×${media['height']}', if ((media['bitDepth'] ?? 0) > 8) '${media['bitDepth']}-bit'].join(' · ')
          ],
        [tr('Audio'), _audioTracks(media)],
        [tr('Bitrate'), media['bitrate'] != null ? '${((media['bitrate'] as num) / 1000).toStringAsFixed(1)} Mbit/s' : '–'],
        if (type != 'track') [tr('Subtitles'), subs.isEmpty ? tr('none') : subs],
        if (media['file'] != null) [tr('Path'), '${media['file']}'],
        if (parts.length > 1) [tr('Parts'), tr('{length} files, played one after the other', {'length': parts.length})],
      ]),
    );
  }

  Widget _person(Map<String, dynamic> p) {
    final name = '${p['name'] ?? '?'}';
    final src = p['thumb'] != null ? api.img('${p['thumb']}') : '${p['photo'] ?? ''}';
    final initials = name.split(' ').where((w) => w.isNotEmpty).map((w) => w[0]).take(2).join();
    return _Lit(builder: (lit, onLit) => InkWell(
      onHover: onLit,
      onFocusChange: onLit,
      borderRadius: BorderRadius.circular(8),
      onTap: () => Navigator.push(context, MaterialPageRoute(builder: (_) => PersonScreen(api: api, keyId: '${p['key'] ?? 'byname'}', name: name))),
      child: Container(
      width: 100 * castSize,
      margin: const EdgeInsets.only(right: 12),
      child: Column(children: [
        // (Its size fixed here: a CircleAvatar grows and shrinks over 200 ms, while the row's height follows the
        // slider at once, so a quick pull to small let the card run over the row's bottom.)
        Container(
          width: 76 * castSize,
          height: 76 * castSize,
          // (A ring under the mouse or in focus, as the posters' frame.)
          foregroundDecoration: lit ? BoxDecoration(shape: BoxShape.circle, border: Border.all(color: context.accent, width: 2)) : null,
          child: CircleAvatar(
            radius: 38 * castSize,
            backgroundColor: context.hair,
            foregroundImage: src.isEmpty ? null : ResizeImage(NetworkImage(src, headers: api.headersFor(src)), width: 200, policy: ResizeImagePolicy.fit),
            onForegroundImageError: src.isEmpty ? null : (_, _) {},
            child: Text(initials),
          ),
        ),
        const SizedBox(height: 6),
        Text(name, maxLines: 2, textAlign: TextAlign.center, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500)),
        if (p['role'] != null) Text('${p['role']}', maxLines: 1, textAlign: TextAlign.center, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 11, color: context.faint)),
      ]),
      ),
    ));
  }

  /// One episode: its picture with the progress bar and a mark when watched (a watched one is dimmed),
  /// title, length and summary. A long press marks it watched or not.
  Widget _episode(Map<String, dynamic> e) {
    final seen = ((e['viewCount'] ?? 0) as int) > 0;
    final off = (e['viewOffset'] ?? 0) as int;
    final dur = (e['duration'] ?? 0) as int;
    final missing = e['missing'] == true;
    final sub = [
      if (dur > 0) fmtMs(dur),
      if (off > 0 && dur > 0) tr('{fmtMs} left', {'fmtMs': fmtMs(dur - off)}),
      if (missing) tr('File missing'),
    ].join(' · ');
    return InkWell(
      onTap: () => openItem(context, api, e),
      onLongPress: () => setWatched('${e['ratingKey'] ?? e['id']}', seen),
      borderRadius: BorderRadius.circular(8),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(
            width: isNarrow(context) ? 120 : 160,
            child: AspectRatio(
              aspectRatio: 16 / 9,
              child: ClipRRect(
                borderRadius: BorderRadius.circular(6),
                child: Stack(fit: StackFit.expand, children: [
                  Container(color: context.hair),
                  Opacity(opacity: seen || missing ? .5 : 1, child: keptImage(api.img(e['thumb'], px: 360), headers: api.auth, fit: BoxFit.cover, cacheWidth: 360, errorBuilder: (_, _, _) => const SizedBox.shrink())),
                  if (missing) const Center(child: Icon(Icons.delete, color: Colors.redAccent, size: 30)),
                  if (seen && !missing)
                    Positioned(
                      top: 4,
                      right: 4,
                      child: Container(
                        width: 20,
                        height: 20,
                        decoration: const BoxDecoration(shape: BoxShape.circle, color: Color(0xB80E1013)),
                        child: const Icon(Icons.check, size: 14, color: Colors.white),
                      ),
                    ),
                  if (off > 0 && dur > 0) Positioned(left: 0, right: 0, bottom: 0, child: LinearProgressIndicator(value: (off / dur).clamp(0, 1).toDouble(), minHeight: 3)),
                ]),
              ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(e['index'] != null ? '${e['index']}. ${e['title']}' : '${e['title']}', style: TextStyle(fontWeight: FontWeight.w600, color: seen ? context.dim : null)),
              if (sub.isNotEmpty) Text(sub, style: TextStyle(fontSize: 12, color: missing ? context.bad : context.faint)),
              if ('${e['summary'] ?? ''}'.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text('${e['summary']}', maxLines: 3, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, color: context.soft))),
            ]),
          ),
          if (!missing) IconButton(tooltip: off > 0 ? tr('Resume') : tr('Play'), onPressed: () => play(e), icon: Icon(Icons.play_circle_fill, color: context.accent)),
        ]),
      ),
    );
  }
}

/// A link in a line of text: the text's colour, the accent colour under the mouse or the remote (as in the web apps).
/// A title's plot, folded to six lines with "More" / "Less" under it when it is longer, as in the web apps.
class _Plot extends StatefulWidget {
  final String text;
  const _Plot(this.text, {super.key});
  @override
  State<_Plot> createState() => _PlotState();
}

class _PlotState extends State<_Plot> {
  static const lines = 6;
  bool open = false;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, box) {
        final style = DefaultTextStyle.of(context).style;
        final tp = TextPainter(text: TextSpan(text: widget.text, style: style), maxLines: lines, textDirection: Directionality.of(context), textScaler: MediaQuery.textScalerOf(context))
          ..layout(maxWidth: box.maxWidth);
        final long = tp.didExceedMaxLines;
        tp.dispose();
        return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          AnimatedSize(
            duration: const Duration(milliseconds: 200),
            alignment: Alignment.topCenter,
            child: Text(widget.text, maxLines: open ? null : lines, overflow: open ? null : TextOverflow.ellipsis),
          ),
          if (long)
            TextButton.icon(
              style: TextButton.styleFrom(padding: const EdgeInsets.symmetric(horizontal: 6), minimumSize: const Size(0, 32), foregroundColor: context.dim),
              onPressed: () => setState(() => open = !open),
              iconAlignment: IconAlignment.end,
              icon: AnimatedRotation(turns: open ? .5 : 0, duration: const Duration(milliseconds: 200), child: const Icon(Icons.expand_more, size: 18)),
              label: Text(open ? tr('Less') : tr('More')),
            ),
        ]);
      });
}

class _Link extends StatefulWidget {
  final String text;
  final VoidCallback onTap;
  final Widget? mark; // the site's logo in front
  const _Link(this.text, this.onTap, {this.mark});
  @override
  State<_Link> createState() => _LinkState();
}

class _LinkState extends State<_Link> {
  bool hot = false;
  @override
  Widget build(BuildContext context) => InkWell(
        onTap: widget.onTap,
        onHover: (v) => setState(() => hot = v),
        onFocusChange: (v) => setState(() => hot = v),
        borderRadius: BorderRadius.circular(4),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          if (widget.mark != null) ...[const SizedBox(width: 4), widget.mark!, const SizedBox(width: 5)],
          Text(widget.text, style: TextStyle(color: hot ? context.accent : null)),
        ]),
      );
}

/// Something that looks different under the mouse or in focus: [builder] gets whether it is, and what to tell it with.
class _Lit extends StatefulWidget {
  final Widget Function(bool lit, ValueChanged<bool> onLit) builder;
  const _Lit({required this.builder});
  @override
  State<_Lit> createState() => _LitState();
}

class _LitState extends State<_Lit> {
  bool lit = false;
  @override
  Widget build(BuildContext context) => widget.builder(lit, (v) {
        if (mounted) setState(() => lit = v);
      });
}
