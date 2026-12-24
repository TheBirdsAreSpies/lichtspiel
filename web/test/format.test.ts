// Numbers, times and names as the Vue app shows them (src/format.ts), in English and in German.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang, t } from '../src/i18n';
import {
  captionFor, cardLines, chapterName, fmtAgo, fmtBits, fmtBytes, fmtDur, fmtLeft, fmtPct, fmtTime, fmtUptime, isWatched, lang2, niceTop, relTime,
  resumeAt, seasonTitle, showSeen,
} from '../src/format';

const item = (x: Partial<Item>) => ({ id: 1, type: 'movie', title: 'Heat', ...x }) as Item;
const prefs = (p: Record<string, string>) => { session.me = { prefs: p } as never; };

beforeEach(() => setLang('en'));
afterEach(() => { session.me = null; vi.useRealTimers(); });

describe('the language', () => {
  it('gives the English text as it is and fills in the names', () => {
    expect(t('{n} episodes', { n: 3 })).toBe('3 episodes');
    expect(t('{n} of {missing}', { n: 1 })).toBe('1 of {missing}');
  });
  it('gives the German text, through a pattern where there is no fixed one', () => {
    setLang('de');
    expect(t('{n} episodes', { n: 3 })).toBe('3 Episoden');
    expect(t('Season 4')).toBe('Staffel 4');
    expect(t('Not in the pack at all')).toBe('Not in the pack at all');
  });
  it('is kept for the next visit and set on the page; one it does not know is ignored', () => {
    setLang('de');
    expect(localStorage.getItem('lang')).toBe('de');
    expect(document.documentElement.lang).toBe('de');
    setLang('xx');
    expect(localStorage.getItem('lang')).toBe('de');
  });
});

describe('times', () => {
  it('a running time in minutes, hours, or seconds when it is under a minute', () => {
    expect(fmtDur(undefined)).toBe('');
    expect(fmtDur(20000)).toBe('20 s');
    expect(fmtDur(45 * 60000)).toBe('45 min');
    expect(fmtDur(170 * 60000)).toBe('2 h 50 min');
    setLang('de');
    expect(fmtDur(170 * 60000)).toBe('2 Std. 50 Min.');
  });
  it('the time left: rounded more the longer it is', () => {
    expect(fmtLeft(0)).toBe('');
    expect(fmtLeft(20)).toBe('about 1 min left');
    expect(fmtLeft(7 * 60 + 40)).toBe('about 8 min left');
    expect(fmtLeft(37 * 60)).toBe('about 35 min left');
    expect(fmtLeft(97 * 60)).toBe('about 1 h 40 min left');
    expect(fmtLeft(5 * 3600)).toBe('about 5 hours left');
    expect(fmtLeft(4 * 86400)).toBe('about 4 days left');
    setLang('de');
    expect(fmtLeft(5 * 3600)).toBe('noch etwa 5 Std.');
  });
  it('a position as 1:02:03 or 2:03', () => {
    expect(fmtTime(3723.9)).toBe('1:02:03');
    expect(fmtTime(123)).toBe('2:03');
    expect(fmtTime(-5)).toBe('0:00');
  });
  it('how long ago, and how long the server runs', () => {
    expect(fmtAgo(1000, 1030)).toBe('just now');
    expect(fmtAgo(1000, 1000 + 5 * 60)).toBe('5 min ago');
    expect(fmtAgo(1000, 1000 + 3 * 3600 + 59)).toBe('3 h ago');
    setLang('de');
    expect(fmtAgo(1000, 1000 + 5 * 60)).toBe('vor 5 min');
    setLang('en');
    expect(fmtUptime(2 * 86400 + 5 * 3600 + 60)).toBe('2 d 5 h');
    expect(fmtUptime(3 * 3600 + 7 * 60)).toBe('3 h 7 min');
    expect(fmtUptime(59)).toBe('0 min');
  });
  it('relative days, weeks, months and years', () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-05T12:00:00Z'));
    const ago = (days: number) => Date.now() / 1000 - days * 86400;
    expect(relTime(ago(0.2))).toBe('today');
    expect(relTime(ago(1))).toBe('yesterday');
    expect(relTime(ago(3))).toBe('3 days ago');
    expect(relTime(ago(21))).toBe('3 weeks ago');
    expect(relTime(ago(92))).toBe('3 months ago');
    expect(relTime(ago(3 * 365))).toBe('3 years ago');
  });
  it('where to go on from: less than a second in is the start', () => {
    expect(resumeAt(item({ viewOffset: 999 }))).toBe(0);
    expect(resumeAt(item({ viewOffset: 61500 }))).toBe(61.5);
  });
});

describe('numbers', () => {
  it('sizes, speeds and percentages as the language writes them', () => {
    expect(fmtBytes(1.5e12)).toBe('1.50 TB');
    expect(fmtBytes(700e6)).toBe('700 MB');
    expect(fmtBits(1.5e6)).toBe('12.0 Mbit/s');
    expect(fmtBits(100)).toBe('800 bit/s');
    expect(fmtPct(null)).toBe('–');
    expect(fmtPct(4.25)).toBe('4.3 %');
    expect(fmtPct(42.4)).toBe('42 %');
    setLang('de');
    expect(fmtBytes(1.5e12)).toBe('1,50 TB');
    expect(fmtBits(1.5e6)).toBe('12,0 Mbit/s');
  });
  it("a chart's axis goes up in round steps", () => {
    expect(niceTop(33.4)).toBe(40);
    expect(niceTop(7)).toBe(8);
    expect(niceTop(0)).toBeCloseTo(4e-9);
    expect(niceTop(950)).toBe(1000);
  });
});

