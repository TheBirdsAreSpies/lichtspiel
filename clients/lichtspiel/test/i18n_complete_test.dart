import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/lang/de.dart';
import 'package:lichtspiel/lang/de_web.dart';

/// Texts that read the same in German, so the pack has none.
const _sameInGerman = {
  'April', 'August', 'September', 'November', ' · Lichtspiel: {fmtBytes}', 'Trailer (online)', 'online · YouTube',
  'Downloads: {parts}', '{num1} Mbit/s', 'Filter ({nActive})', 'Filter ({length})', ' · in {left} s', 'PIN 🔒', 'Code: {code}',
};

/// Every text the app passes to tr() as it is written has its German text (lib/lang/de.dart, or the web app's
/// pack): a new text without one would show in English to someone who chose German.
void main() {
  test('every tr() text in lib/ has its German text', () {
    final de = {...deFromWeb, ...deStrings};
    // tr('…') or tr("…") with the text written out (not one put together or held in a variable).
    final call = RegExp(r'''\btr\(\s*(?:'((?:[^'\\\n]|\\.)*)'|"((?:[^"\\\n]|\\.)*)")\s*[,)]''');
    String unescape(String s) => s.replaceAllMapped(RegExp(r'\\(.)'), (m) => switch (m[1]) { 'n' => '\n', 't' => '\t', _ => m[1]! });
    final missing = <String>{};
    var seen = 0;
    for (final f in Directory('lib').listSync(recursive: true).whereType<File>().where((f) => f.path.endsWith('.dart'))) {
      if (f.path.replaceAll(r'\', '/').contains('lib/lang/')) continue;
      for (final m in call.allMatches(f.readAsStringSync())) {
        seen++;
        final key = unescape(m[1] ?? m[2]!);
        if (!de.containsKey(key) && !_sameInGerman.contains(key)) missing.add('${f.path}: $key');
      }
    }
    expect(seen, greaterThan(1000), reason: 'the texts were found at all');
    expect(missing, isEmpty);
  });
}
