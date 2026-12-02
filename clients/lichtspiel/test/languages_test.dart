import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/i18n.dart';
import 'package:lichtspiel/languages.dart';
import 'package:lichtspiel/tracks.dart';

void main() {
  tearDown(() => I18n.lang.value = 'en');

  test('a track language is named by its code, of either kind', () {
    I18n.lang.value = 'en';
    expect(langName('nno'), 'Norwegian (Nynorsk)');
    expect(langName('ger'), 'German');
    expect(langName('deu'), 'German');
    expect(langName('de-DE'), 'German');
    expect(langName('HUN'), 'Hungarian');
  });

  test('in German, as the web apps show it', () {
    I18n.lang.value = 'de';
    expect(langName('nno'), 'Norwegisch (Nynorsk)');
    expect(langName('nob'), 'Norwegisch (Bokmål)');
    expect(langName('cze'), 'Tschechisch');
  });

  test('an unknown code stays, none gives nothing', () {
    expect(langName('xyz'), 'xyz');
    expect(langName(''), '');
    expect(langName(null), '');
  });

  test('the kept choice keeps the web apps\' codes (only the common languages get two letters)', () {
    expect(lang2('ger'), 'de');
    expect(lang2('hun'), 'hun');
    expect(lang2('nno'), 'nno');
  });
}
