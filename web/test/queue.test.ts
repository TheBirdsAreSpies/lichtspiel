// What plays next (src/queue.ts): a playlist's rest, the neighbours of an episode, shuffling, "Add to queue".
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Router } from 'vue-router';
import type { Item } from '../src/api';
import { setLang } from '../src/i18n';
import { addToQueue, eachFileOnce, episodeNeighbours, nextInQueue, playAll, queue, queueTitle, smartShuffle, upQueue } from '../src/queue';
import { toastState } from '../src/toast';

const ep = (id: number, season: number, index: number, x: Partial<Item> = {}) =>
  ({ id, type: 'episode', title: 'E' + id, grandparentTitle: 'Lost', parentIndex: season, index, ...x }) as Item;
const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { 'content-type': 'application/json' } });

beforeEach(() => { setLang('en'); upQueue.list = []; queue.items = []; localStorage.clear(); });
afterEach(() => vi.unstubAllGlobals());

describe("an episode's neighbours", () => {
  const all = [ep(1, 0, 1), ep(2, 1, 1), ep(3, 1, 2, { missing: true }), ep(4, 1, 3), ep(5, 2, 1), ep(6, 0, 2)];
  it('across seasons, without missing ones', () => {
    expect(episodeNeighbours(all[1], all)).toEqual({ prev: null, next: all[3] });
    expect(episodeNeighbours(all[3], all)).toEqual({ prev: all[1], next: all[4] });
    expect(episodeNeighbours(all[4], all).next).toBeNull();
  });
  it('the specials only among themselves', () => {
    expect(episodeNeighbours(all[0], all)).toEqual({ prev: null, next: all[5] });
  });
  it('a missing one itself still has its neighbours; one not in the list has none', () => {
    expect(episodeNeighbours(all[2], all)).toEqual({ prev: all[1], next: all[3] });
    expect(episodeNeighbours(ep(99, 1, 9), all)).toEqual({ prev: null, next: null });
  });
  it('the other episodes of the same file are passed over', () => {
    const f = { id: 50 } as Item['sharedFile'];
    const two = [ep(1, 1, 1), ep(2, 1, 2, { sharedFile: f }), ep(3, 1, 3, { sharedFile: f }), ep(4, 1, 4)];
    expect(episodeNeighbours(two[1], two)).toEqual({ prev: two[0], next: two[3] });
    expect(eachFileOnce(two).map(x => x.id)).toEqual([1, 2, 4]);
  });
});

describe('playing all', () => {
  it('plays the first, where it was left, and keeps the rest', () => {
    const push = vi.fn();
    const items = [ep(1, 1, 1, { viewOffset: 90500 }), ep(2, 1, 2), ep(3, 1, 3)];
    playAll({ push } as unknown as Router, items);
    expect(push).toHaveBeenCalledWith({ name: 'play', params: { id: 1 }, query: { t: '90', queue: '1' } });
    expect(nextInQueue()?.id).toBe(2);
    expect(nextInQueue()?.id).toBe(3);
    expect(nextInQueue()).toBeNull();
  });
  it('nothing to play: nothing happens', () => {
    const push = vi.fn();
    playAll({ push } as unknown as Router, []);
    expect(push).not.toHaveBeenCalled();
  });
});

describe('shuffling', () => {
  it('keeps every title and does not play one show twice in a row while others are left', () => {
    const show = (s: string) => (id: number) => ({ id, type: 'episode', title: s, grandparentRatingKey: s }) as unknown as Item;
    const items = [...[1, 2, 3].map(show('a')), ...[4, 5, 6].map(show('b')), ...[7, 8].map(show('c'))];
    for (let n = 0; n < 50; n++) {
      const out = smartShuffle(items);
      expect(out.map(x => x.id).sort((a, b) => a - b)).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
      for (let i = 1; i < out.length; i++) expect(out[i].grandparentRatingKey).not.toBe(out[i - 1].grandparentRatingKey);
    }
  });
  it('one show with most of it: its episodes are spread out, twice in a row only as often as must be', () => {
    const show = (s: string) => (id: number) => ({ id, type: 'episode', title: s, grandparentRatingKey: s }) as unknown as Item;
    const movie = (id: number) => ({ id, type: 'movie', title: 'M' }) as Item;
    const items = [...[1, 2, 3, 4, 5, 6].map(show('a')), ...[7, 8].map(show('b')), movie(9)];
    for (let n = 0; n < 50; n++) {
      const out = smartShuffle(items);
      let twice = 0;
      for (let i = 1; i < out.length; i++) if (out[i].grandparentRatingKey && out[i].grandparentRatingKey === out[i - 1].grandparentRatingKey) twice++;
      expect(twice).toBe(2);
      expect(out[0].grandparentRatingKey).toBe('a');
    }
  });
});

describe('Add to queue', () => {
  it('a movie goes on the end, kept in this browser', async () => {
    await addToQueue({ id: 9, type: 'movie', title: 'Heat', duration: 100 } as Item);
    expect(upQueue.list.map(x => x.id)).toEqual([9]);
    expect(JSON.parse(localStorage.getItem('queue') || '[]')[0].title).toBe('Heat');
    expect(toastState.text).toBe('Added to the queue');
  });
  it("a show: its episodes, without missing ones and each file once", async () => {
    const f = { id: 50 } as Item['sharedFile'];
    const fetch = vi.fn(async (_url: string) => json({ MediaContainer: { Metadata: [ep(1, 1, 1), ep(2, 1, 2, { missing: true }), ep(3, 1, 3, { sharedFile: f }), ep(4, 1, 4, { sharedFile: f })] } }));
    vi.stubGlobal('fetch', fetch);
    await addToQueue({ id: 8, type: 'show', title: 'Lost' } as Item);
    expect(fetch.mock.calls[0][0]).toBe('/library/metadata/8/allLeaves');
    expect(upQueue.list.map(x => x.id)).toEqual([1, 3]);
    expect(toastState.text).toBe('2 episodes added to the queue');
  });
  it('nothing there, or the server out of reach: says so and adds nothing', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => { throw new TypeError('offline'); }));
    await addToQueue({ id: 8, type: 'season', title: 'Season 1' } as Item);
    expect(upQueue.list).toEqual([]);
    expect(toastState.text).toBe('Nothing to add');
  });
  it('another tab changing it is taken over', () => {
    window.dispatchEvent(new StorageEvent('storage', { key: 'queue', newValue: JSON.stringify([{ id: 3, type: 'movie', title: 'X' }]) }));
    expect(upQueue.list.map(x => x.id)).toEqual([3]);
    window.dispatchEvent(new StorageEvent('storage', { key: 'queue', newValue: '{broken' }));
    expect(upQueue.list).toEqual([]);
  });
  it('its lines name the show and episode', () => {
    expect(queueTitle({ id: 1, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', parentIndex: 1, index: 2 })).toBe('Lost · S1E2 Pilot');
    expect(queueTitle({ id: 1, type: 'track', title: 'Song', grandparentTitle: 'Band' })).toBe('Band · Song');
    expect(queueTitle({ id: 1, type: 'movie', title: 'Heat' })).toBe('Heat');
  });
});
