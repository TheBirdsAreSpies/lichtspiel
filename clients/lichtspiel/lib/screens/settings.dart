import 'dart:convert';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:url_launcher/url_launcher.dart';
import '../theme_music.dart';
import '../api.dart';
import 'home.dart' show homeLayoutChanged, tvTopKey;
import 'libraries.dart';
import 'maintenance.dart';
import 'player.dart' show playerQualities, playerSubSizes, qualityKey, subSizeKey;
import 'plugins.dart';
import 'server_settings.dart';
import 'users.dart';
import '../widgets/bar.dart';
import '../theme.dart';
import '../widgets/narrow_list.dart';
import '../widgets/states.dart';
import '../widgets/tv_field.dart' show onTv;
import '../i18n.dart';
import '../update.dart';

String fmtDateTime(dynamic secs) {
  // Beyond what a date can hold (a broken line in the server log had one) it is no time either.
  if (secs is! num || secs <= 0 || secs > 8.64e12) return '–';
  final d = DateTime.fromMillisecondsSinceEpoch((secs * 1000).round());
  String two(int n) => n.toString().padLeft(2, '0');
  return '${two(d.day)}.${two(d.month)}.${d.year} ${two(d.hour)}:${two(d.minute)}';
}

/// The account's settings like the web app's: account, playback, devices and the watchlist feed.
class SettingsScreen extends StatefulWidget {
  final Api api;
  final bool admin;
  const SettingsScreen({super.key, required this.api, required this.admin});
  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 4,
      child: Scaffold(
        appBar: AppBar(
          title: Text(tr('Settings')),
          actions: [
            if (widget.admin)
              ...barActions(context, labels: true, [
                BarAction(Icons.video_library_outlined, tr('Libraries'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => LibrariesScreen(api: widget.api)))),
                BarAction(Icons.dns_outlined, tr('Server'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => ServerSettingsScreen(api: widget.api)))),
                BarAction(Icons.extension_outlined, tr('Plugins'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => PluginsScreen(api: widget.api)))),
                BarAction(Icons.build_outlined, tr('Maintenance'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => MaintenanceScreen(api: widget.api)))),
                BarAction(Icons.group_outlined, tr('Users & invites'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => UsersScreen(api: widget.api)))),
              ]),
          ],
          bottom: TabBar(isScrollable: true, tabAlignment: isNarrow(context) ? TabAlignment.start : TabAlignment.center, tabs: [Tab(text: tr('Account')), Tab(text: tr('Playback')), Tab(text: tr('Devices')), Tab(text: tr('Watchlist feed'))]),
        ),
        body: TabBarView(children: [
          _AccountTab(api: widget.api),
          _PlaybackTab(api: widget.api),
          _DevicesTab(api: widget.api),
          _FeedTab(api: widget.api),
        ]),
      ),
    );
  }
}

/// The banner on the start screen: on or off and what it shows, as under "Customize home" in the web app.
/// Kept with the account in the pref "homeLayout" (with the rows' order, which stays as the web app set it).
class _HomeBanner extends StatefulWidget {
  final Api api;
  final Map<String, dynamic> me;
  const _HomeBanner({required this.api, required this.me});
  @override
  State<_HomeBanner> createState() => _HomeBannerState();
}

class _HomeBannerState extends State<_HomeBanner> {
  static Map<String, String> get choices => {
        'mixed': tr('Continue watching and what is new'),
        'new': tr('Only what is new'),
        'watchlist': tr('The watchlist'),
        'random': tr('At random, not seen yet'),
      };
  late Map<String, dynamic> layout = _read();
  bool tvTop = true;

  @override
  void initState() {
    super.initState();
    SharedPreferences.getInstance().then((p) {
      if (mounted) setState(() => tvTop = p.getBool(tvTopKey) ?? true);
    });
  }

  Future<void> saveTvTop(bool v) async {
    setState(() => tvTop = v);
    await (await SharedPreferences.getInstance()).setBool(tvTopKey, v);
    homeLayoutChanged.value++;
  }

