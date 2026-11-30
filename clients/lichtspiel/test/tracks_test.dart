import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/tracks.dart';

Map<String, dynamic> episode({Map? pick}) => {
      'Media': [
        {
          'streams': [
            {'kind': 'video'},
            {'kind': 'audio', 'language': 'eng', 'index': 1},
            {'kind': 'audio', 'language': 'ger', 'index': 2},
          ],
          'subtitles': [
            {'language': 'eng', 'forced': true},
            {'language': 'eng'},
            {'language': 'deu', 'sdh': true},
            {'language': 'deu'},
          ],
        },
      ],
      'trackPick': ?pick,
    };

void main() {
  test('the choice for the show comes first, by language', () {
    expect(chooseTracks(episode(pick: {'audio': 'de', 'subtitle': 'en'})), (1, 1));
    expect(chooseTracks(episode(pick: {'audio': 'de', 'subtitle': 'en:forced'})), (1, 0));
    expect(chooseTracks(episode(pick: {'audio': '', 'subtitle': 'de:sdh'})), (0, 2));
    expect(chooseTracks(episode(pick: {'audio': '', 'subtitle': 'de'})), (0, 3));
  });

  test('"off" means no subtitles, even with a last choice on the device', () {
    expect(chooseTracks(episode(pick: {'audio': 'en', 'subtitle': 'off'}), subLang: 'de'), (0, -1));
  });

  test('without a choice the device decides; a language the file lacks falls back', () {
    expect(chooseTracks(episode(), audioLang: 'de', subLang: 'eng'), (1, 1));
    expect(chooseTracks(episode(pick: {'audio': 'fr', 'subtitle': ''}), audioLang: 'de'), (1, -1));
    expect(chooseTracks(episode()), (0, -1));
  });

  test('a track is kept by its language', () {
    expect(lang2('ger'), 'de');
    expect(subCode({'language': 'eng', 'forced': true}), 'en:forced');
    expect(subCode(null), 'off');
    expect(audioCode({'language': 'pt-BR'}), 'pt');
  });
}
