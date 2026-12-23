import 'dart:async';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../api.dart';
import '../widgets/guest_link.dart' show GuestLinks;
import '../widgets/activity.dart';
import '../widgets/bar.dart';
import '../widgets/poster.dart';
import '../widgets/queue.dart';
import '../widgets/states.dart';
import '../widgets/together.dart';
import '../widgets/tv_field.dart' show onTv;
import '../widgets/tv_rows.dart' show TvStartNode;
import '../theme.dart';
import 'dashboard.dart';
import 'downloads.dart';
import 'home.dart';
import 'library.dart';
import 'playlists.dart';
import 'plugins.dart' show PluginPageScreen, pluginPanels;
import 'settings.dart';
import 'search.dart';
import 'channels.dart';
import 'offline.dart';
import 'notices.dart';
import 'night.dart';
import '../widgets/avatar.dart';
import '../offline.dart';
import 'stats.dart';
import 'watchlist.dart';
import '../i18n.dart';
import '../remote.dart';
import '../update.dart';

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
  bool railOpen = false; // TV: the remote is in the menu at the side, which then shows its names
  final railFocus = FocusNode(canRequestFocus: false, skipTraversal: true, debugLabel: 'rail');
  bool admin = false;
  bool channels = false; // own channels are switched on (Settings → Server)
  List<Map<String, dynamic>> sections = [], plugins = [];
  Map<String, dynamic> sidebar = {}; // the person's order of the left menu and what is unpinned (shared with the web app)

  /// Bumped when a tab is chosen again, so the watchlist and the playlists show what changed meanwhile.
  final version = <String, int>{};
  final built = <String>{'home'}; // tabs are built the first time they are chosen
  Timer? updateLook;
  AppLifecycleListener? offlineLife;

  @override
  void initState() {
    super.initState();
    widget.api.get('/api/me').then((m) {
      if (mounted && m is Map) {
        DownloadRights.allowed = m['can_download'] == true;
        DownloadRights.convert = m['admin'] == true || m['allow_transcode'] != false;
        // "On the go": the episodes kept on this device are synced while the app runs.
        Offline.of(widget.api).enabled = m['offline_episodes'] == true && m['can_download'] == true;
        // The bell (Settings → Server → Notifications).
        Notices.of(widget.api).start(m['notifications'] == true);
        MoreScreen.night = m['movie_night'] == true;
        GuestLinks.allowed = m['guest_links'] == true;
        GuestLinks.rooms = m['guest_rooms'] == true;
        setState(() {
          Poster.admin = admin = m['admin'] == true;
          Poster.kids = m['kids'] == true;
          channels = m['channels'] == true;
          if (m['sidebar'] is Map) sidebar = Map<String, dynamic>.from(m['sidebar']);
        });
      }
      if (mounted && m is Map && m['admin'] == true) Activity.start(widget.api);
      // "Play on …": this app waits for orders once the server answers.
      if (mounted) RemotePlayer.start(context, widget.api);
      if (mounted) Offline.of(widget.api).start();
    }).catchError((_) {});
    widget.api.sections().then((s) {
      if (mounted) setState(() => sections = s);
    }).catchError((_) {});
    pluginPanels(widget.api).then((p) {
      if (mounted) setState(() => plugins = p);
    }).catchError((_) {});
    TogetherInvites.start(context, widget.api);
    // (Read at once: without a connection "On the go" is still in the menu.)
    Offline.of(widget.api).load().then((_) {
      if (mounted) setState(() {});
    });
    offlineLife = AppLifecycleListener(onResume: () => Offline.of(widget.api).sync());
    // TV: the remote starts on the start page (its banner), not in the menu at the side, as in Plex. With nothing
    // in focus Flutter's first arrow went to what comes first in the tree: the menu.
    if (onTv) WidgetsBinding.instance.addPostFrameCallback((_) => enter('home', wait: 100));
    // A newer app on the server: offered once a session (lib/update.dart).
    if (AppUpdate.version.isNotEmpty) {
      updateLook = Timer(const Duration(seconds: 3), () {
        if (mounted) AppUpdate.onStart(context, widget.api);
      });
    }
  }

  /// As in the web app's left menu: each library, Playlists, Statistics and the plugins' pages, in the
  /// person's order; [hidden] gives the unpinned ones (they are under "More").
  List<_Dest> menu({required bool hidden}) {
    final off = {for (final k in (sidebar['hidden'] as List? ?? const [])) '$k'};
    return allMenu().where((d) => off.contains(d.key) == hidden).toList();
  }

  /// Sorts the menu and pins or unpins its entries (as the web app's "Edit the menu"); kept per person on the
  /// server, so the web app shows the same.
  Future<void> editMenu() async {
    final off = {for (final k in (sidebar['hidden'] as List? ?? const [])) '$k'};
    await Navigator.push(
      context,
      MaterialPageRoute(
        builder: (_) => MenuEditScreen(
          entries: [for (final d in allMenu()) (key: d.key, icon: d.icon, label: d.label, pinned: !off.contains(d.key))],
          onChanged: (order, hidden) async {
            final sb = {'order': order, 'hidden': hidden};
            setState(() => sidebar = sb);
            try {
              await widget.api.put('/api/me/sidebar', sb);
            } catch (e) {
              if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
            }
          },
        ),
      ),
    );
  }

  /// Every entry of the menu, in the person's order (pinned or not).
  List<_Dest> allMenu() {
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
      if (!Poster.kids) (key: 'playlists', icon: Icons.playlist_play_outlined, on: Icons.playlist_play, label: tr('Playlists'), page: () => PlaylistsScreen(key: ValueKey('p${version['playlists'] ?? 0}'), api: api)),
      if (!Poster.kids) (key: 'stats', icon: Icons.insights_outlined, on: Icons.insights, label: tr('Statistics'), page: () => StatsScreen(api: api, admin: admin)),
      if (channels) (key: 'channels', icon: Icons.live_tv_outlined, on: Icons.live_tv, label: tr('TV channels'), page: () => ChannelsScreen(api: api)),
      for (final p in plugins)
        if (p['sidebar'] == true && !Poster.kids)
          (key: 'p:${p['id']}', icon: Icons.extension_outlined, on: Icons.extension, label: '${p['name']}', page: () => PluginPageScreen(api: api, id: '${p['id']}', name: '${p['name']}', on: on)),
    ];
    final order = [for (final k in (sidebar['order'] as List? ?? const [])) '$k'];
    final pos = {for (var i = 0; i < all.length; i++) all[i].key: order.contains(all[i].key) ? order.indexOf(all[i].key) : order.length + i};
    return all..sort((a, b) => pos[a.key]!.compareTo(pos[b.key]!));
  }

  /// Each page's place in the focus tree, so a TV remote can be sent into it.
  final pageFocus = <String, FocusNode>{};
  Timer? entering;

  /// TV: OK on a menu entry takes the remote into its page, as in Plex: to what comes first there (top left,
  /// not the bar at the top, not a text field). The page may still be loading: it is looked for again for a few
  /// seconds ([wait] tenths), and given up as soon as the remote moves on in the menu.
  void enter(String key, {int wait = 40}) {
    entering?.cancel();
    final from = FocusManager.instance.primaryFocus;
    var tries = 0;
    entering = Timer.periodic(const Duration(milliseconds: 100), (t) {
      final node = pageFocus[key];
      if (!mounted || node == null || FocusManager.instance.primaryFocus != from || ++tries > wait) return t.cancel();
      // Where the page says to start (a library's posters), waiting for it while it loads; else anywhere.
      final start = node.descendants.whereType<TvStartNode>().firstOrNull;
      final all = [
        for (final n in (start != null && tries < wait ? start : node).descendants)
          if (n.canRequestFocus && !n.skipTraversal && n is! FocusScopeNode && n.context != null && n.context!.mounted &&
              n.context!.findAncestorWidgetOfExactType<AppBar>() == null && n.context!.findAncestorWidgetOfExactType<EditableText>() == null)
            n,
      ];
      if (all.isEmpty) return;
      t.cancel();
      // Top left first (rows within a few points count as one).
      all.sort((a, b) => (a.rect.top - b.rect.top).abs() > 8 ? a.rect.top.compareTo(b.rect.top) : a.rect.left.compareTo(b.rect.left));
      all.first.requestFocus();
    });
  }

  @override
  void dispose() {
    entering?.cancel();
    offlineLife?.dispose();
    Offline.of(widget.api).stop();
    Notices.of(widget.api).stop();
    railFocus.dispose();
    for (final n in pageFocus.values) {
      n.dispose();
    }
    updateLook?.cancel();
    Activity.stop();
    TogetherInvites.stop();
    RemotePlayer.stop();
    super.dispose();
  }

  void go(String key) => setState(() {
        if (key != tab && (key == 'watchlist' || key == 'playlists')) version[key] = (version[key] ?? 0) + 1;
        if (key != tab && key == 'home' && built.contains('home')) homeShownAgain.value++;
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
          page: () => MoreScreen(api: api, admin: admin, onSignOut: widget.onSignOut, stats: narrow, onEditMenu: narrow ? null : editMenu, extra: [for (final d in extra) (icon: d.icon, label: d.label, page: d.page)]),
        );
    if (narrow) {
      return [
        home,
        (key: 'libraries', icon: Icons.video_library_outlined, on: Icons.video_library, label: tr('Libraries'), page: () => SectionsScreen(api: api)),
        watchlist,
        if (!Poster.kids) (key: 'playlists', icon: Icons.playlist_play_outlined, on: Icons.playlist_play, label: tr('Playlists'), page: () => PlaylistsScreen(key: ValueKey('p${version['playlists'] ?? 0}'), api: api)),
        more(const []),
      ];
    }
    return [home, watchlist, ...menu(hidden: false), more(menu(hidden: true))];
  }

  /// TV, the remote's ☰: into the menu at the side, on the open page's entry; from there back into the page.
  void toggleRail(List<_Dest> list, int at) {
    if (railOpen) return enter(list[at].key);
    // The search at the top first, then the entries in their order.
    final all = railFocus.descendants.where((n) => n.canRequestFocus && !n.skipTraversal && n.context != null && n.rect.isFinite).toList()
      ..sort((a, b) => a.rect.top.compareTo(b.rect.top));
    if (all.isEmpty) return;
    final to = all[(at + 1).clamp(0, all.length - 1)];
    to.requestFocus();
    if (to.context != null) Scrollable.ensureVisible(to.context!);
  }

  /// The menu at the side. Many libraries do not fit the height: it scrolls then. Its own scrolling, not a
  /// scroll view around an IntrinsicHeight: that measures a label wrapped on two lines as one, so the end of
  /// the list could not be scrolled to. On a TV only its icons, with [open] its names beside them.
  Widget rail(List<_Dest> list, int at, void Function(int) pick, {bool open = false}) => NavigationRail(
        scrollable: true,
        leading: Padding(padding: const EdgeInsets.only(top: 4), child: searchButton(context, widget.api)),
        selectedIndex: at,
        onDestinationSelected: pick,
        extended: onTv && open,
        minWidth: onTv ? 72 : 80,
        labelType: onTv ? NavigationRailLabelType.none : NavigationRailLabelType.all,
        destinations: [
          for (final d in list)
            NavigationRailDestination(
              icon: Icon(d.icon),
              selectedIcon: Icon(d.on),
              label: ConstrainedBox(constraints: BoxConstraints(maxWidth: onTv ? 180 : 88), child: Text(d.label, textAlign: onTv ? TextAlign.start : TextAlign.center, maxLines: 2, overflow: TextOverflow.ellipsis)),
            ),
        ],
      );

  /// A TV's menu at the side, as Plex's: the open page's entry in the accent colour, the one the remote is on
  /// in the frame around it (widgets/tv_focus.dart), each a whole line. Material's rail marked both alike (the
  /// open page's pill, the remote a faint grey spot on the icon only), so where the remote was could not be told
  /// from what was open. Closed only the icons; with the remote in it the names beside them.
  Widget tvRail(List<_Dest> list, int at, void Function(int) pick, {bool open = false}) {
    Widget entry(IconData icon, String label, bool on, VoidCallback tap) => Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
          child: Material(
            color: on ? context.accent.withValues(alpha: .14) : Colors.transparent,
            shape: const StadiumBorder(),
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              onTap: tap,
              focusColor: Theme.of(context).colorScheme.onSurface.withValues(alpha: .08),
              child: SizedBox(
                height: 48,
                child: Row(children: [
                  SizedBox(width: 56, child: Icon(icon, color: on ? context.accent : context.soft)),
                  if (open)
                    Expanded(
                      child: Padding(
                        padding: const EdgeInsets.only(right: 16),
                        child: Text(label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(fontSize: 15, color: on ? context.accent : context.soft, fontWeight: on ? FontWeight.w600 : FontWeight.w400)),
                      ),
                    ),
                ]),
              ),
            ),
          ),
        );
    return SizedBox(
      width: open ? 260 : 72,
      child: ListView(padding: const EdgeInsets.symmetric(vertical: 8), children: [
        // The search first, as the rail's (toggleRail counts on it).
        entry(Icons.search, tr('Search'), false, () => openSearch(context, widget.api)),
        const SizedBox(height: 8),
        for (var i = 0; i < list.length; i++) entry(i == at ? list[i].on : list[i].icon, list[i].label, i == at, () => pick(i)),
      ]),
    );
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
    final body = IndexedStack(index: at, children: [
      for (final d in list)
        built.contains(d.key)
            ? KeyedSubtree(key: ValueKey(d.key), child: Focus(focusNode: pageFocus.putIfAbsent(d.key, () => FocusNode(canRequestFocus: false, skipTraversal: true, debugLabel: 'page ${d.key}')), child: d.page()))
            : SizedBox.shrink(key: ValueKey(d.key)),
    ]);
    void pick(int i) {
      go(list[i].key);
      if (onTv) enter(list[i].key);
    }
    // Ctrl+F (⌘F) opens the search from any main screen.
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.keyF, control: true): () => openSearch(context, widget.api),
        const SingleActivator(LogicalKeyboardKey.keyF, meta: true): () => openSearch(context, widget.api),
        // A TV remote's ☰: into the menu at the side (on the page open), again: back into the page.
        if (onTv) const SingleActivator(LogicalKeyboardKey.contextMenu): () => toggleRail(list, at),
      },
      child: PopScope(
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
          : onTv
          // A TV, as Plex: the menu only as icons, so the page gets the width; with the remote in it, it opens
          // over the page with the names.
          ? Scaffold(
              body: Stack(children: [
                Positioned.fill(left: 73, child: body),
                Positioned(
                  left: 0,
                  top: 0,
                  bottom: 0,
                  child: Focus(
                    focusNode: railFocus,
                    onFocusChange: (f) => setState(() => railOpen = f),
                    child: Material(
                      elevation: railOpen ? 12 : 0,
                      color: Theme.of(context).scaffoldBackgroundColor,
                      child: Row(mainAxisSize: MainAxisSize.min, children: [tvRail(list, at, pick, open: railOpen), VerticalDivider(width: 1, color: context.hair)]),
                    ),
                  ),
                ),
              ]),
            )
          : Scaffold(
              body: Row(children: [
                rail(list, at, pick),
                VerticalDivider(width: 1, color: context.hair),
                Expanded(child: body),
              ]),
            ),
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
    setState(() { data = widget.api.sections(); });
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
      appBar: AppBar(title: Text(tr('Libraries')), actions: [searchButton(context, widget.api)]),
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
  /// Movie night is switched on (Settings → Server), from /api/me.
  static bool night = false;
  final Api api;
  final bool admin;
  final VoidCallback onSignOut;
  final bool stats; // the statistics here (on a phone; on a wider screen they are in the rail)
  final List<({IconData icon, String label, Widget Function() page})> extra; // the entries unpinned from the rail
  final VoidCallback? onEditMenu; // sorting and pinning the rail's entries (on a wider screen)
  const MoreScreen({super.key, required this.api, required this.admin, required this.onSignOut, this.stats = true, this.extra = const [], this.onEditMenu});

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
    // Kids mode: only what is unpinned from the menu, and signing out (to switch the profile).
    final grown = !Poster.kids;
    return Scaffold(
      appBar: AppBar(title: Text(tr('More')), actions: [searchButton(context, api)]),
      body: ListView(children: [
        for (final e in extra) ListTile(leading: Icon(e.icon), title: Text(e.label), onTap: () => push(e.page())),
        if (grown) ...[
        if (onEditMenu != null) ListTile(leading: const Icon(Icons.edit_note), title: Text(tr('Edit the menu')), subtitle: Text(tr('Sort the libraries at the side and choose which are pinned')), onTap: onEditMenu),
        if (extra.isNotEmpty || onEditMenu != null) const Divider(),
        ListTile(leading: const Icon(Icons.queue_music), title: Text(tr('Queue')), onTap: () => showQueueDialog(context, api)),
        ListTile(leading: const Icon(Icons.settings_remote_outlined), title: Text(tr('Remote control')), subtitle: Text(tr('Control what plays on your TV or another device')), onTap: () => remoteControlDialog(context, api)),
        ListTile(leading: const Icon(Icons.groups_outlined), title: Text(tr('Watch together')), subtitle: Text(tr('Join a room with a code')), onTap: () => joinTogetherDialog(context, api)),
        if (DownloadRights.allowed) ListTile(leading: const Icon(Icons.download_outlined), title: Text(tr('Downloads')), onTap: () => push(DownloadsScreen(api: api))),
        if (MoreScreen.night) ListTile(leading: const Icon(Icons.how_to_vote_outlined), title: Text(tr('Movie night')), subtitle: Text(tr('Choose a movie together: everyone votes on their phone')), onTap: () => push(NightScreen(api: api))),
        if (Offline.of(api).enabled || !Offline.of(api).isEmpty)
          ListTile(leading: const Icon(Icons.offline_pin_outlined), title: Text(tr('On the go')), subtitle: Text(tr('Episodes kept on this device')), onTap: () => push(OfflineScreen(api: api))),
        if (stats) ListTile(leading: const Icon(Icons.insights_outlined), title: Text(tr('Statistics')), subtitle: Text(tr('What you watch, when and how much')), onTap: () => push(StatsScreen(api: api, admin: admin))),
        if (admin) ListTile(leading: const Icon(Icons.monitor_heart_outlined), title: Text(tr('Dashboard')), onTap: () => push(DashboardScreen(api: api))),
        ListTile(leading: const Icon(Icons.settings_outlined), title: Text(tr('Settings')), onTap: () => push(SettingsScreen(api: api, admin: admin))),
        ListTile(leading: const Icon(Icons.face_outlined), title: Text(tr('Profile picture…')), onTap: () => avatarDialog(context, api, '/api/me/avatar', '')),
        ],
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

/// One entry of the menu while it is being edited.
typedef MenuEntry = ({String key, IconData icon, String label, bool pinned});

/// Sorting the menu at the side (drag the pinned ones) and pinning or unpinning its entries, as the web
/// app's "Edit the menu". Each change is passed on at once: the order (pinned first) and the unpinned keys.
class MenuEditScreen extends StatefulWidget {
  final List<MenuEntry> entries;
  final void Function(List<String> order, List<String> hidden) onChanged;
  const MenuEditScreen({super.key, required this.entries, required this.onChanged});
  @override
  State<MenuEditScreen> createState() => _MenuEditScreenState();
}

class _MenuEditScreenState extends State<MenuEditScreen> {
  late final pinned = [for (final e in widget.entries) if (e.pinned) e];
  late final unpinned = [for (final e in widget.entries) if (!e.pinned) e];

  void save() => widget.onChanged([for (final e in [...pinned, ...unpinned]) e.key], [for (final e in unpinned) e.key]);

  void pin(MenuEntry e, bool on) {
    setState(() {
      if (on) {
        unpinned.remove(e);
        pinned.add((key: e.key, icon: e.icon, label: e.label, pinned: true));
      } else {
        pinned.remove(e);
        unpinned.add((key: e.key, icon: e.icon, label: e.label, pinned: false));
      }
    });
    save();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(tr('Edit the menu')), actions: [
        if (unpinned.isNotEmpty)
          TextButton(
            onPressed: () {
              setState(() {
                pinned.addAll([for (final e in unpinned) (key: e.key, icon: e.icon, label: e.label, pinned: true)]);
                unpinned.clear();
              });
              save();
            },
            child: Text(tr('Pin all')),
          ),
      ]),
      body: ReorderableListView(
        buildDefaultDragHandles: false,
        padding: const EdgeInsets.symmetric(vertical: 8),
        header: Padding(padding: const EdgeInsets.fromLTRB(16, 4, 16, 8), child: Text(tr('Drag to sort. ✕ unpins, + pins again.'), style: TextStyle(color: context.dim))),
        onReorderItem: (from, to) {
          setState(() => pinned.insert(to, pinned.removeAt(from)));
          save();
        },
        footer: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          if (unpinned.isNotEmpty) Padding(padding: const EdgeInsets.fromLTRB(16, 16, 16, 4), child: Text(tr('NOT PINNED'), style: TextStyle(fontSize: 12, color: context.faint, letterSpacing: .5))),
          for (final e in unpinned)
            ListTile(
              leading: Icon(e.icon, color: context.faint),
              title: Text(e.label, style: TextStyle(color: context.dim)),
              trailing: IconButton(tooltip: tr('Pin'), icon: const Icon(Icons.add), onPressed: () => pin(e, true)),
            ),
        ]),
        children: [
          for (var i = 0; i < pinned.length; i++)
            ListTile(
              key: ValueKey(pinned[i].key),
              leading: ReorderableDragStartListener(index: i, child: const MouseRegion(cursor: SystemMouseCursors.grab, child: Icon(Icons.drag_indicator))),
              title: Row(children: [Icon(pinned[i].icon, size: 20), const SizedBox(width: 12), Flexible(child: Text(pinned[i].label))]),
              trailing: IconButton(tooltip: tr('Unpin'), icon: const Icon(Icons.close), onPressed: () => pin(pinned[i], false)),
            ),
        ],
      ),
    );
  }
}