  Map<String, dynamic> _read() {
    final v = widget.me['prefs'] is Map ? widget.me['prefs']['homeLayout'] : null;
    try {
      final m = v is String ? jsonDecode(v) : v;
      return m is Map ? Map<String, dynamic>.from(m) : {};
    } catch (_) {
      return {};
    }
  }

  bool get on => layout['banner'] != false;
  String get from => choices.containsKey(layout['bannerFrom']) ? '${layout['bannerFrom']}' : 'mixed';

  Future<void> save(Map<String, dynamic> change) async {
    final next = {...layout, ...change};
    setState(() => layout = next);
    final text = jsonEncode(next);
    try {
      await widget.api.post('/api/me/prefs', {'homeLayout': text});
      if (widget.me['prefs'] is Map) (widget.me['prefs'] as Map)['homeLayout'] = text;
      homeLayoutChanged.value++;
    } catch (e) {
      if (mounted) _say(context, errorText(e));
    }
  }

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SwitchListTile(contentPadding: EdgeInsets.zero, title: Text(tr('Banner at the top')), value: on, onChanged: (v) => save({'banner': v})),
        if (on)
          Row(children: [
            Text(tr('The banner shows')),
            const SizedBox(width: 16),
            Flexible(
              child: DropdownButton<String>(
                isExpanded: true,
                value: from,
                items: [for (final e in choices.entries) DropdownMenuItem(value: e.key, child: Text(e.value, overflow: TextOverflow.ellipsis))],
                onChanged: (v) => v == null ? null : save({'bannerFrom': v}),
              ),
            ),
          ]),
        const SizedBox(height: 6),
        Text(tr('Shared with the web app. What you have seen already stays out, except what you are in the middle of.'), style: TextStyle(fontSize: 12, color: context.dim)),
        // (Only on this device: kept in the app, not with the account.)
        if (onTv) ...[
          const SizedBox(height: 10),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(tr('Title the remote is on at the top')),
            subtitle: Text(tr('Logo, plot and cast of the title the remote is on, the posters bigger. On this TV only.')),
            value: tvTop,
            onChanged: saveTvTop,
          ),
        ],
      ]);
}

/// A section: its name over a card.
Widget _panel(BuildContext context, String title, List<Widget> children) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(4, 8, 4, 8),
        child: Text(title, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w700)),
      ),
      Card(
        margin: const EdgeInsets.only(bottom: 20),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: children),
        ),
      ),
    ]);

/// A setting: its name (and what it does) on the left, the control on the right; a wide control goes below on a phone.
Widget _setting(BuildContext context, String label, Widget control, {String help = '', bool wide = false}) {
  final text = Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
    Text(label, style: Theme.of(context).textTheme.bodyLarge),
    if (help.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 2), child: Text(help, style: TextStyle(fontSize: 12, color: context.dim))),
  ]);
  return Padding(
    padding: const EdgeInsets.symmetric(vertical: 6),
    child: LayoutBuilder(
      builder: (_, box) => wide && box.maxWidth < 640
          ? Column(crossAxisAlignment: CrossAxisAlignment.start, children: [text, const SizedBox(height: 10), control])
          : Row(children: [Expanded(child: text), const SizedBox(width: 16), control]),
    ),
  );
}

/// The line between two settings of a section.
Widget _line(BuildContext context) => Divider(height: 13, color: context.hair);

void _say(BuildContext c, String s) => ScaffoldMessenger.of(c).showSnackBar(SnackBar(content: Text(s)));

Future<String?> _askPassword(BuildContext context, String title, {bool secret = true}) {
  final c = TextEditingController();
  return showDialog<String>(
    context: context,
    builder: (d) => AlertDialog(
      title: Text(title),
      content: TextField(controller: c, obscureText: secret, autofocus: true, onSubmitted: (v) => Navigator.pop(d, v)),
      actions: [
        TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Cancel'))),
        FilledButton(onPressed: () => Navigator.pop(d, c.text), child: const Text('OK')),
      ],
    ),
  );
}

