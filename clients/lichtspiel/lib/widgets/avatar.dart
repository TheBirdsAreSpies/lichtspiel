import 'dart:convert';
import 'dart:isolate';
import 'package:image_picker/image_picker.dart';
import 'package:material_ui/material_ui.dart';
import '../api.dart';
import '../i18n.dart';
import '../picture.dart';
import '../theme.dart';

/// A profile picture, as in the web apps: the person's own picture, their emoji, or the first letter of the name.
class UserAvatar extends StatelessWidget {
  final Api api;
  final Map user;
  final double radius;
  const UserAvatar({super.key, required this.api, required this.user, this.radius = 18});
  @override
  Widget build(BuildContext context) {
    final name = '${user['display_name'] ?? user['username'] ?? ''}';
    final url = user['avatar_url'], emoji = '${user['avatar'] ?? ''}';
    if (url != null) {
      return CircleAvatar(radius: radius, backgroundColor: context.hair, backgroundImage: NetworkImage(api.img('$url'), headers: api.headersFor(api.img('$url'))));
    }
    if (emoji.isNotEmpty) return CircleAvatar(radius: radius, backgroundColor: context.hair, child: Text(emoji, style: TextStyle(fontSize: radius)));
    return CircleAvatar(radius: radius, child: Text(
      name.isEmpty ? '?' : name[0].toUpperCase(),
      // (Without the line's room above and below, which is not the same: the letter stands in the middle.)
      textHeightBehavior: const TextHeightBehavior(leadingDistribution: TextLeadingDistribution.even),
      style: TextStyle(fontSize: radius, height: 1, fontWeight: FontWeight.w600),
    ));
  }
}

const avatarEmoji = ['🦊', '🐻', '🐼', '🐨', '🐯', '🦁', '🐸', '🐵', '🐧', '🐢', '🦄', '🐙', '🦖', '🐝', '🐱', '🐶', '🌟', '🚀', '⚽', '🎸', '🍕', '🌈', '👻', '🤖'];

/// Choosing a profile picture: an emoji, a picture of one's own or none. [path]: /api/me/avatar or
/// /api/users/{id}/avatar. Gives what the server answered, or null.
Future<Map<String, dynamic>?> avatarDialog(BuildContext context, Api api, String path, String name) async {
  final messenger = ScaffoldMessenger.of(context);
  final body = await showDialog<Map<String, dynamic>>(
    context: context,
    builder: (d) => AlertDialog(
      title: Text(name.isEmpty ? tr('Profile picture') : tr('Profile picture for {name}', {'name': name})),
      content: SizedBox(
        width: 320,
        child: Wrap(spacing: 4, runSpacing: 4, children: [
          for (final e in avatarEmoji) TextButton(onPressed: () => Navigator.pop(d, {'emoji': e}), child: Text(e, style: const TextStyle(fontSize: 24))),
        ]),
      ),
      actions: [
        TextButton(
          onPressed: () async {
            try {
              final f = await ImagePicker().pickImage(source: ImageSource.gallery, maxWidth: 800, maxHeight: 800, imageQuality: 85, requestFullMetadata: false);
              if (f == null) return;
              final bytes = await f.readAsBytes();
              final pic = await Isolate.run(() => shrinkPicture(bytes, mime: f.mimeType ?? 'image/jpeg', maxBytes: 2000000, maxSide: 800));
              if (pic == null) throw tr('The picture is larger than 2 MB');
              if (d.mounted) Navigator.pop(d, {'data': 'data:${pic.mime};base64,${base64Encode(pic.bytes)}'});
            } catch (e) {
              messenger.showSnackBar(SnackBar(content: Text('$e')));
            }
          },
          child: Text(tr('Choose a picture…')),
        ),
        TextButton(onPressed: () => Navigator.pop(d, {'remove': true}), child: Text(tr('No picture'))),
        TextButton(onPressed: () => Navigator.pop(d), child: Text(tr('Cancel'))),
      ],
    ),
  );
  if (body == null) return null;
  try {
    return Map<String, dynamic>.from(await api.put(path, body));
  } catch (e) {
    messenger.showSnackBar(SnackBar(content: Text(e is ApiError ? tr(e.message) : '$e')));
    return null;
  }
}
