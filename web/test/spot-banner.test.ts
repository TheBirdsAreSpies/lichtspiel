// The home page's banner (components/SpotBanner.vue): titles in turn, dots, a swipe, play or the next episode.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import SpotBanner, { type Spot } from '../src/components/SpotBanner.vue';
import { fakeServer } from './server';

let w: VueWrapper | null = null;
const HEAT = { id: 11, type: 'movie', title: 'Heat', year: 1995, duration: 10_200_000, genres: ['Krimi', 'Drama', 'Action'], summary: 'L.A.', Media: [{}], viewOffset: 600_000 } as Item;
const PILOT = { id: 32, type: 'episode', title: 'Pilot', grandparentTitle: 'Lost', grandparentRatingKey: '30', parentIndex: 1, index: 1, Media: [{}] } as Item;
const LOST = { id: 30, type: 'show', title: 'Lost', leafCount: 3 } as Item;
const spots = (...its: Item[]): Spot[] => its.map((it, i) => ({ it, label: i ? '' : 'New' }));
function open(s: Spot[]) {
  w = mount(SpotBanner, { props: { spots: s }, global: { plugins: [router] } });
  return w;
}
const end = async (w: VueWrapper, k: number) => { const e = new Event('animationend') as AnimationEvent; Object.defineProperty(e, 'animationName', { value: 'spot-run' }); w.findAll('.spot-dots i')[k].element.dispatchEvent(e); await flushPromises(); };
const swipe = async (w: VueWrapper, dx: number) => {
  await w.get('.spot').trigger('pointerdown', { pointerType: 'touch', clientX: 200 });
  await w.get('.spot').trigger('pointerup', { pointerType: 'touch', clientX: 200 + dx });
};

beforeEach(async () => { setLang('en'); session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never; fakeServer({}); await router.push('/'); });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); });

describe('the banner', () => {
  it("a movie: its label, facts, two genres, resume where it stopped; only its own and the next backdrop asked for", () => {
    const w = open(spots(HEAT, PILOT, LOST));
    expect(w.get('.spot-label').text()).toBe('New');
    expect(w.get('.spot-title').text()).toBe('Heat');
    expect(w.get('.spot-facts').text()).toBe('1995 · 2 h 50 min · Krimi · Drama');
    expect(w.get('.spot-act button').text()).toBe('▶ Resume from 10:00');
    expect(w.findAll('.spot-bg img')).toHaveLength(2);
  });

  it('once its backdrop is there, the one before is asked for too (a swipe back); by hand it fades faster', async () => {
    const w = open(spots(HEAT, PILOT, LOST, { ...HEAT, id: 12 } as Item));
    expect(w.findAll('.spot-bg img')).toHaveLength(2);
    await w.findAll('.spot-bg img')[0].trigger('load');
    expect(w.findAll('.spot-bg img')).toHaveLength(3);
    expect(w.findAll('.spot-bg img')[2].attributes('src')).toContain('/library/metadata/12/art');
    await swipe(w, 80);
    expect(w.get('.spot').classes()).toContain('quick');
    await end(w, 3);
    expect(w.get('.spot').classes()).not.toContain('quick');
  });

  it('an episode under its show with its number; the backdrop is the show\'s', async () => {
    const w = open(spots(HEAT, PILOT, LOST));
    await w.findAll('.spot-dots button')[1].trigger('click');
    expect(w.get('.spot-facts').text()).toBe('S1 E1 · Pilot');
    expect(w.findAll('.spot-bg img')[1].attributes('src')).toContain('/library/metadata/30/art');
    expect(w.findAll('.spot-dots button')[1].attributes('aria-current')).toBe('true');
  });

  it('the bar in the dot running out turns to the next, round the end; a swipe either way', async () => {
    const w = open(spots(HEAT, PILOT, LOST));
    await end(w, 0);
    // The episode's show, by its logo (the name until it is known that there is none).
    expect(w.get('.spot-title img').attributes('alt')).toBe('Lost');
    expect(w.get('.spot-title img').attributes('src')).toContain('/library/metadata/30/logo');
    await end(w, 0);  // an old dot's bar: nothing
    expect(w.findAll('.spot-dots button.on')).toHaveLength(1);
    expect(w.findAll('.spot-dots button')[1].classes()).toContain('on');
    await swipe(w, -80);
    expect(w.findAll('.spot-dots button')[2].classes()).toContain('on');
    await swipe(w, -80);
    expect(w.findAll('.spot-dots button')[0].classes()).toContain('on');
    await swipe(w, 30);  // too short
    expect(w.findAll('.spot-dots button')[0].classes()).toContain('on');
    await swipe(w, 80);
    expect(w.findAll('.spot-dots button')[2].classes()).toContain('on');
  });

  it('a show plays its next episode not watched, where it stopped', async () => {
    fakeServer({ 'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [{ id: 31, viewCount: 1 }, { id: 32, viewOffset: 90_000, duration: 2_600_000 }, { id: 33 }] } } });
    const w = open(spots(LOST));
    expect(w.find('.spot-dots').exists()).toBe(false);
    await w.get('.spot-act button').trigger('click');
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.params.id).toBe('32'));
    expect(router.currentRoute.value.query.t).toBe('90');
  });

  it('a new list starts at its first title', async () => {
    const w = open(spots(HEAT, PILOT));
    await w.findAll('.spot-dots button')[1].trigger('click');
    await w.setProps({ spots: spots(LOST, HEAT) });
    expect(w.findAll('.spot-dots button')[0].classes()).toContain('on');
    expect(w.get('.spot-title').text()).toBe('Lost');
  });
});