/// Switching two-step sign-in on: the key to type into an authenticator app (or open its link), then a code from it.
Future<void> _twoFactorDialog(BuildContext context, Api api, String secret, String uri) {
  final code = TextEditingController();
  String? err;
  return showDialog(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, set) => AlertDialog(
        title: Text(tr('Set up two-step sign-in')),
        content: SizedBox(
          width: 420,
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(tr('Type this key into your authenticator app or open the link on this device:')),
            const SizedBox(height: 8),
            SelectableText(secret, style: const TextStyle(fontSize: 18, fontFamily: 'monospace')),
            Row(children: [
              TextButton(onPressed: () => Clipboard.setData(ClipboardData(text: secret)), child: Text(tr('Copy the key'))),
              TextButton(onPressed: () => launchUrl(Uri.parse(uri), mode: LaunchMode.externalApplication), child: Text(tr('Open in authenticator'))),
            ]),
            const SizedBox(height: 8),
            Text(tr('Then the 6-digit code it shows:')),
            TextField(controller: code, keyboardType: TextInputType.number, decoration: InputDecoration(hintText: '123456', errorText: err)),
          ]),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('Cancel'))),
          FilledButton(
            onPressed: () async {
              try {
                await api.post('/api/me/2fa/enable', {'code': code.text.trim()});
                if (ctx.mounted) Navigator.pop(ctx);
              } catch (e) {
                set(() => err = errorText(e));
              }
            },
            child: Text(tr('Switch on')),
          ),
        ],
      ),
    ),
  );
}

class _AccountTab extends StatefulWidget {
  final Api api;
  const _AccountTab({required this.api});
  @override
  State<_AccountTab> createState() => _AccountTabState();
}

class _AccountTabState extends State<_AccountTab> {
  Map<String, dynamic>? me;
  final name = TextEditingController();

  @override
  void initState() {
    super.initState();
    widget.api.get('/api/me').then((m) {
      if (mounted && m is Map) {
        setState(() {
          me = Map<String, dynamic>.from(m);
          name.text = '${m['full_name'] ?? ''}';
        });
      }
    }).catchError((_) {});
  }

  Future<void> run(Future<void> Function() f, String ok) async {
    try {
      await f();
      if (mounted) _say(context, ok);
    } catch (e) {
      if (mounted) _say(context, errorText(e));
    }
  }

