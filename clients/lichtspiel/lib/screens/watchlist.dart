import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../widgets/glass.dart';
import '../widgets/account.dart';
import '../widgets/poster.dart';
import 'detail.dart';
import 'library.dart' show showFilters, filterName, valueName;
import '../widgets/bar.dart';
import '../widgets/states.dart';
import '../theme.dart';
import '../i18n.dart';
import 'search.dart';

/// What you want to watch later, with the type, sort, year and title filters of the web app.
class WatchlistScreen extends StatefulWidget {
  final Api api;
  const WatchlistScreen({super.key, required this.api});
  @override
  State<WatchlistScreen> createState() => _WatchlistScreenState();
}

class _WatchlistScreenState extends State<WatchlistScreen> {
  static Map<String, String> get sorts => {
    '': tr('Added to the watchlist (newest)'),
    'oldest': tr('Added to the watchlist (oldest)'),
    'title': tr('Title'),
    'year': tr('Year'),
    'rating': tr('Rating'),
    'added_at': tr('Added to the library'),
  };
  String type = '', sort = '';
  final filters = <String, String>{};
  FilterSource? _filterSource; // the filters with the values found on the watchlist (per type)
  FilterSource get filterSource {
    final s = widget.api.watchlistFilters(q);
    if (_filterSource?.url != s.url) _filterSource = s;
    return _filterSource!;
  }
  final search = TextEditingController(), from = TextEditingController(), to = TextEditingController();
  List<Map<String, dynamic>>? items;
  Object? error;
  int gen = 0;

  @override
  void initState() {
    super.initState();
    reload();
  }

  /// What the list is asked for with (the filter menu counts on the same).
  Map<String, String> get q => {
        if (type.isNotEmpty) 'type': type,
        if (sort.isNotEmpty) 'sort': sort,
        if (from.text.trim().isNotEmpty) 'year>': from.text.trim(),
        if (to.text.trim().isNotEmpty) 'year<': to.text.trim(),
        if (search.text.trim().isNotEmpty) 'q': search.text.trim(),
        ...filters,
      };

  Future<void> reload() async {
    final my = ++gen;
    filterSource.prefetch();
    setState(() => error = null);
    try {
      final r = await widget.api.watchlist(q);
      if (mounted && my == gen) setState(() => items = r);
    } catch (e) {
      if (mounted && my == gen) setState(() => error = e);
    }
  }

  Future<void> openFilters() async {
    try {
      await filterSource.kinds();
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
      return;
    }
    if (!mounted) return;
    await showFilters(context, source: () => filterSource, filters: filters, onChanged: reload);
    if (mounted) setState(() {});
  }

