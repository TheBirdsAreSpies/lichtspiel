import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/screens/stats.dart';

void main() {
  test('a month goes by day, a year by week from Monday, everything by month', () {
    final now = DateTime(2026, 11, 22, 15);
    final days = statBuckets(now, 30, 30);
    expect(days.length, 30);
    expect(days.last.label, '22.11.');
    final weeks = statBuckets(now, 365, 365);
    expect(DateTime.fromMillisecondsSinceEpoch((weeks.first.from * 1000).toInt()).weekday, DateTime.monday);
    expect(weeks.last.to * 1000, greaterThan(DateTime(2026, 11, 22).millisecondsSinceEpoch));
    // Viewing only since three years ago: months from then, not ten years of empty ones.
    final months = statBuckets(now, 3660, 3 * 365);
    expect(months.first.label, '11/23');
    expect(months.last.label, '11/26');
  });

  test('the longest streak, the one going now, and the counts to compare with', () {
    final now = DateTime(2026, 11, 22, 15);
    int day(int y, int m, int d) => dayNo(DateTime(y, m, d, 21).millisecondsSinceEpoch / 1000);
    // Three days in October, then yesterday and the day before: today has nothing yet.
    final s = streaks([day(2026, 10, 1), day(2026, 10, 2), day(2026, 10, 2), day(2026, 10, 3), day(2026, 11, 20), day(2026, 11, 21)], now);
    expect(s.best, 3);
    expect(s.bestEnd, day(2026, 10, 3));
    expect(s.cur, 2);
    expect(streaks([day(2026, 11, 1)], now).cur, 0);
    final at = DateTime(2026, 11, 1, 20).millisecondsSinceEpoch / 1000;
    final t = viewTotals([[at, 'movie', 100], [at + 3600, 'episode', 40], [at + 86400, 'episode', 40]]);
    expect(t, {'size': 3, 'minutes': 180, 'movies': 1, 'episodes': 2, 'days': 2});
    expect(compareText(120, 100, 365), startsWith('▲ +20 %'));
    expect(compareText(50, 100, 30), startsWith('▼ -50 %'));
  });
}