  @override
  Widget build(BuildContext context) {
    final m = me;
    if (m == null) return const Center(child: CircularProgressIndicator());
    return NarrowList(children: [
      _panel(context, tr('Your account'), [
        Text(tr('User name: {m}', {'m': m['username']})),
        const SizedBox(height: 12),
        TextField(controller: name, decoration: InputDecoration(labelText: tr('Full name'), border: OutlineInputBorder())),
        const SizedBox(height: 12),
        Align(
          alignment: Alignment.centerLeft,
          child: FilledButton(onPressed: () => run(() async => widget.api.post('/api/me/profile', {'full_name': name.text}), tr('Saved')), child: Text(tr('Save'))),
        ),
        const SizedBox(height: 8),
        // Whether others see on a title what this person watched, rated or put on their watchlist (pref "shareActivity").
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(tr('Show others what I watch')),
          subtitle: Text(tr('On a title, others see who watched it, is watching it, rated it or put it on their watchlist. Admins always see it.')),
          value: '${(m['prefs'] as Map?)?['shareActivity'] ?? '1'}' != '0',
          onChanged: (v) async {
            final val = v ? '1' : '0';
            setState(() => m['prefs'] = {...?(m['prefs'] as Map?), 'shareActivity': val});
            try {
              await widget.api.post('/api/me/prefs', {'shareActivity': val});
            } catch (e) {
              if (context.mounted) _say(context, errorText(e));
            }
          },
        ),
      ]),
      _panel(context, tr('Home page'), [_HomeBanner(api: widget.api, me: m)]),
      _panel(context, tr('Appearance'), [
        ListenableBuilder(
          listenable: AppTheme.changes,
          builder: (context, _) {
            // Kept with the account, so the web app shows the same.
            Future<void> save(Map<String, String> prefs) async {
              try {
                await widget.api.post('/api/me/prefs', prefs);
              } catch (_) {}
            }

            return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              // The language is kept with the account too (pref "lang", as in the web app). Choosing one
              // builds the app again in it, so it is saved first.
              _setting(
                context,
                tr('Language'),
                DropdownButton<String>(
                  underline: const SizedBox.shrink(),
                  value: I18n.lang.value,
                  items: [for (final e in I18n.names.entries) DropdownMenuItem(value: e.key, child: Text(e.value))],
                  onChanged: (v) async {
                    if (v == null || v == I18n.lang.value) return;
                    await save({'lang': v});
                    await I18n.set(v);
                  },
                ),
              ),
              _line(context),
              _setting(
                context,
                tr('Theme'),
                help: tr("“System” follows the device's setting. “OLED” is pure black."),
                wide: true,
                SegmentedButton<String>(
                  showSelectedIcon: false,
                  segments: [
                    ButtonSegment(value: 'system', icon: Icon(Icons.brightness_auto_outlined), label: Text(tr('System'))),
                    ButtonSegment(value: 'light', icon: Icon(Icons.light_mode_outlined), label: Text(tr('Light'))),
                    ButtonSegment(value: 'dark', icon: Icon(Icons.dark_mode_outlined), label: Text(tr('Dark'))),
                    ButtonSegment(value: 'oled', icon: Icon(Icons.contrast), label: Text('OLED')),
                  ],
                  selected: {AppTheme.choice.value},
                  onSelectionChanged: (v) async {
                    await AppTheme.set(theme: v.first);
                    await save({'theme': v.first});
                  },
                ),
              ),
              _line(context),
              _setting(
                context,
                tr('Accent colour'),
                wide: true,
                Wrap(spacing: 12, children: [
                  for (final e in AppTheme.accents.entries)
                    Semantics(
                      button: true,
                      selected: AppTheme.accent.value == e.key,
                      label: e.key,
                      child: InkWell(
                        customBorder: const CircleBorder(),
                        onTap: () async {
                          await AppTheme.set(accentName: e.key);
                          await save({'accent': e.key});
                        },
                        child: Container(
                          width: 36,
                          height: 36,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: e.value[context.isDark ? 0 : 1],
                            border: Border.all(color: AppTheme.accent.value == e.key ? Theme.of(context).colorScheme.onSurface : context.hair2, width: AppTheme.accent.value == e.key ? 3 : 1),
                          ),
                        ),
                      ),
                    ),
                ]),
              ),
              _line(context),
              // Watched posters, as the web apps' Settings → Watched indicator (kept with the account).
              ListenableBuilder(
                listenable: AppTheme.watchedLook,
                builder: (context, _) => Column(children: [
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(tr('Darken watched posters')),
                    value: AppTheme.watchedDim.value,
                    onChanged: (v) async {
                      await AppTheme.set(dim: v);
                      await save({'watchedDim': v ? '1' : '0'});
                    },
                  ),
                  _line(context),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(tr('Watched posters in black and white')),
                    value: AppTheme.watchedGray.value,
                    onChanged: (v) async {
                      await AppTheme.set(gray: v);
                      await save({'watchedGray': v ? '1' : '0'});
                    },
                  ),
                ]),
              ),
            ]);
          },
        ),
      ]),
      _panel(context, tr('Two-step sign-in'), [
        if (m['two_factor'] == true) ...[
          Text(tr('Two-step sign-in is on.')),
          const SizedBox(height: 12),
          Align(
            alignment: Alignment.centerLeft,
            child: OutlinedButton(
              onPressed: () async {
                final pw = await _askPassword(context, tr('Your password'));
                if (pw == null || pw.isEmpty || !context.mounted) return;
                final code = await _askPassword(context, tr('Code from the authenticator app'), secret: false);
                if (code == null || code.isEmpty) return;
                await run(() async {
                  await widget.api.post('/api/me/2fa/disable', {'password': pw, 'code': code});
                  final fresh = await widget.api.get('/api/me');
                  if (mounted) setState(() => me = Map<String, dynamic>.from(fresh));
                }, tr('Switched off'));
              },
              child: Text(tr('Switch off')),
            ),
          ),
        ] else ...[
          Text(tr('When signing in with a password the server also asks for a code from an authenticator app (Google Authenticator, Aegis, 1Password …).')),
          const SizedBox(height: 12),
          Align(
            alignment: Alignment.centerLeft,
            child: OutlinedButton(
              onPressed: () async {
                try {
                  final x = await widget.api.post('/api/me/2fa/setup');
                  if (!context.mounted) return;
                  await _twoFactorDialog(context, widget.api, '${x['secret']}', '${x['uri']}');
                  final fresh = await widget.api.get('/api/me');
                  if (mounted) setState(() => me = Map<String, dynamic>.from(fresh));
                } catch (e) {
                  if (context.mounted) _say(context, errorText(e));
                }
              },
              child: Text(tr('Set up')),
            ),
          ),
        ],
      ]),
      _panel(context, tr('Password'), [
        Align(
          alignment: Alignment.centerLeft,
          child: OutlinedButton(
            onPressed: () async {
              final old = await _askPassword(context, tr('Current password'));
              if (old == null || old.isEmpty || !context.mounted) return;
              final nw = await _askPassword(context, tr('New password (at least 6 characters)'));
              if (nw == null || nw.isEmpty) return;
              run(() async => widget.api.post('/api/me/password', {'old': old, 'new': nw}), tr('Password changed'));
            },
            child: Text(tr('Change password')),
          ),
        ),
      ]),
      PluginPanels(api: widget.api),
      _panel(context, tr('The app'), [_AppVersion(api: widget.api)]),
      // Where the source code is (the AGPL asks for it to be offered); a changed copy points it at its own.
      ListTile(
        contentPadding: EdgeInsets.zero,
        leading: const Icon(Icons.code),
        title: Text(tr('Source code')),
        subtitle: Text(tr('Lichtspiel is free software under the GNU AGPL.')),
        onTap: () => launchUrl(Uri.parse('https://github.com/TheBirdsAreSpies/lichtspiel'), mode: LaunchMode.externalApplication),
      ),
    ]);
  }
}

