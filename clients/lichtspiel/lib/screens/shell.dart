import 'package:flutter/material.dart';
import '../api.dart';
import '../widgets/activity.dart';
import '../widgets/bar.dart';
import '../widgets/poster.dart';
import '../widgets/queue.dart';
import '../widgets/states.dart';
import '../widgets/together.dart';
import '../theme.dart';
import 'dashboard.dart';
import 'downloads.dart';
import 'home.dart';
import 'library.dart';
import 'playlists.dart';
import 'plugins.dart' show PluginPageScreen, pluginPanels;
import 'settings.dart';
import 'stats.dart';
import 'watchlist.dart';
import '../i18n.dart';
import '../remote.dart';

/// The icon of a library by its kind.
IconData sectionIcon(Object? type) => switch ('$type') {
      'show' => Icons.tv,
      'movie' => Icons.movie_outlined,
      'music' || 'artist' => Icons.library_music_outlined,
      'photo' => Icons.photo_library_outlined,
      _ => Icons.video_library_outlined,
    };

/// The frame around the main screens: Start, Bibliotheken, Merkliste, Playlists and Mehr, as a bar at the
/// bottom on a phone and a rail at the side on wider screens.
class AppShell extends StatefulWidget {
  final Api api;
  final VoidCallback onSignOut;
  const AppShell({super.key, required this.api, required this.onSignOut});
  @override
  State<AppShell> createState() => _AppShellState();
}

/// One place in the bar or the rail: its key (as in the web app's left menu: "s3", "playlists", "stats",
/// "p:wrapped"), icons, name and screen.
typedef _Dest = ({String key, IconData icon, IconData on, String label, Widget Function() page});

class _AppShellState extends State<AppShell> {
  String tab = 'home';
  bool admin = false;
  List<Map<String, dynamic>> sections = [], plugins = [];
  Map<String, dynamic> sidebar = {}; // the person's order of the left menu and what is unpinned (shared with the web app)

  /// Bumped when a tab is chosen again, so the watchlist and the playlists show what changed meanwhile.
  final version = <String, int>{};
  final built = <String>{'home'}; // tabs are built the first time they are chosen

  @override
  void initState() {
    super.initState();
    widget.api.get('/api/me').then((m) {
      if (mounted && m is Map) {
        DownloadRights.allowed = m['can_download'] == true;
        DownloadRights.convert = m['admin'] == true || m['allow_transcode'] != false;
        setState(() {
          Poster.admin = admin = m['admin'] == true;
          if (m['sidebar'] is Map) sidebar = Map<String, dynamic>.from(m['sidebar']);
        });
      }
      if (mounted && m is Map && m['admin'] == true) Activity.start(widget.api);
      // "Play on …": this app waits for orders once the server answers.
      if (mounted) RemotePlayer.start(context, widget.api);
    }).catchError((_) {});
    widget.api.sections().then((s) {
      if (mounted) setState(() => sections = s);
    }).catchError((_) {});
    pluginPanels(widget.api).then((p) {
      if (mounted) setState(() => plugins = p);
    }).catchError((_) {});
    TogetherInvites.start(context, widget.api);
  }

  /// As in the web app's left menu: each library, Playlists, Statistics and the plugins' pages, in the
  /// person's order; [hidden] gives the unpinned ones (they are under "More").
  List<_Dest> menu({required bool hidden}) {
    final api = widget.api;
    final on = {for (final p in plugins) '${p['id']}'};
    final all = <_Dest>[
      for (final s in sections)
        (
          key: 's${s['key']}',
          icon: sectionIcon(s['type']),
          on: sectionIcon(s['type']),
          label: '${s['title']}',
          page: () => LibraryScreen(key: ValueKey('lib${s['key']}'), api: api, section: s),
        ),
      (key: 'playlists', icon: Icons.playlist_play_outlined, on: Icons.playlist_play, label: tr('Playlists'), page: () => PlaylistsScreen(key: ValueKey('p${version['playlists'] ?? 0}'), api: api)),
      (key: 'stats', icon: Icons.insights_outlined, on: Icons.insights, label: tr('Statistics'), page: () => StatsScreen(api: api, admin: admin)),
      for (final p in plugins)
        if (p['sidebar'] == true)
          (key: 'p:${p['id']}', icon: Icons.extension_outlined, on: Icons.extension, label: '${p['name']}', page: () => PluginPageScreen(api: api, id: '${p['id']}', name: '${p['name']}', on: on)),
    ];
    final order = [for (final k in (sidebar['order'] as List? ?? const [])) '$k'];
    final off = {for (final k in (sidebar['hidden'] as List? ?? const [])) '$k'};
    int pos(_Dest d) => order.contains(d.key) ? order.indexOf(d.key) : order.length + all.indexOf(d);
    return (all..sort((a, b) => pos(a).compareTo(pos(b)))).where((d) => off.contains(d.key) == hidden).toList();
  }

  @override
  void dispose() {
    Activity.stop();
    TogetherInvites.stop();
    RemotePlayer.stop();
    super.dispose();
  }

