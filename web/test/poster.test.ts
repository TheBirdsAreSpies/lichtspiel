// A poster (components/PosterCard.vue) and a row of them (components/PosterRow.vue).
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import PosterCard from '../src/components/PosterCard.vue';
import PosterRow from '../src/components/PosterRow.vue';
import { fakeServer, type Answer, type Call } from './server';

let calls: Call[];
let w: VueWrapper | null = null;
// The "⋯" menu says what it did by a click on it: .changed or .removed.
const ItemMenu = { emits: ['changed', 'removed', 'select'], template: '<i><b class="m-changed" @click.prevent.stop="$emit(\'changed\')"></b><b class="m-removed" @click.prevent.stop="$emit(\'removed\')"></b></i>' };
const global = { plugins: [router], stubs: { teleport: true, Icon: true, ItemMenu, EditDetails: true } };
function mountIt(c: object, props: Record<string, unknown>, routes: Record<string, Answer> = {}) {
  calls = fakeServer(routes);
  w = mount(c as never, { props: props as never, global, attachTo: document.body });
  return w;
}
const HEAT = { id: 7, type: 'movie', title: 'Heat', year: 1995, thumb: '/t/7', duration: 600_000, viewOffset: 150_000, Media: [{}] } as Item;

beforeEach(async () => { setLang('en'); session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never; await router.push('/'); });
afterEach(() => { w?.unmount(); w = null; vi.unstubAllGlobals(); document.body.innerHTML = ''; });

describe('a poster', () => {
  it('its page, how far it was watched, played from there', async () => {
    const w = mountIt(PosterCard, { item: HEAT });
    expect(w.attributes('href')).toContain('/item/7');
    expect(w.get('.t').text()).toBe('Heat');
    expect(w.get('.bar i').attributes('style')).toContain('width: 25%');
    expect(w.find('.edit').exists()).toBe(false);
    await w.get('.play').trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/play/7?t=150'));
  });

  it("a show: the episodes left, and its next one played (specials last)", async () => {
    const w = mountIt(PosterCard, { item: { id: 30, type: 'show', title: 'Lost', leafCount: 10, viewedLeafCount: 4 } as Item }, {
      'GET /library/metadata/30/allLeaves': { MediaContainer: { Metadata: [{ id: 90, parentIndex: 0 }, { id: 31, parentIndex: 1, viewCount: 1 }, { id: 32, parentIndex: 1, viewOffset: 60_000 }] } },
    });
    expect(w.get('.badge').text()).toBe('6');
    expect(w.find('.gone').exists()).toBe(false);
    await w.get('[aria-label="Next episode"]').trigger('click');
    await flushPromises();
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/play/32?t=60'));
  });

  it('a show with episodes whose files are gone: how many, next to those there', () => {
    const w = mountIt(PosterCard, { item: { id: 30, type: 'show', title: 'Lost', leafCount: 10, viewedLeafCount: 10, missingLeafCount: 3 } as Item });
    expect(w.get('.s').text()).toBe('10 episodes');
    expect(w.get('.gone.some').text()).toBe('3');
    expect(w.get('.gone.some').attributes('aria-label')).toBe('3 unavailable');
    expect(w.classes()).not.toContain('missing');
    expect(w.classes()).toContain('watched');
  });

  it('watched: the tick; gone from disk: no play button', () => {
    let w = mountIt(PosterCard, { item: { ...HEAT, viewOffset: 0, viewCount: 1 } });
    expect(w.classes()).toContain('watched');
    expect(w.find('.seen').exists()).toBe(true);
    w.unmount();
    w = mountIt(PosterCard, { item: { ...HEAT, missing: true } });
    expect(w.find('.gone').exists()).toBe(true);
    expect(w.find('.play').exists()).toBe(false);
  });

  it('selecting: the circle, or a click with Ctrl; a plain click opens it', async () => {
    const w = mountIt(PosterCard, { item: HEAT, pickable: true });
    await w.get('.pick').trigger('click');
    await w.trigger('click', { ctrlKey: true });
    expect(w.emitted('pick')).toHaveLength(2);
    await w.trigger('click');
    expect(w.emitted('pick')).toHaveLength(2);
  });

  it('changed by its menu: read again and drawn as the server has it now', async () => {
    const w = mountIt(PosterCard, { item: HEAT }, { 'GET /library/metadata/7': { MediaContainer: { Metadata: [{ ...HEAT, viewOffset: 0, viewCount: 1 }] } } });
    await w.get('.m-changed').trigger('click');
    await flushPromises();
    expect(w.emitted('changed')).toEqual([[7]]);
    expect(w.find('.seen').exists()).toBe(true);
    expect(w.find('.bar').exists()).toBe(false);
  });

  it('the owner gets the pencil; a plain poster has neither it nor the menu', () => {
    session.me = { ...(session.me as object), admin: true } as never;
    let w = mountIt(PosterCard, { item: HEAT });
    expect(w.find('.edit').exists()).toBe(true);
    w.unmount();
    w = mountIt(PosterCard, { item: HEAT, plain: true });
    expect(w.find('.edit').exists()).toBe(false);
    expect(w.find('.m-changed').exists()).toBe(false);
  });
});