/// This app's version and, when the server has a newer one, the button to update (lib/update.dart).
class _AppVersion extends StatefulWidget {
  final Api api;
  const _AppVersion({required this.api});
  @override
  State<_AppVersion> createState() => _AppVersionState();
}

class _AppVersionState extends State<_AppVersion> {
  var looking = false;

  Future<void> look() async {
    setState(() => looking = true);
    try {
      final r = await AppUpdate.check(widget.api, look: true);
      if (!mounted) return;
      if (r == null) {
        _say(context, tr('The app is up to date'));
      } else {
        await AppUpdate.show(context, widget.api, r);
      }
    } catch (e) {
      if (mounted) _say(context, errorText(e));
    } finally {
      if (mounted) setState(() => looking = false);
    }
  }

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<AppRelease?>(
        valueListenable: AppUpdate.available,
        builder: (context, r, _) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(AppUpdate.version.isEmpty ? tr('This app: a development build') : tr('This app: version {v}', {'v': AppUpdate.version})),
          if (r != null) Text(tr('Version {v} is ready.', {'v': r.version}), style: TextStyle(color: Theme.of(context).colorScheme.primary)),
          const SizedBox(height: 12),
          Align(
            alignment: Alignment.centerLeft,
            child: r != null
                ? FilledButton(onPressed: () => AppUpdate.show(context, widget.api, r), child: Text(tr('Update')))
                : OutlinedButton(onPressed: looking ? null : look, child: Text(tr('Look for updates'))),
          ),
        ]),
      );
}

