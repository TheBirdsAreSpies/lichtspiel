// Coming soon (src/coming.ts): which day, and what it is.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../src/i18n';
import { comingDay, comingWhat } from '../src/coming';

beforeEach(() => {
  setLang('en');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 11, 5, 23, 30)); // a Saturday, late in the evening
});
afterEach(() => vi.useRealTimers());

describe('the day', () => {
  it('today, tomorrow, the weekday within a week, else the date', () => {
    expect(comingDay('2026-12-05')).toBe('Today');
    expect(comingDay('2026-12-06')).toBe('Tomorrow');
    expect(comingDay('2026-12-09')).toBe('Wednesday');
    expect(comingDay('2026-12-12')).toBe('Sat, 12/12');
  });
  it('long: with the full date', () => {
    expect(comingDay('2026-12-06', true)).toBe('Tomorrow · Sunday, December 6');
    expect(comingDay('2026-12-09', true)).toBe('Wednesday, December 9');
  });
  it('in German', () => {
    setLang('de');
    expect(comingDay('2026-12-05')).toBe('Heute');
    expect(comingDay('2026-12-12')).toBe('Sa., 12.12.');
  });
  it('across the change to summer time', () => {
    vi.setSystemTime(new Date(2027, 2, 27, 12));
    expect(comingDay('2027-03-28')).toBe('Tomorrow');
    expect(comingDay('2027-03-29')).toBe('Monday');
  });
});

describe('what it is', () => {
  it('an episode: its number and name', () => {
    expect(comingWhat({ kind: 'episode', title: 'Lost', season: 2, episode: 5, name: 'Orientation', date: '' })).toBe('S2 E5 · Orientation');
    expect(comingWhat({ kind: 'episode', title: 'Lost', season: 0, episode: 1, date: '' })).toBe('S0 E1');
    expect(comingWhat({ kind: 'episode', title: 'Lost', name: 'Special', date: '' })).toBe('Special');
  });
  it('a movie: its year and how it comes out', () => {
    setLang('de');
    expect(comingWhat({ kind: 'movie', title: 'Dune', year: 2026, note: 'in cinemas', date: '' })).toBe('2026 · Im Kino');
    expect(comingWhat({ kind: 'movie', title: 'Dune', note: 'streaming', date: '' })).toBe('streaming');
  });
});