  void go(String key) => setState(() {
        if (key != tab && (key == 'watchlist' || key == 'playlists')) version[key] = (version[key] ?? 0) + 1;
        tab = key;
        built.add(key);
      });

  /// On a phone the bar at the bottom: Start, Libraries (all of them in one list), Watchlist, Playlists, More.
  /// On a wider screen the rail at the side lists each library on its own, as the web app's left menu does.
  List<_Dest> dests(bool narrow) {
    final api = widget.api;
    _Dest home = (key: 'home', icon: Icons.home_outlined, on: Icons.home, label: tr('Home'), page: () => HomeScreen(api: api));
    _Dest watchlist = (key: 'watchlist', icon: Icons.bookmark_border, on: Icons.bookmark, label: tr('Watchlist'), page: () => WatchlistScreen(key: ValueKey('w${version['watchlist'] ?? 0}'), api: api));
    _Dest more(List<_Dest> extra) => (
          key: 'more',
          icon: Icons.more_horiz,
          on: Icons.more_horiz,
          label: tr('More'),
          page: () => MoreScreen(api: api, admin: admin, onSignOut: widget.onSignOut, stats: narrow, extra: [for (final d in extra) (icon: d.icon, label: d.label, page: d.page)]),
        );
    if (narrow) {
      return [
        home,
        (key: 'libraries', icon: Icons.video_library_outlined, on: Icons.video_library, label: tr('Libraries'), page: () => SectionsScreen(api: api)),
        watchlist,
        (key: 'playlists', icon: Icons.playlist_play_outlined, on: Icons.playlist_play, label: tr('Playlists'), page: () => PlaylistsScreen(key: ValueKey('p${version['playlists'] ?? 0}'), api: api)),
        more(const []),
      ];
    }
    return [home, watchlist, ...menu(hidden: false), more(menu(hidden: true))];
  }

  @override
  Widget build(BuildContext context) {
    final narrow = isNarrow(context);
    final list = dests(narrow);
    // A tab that is not there on this width (a library after turning a tablet, ...) goes to Start.
    var at = list.indexWhere((d) => d.key == tab);
    if (at < 0) {
      at = 0;
      tab = 'home';
    }
    final body = IndexedStack(index: at, children: [for (final d in list) built.contains(d.key) ? KeyedSubtree(key: ValueKey(d.key), child: d.page()) : SizedBox.shrink(key: ValueKey(d.key))]);
    void pick(int i) => go(list[i].key);
    return PopScope(
      // Back on another tab goes to Start first, then leaves the app.
      canPop: tab == 'home',
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) go('home');
      },
      child: narrow
          ? Scaffold(
              body: body,
              bottomNavigationBar: NavigationBar(
                selectedIndex: at,
                onDestinationSelected: pick,
                labelBehavior: NavigationDestinationLabelBehavior.alwaysShow,
                destinations: [for (final d in list) NavigationDestination(icon: Icon(d.icon), selectedIcon: Icon(d.on), label: d.label)],
              ),
            )
          : Scaffold(
              body: Row(children: [
                // Many libraries do not fit the height: the rail scrolls then.
                LayoutBuilder(
                  builder: (context, box) => SingleChildScrollView(
                    child: ConstrainedBox(
                      constraints: BoxConstraints(minHeight: box.maxHeight),
                      child: IntrinsicHeight(
                        child: NavigationRail(
                          selectedIndex: at,
                          onDestinationSelected: pick,
                          labelType: NavigationRailLabelType.all,
                          destinations: [
                            for (final d in list)
                              NavigationRailDestination(
                                icon: Icon(d.icon),
                                selectedIcon: Icon(d.on),
                                label: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 88), child: Text(d.label, textAlign: TextAlign.center, maxLines: 2, overflow: TextOverflow.ellipsis)),
                              ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
                VerticalDivider(width: 1, color: context.hair),
                Expanded(child: body),
              ]),
            ),
    );
  }
}

/// All libraries the signed-in person may see.
class SectionsScreen extends StatefulWidget {
  final Api api;
  const SectionsScreen({super.key, required this.api});
  @override
  State<SectionsScreen> createState() => _SectionsScreenState();
}

class _SectionsScreenState extends State<SectionsScreen> {
  late Future<List<Map<String, dynamic>>> data = widget.api.sections();
  List<Map<String, dynamic>> plugins = []; // the plugins' panels; those placed in the left menu show below the libraries

  @override
  void initState() {
    super.initState();
    loadPlugins();
  }

  Future<void> loadPlugins() async {
    try {
      final l = await pluginPanels(widget.api);
      if (mounted) setState(() => plugins = l);
    } catch (_) {}
  }

  Future<void> reload() async {
    setState(() => data = widget.api.sections());
    loadPlugins();
    await data;
  }

  String count(Map<String, dynamic> s) {
    final n = s['count'] ?? s['videoCount'];
    if (n == null) return '';
    return switch ('${s['type']}') {
      'show' => tr('{n} shows', {'n': n}),
      'movie' => tr('{n} movies', {'n': n}),
      'music' || 'artist' => tr('{n} artists', {'n': n}),
      _ => tr('{n} items', {'n': n}),
    };
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(tr('Libraries'))),
      body: FutureBuilder<List<Map<String, dynamic>>>(
        future: data,
        builder: (context, snap) {
          if (snap.hasError) return ErrorView(error: snap.error!, onRetry: reload);
          if (!snap.hasData) return const Center(child: CircularProgressIndicator());
          final secs = snap.data!;
          if (secs.isEmpty) return ErrorView(error: tr('No library you may see yet.'));
          return RefreshIndicator(
            onRefresh: reload,
            child: ListView(padding: const EdgeInsets.all(12), children: [
              for (final s in secs)
                Card(
                  child: ListTile(
                    leading: CircleAvatar(backgroundColor: context.hair, child: Icon(sectionIcon(s['type']), color: context.accent)),
                    title: Text('${s['title']}', style: const TextStyle(fontWeight: FontWeight.w600)),
                    subtitle: count(s).isEmpty ? null : Text(count(s)),
                    trailing: const Icon(Icons.chevron_right),
                    onTap: () => Navigator.push(context, MaterialPageRoute(builder: (_) => LibraryScreen(api: widget.api, section: s))),
                  ),
                ),
              // As in the web app's left menu: a plugin placed there is a page of its own.
              for (final p in plugins)
                if (p['sidebar'] == true)
                  Card(
                    child: ListTile(
                      leading: CircleAvatar(backgroundColor: context.hair, child: Icon(Icons.extension_outlined, color: context.accent)),
                      title: Text('${p['name']}', style: const TextStyle(fontWeight: FontWeight.w600)),
                      subtitle: '${p['description'] ?? ''}'.isEmpty ? null : Text(tr('${p['description']}'), maxLines: 2, overflow: TextOverflow.ellipsis),
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () => Navigator.push(
                          context,
                          MaterialPageRoute(
                              builder: (_) => PluginPageScreen(api: widget.api, id: '${p['id']}', name: '${p['name']}', on: {for (final x in plugins) '${x['id']}'}))),
                    ),
                  ),
            ]),
          );
        },
      ),
    );
  }
}

/// Everything that is not a main screen: queue, watching together, downloads, dashboard, settings, signing out.
class MoreScreen extends StatelessWidget {
  final Api api;
  final bool admin;
  final VoidCallback onSignOut;
  final bool stats; // the statistics here (on a phone; on a wider screen they are in the rail)
  final List<({IconData icon, String label, Widget Function() page})> extra; // the entries unpinned from the rail
  const MoreScreen({super.key, required this.api, required this.admin, required this.onSignOut, this.stats = true, this.extra = const []});