class _PlaybackTab extends StatefulWidget {
  final Api api;
  const _PlaybackTab({required this.api});
  @override
  State<_PlaybackTab> createState() => _PlaybackTabState();
}

class _PlaybackTabState extends State<_PlaybackTab> {
  static Map<String, String> get langs => {
    '': tr('Not set'),
    'en': tr('English'),
    'de': tr('German'),
    'fr': tr('French'),
    'es': tr('Spanish'),
    'it': tr('Italian'),
    'pt': tr('Portuguese'),
    'nl': tr('Dutch'),
    'sv': tr('Swedish'),
    'da': tr('Danish'),
    'no': tr('Norwegian'),
    'fi': tr('Finnish'),
    'pl': tr('Polish'),
    'ru': tr('Russian'),
    'tr': tr('Turkish'),
    'ja': tr('Japanese'),
    'ko': tr('Korean'),
    'zh': tr('Chinese'),
  };
  SharedPreferences? p;

  @override
  void initState() {
    super.initState();
    SharedPreferences.getInstance().then((v) async {
      // The account's values win, like in the web app.
      try {
        final m = await widget.api.get('/api/me');
        final prefs = m is Map ? m['prefs'] : null;
        if (prefs is Map) {
          for (final k in ['quality', 'audioLang', 'subLang']) {
            if (prefs[k] != null) await v.setString(k, '${prefs[k]}');
          }
          if (prefs['subSize'] != null) await v.setInt('subSize', int.tryParse('${prefs['subSize']}') ?? 100);
          if (prefs['autoNext'] != null) await v.setBool('autoNext', '${prefs['autoNext']}' == '1');
          if (prefs['nightMode'] != null) await v.setBool('nightMode', '${prefs['nightMode']}' == '1');
        }
        // Older versions saved names the server does not know (1080, 720, ...): put the server's name in their place.
        final q = v.getString('quality');
        if (q != null && q != qualityKey(q)) {
          await v.setString('quality', qualityKey(q));
          await widget.api.post('/api/me/prefs', {'quality': qualityKey(q)});
        }
        final z = v.getInt('subSize');
        if (z != null && z != subSizeKey(z)) {
          await v.setInt('subSize', subSizeKey(z));
          await widget.api.post('/api/me/prefs', {'subSize': '${subSizeKey(z)}'});
        }
      } catch (_) {}
      if (mounted) setState(() => p = v);
    });
  }

  Future<void> save(String k, Object v) async {
    final s = p!;
    if (v is String) await s.setString(k, v);
    if (v is int) await s.setInt(k, v);
    if (v is bool) await s.setBool(k, v);
    setState(() {});
    try {
      await widget.api.post('/api/me/prefs', {k: v is bool ? (v ? '1' : '0') : '$v'});
    } catch (_) {}
  }

  Widget row(String label, Widget control, [String help = '']) => _setting(context, label, control, help: help);

