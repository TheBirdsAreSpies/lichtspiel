// The names of the languages of audio tracks and subtitles, as the web apps show them (there the browser's
// Intl.DisplayNames). Files mark them with ISO 639-2 codes ("ger", "deu", "nno") or ISO 639-1 ("de").
import 'i18n.dart';

/// Two letters (or three where there are none), the three-letter codes for it, the English and German name.
const _table = <(String, List<String>, String, String)>[
  ('af', ['afr'], 'Afrikaans', 'Afrikaans'),
  ('sq', ['alb', 'sqi'], 'Albanian', 'Albanisch'),
  ('am', ['amh'], 'Amharic', 'Amharisch'),
  ('ar', ['ara'], 'Arabic', 'Arabisch'),
  ('hy', ['arm', 'hye'], 'Armenian', 'Armenisch'),
  ('az', ['aze'], 'Azerbaijani', 'Aserbaidschanisch'),
  ('eu', ['baq', 'eus'], 'Basque', 'Baskisch'),
  ('be', ['bel'], 'Belarusian', 'Belarussisch'),
  ('bn', ['ben'], 'Bengali', 'Bengalisch'),
  ('bs', ['bos'], 'Bosnian', 'Bosnisch'),
  ('br', ['bre'], 'Breton', 'Bretonisch'),
  ('bg', ['bul'], 'Bulgarian', 'Bulgarisch'),
  ('my', ['bur', 'mya'], 'Burmese', 'Birmanisch'),
  ('ca', ['cat'], 'Catalan', 'Katalanisch'),
  ('zh', ['chi', 'zho'], 'Chinese', 'Chinesisch'),
  ('yue', [], 'Cantonese', 'Kantonesisch'),
  ('cmn', [], 'Mandarin', 'Mandarin'),
  ('hr', ['hrv'], 'Croatian', 'Kroatisch'),
  ('cs', ['cze', 'ces'], 'Czech', 'Tschechisch'),
  ('da', ['dan'], 'Danish', 'Dänisch'),
  ('nl', ['dut', 'nld'], 'Dutch', 'Niederländisch'),
  ('en', ['eng'], 'English', 'Englisch'),
  ('eo', ['epo'], 'Esperanto', 'Esperanto'),
  ('et', ['est'], 'Estonian', 'Estnisch'),
  ('fo', ['fao'], 'Faroese', 'Färöisch'),
  ('fil', [], 'Filipino', 'Filipino'),
  ('fi', ['fin'], 'Finnish', 'Finnisch'),
  ('fr', ['fre', 'fra'], 'French', 'Französisch'),
  ('gl', ['glg'], 'Galician', 'Galicisch'),
  ('ka', ['geo', 'kat'], 'Georgian', 'Georgisch'),
  ('de', ['ger', 'deu'], 'German', 'Deutsch'),
  ('gsw', [], 'Swiss German', 'Schweizerdeutsch'),
  ('el', ['gre', 'ell'], 'Greek', 'Griechisch'),
  ('gu', ['guj'], 'Gujarati', 'Gujarati'),
  ('he', ['heb'], 'Hebrew', 'Hebräisch'),
  ('hi', ['hin'], 'Hindi', 'Hindi'),
  ('hu', ['hun'], 'Hungarian', 'Ungarisch'),
  ('is', ['ice', 'isl'], 'Icelandic', 'Isländisch'),
  ('id', ['ind'], 'Indonesian', 'Indonesisch'),
  ('ga', ['gle'], 'Irish', 'Irisch'),
  ('it', ['ita'], 'Italian', 'Italienisch'),
  ('ja', ['jpn'], 'Japanese', 'Japanisch'),
  ('kn', ['kan'], 'Kannada', 'Kannada'),
  ('kk', ['kaz'], 'Kazakh', 'Kasachisch'),
  ('km', ['khm'], 'Khmer', 'Khmer'),
  ('ko', ['kor'], 'Korean', 'Koreanisch'),
  ('ku', ['kur'], 'Kurdish', 'Kurdisch'),
  ('lo', ['lao'], 'Lao', 'Laotisch'),
  ('la', ['lat'], 'Latin', 'Latein'),
  ('lv', ['lav'], 'Latvian', 'Lettisch'),
  ('lt', ['lit'], 'Lithuanian', 'Litauisch'),
  ('lb', ['ltz'], 'Luxembourgish', 'Luxemburgisch'),
  ('mk', ['mac', 'mkd'], 'Macedonian', 'Mazedonisch'),
  ('ms', ['may', 'msa'], 'Malay', 'Malaiisch'),
  ('ml', ['mal'], 'Malayalam', 'Malayalam'),
  ('mt', ['mlt'], 'Maltese', 'Maltesisch'),
  ('mi', ['mao', 'mri'], 'Māori', 'Māori'),
  ('mr', ['mar'], 'Marathi', 'Marathi'),
  ('mn', ['mon'], 'Mongolian', 'Mongolisch'),
  ('ne', ['nep'], 'Nepali', 'Nepalesisch'),
  ('no', ['nor'], 'Norwegian', 'Norwegisch'),
  ('nb', ['nob'], 'Norwegian (Bokmål)', 'Norwegisch (Bokmål)'),
  ('nn', ['nno'], 'Norwegian (Nynorsk)', 'Norwegisch (Nynorsk)'),
  ('fa', ['per', 'fas'], 'Persian', 'Persisch'),
  ('pl', ['pol'], 'Polish', 'Polnisch'),
  ('pt', ['por'], 'Portuguese', 'Portugiesisch'),
  ('pa', ['pan'], 'Punjabi', 'Panjabi'),
  ('ro', ['rum', 'ron'], 'Romanian', 'Rumänisch'),
  ('ru', ['rus'], 'Russian', 'Russisch'),
  ('se', ['sme'], 'Northern Sami', 'Nordsamisch'),
  ('sr', ['srp'], 'Serbian', 'Serbisch'),
  ('si', ['sin'], 'Sinhala', 'Singhalesisch'),
  ('sk', ['slo', 'slk'], 'Slovak', 'Slowakisch'),
  ('sl', ['slv'], 'Slovenian', 'Slowenisch'),
  ('so', ['som'], 'Somali', 'Somali'),
  ('es', ['spa'], 'Spanish', 'Spanisch'),
  ('sw', ['swa'], 'Swahili', 'Suaheli'),
  ('sv', ['swe'], 'Swedish', 'Schwedisch'),
  ('tl', ['tgl'], 'Tagalog', 'Tagalog'),
  ('ta', ['tam'], 'Tamil', 'Tamil'),
  ('te', ['tel'], 'Telugu', 'Telugu'),
  ('th', ['tha'], 'Thai', 'Thailändisch'),
  ('bo', ['tib', 'bod'], 'Tibetan', 'Tibetisch'),
  ('tr', ['tur'], 'Turkish', 'Türkisch'),
  ('uk', ['ukr'], 'Ukrainian', 'Ukrainisch'),
  ('ur', ['urd'], 'Urdu', 'Urdu'),
  ('uz', ['uzb'], 'Uzbek', 'Usbekisch'),
  ('vi', ['vie'], 'Vietnamese', 'Vietnamesisch'),
  ('cy', ['wel', 'cym'], 'Welsh', 'Walisisch'),
  ('yi', ['yid'], 'Yiddish', 'Jiddisch'),
  ('zu', ['zul'], 'Zulu', 'Zulu'),
  ('und', [], 'Unknown language', 'Unbekannte Sprache'),
  ('mul', [], 'Multiple languages', 'Mehrsprachig'),
  ('zxx', [], 'No language', 'Keine Sprache'),
];

/// Three-letter codes to two ("ger" → "de", "nno" → "nn"). (Only for the names: a track's language as a kept
/// choice goes through tracks.dart's lang2, which matches the web apps'.)
final Map<String, String> _to2 = {for (final l in _table) for (final c in l.$2) c: l.$1};
final Map<String, (String, String)> _names = {for (final l in _table) l.$1: (l.$3, l.$4)};

String _key(String c) {
  final s = c.toLowerCase().split(RegExp('[-_]')).first;
  return s.length == 3 ? (_to2[s] ?? s) : s;
}

/// The name of a language in the app's language ("nno" → "Norwegisch (Nynorsk)"); the code itself when it is
/// not known, "" for none.
String langName(String? code) {
  final c = (code ?? '').trim();
  if (c.isEmpty) return '';
  final n = _names[_key(c)];
  if (n == null) return c;
  return I18n.lang.value == 'de' ? n.$2 : n.$1;
}
