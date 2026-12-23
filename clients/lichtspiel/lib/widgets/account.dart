import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../remote.dart';
import '../screens/settings.dart';
import '../theme.dart';
import 'avatar.dart';
import 'poster.dart';
import 'tv_field.dart' show onTv;

/// Asks, then signs out of this device.
Future<void> askSignOut(BuildContext context, Api api, VoidCallback onSignOut) async {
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

/// The person's picture at the top right of the main screens, as in the web apps: settings, profile picture, remote
/// control and signing out. Not on a page opened over another one, nor on a TV (there it is all under "More").
class AccountButton extends StatelessWidget {
  final Api api;
  const AccountButton({super.key, required this.api});

  /// Who is signed in (/api/me) and how to sign out; set by the frame around the main screens.
  static final me = ValueNotifier<Map?>(null);
  static VoidCallback? onSignOut;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<Map?>(
        valueListenable: me,
        builder: (context, user, _) {
          if (user == null || onTv || Navigator.canPop(context)) return const SizedBox.shrink();
          PopupMenuItem<VoidCallback> entry(IconData icon, String label, VoidCallback go, {Color? color}) => PopupMenuItem(
                value: go,
                child: Row(children: [Icon(icon, size: 20, color: color), const SizedBox(width: 12), Flexible(child: Text(label, style: TextStyle(color: color)))]),
              );
          return Padding(
            // (As far from the edge as the title on the other side.)
            padding: const EdgeInsets.only(right: 8),
            child: PopupMenuButton<VoidCallback>(
              tooltip: tr('Your account'),
              position: PopupMenuPosition.under,
              padding: EdgeInsets.zero,
              icon: UserAvatar(api: api, user: user, radius: 16),
              onSelected: (go) => go(),
              itemBuilder: (_) => [
                PopupMenuItem(enabled: false, child: Text('${user['display_name'] ?? user['username'] ?? ''}', style: TextStyle(fontWeight: FontWeight.w600, color: Theme.of(context).colorScheme.onSurface))),
                const PopupMenuDivider(),
                _LookEntry(api: api),
                const PopupMenuDivider(),
                if (!Poster.kids) ...[
                  entry(Icons.settings_outlined, tr('Settings'), () => Navigator.push(context, MaterialPageRoute(builder: (_) => SettingsScreen(api: api, admin: Poster.admin)))),
                  entry(Icons.face_outlined, tr('Profile picture…'), () async {
                    final v = await avatarDialog(context, api, '/api/me/avatar', '');
                    if (v != null) me.value = {...user, 'avatar': v['avatar'], 'avatar_url': v['avatar_url']};
                  }),
                  entry(Icons.settings_remote_outlined, tr('Remote control'), () => remoteControlDialog(context, api)),
                  const PopupMenuDivider(),
                ],
                entry(Icons.logout, tr('Sign out'), () => askSignOut(context, api, () => onSignOut?.call()), color: context.bad),
              ],
            ),
          );
        },
      );
}

/// The look, right in the menu: light, dark or pure black and the accent colour. A choice shows at once and the
/// menu stays open; it is kept with the account, as in the settings.
class _LookEntry extends PopupMenuEntry<VoidCallback> {
  final Api api;
  const _LookEntry({required this.api});
  @override
  double get height => 96;
  @override
  bool represents(VoidCallback? value) => false;
  @override
  State<_LookEntry> createState() => _LookEntryState();
}

class _LookEntryState extends State<_LookEntry> {
  Future<void> choose({String? theme, String? accent}) async {
    await AppTheme.set(theme: theme, accentName: accent);
    try {
      await widget.api.post('/api/me/prefs', {'theme': ?theme, 'accent': ?accent});
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: AppTheme.changes,
        builder: (context, _) => Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
              for (final (v, icon, name) in [
                ('system', Icons.brightness_auto_outlined, tr('System')),
                ('light', Icons.light_mode_outlined, tr('Light')),
                ('dark', Icons.dark_mode_outlined, tr('Dark')),
                ('oled', Icons.contrast, 'OLED'),
              ])
                IconButton(
                  tooltip: name,
                  isSelected: AppTheme.choice.value == v,
                  style: AppTheme.choice.value == v ? IconButton.styleFrom(backgroundColor: context.accent.withValues(alpha: .2), foregroundColor: context.accent) : null,
                  icon: Icon(icon, size: 20),
                  onPressed: () => choose(theme: v),
                ),
            ]),
            const SizedBox(height: 4),
            Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
              for (final e in AppTheme.accents.entries)
                Semantics(
                  button: true,
                  selected: AppTheme.accent.value == e.key,
                  label: e.key,
                  child: InkWell(
                    key: ValueKey('accent-${e.key}'),
                    customBorder: const CircleBorder(),
                    onTap: () => choose(accent: e.key),
                    child: Padding(
                      padding: const EdgeInsets.all(5),
                      child: Container(
                        width: 22,
                        height: 22,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: e.value[context.isDark ? 0 : 1],
                          border: AppTheme.accent.value == e.key ? Border.all(color: Theme.of(context).colorScheme.onSurface, width: 2) : null,
                        ),
                      ),
                    ),
                  ),
                ),
            ]),
          ]),
        ),
      );
}