  Future<void> signOut(BuildContext context) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (d) => AlertDialog(
        title: Text(tr('Sign out?')),
        content: Text(tr('You sign out of {Uri} on this device.', {'Uri': Uri.tryParse(api.base)?.host ?? api.base})),
        actions: [
          TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))),
          FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Sign out'))),
        ],
      ),
    );
    if (ok == true) onSignOut();
  }

  @override
  Widget build(BuildContext context) {
    void push(Widget w) => Navigator.push(context, MaterialPageRoute(builder: (_) => w));
    return Scaffold(
      appBar: AppBar(title: Text(tr('More'))),
      body: ListView(children: [
        for (final e in extra) ListTile(leading: Icon(e.icon), title: Text(e.label), onTap: () => push(e.page())),
        if (extra.isNotEmpty) const Divider(),
        ListTile(leading: const Icon(Icons.queue_music), title: Text(tr('Queue')), onTap: () => showQueueDialog(context, api)),
        ListTile(leading: const Icon(Icons.settings_remote_outlined), title: Text(tr('Remote control')), subtitle: Text(tr('Control what plays on your TV or another device')), onTap: () => remoteControlDialog(context, api)),
        ListTile(leading: const Icon(Icons.groups_outlined), title: Text(tr('Watch together')), subtitle: Text(tr('Join a room with a code')), onTap: () => joinTogetherDialog(context, api)),
        if (DownloadRights.allowed) ListTile(leading: const Icon(Icons.download_outlined), title: Text(tr('Downloads')), onTap: () => push(DownloadsScreen(api: api))),
        if (stats) ListTile(leading: const Icon(Icons.insights_outlined), title: Text(tr('Statistics')), subtitle: Text(tr('What you watch, when and how much')), onTap: () => push(StatsScreen(api: api, admin: admin))),
        if (admin) ListTile(leading: const Icon(Icons.monitor_heart_outlined), title: Text(tr('Dashboard')), onTap: () => push(DashboardScreen(api: api))),
        ListTile(leading: const Icon(Icons.settings_outlined), title: Text(tr('Settings')), onTap: () => push(SettingsScreen(api: api, admin: admin))),
        const Divider(),
        ListTile(
          leading: Icon(Icons.logout, color: context.bad),
          title: Text(tr('Sign out'), style: TextStyle(color: context.bad)),
          subtitle: Text(api.base, style: TextStyle(color: context.faint)),
          onTap: () => signOut(context),
        ),
      ]),
    );
  }
}
