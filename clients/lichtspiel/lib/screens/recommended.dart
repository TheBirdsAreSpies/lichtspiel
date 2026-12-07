import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../widgets/poster.dart';
import '../widgets/states.dart';
import '../i18n.dart';
import 'home.dart' show openItem;

/// A library's **Recommended** page, as in the web app: the server's rows for it (continue watching,
/// recently released and added, today's genre or person, unwatched picks, because you watched …,
/// the time of year, recently watched).
class RecommendedScreen extends StatefulWidget {
  final Api api;
  final Map<String, dynamic> section;
  const RecommendedScreen({super.key, required this.api, required this.section});
  @override
  State<RecommendedScreen> createState() => _RecommendedScreenState();
}

class _RecommendedScreenState extends State<RecommendedScreen> {
  late Future<List<Map<String, dynamic>>> data = widget.api.sectionHubs('${widget.section['key']}');

  Future<void> reload() async {
    setState(() { data = widget.api.sectionHubs('${widget.section['key']}'); });
    await data.catchError((_) => <Map<String, dynamic>>[]);
  }

  @override
  Widget build(BuildContext context) {
    final api = widget.api;
    return Scaffold(
      appBar: AppBar(title: Text('${widget.section['title']} · ${tr('Recommended')}')),
      body: FutureBuilder<List<Map<String, dynamic>>>(
        future: data,
        builder: (context, snap) {
          if (snap.hasError) return ErrorView(error: snap.error!, onRetry: reload);
          if (!snap.hasData) return const RowsSkeleton();
          final hubs = snap.data!.where((h) => ((h['Metadata'] as List?) ?? const []).isNotEmpty).toList();
          if (hubs.isEmpty) return ErrorView(error: tr('Nothing to recommend yet. Rows appear once the library has titles.'), icon: Icons.auto_awesome_outlined);
          return RefreshIndicator(
            onRefresh: reload,
            child: ListView(padding: const EdgeInsets.only(bottom: 16), children: [
              for (final hub in hubs) _row(context, api, hub),
            ]),
          );
        },
      ),
    );
  }

  Widget _row(BuildContext context, Api api, Map<String, dynamic> hub) {
    final items = (hub['Metadata'] as List).map((e) => Map<String, dynamic>.from(e)).toList();
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Padding(padding: const EdgeInsets.fromLTRB(16, 20, 16, 8), child: Text(tr('${hub['title']}'), style: Theme.of(context).textTheme.titleMedium)),
      SizedBox(
        height: 280,
        child: ListView.separated(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(horizontal: 16),
          itemCount: items.length,
          separatorBuilder: (_, _) => const SizedBox(width: 12),
          itemBuilder: (_, i) => Poster(api: api, item: items[i], onTap: () => openItem(context, api, items[i])),
        ),
      ),
    ]);
  }
}