describe('a row of posters', () => {
  it('its posters; one taken off from its menu leaves the row; empty, no row', async () => {
    const w = mountIt(PosterRow, { title: 'Continue Watching', cont: true, items: [HEAT, { ...HEAT, id: 8, title: 'Ronin' }] });
    expect(w.get('h2').text()).toBe('Continue Watching');
    expect(w.findAll('.card .t').map(t => t.text())).toEqual(['Heat', 'Ronin']);
    await w.findAll('.m-removed')[0].trigger('click');
    expect(w.findAll('.card .t').map(t => t.text())).toEqual(['Ronin']);
    await w.get('.m-removed').trigger('click');
    expect(w.find('section').exists()).toBe(false);
  });

  it('a new title: the others slide aside, it comes in; the row stays at its start; none with animations off', async () => {
    // (Laid out by hand: 100 px each, side by side.)
    const real = Element.prototype.getBoundingClientRect, had = Element.prototype.animate;
    const animate = vi.fn(function (this: Element, _frames: Keyframe[]) { return { cancel() {}, onfinish: null }; });
    Element.prototype.getBoundingClientRect = function () {
      const i = this.classList.contains('card') ? [...this.parentElement!.children].indexOf(this) : -1;
      return i < 0 ? new DOMRect(0, 0, 1000, 300) : new DOMRect(i * 100, 0, 100, 150);
    };
    Element.prototype.animate = animate as never;
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
    try {
      const two = [HEAT, { ...HEAT, id: 8, title: 'Ronin' }], fresh = { ...HEAT, id: 9, title: 'Tenet' };
      const w = mountIt(PosterRow, { title: 'New', items: two });
      await w.setProps({ items: two.map(x => ({ ...x })) } as never);
      expect(animate).not.toHaveBeenCalled();
      await w.setProps({ items: [fresh, ...two] } as never);
      expect(animate.mock.calls.map(c => c[0][0].transform)).toEqual(['scale(.9)', 'translate(-100px, 0px)', 'translate(-100px, 0px)']);
      expect(w.get('.strip').element.scrollLeft).toBe(0);
      animate.mockClear();
      session.me = { ...session.me, prefs: { motion: '0' } } as never;
      await w.setProps({ items: two } as never);
      expect(animate).not.toHaveBeenCalled();
    } finally { Element.prototype.getBoundingClientRect = real; Element.prototype.animate = had; }
  });

  it("a poster's change is passed on", async () => {
    const w = mountIt(PosterRow, { title: 'Movies', items: [HEAT] }, { 'GET /library/metadata/7': { MediaContainer: { Metadata: [HEAT] } } });
    await w.get('.m-changed').trigger('click');
    await flushPromises();
    expect(w.emitted('changed')).toEqual([[7]]);
    expect(calls).toHaveLength(1);
  });
});
