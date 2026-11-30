// The sound and subtitles a video starts with, as in the web apps: what was chosen for its movie or show (the
// detail page's "Audio" / "Subtitles", or switched in the player; kept on the server as item['trackPick']) where
// the file has that language, else this device's last choice (audioLang / subLang).
import 'api.dart';

const _to2 = {
  'eng': 'en', 'deu': 'de', 'ger': 'de', 'fra': 'fr', 'fre': 'fr', 'spa': 'es', 'ita': 'it', 'por': 'pt', 'nld': 'nl', 'dut': 'nl',
  'swe': 'sv', 'dan': 'da', 'nor': 'no', 'fin': 'fi', 'pol': 'pl', 'rus': 'ru', 'tur': 'tr', 'jpn': 'ja', 'kor': 'ko', 'zho': 'zh', 'chi': 'zh',
};

/// A language code as two letters where it is known ("ger" → "de"), lower case; "" for none.
String lang2(String? c) {
  final s = (c ?? '').toLowerCase().split(RegExp('[-_]')).first;
  return s.length == 3 ? (_to2[s] ?? s) : s;
}

/// How a track is kept as a choice: its language ("de"), subtitles with ":forced" / ":sdh"; no subtitles: "off".
String audioCode(Map? a) => lang2('${a?['language'] ?? ''}');
String subCode(Map? s) => s == null ? 'off' : lang2('${s['language'] ?? ''}') + (s['forced'] == true ? ':forced' : s['sdh'] == true ? ':sdh' : '');

/// The item's choice: (audio language, subtitle choice), "" where nothing was chosen.
(String, String) trackPick(Map it) {
  final p = it['trackPick'];
  return p is Map ? ('${p['audio'] ?? ''}', '${p['subtitle'] ?? ''}') : ('', '');
}

/// Which audio track (index among the file's audio streams, -1 none) and subtitles (index among its subtitles,
/// -1 none) the item starts with; `audioLang` / `subLang` are this device's last choices.
(int, int) chooseTracks(Map it, {String audioLang = '', String subLang = ''}) {
  final m = (it['Media'] as List?)?.isNotEmpty == true ? (it['Media'] as List).first as Map : const {};
  final auds = ((m['streams'] as List?) ?? const []).whereType<Map>().where((s) => s['kind'] == 'audio').toList();
  final subs = ((m['subtitles'] as List?) ?? const []).whereType<Map>().toList();
  final (pa, ps) = trackPick(it);
  int find(String l) => l.isEmpty ? -1 : auds.indexWhere((a) => audioCode(a) == l);
  var audio = find(pa);
  if (audio < 0) audio = find(lang2(audioLang));
  if (audio < 0) audio = auds.isEmpty ? -1 : 0;
  if (ps == 'off') return (audio, -1);
  int sub = -1;
  if (ps.isNotEmpty) {
    final parts = ps.split(':');
    final kind = parts.length > 1 ? parts[1] : '';
    final same = [for (var i = 0; i < subs.length; i++) if (lang2('${subs[i]['language'] ?? ''}') == parts.first) i];
    final forced = same.where((i) => subs[i]['forced'] == true).toList(), full = same.where((i) => subs[i]['forced'] != true).toList();
    final pool = kind == 'forced' ? forced : (full.isEmpty ? same : full);
    if (pool.isNotEmpty) {
      final sdh = pool.where((i) => subs[i]['sdh'] == true).toList(), plain = pool.where((i) => subs[i]['sdh'] != true).toList();
      sub = kind == 'sdh' ? (sdh.isNotEmpty ? sdh.first : pool.first) : (plain.isNotEmpty ? plain.first : pool.first);
    }
  }
  if (sub < 0 && ps.isEmpty && subLang.isNotEmpty) sub = subs.indexWhere((s) => lang2('${s['language'] ?? ''}') == lang2(subLang) && s['forced'] != true);
  return (audio, sub);
}

/// Keeps a choice for the item's movie or show (for every app); a track without a language is not kept (it
/// could not be found again in another episode).
Future<void> rememberTracks(Api api, Map it, {String? audio, String? subtitle}) async {
  final ok = RegExp(r'^[a-z]{2,3}$'), okSub = RegExp(r'^(off|[a-z]{2,3}(:forced|:sdh)?)$');
  if ((audio != null && !ok.hasMatch(audio)) || (subtitle != null && !okSub.hasMatch(subtitle))) return;
  final id = '${it['ratingKey'] ?? it['id'] ?? ''}';
  if (id.isEmpty) return;
  final (pa, ps) = trackPick(it);
  it['trackPick'] = {'audio': audio ?? pa, 'subtitle': subtitle ?? ps};
  try {
    await api.put('/api/items/$id/tracks', {'audio': ?audio, 'subtitle': ?subtitle});
  } catch (_) {
    // kept for this time only
  }
}
