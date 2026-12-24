// Library filters (src/filters.ts): names, chips, the address, and the list kept for a minute.
// (The server's lists of filter kinds, read as they are.)
import queryRs from '../../src/library/query.rs?raw';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../src/i18n';
import { chipLabel, filterName, fromQuery, loadFilters, loadKinds, loadValues, valueName } from '../src/filters';

const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { 'content-type': 'application/json' } });
const answer = (values: string[]) => json({ MediaContainer: { Filter: [{ filter: 'genre', type: 'string', values: values.map(value => ({ value, count: 1 })) }] } });

beforeEach(() => setLang('en'));
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

describe('names', () => {
  it('a filter, its values and its chip', () => {
    expect(filterName('content_rating')).toBe('Age rating');
    expect(filterName('made_up')).toBe('made_up');
    expect(valueName('video_resolution', '1080')).toBe('1080p');
    expect(valueName('decade', '1990')).toBe('1990s');
    expect(valueName('audio_language', 'ger')).toBe('German');
    expect(chipLabel('unwatched', 'true')).toBe('Unwatched');
    expect(chipLabel('hdr', 'false')).toBe('HDR: no');
    expect(chipLabel('genre', 'Drama')).toBe('Genre: Drama');
    setLang('de');
    expect(chipLabel('unwatched', 'false')).toBe('Nicht gesehen: nein');
    expect(valueName('decade', '1990')).toBe('1990er');
  });
  it("every kind the server offers has a name; a music library's release types too", () => {
    const lists = [...queryRs.matchAll(/pub const \w+_FILTERS: &\[&str\] = &\[([\s\S]*?)\];/g)].map(m => m[1]).join(',');
    const kinds = [...new Set([...lists.matchAll(/"(\w+)"/g)].map(m => m[1]))];
    expect(kinds.length).toBeGreaterThan(20);
    expect(kinds.filter(k => filterName(k) === k)).toEqual([]);
    expect(filterName('release')).toBe('Release type');
    expect(valueName('release', 'ep')).toBe('EP');
    setLang('de');
    expect(filterName('artist')).toBe('Künstler');
    expect(filterName('release')).toBe('Art der Veröffentlichung');
    setLang('en');
  });

  it('the filters in an address: f.<name>, empty ones left out', () => {
    expect(fromQuery({ 'f.genre': 'Drama', 'f.year': '', sort: 'title', 'f.x': ['a'] })).toEqual({ genre: 'Drama' });
  });
});

describe('the list of a library', () => {
  it('is asked for once a minute; the kinds without values, one kind with its own', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(1_000_000);
    const fetch = vi.fn(async (_url: string) => answer(['Drama']));
    vi.stubGlobal('fetch', fetch);
    await loadKinds('/library/sections/1/filters?type=1');
    expect(fetch.mock.calls[0][0]).toBe('/library/sections/1/filters?type=1&values=0');
    expect(await loadValues('/library/sections/1/filters', 'genre')).toEqual([{ value: 'Drama', count: 1 }]);
    expect(fetch.mock.calls[1][0]).toBe('/library/sections/1/filters?filter=genre');
    await loadKinds('/library/sections/1/filters?type=1');
    expect(fetch).toHaveBeenCalledTimes(2);
  });
  it('after a minute the older answer is shown at once and the new one the next time', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(2_000_000);
    let n = 0;
    vi.stubGlobal('fetch', vi.fn(async () => answer([n++ ? 'New' : 'Old'])));
    const url = '/library/sections/2/filters';
    const first = (l: { values: { value: string }[] | null }[]) => l[0].values?.[0].value;
    expect(first(await loadFilters(url))).toBe('Old');
    vi.setSystemTime(2_000_000 + 61000);
    expect(first(await loadFilters(url))).toBe('Old');
    expect(first(await loadFilters(url))).toBe('New');
  });
  it('a failed answer is not kept: the older one stays, or it is asked again', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(3_000_000);
    const url = '/library/sections/3/filters';
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{"error":"Busy"}', { status: 500 })));
    await expect(loadFilters(url)).rejects.toThrow('Busy');
    vi.stubGlobal('fetch', vi.fn(async () => answer(['Drama'])));
    expect((await loadFilters(url))[0].filter).toBe('genre');
    vi.setSystemTime(3_000_000 + 61000);
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{"error":"Busy"}', { status: 500 })));
    expect((await loadFilters(url))[0].values?.[0].value).toBe('Drama');
    await Promise.resolve();
    await new Promise(r => setTimeout(r, 0));
    vi.stubGlobal('fetch', vi.fn(async () => answer(['Krimi'])));
    expect((await loadFilters(url))[0].values?.[0].value).toBe('Drama');
  });
});