  /// Phones: the year range, which has no room in the bar.
  Future<void> openYears() async {
    await showModalBottomSheet(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      showDragHandle: true,
      builder: (ctx) => Padding(
        padding: EdgeInsets.fromLTRB(16, 0, 16, 16 + MediaQuery.viewInsetsOf(ctx).bottom),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(tr('Year'), style: Theme.of(ctx).textTheme.titleSmall),
          const SizedBox(height: 8),
          Row(children: [Expanded(child: field(from, tr('from'), null, number: true)), const SizedBox(width: 12), Expanded(child: field(to, tr('to'), null, number: true))]),
          const SizedBox(height: 16),
          Align(alignment: Alignment.centerRight, child: FilledButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('Apply')))),
        ]),
      ),
    );
    if (mounted) reload();
  }

  Widget field(TextEditingController c, String hint, double? w, {bool number = false}) => SizedBox(
        width: w,
        child: TextField(
          controller: c,
          keyboardType: number ? TextInputType.number : TextInputType.text,
          decoration: InputDecoration(isDense: true, hintText: hint, border: const OutlineInputBorder()),
          onSubmitted: (_) => reload(),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final list = items;
    final narrow = isNarrow(context);
    final years = (from.text.trim().isNotEmpty ? 1 : 0) + (to.text.trim().isNotEmpty ? 1 : 0);
    final types = SegmentedButton<String>(
      showSelectedIcon: false,
      segments: [
        ButtonSegment(value: '', label: Text(tr('All'))),
        ButtonSegment(value: 'movie', label: Text(tr('Movies'))),
        ButtonSegment(value: 'show', label: Text(tr('Shows'))),
        ButtonSegment(value: 'episode', label: Text(tr('Episodes'))),
      ],
      selected: {type},
      onSelectionChanged: (s) {
        type = s.first;
        filters.clear(); // the kinds of filter differ per type
        reload();
      },
    );
    final compact = Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 4, 0),
      child: Column(children: [
        SizedBox(width: double.infinity, child: types),
        const SizedBox(height: 8),
        Row(children: [
          Expanded(child: field(search, tr('Filter by title'), null)),
          IconButton(tooltip: 'Filter', onPressed: openFilters, icon: Badge(isLabelVisible: filters.isNotEmpty, label: Text('${filters.length}'), child: const Icon(Icons.filter_list))),
          PopupMenuButton<String>(
            tooltip: tr('Sort: {sorts}', {'sorts': sorts[sort]}),
            icon: const Icon(Icons.sort),
            onSelected: (v) {
              sort = v;
              reload();
            },
            itemBuilder: (_) => [for (final e in sorts.entries) CheckedPopupMenuItem(value: e.key, checked: e.key == sort, child: Text(e.value))],
          ),
          IconButton(tooltip: tr('Year'), onPressed: openYears, icon: Badge(isLabelVisible: years > 0, label: Text('$years'), child: const Icon(Icons.date_range_outlined))),
        ]),
      ]),
    );
    return GlassPage(
        title: narrow && list != null
            ? Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(tr('Watchlist')),
                Text(list.length == 1 ? tr('1 item') : tr('{length} items', {'length': list.length}), style: TextStyle(fontSize: 12, color: context.dim)),
              ])
            : Text(tr('Watchlist')),
        actions: [searchButton(context, widget.api), AccountButton(api: widget.api)],
      head: Column(children: [
        if (narrow) compact else Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
          child: Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
            types,
            PopupMenuButton<String>(
              tooltip: tr('Sort'),
              onSelected: (v) {
                sort = v;
                reload();
              },
              itemBuilder: (_) => [for (final e in sorts.entries) CheckedPopupMenuItem(value: e.key, checked: e.key == sort, child: Text(e.value))],
              child: Chip(avatar: const Icon(Icons.sort, size: 18), label: Text(sorts[sort]!)),
            ),
            OutlinedButton.icon(onPressed: openFilters, icon: const Icon(Icons.filter_list), label: Text(filters.isNotEmpty ? tr('Filter ({length})', {'length': filters.length}) : 'Filter')),
            field(search, tr('Filter by title'), 170),
            field(from, tr('Year from'), 115, number: true),
            field(to, tr('Year to'), 115, number: true),
            if (list != null) Text(list.length == 1 ? tr('1 item') : tr('{length} items', {'length': list.length}), style: TextStyle(color: context.dim)),
          ]),
        ),
        if (filters.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
            child: Align(
              alignment: Alignment.centerLeft,
              child: Wrap(spacing: 8, runSpacing: 4, children: [
                for (final e in filters.entries)
                  InputChip(
                    label: Text(e.value == 'true' ? filterName(e.key) : e.value == 'false' ? tr('{filterName}: no', {'filterName': filterName(e.key)}) : '${filterName(e.key)}: ${valueName(e.key, e.value)}'),
                    onDeleted: () {
                      filters.remove(e.key);
                      reload();
                    },
                  ),
                if (filters.length > 1)
                  TextButton(
                    onPressed: () {
                      filters.clear();
                      reload();
                    },
                    child: Text(tr('Clear filters')),
                  ),
              ]),
            ),
          ),
      ]),
      body: (_, top) => Column(children: [
        Expanded(
          child: error != null
              ? ErrorView(error: error!, onRetry: reload)
              : list == null
                  ? Padding(padding: EdgeInsets.only(top: top), child: const GridSkeleton())
                  : list.isEmpty
                      ? ErrorView(
                          error: filters.isNotEmpty || years > 0 || search.text.trim().isNotEmpty || type.isNotEmpty
                              ? tr('Nothing on the watchlist matches these filters.')
                              : tr('Your watchlist is empty. Use “Add to watchlist” on a movie or a show.'),
                        )
                      : GridView.builder(
                          padding: EdgeInsets.fromLTRB(16, top + 16, 16, 16),
                          gridDelegate: PosterGrid(context),
                          itemCount: list.length,
                          itemBuilder: (_, i) => Poster(
                            api: widget.api,
                            item: list[i],
                            width: 170,
                            onTap: () async {
                              await Navigator.push(context, MaterialPageRoute(builder: (_) => DetailScreen(api: widget.api, id: '${list[i]['ratingKey']}')));
                              reload();
                            },
                          ),
                        ),
        ),
      ]),
    );
  }
}