describe('names', () => {
  it('language codes of two or three letters', () => {
    expect(lang2('ger')).toBe('de');
    expect(lang2('deu')).toBe('de');
    expect(lang2('de-DE')).toBe('de');
    expect(lang2('pt_BR')).toBe('pt');
    expect(lang2('tlh')).toBe('tlh');
    expect(lang2(undefined)).toBe('');
  });
  it('chapters and seasons without a name of their own are translated, others kept', () => {
    setLang('de');
    expect(chapterName('Chapter 3')).toBe('Kapitel 3');
    expect(chapterName('The Heist')).toBe('The Heist');
    expect(seasonTitle('Season 2')).toBe('Staffel 2');
    expect(seasonTitle('The Lost Tapes')).toBe('The Lost Tapes');
    expect(seasonTitle(undefined)).toBe('');
  });
  it('the line under a poster, by kind', () => {
    expect(cardLines(item({ type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentIndex: 1, index: 2 }))).toEqual(['Lost', 'S1 E2 · Pilot']);
    expect(cardLines(item({ type: 'season', title: 'Season 1', parentTitle: 'Lost' }))).toEqual(['Season 1', 'Lost']);
    expect(cardLines(item({ type: 'show', title: 'Lost', leafCount: 121 }))).toEqual(['Lost', '121 episodes']);
    expect(cardLines(item({ type: 'album', title: 'Live', parentTitle: 'Band', year: 1999, releaseType: 'live' }))).toEqual(['Live', 'Band · 1999 · Live']);
    expect(cardLines(item({ year: 1995, editionTitle: "Director's Cut" }))).toEqual(['Heat', "1995 · Director's Cut"]);
    expect(cardLines(item({}))).toEqual(['Heat', '']);
  });
});

describe('watched', () => {
  it('a show counts as watched when all its episodes are', () => {
    expect(isWatched(item({ type: 'show', leafCount: 3, viewedLeafCount: 2 }))).toBe(false);
    expect(isWatched(item({ type: 'show', leafCount: 3, viewedLeafCount: 3 }))).toBe(true);
    expect(isWatched(item({ viewCount: 1 }))).toBe(true);
    expect(isWatched(item({}))).toBe(false);
  });
  it('the mark on a poster follows Settings → Playback', () => {
    const movie = item({ viewCount: 1 }), show = item({ type: 'show', leafCount: 1, viewedLeafCount: 1 });
    expect([showSeen(movie), showSeen(show)]).toEqual([true, true]);
    prefs({ watchedMark: 'movies' });
    expect([showSeen(movie), showSeen(show)]).toEqual([true, false]);
    prefs({ watchedMark: 'shows' });
    expect([showSeen(movie), showSeen(show)]).toEqual([false, true]);
    prefs({ watchedMark: 'none' });
    expect([showSeen(movie), showSeen(show)]).toEqual([false, false]);
  });
});

describe('what a poster says by the sorting', () => {
  it('the value sorted by, or null for the usual line', () => {
    const it2 = item({ duration: 6000000, viewOffset: 1500000, viewCount: 2, contentRating: 'FSK 12', userRating: 8, rating: 7.25, Media: [{ height: 2160, bitrate: 15500 }] as never });
    expect(captionFor('duration', it2)).toEqual({ text: '1 h 40 min' });
    expect(captionFor('progress', it2)).toEqual({ text: '25 %' });
    expect(captionFor('view_count', it2)).toEqual({ text: '2 plays' });
    expect(captionFor('content_rating', it2)).toEqual({ text: 'FSK 12' });
    expect(captionFor('user_rating', it2)).toEqual({ text: '★★★★' });
    expect(captionFor('audience_rating', it2)).toEqual({ text: '7.3' });
    expect(captionFor('resolution', it2)).toEqual({ text: '4K' });
    expect(captionFor('bitrate', it2)).toEqual({ text: '15.5 Mbit/s' });
    expect(captionFor('resolution', item({ Media: [{ height: 720 }] as never }))).toEqual({ text: '720p' });
    expect(captionFor('duration', item({}))).toBeNull();
    expect(captionFor('title', it2)).toBeNull();
  });
  it('a score comes with its site and mark, IMDb before TMDB', () => {
    const c = captionFor('audience_rating', item({ scores: { tmdb: '6.9', imdb: '7.8/10' } } as never));
    expect([c?.src, c?.text]).toEqual(['IMDb', '7.8']);
    expect(c?.mark).toContain('<svg');
    expect(captionFor('critic_rating', item({ scores: { metacritic: '45' } } as never))?.mark).toContain('#ffbd3f');
    expect(captionFor('critic_rating', item({}))).toBeNull();
  });
});
