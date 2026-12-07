import 'package:material_ui/material_ui.dart';
import '../i18n.dart';

/// Several files of one movie or episode (4K and 1080p, ...) are versions of one title: its `Media`, the
/// title's own file first. Each version is an item of its own; progress and "watched" count for the title.

/// "4K · 58.3 GB", "1080p · Director's Cut · 12.1 GB".
String versionName(Map v) {
  final h = ((v['height'] ?? 0) as num).toInt();
  final size = ((v['size'] ?? 0) as num).toDouble();
  final e = '${v['edition'] ?? ''}';
  return [
    if (h > 0) h >= 2000 ? '4K' : '${h}p',
    if (e.isNotEmpty) e,
    if (size > 0) size > 1e9 ? '${(size / 1e9).toStringAsFixed(1)} GB' : '${(size / 1e6).round()} MB',
  ].join(' · ');
}

/// The versions of [item] (none when it has only its own file).
List<Map> versionsOf(Map item) {
  final m = item['Media'];
  return m is List && m.length > 1 ? m.whereType<Map>().toList() : const [];
}

/// [item] as its version [i] plays: the version's id, the title's progress; 0 is the title's own file.
Map<String, dynamic> asVersion(Map<String, dynamic> item, int i) {
  final m = versionsOf(item);
  if (i <= 0 || i >= m.length) return item;
  final v = m[i]['id'];
  return {...item, 'id': v, 'ratingKey': '$v', 'Media': null};
}

/// Started from a poster (not from the title's page, which has its own choice): with several versions it
/// asks which one plays. Null when the question is closed: nothing plays.
Future<Map<String, dynamic>?> chooseVersion(BuildContext context, Map<String, dynamic> item) async {
  final m = versionsOf(item);
  if (m.length < 2) return item;
  final i = await showDialog<int>(
    context: context,
    builder: (d) => SimpleDialog(
      title: Text(tr('Which version?')),
      children: [
        for (var i = 0; i < m.length; i++)
          SimpleDialogOption(
            onPressed: () => Navigator.pop(d, i),
            child: Text(versionName(m[i]).isEmpty ? tr('Version {n}', {'n': i + 1}) : versionName(m[i])),
          ),
      ],
    ),
  );
  return i == null ? null : asVersion(item, i);
}
