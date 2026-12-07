import 'dart:async';
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../theme.dart';
import '../widgets/poster.dart';
import '../widgets/states.dart';
import '../i18n.dart';
import 'home.dart' show openItem;

/// Opens the search, as a page of its own (back returns to where it was opened), with [text] typed already.
Future<void> openSearch(BuildContext context, Api api, [String text = '']) =>
    Navigator.push(context, MaterialPageRoute(builder: (_) => SearchScreen(api: api, initial: text)));

/// The search button for a screen's bar.
Widget searchButton(BuildContext context, Api api) => IconButton(tooltip: tr('Search'), icon: const Icon(Icons.search), onPressed: () => openSearch(context, api));

/// The search, as the web apps' (GET /hubs/search; the server finds titles also with a typo, by year
/// ("coup 2014"), episode ("simpsons s02e05"), genre, studio or person, and words of several of them
/// ("nolan 2010")). The results grouped by kind when there are several, as in the Vue app.
class SearchScreen extends StatefulWidget {
  final Api api;
  final String initial;
  const SearchScreen({super.key, required this.api, this.initial = ''});
  @override
  State<SearchScreen> createState() => _SearchScreenState();
}

class _SearchScreenState extends State<SearchScreen> {
  static const kinds = {
    'movie': 'Movies',
    'show': 'Shows',
    'season': 'Seasons',
    'episode': 'Episodes',
    'artist': 'Artists',
    'album': 'Albums',
    'track': 'Songs',
    'clip': 'Videos',
    'photo': 'Photos',
    'collection': 'Collections',
  };

  late final field = TextEditingController(text: widget.initial);
  List<Map<String, dynamic>>? results;
  Object? error;
  bool searching = false;
  Timer? typing;
  int gen = 0; // a slow answer to an older search is dropped

  @override
  void initState() {
    super.initState();
    if (widget.initial.trim().isNotEmpty) run(widget.initial);
  }

  @override
  void dispose() {
    typing?.cancel();
    field.dispose();
    super.dispose();
  }

  /// Searches a moment after the typing stops (Enter searches at once), as the web apps.
  void typed(String q) {
    setState(() {}); // the clear button
    typing?.cancel();
    typing = Timer(const Duration(milliseconds: 350), () => run(q));
  }

  Future<void> run(String q) async {
    typing?.cancel();
    final my = ++gen;
    if (q.trim().isEmpty) {
      return setState(() {
        results = null;
        error = null;
        searching = false;
      });
    }
    setState(() => searching = true);
    try {
      final r = await widget.api.search(q.trim());
      if (mounted && my == gen) {
        setState(() {
          results = r;
          error = null;
        });
      }
    } catch (e) {
      if (mounted && my == gen) setState(() => error = e);
    } finally {
      if (mounted && my == gen) setState(() => searching = false);
    }
  }

  void clear() {
    field.clear();
    run('');
  }

  @override
  Widget build(BuildContext context) {
    final api = widget.api;
    final r = results;
    // By kind, in the order they first come (the server sends the best first).
    final groups = <String, List<Map<String, dynamic>>>{};
    for (final it in r ?? const <Map<String, dynamic>>[]) {
      groups.putIfAbsent(kinds.containsKey(it['type']) ? '${it['type']}' : 'other', () => []).add(it);
    }
    return Scaffold(
      appBar: AppBar(
        title: TextField(
          controller: field,
          autofocus: true,
          textInputAction: TextInputAction.search,
          onChanged: typed,
          onSubmitted: run,
          decoration: InputDecoration(hintText: tr('Search…'), border: InputBorder.none),
        ),
        actions: [
          if (searching)
            const Padding(padding: EdgeInsets.all(16), child: SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2)))
          else if (field.text.isNotEmpty)
            IconButton(tooltip: tr('Clear'), icon: const Icon(Icons.close), onPressed: clear),
        ],
      ),
      body: error != null
          ? ErrorView(error: error!, onRetry: () => run(field.text))
          : r == null
              ? searching
                  ? const GridSkeleton()
                  : Center(
                      child: Padding(
                        padding: const EdgeInsets.all(32),
                        child: Column(mainAxisSize: MainAxisSize.min, children: [
                          Icon(Icons.search, size: 48, color: context.faint),
                          const SizedBox(height: 12),
                          Text(
                            tr('Titles, people, genres, studios and years – also with a typo, as “coup 2014”, “nolan drama” or “simpsons s02e05”.'),
                            textAlign: TextAlign.center,
                            style: TextStyle(color: context.dim),
                          ),
                        ]),
                      ),
                    )
              : r.isEmpty
                  ? ErrorView(error: tr('Nothing found.'), icon: Icons.search_off)
                  : ListView(padding: const EdgeInsets.fromLTRB(16, 8, 16, 24), children: [
                      for (final g in groups.entries) ...[
                        if (groups.length > 1)
                          Padding(
                            padding: const EdgeInsets.only(top: 12, bottom: 10),
                            child: Text.rich(TextSpan(children: [
                              TextSpan(text: tr(kinds[g.key] ?? 'Other'), style: Theme.of(context).textTheme.titleMedium),
                              TextSpan(text: '  ${g.value.length}', style: TextStyle(color: context.dim)),
                            ])),
                          ),
                        Wrap(spacing: 12, runSpacing: 16, children: [for (final i in g.value) Poster(api: api, item: i, onTap: () => openItem(context, api, i))]),
                      ],
                    ]),
    );
  }
}