  Widget drop(String k, String def, Map<String, String> opts) {
    final cur = p!.getString(k) ?? def;
    return DropdownButton<String>(
      underline: const SizedBox.shrink(),
      value: opts.containsKey(cur) ? cur : def,
      items: [for (final e in opts.entries) DropdownMenuItem(value: e.key, child: Text(e.value))],
      onChanged: (v) => save(k, v ?? def),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (p == null) return const Center(child: CircularProgressIndicator());
    final s = p!;
    return NarrowList(children: [
      _panel(context, tr('Quality'), [
        row(tr('Video quality'), drop('quality', 'original', playerQualities), tr('The quality a video starts with. Can be changed in the player.')),
        _line(context),
        row(tr('Next episode by itself'), Switch(value: s.getBool('autoNext') ?? true, onChanged: (v) => save('autoNext', v)), tr('Start the next episode 10 seconds after one ends.')),
      ]),
      _panel(context, tr('Audio and subtitles'), [
        row(tr('Preferred audio language'), drop('audioLang', '', langs)),
        _line(context),
        row(tr('Preferred subtitle language'), drop('subLang', '', langs)),
        _line(context),
        row(
          tr('Subtitle size'),
          DropdownButton<int>(
            underline: const SizedBox.shrink(),
            value: playerSubSizes.containsKey(s.getInt('subSize')) ? s.getInt('subSize') : 100,
            items: [for (final e in playerSubSizes.entries) DropdownMenuItem(value: e.key, child: Text(e.value))],
            onChanged: (v) => save('subSize', v ?? 100),
          ),
        ),
      ]),
      // Kept on this device only, as the web app keeps it in the browser.
      _panel(context, tr('Theme music'), [
        row(
          tr('Play theme music'),
          Switch(value: s.getBool(ThemeMusic.playKey) ?? true, onChanged: (v) async {
            await s.setBool(ThemeMusic.playKey, v);
            setState(() {});
          }),
          tr('Quietly on the page of a movie or show (also its seasons and episodes): a theme.mp3 from its folder, or for a show the music cut from its intro.'),
        ),
        _line(context),
        row(
          tr('Theme music repeats'),
          Switch(value: s.getBool(ThemeMusic.loopKey) ?? true, onChanged: (v) async {
            await s.setBool(ThemeMusic.loopKey, v);
            setState(() {});
          }),
          tr('Off: it plays once.'),
        ),
      ]),
    ]);
  }
}

class _DevicesTab extends StatefulWidget {
  final Api api;
  const _DevicesTab({required this.api});
  @override
  State<_DevicesTab> createState() => _DevicesTabState();
}

class _DevicesTabState extends State<_DevicesTab> {
  List<Map<String, dynamic>>? tokens;
  String? error;

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> load() async {
    try {
      final r = await widget.api.get('/api/tokens');
      final l = ((r?['tokens'] as List?) ?? const []).map((e) => Map<String, dynamic>.from(e)).toList();
      num when(Map<String, dynamic> k) => (k['last_used'] ?? k['created_at'] ?? 0) as num;
      l.sort((a, b) => when(b).compareTo(when(a)));
      if (mounted) setState(() => tokens = l);
    } catch (e) {
      if (mounted) setState(() => error = errorText(e));
    }
  }

