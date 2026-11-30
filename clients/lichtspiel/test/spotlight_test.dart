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

  test('what is seen already stays out, except what you are in the middle of', () {
    final s = spotsOf([
      hub('continueWatching', [{...movie(1), 'viewCount': 1}]),
      hub('recentlyAddedMovies', [{...movie(2), 'viewCount': 2}, movie(3)]),
      hub('recentlyAddedEpisodes', [{...ep(4, 100), 'viewCount': 1}, ep(5, 200)]),
      hub('watchlist', [{'ratingKey': '6', 'type': 'show', 'leafCount': 4, 'viewedLeafCount': 4}, {'ratingKey': '7', 'type': 'show', 'leafCount': 4, 'viewedLeafCount': 1}]),
    ]);
    expect(s.map((x) => x.it['ratingKey']), ['1', '3', '5']);
  });

  test('the banner shows what was chosen, and the usual when that has nothing', () {
    final hubs = [
      hub('continueWatching', [movie(1)]),
      hub('recentlyAddedMovies', [movie(2)]),
      hub('watchlist', [movie(3), {...movie(4), 'viewCount': 1}]),
    ];
    expect(spotsOf(hubs, from: 'new').map((x) => x.it['ratingKey']), ['2']);
    expect(spotsOf(hubs, from: 'watchlist').map((x) => x.it['ratingKey']), ['3']);
    expect(spotsOf(hubs, from: 'random', random: [(it: movie(9), label: 'Filme')]).single.label, 'Filme');
    expect(spotsOf(hubs, from: 'random').map((x) => x.it['ratingKey']), ['1', '2']);
  });

  test('nothing new and nothing begun: the banner takes from the other rows', () {
    final s = spotsOf([
      hub('onDeck', const []),
      hub('topRated', [movie(1), {'ratingKey': '2', 'type': 'track'}, movie(3), movie(4)]),
    ]);
    expect(s.map((x) => x.it['ratingKey']), ['1', '3']);
  });
}
