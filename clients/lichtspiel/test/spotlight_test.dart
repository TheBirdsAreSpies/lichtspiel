import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/widgets/spotlight.dart';

Map<String, dynamic> hub(String id, List<Map<String, dynamic>> items) => {'hubIdentifier': id, 'title': id, 'Metadata': items};
Map<String, dynamic> ep(int id, int show) => {'ratingKey': '$id', 'type': 'episode', 'grandparentRatingKey': '$show'};
Map<String, dynamic> movie(int id) => {'ratingKey': '$id', 'type': 'movie'};

void main() {
  test('the banner: continue watching first, then new titles, one per show, at most five', () {
    final s = spotsOf([
      hub('continueWatching', [ep(1, 100), movie(2), movie(3)]),
      hub('recentlyAddedMovies', [movie(2), movie(4), {...movie(5), 'missing': true}, movie(6), movie(7)]),
      hub('recentlyAddedEpisodes', [ep(8, 100), ep(9, 200)]),
    ]);
    expect(s.map((x) => x.it['ratingKey']), ['1', '2', '4', '6', '9']);
    expect(s.first.label, 'continueWatching');
  });

  test('nothing new and nothing begun: the banner takes from the other rows', () {
    final s = spotsOf([
      hub('onDeck', const []),
      hub('topRated', [movie(1), {'ratingKey': '2', 'type': 'track'}, movie(3), movie(4)]),
    ]);
    expect(s.map((x) => x.it['ratingKey']), ['1', '3']);
  });
}
