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
            padding: const EdgeInsets.symmetric(horizontal: 6),
            child: PopupMenuButton<VoidCallback>(
              tooltip: tr('Your account'),
              position: PopupMenuPosition.under,
              onSelected: (go) => go(),
              itemBuilder: (_) => [
                PopupMenuItem(enabled: false, child: Text('${user['display_name'] ?? user['username'] ?? ''}', style: TextStyle(fontWeight: FontWeight.w600, color: Theme.of(context).colorScheme.onSurface))),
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
              child: Padding(padding: const EdgeInsets.all(6), child: UserAvatar(api: api, user: user, radius: 16)),
            ),
          );
        },
      );
}