  /// Swaps the token this app uses for a new one (the old one stops working); [all] also ends every other sign-in.
  Future<void> rotate(bool all) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (d) => AlertDialog(
        content: Text(all ? tr('Make a new token and sign out all other devices and scripts?') : tr('Make a new token? Scripts with the old token stop working.')),
        actions: [TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))), FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Yes')))],
      ),
    );
    if (ok != true) return;
    try {
      final r = await widget.api.post('/api/tokens/rotate', {'all': all});
      widget.api.token = r['token'];
      await widget.api.save();
      if (mounted) _say(context, all ? tr('New token; {x} other sign-in(s) ended', {'x': (r['revoked'] ?? 1) - 1}) : tr('New token; the old one no longer works'));
    } catch (e) {
      if (mounted) _say(context, errorText(e));
    }
    load();
  }

  @override
  Widget build(BuildContext context) {
    if (error != null) return Center(child: Text(error!));
    final l = tokens;
    if (l == null) return const Center(child: CircularProgressIndicator());
    if (l.isEmpty) return Center(child: Text(tr('No devices.')));
    return NarrowList(children: [
      Padding(padding: EdgeInsets.only(bottom: 8), child: Text(tr('Browsers, apps and scripts signed in to your account.'), style: TextStyle(color: context.dim))),
      Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: Wrap(spacing: 8, children: [
          OutlinedButton(onPressed: () => rotate(false), child: Text(tr('Renew the token'))),
          OutlinedButton(onPressed: () => rotate(true), child: Text(tr('Renew and sign out everywhere else'))),
        ]),
      ),
      for (final k in l)
        Card(
          child: ListTile(
            leading: const Icon(Icons.devices_other),
            title: Row(children: [
              Flexible(child: Text('${k['last_device'] ?? k['device'] ?? tr('Web app')}')),
              if (k['current'] == true) Padding(padding: EdgeInsets.only(left: 8), child: Chip(label: Text(tr('this device')), visualDensity: VisualDensity.compact)),
            ]),
            // As in the web app: the name it signed in with when it calls itself differently now, then when and where from.
            subtitle: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              if (k['device'] != null && k['last_device'] != null && k['device'] != k['last_device']) Text('${k['device']}'),
              Text([
                '${tr('Last used')}: ${fmtDateTime(k['last_used'])}',
                if (k['last_ip'] != null) '${k['last_ip']}',
                '${tr('Signed in')}: ${fmtDateTime(k['created_at'])}',
              ].join(' · '), style: const TextStyle(fontSize: 12)),
            ]),
            trailing: k['current'] == true
                ? null
                : TextButton(
                    onPressed: () async {
                      final ok = await showDialog<bool>(
                        context: context,
                        builder: (d) => AlertDialog(
                          content: Text(tr('Sign this device out? It has to sign in again.')),
                          actions: [TextButton(onPressed: () => Navigator.pop(d, false), child: Text(tr('Cancel'))), FilledButton(onPressed: () => Navigator.pop(d, true), child: Text(tr('Sign out')))],
                        ),
                      );
                      if (ok != true) return;
                      try {
                        await widget.api.delete('/api/tokens/${k['id']}');
                      } catch (e) {
                        if (context.mounted) _say(context, errorText(e));
                      }
                      load();
                    },
                    child: Text(tr('Sign out')),
                  ),
          ),
        ),
    ]);
  }
}

class _FeedTab extends StatefulWidget {
  final Api api;
  const _FeedTab({required this.api});
  @override
  State<_FeedTab> createState() => _FeedTabState();
}

class _FeedTabState extends State<_FeedTab> {
  Map<String, dynamic>? feed;

  @override
  void initState() {
    super.initState();
    widget.api.get('/api/rss').then((r) {
      if (mounted && r is Map) setState(() => feed = Map<String, dynamic>.from(r));
    }).catchError((_) {});
  }

  Future<void> change(Map<String, dynamic> body) async {
    try {
      final r = await widget.api.post('/api/rss', body);
      if (mounted && r is Map) setState(() => feed = Map<String, dynamic>.from(r));
    } catch (e) {
      if (mounted) _say(context, errorText(e));
    }
  }

  @override
  Widget build(BuildContext context) {
    final f = feed;
    if (f == null) return const Center(child: CircularProgressIndicator());
    final on = f['enabled'] == true;
    return NarrowList(children: [
      _panel(context, tr('Watchlist as a feed'), [
        Text(tr('Your watchlist as an RSS feed for a feed reader or an automation. Anyone who knows the address can read the list – so keep it private.'), style: TextStyle(color: context.dim)),
        const SizedBox(height: 12),
        if (on) ...[
          SelectableText('${f['url']}'),
          const SizedBox(height: 12),
          Wrap(spacing: 8, children: [
            OutlinedButton(
              onPressed: () {
                Clipboard.setData(ClipboardData(text: '${f['url']}'));
                _say(context, tr('Link copied'));
              },
              child: Text(tr('Copy the link')),
            ),
            OutlinedButton(onPressed: () => change({'regenerate': true}), child: Text(tr('New address'))),
            OutlinedButton(onPressed: () => change({'enabled': false}), child: Text(tr('Switch off'))),
          ]),
        ] else
          FilledButton(onPressed: () => change({'enabled': true}), child: Text(tr('Switch on'))),
      ]),
    ]);
  }
}
