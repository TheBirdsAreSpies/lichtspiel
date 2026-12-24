import 'dart:async';
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../theme.dart';
import 'dashboard.dart' show fmtAgo;
import 'detail.dart';
import 'downloads.dart';

/// The bell (with the owner's "Notifications" on): new episodes of shows you watch, downloads that are ready,
/// wishes that arrived and what plugins report, as in the web apps. Asked for every minute while the app runs.
class Notices extends ChangeNotifier {
  Notices._(this.api);
  final Api api;
  static final _all = <String, Notices>{};
  static Notices of(Api api) => _all.putIfAbsent(api.base, () => Notices._(api));

  bool enabled = false;
  int unread = 0;
  List<Map<String, dynamic>> list = [];
  Timer? _timer;
  int _changes = 0; // bumped by each change made here: an answer asked for before it is out of date

  void start(bool on) {
    enabled = on;
    _timer?.cancel();
    if (on) {
      load();
      _timer = Timer.periodic(const Duration(minutes: 1), (_) => load());
    }
    notifyListeners();
  }

  void stop() => _timer?.cancel();

  Future<void> load() async {
    if (!enabled) return;
    final at = _changes;
    try {
      final r = await api.get('/api/notifications');
      if (at != _changes) return;
      unread = ((r['unread'] ?? 0) as num).toInt();
      list = [for (final n in (r['notifications'] as List? ?? const [])) Map<String, dynamic>.from(n as Map)];
      notifyListeners();
    } catch (_) {} // the server away for a moment: asked again in a minute
  }

  Future<void> read(Map<String, dynamic> n) async {
    if (n['read'] == true) return;
    _changes++;
    n['read'] = true;
    unread = (unread - 1).clamp(0, 1 << 30);
    notifyListeners();
    try {
      await api.post('/api/notifications/read', {'id': n['id']});
    } catch (_) {}
  }

  Future<void> readAll() async {
    _changes++;
    for (final n in list) {
      n['read'] = true;
    }
    unread = 0;
    notifyListeners();
    try {
      await api.post('/api/notifications/read', {});
    } catch (_) {}
  }

  Future<void> clear() async {
    _changes++;
    list = [];
    unread = 0;
    notifyListeners();
    try {
      await api.delete('/api/notifications');
    } catch (_) {}
  }
}

/// What a notification says: its headline and the line under it.
(String, String) noticeText(Map<String, dynamic> n) {
  final item = n['item'] is Map ? n['item'] as Map : const {};
  final title = '${item['title'] ?? ''}';
  final count = ((n['count'] ?? 1) as num).toInt();
  switch (n['kind']) {
    case 'episode':
      return (count > 1 ? tr('{n} new episodes of {show}', {'n': count, 'show': title}) : tr('New episode of {show}', {'show': title}), '${n['detail'] ?? ''}');
    case 'download':
      return (tr('Your download is ready'), title);
    case 'wish':
      return (tr('Your wish is here'), title);
    default:
      return ('${n['text'] ?? ''}', title);
  }
}

/// The bell in a bar, with how many are new; it opens the list.
class NoticeBell extends StatelessWidget {
  final Api api;
  const NoticeBell({super.key, required this.api});
  @override
  Widget build(BuildContext context) {
    final bell = Notices.of(api);
    return ListenableBuilder(
      listenable: bell,
      builder: (context, _) => !bell.enabled
          ? const SizedBox.shrink()
          : IconButton(
              tooltip: bell.unread > 0 ? tr('{n} new notifications', {'n': bell.unread}) : tr('Notifications'),
              onPressed: () => Navigator.push(context, MaterialPageRoute(builder: (_) => NoticesScreen(api: api))),
              icon: Badge(
                isLabelVisible: bell.unread > 0,
                label: Text(bell.unread > 9 ? '9+' : '${bell.unread}'),
                child: Icon(bell.unread > 0 ? Icons.notifications : Icons.notifications_none),
              ),
            ),
    );
  }
}

class NoticesScreen extends StatefulWidget {
  final Api api;
  const NoticesScreen({super.key, required this.api});
  @override
  State<NoticesScreen> createState() => _NoticesScreenState();
}

class _NoticesScreenState extends State<NoticesScreen> {
  late final bell = Notices.of(widget.api);

  @override
  void initState() {
    super.initState();
    bell.load();
  }

  void open(Map<String, dynamic> n) {
    bell.read(n);
    final item = n['item'] is Map ? n['item'] as Map : null;
    final Widget? page = n['kind'] == 'download'
        ? DownloadsScreen(api: widget.api)
        : n['kind'] == 'episode' && n['count'] == 1 && n['latest'] != null
            ? DetailScreen(api: widget.api, id: '${n['latest']}')
            : item != null
                ? DetailScreen(api: widget.api, id: '${item['ratingKey']}')
                : null;
    if (page != null) Navigator.push(context, MaterialPageRoute(builder: (_) => page));
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: bell,
      builder: (context, _) {
        final now = DateTime.now().millisecondsSinceEpoch / 1000;
        return Scaffold(
          appBar: AppBar(title: Text(tr('Notifications')), actions: [
            if (bell.unread > 0) TextButton(onPressed: bell.readAll, child: Text(tr('Mark all as read'))),
            if (bell.list.isNotEmpty) IconButton(tooltip: tr('Clear all'), onPressed: bell.clear, icon: const Icon(Icons.delete_sweep_outlined)),
          ]),
          body: bell.list.isEmpty
              ? Center(
                  child: Padding(
                    padding: const EdgeInsets.all(32),
                    child: Text(tr('Nothing new. New episodes of shows you watch or have on your watchlist, downloads that are ready and wishes that arrived show up here.'),
                        textAlign: TextAlign.center, style: TextStyle(color: context.faint)),
                  ),
                )
              : ListView(children: [
                  for (final n in bell.list)
                    () {
                      final (head, line) = noticeText(n);
                      final item = n['item'] is Map ? n['item'] as Map : null;
                      final thumb = item?['thumb'];
                      return ListTile(
                        leading: thumb != null
                            ? ClipRRect(
                                borderRadius: BorderRadius.circular(4),
                                child: Image.network(widget.api.img('$thumb', px: 100), headers: widget.api.auth, width: 40, height: 60, fit: BoxFit.cover, cacheWidth: 100, errorBuilder: (_, _, _) => const SizedBox(width: 40, height: 60)),
                              )
                            : const SizedBox(width: 40, child: Icon(Icons.notifications_none)),
                        title: Text(head, style: TextStyle(fontWeight: n['read'] == true ? FontWeight.normal : FontWeight.w700)),
                        subtitle: Text([if (line.isNotEmpty) line, fmtAgo((n['at'] ?? 0) as num, now)].join(' · '), style: TextStyle(color: context.faint)),
                        trailing: n['read'] == true ? null : Icon(Icons.circle, size: 10, color: context.accent),
                        onTap: () => open(n),
                      );
                    }(),
                ]),
        );
      },
    );
  }
}
