// Several versions of one title (versions.ts, components/VersionDialog.vue): started from a poster, the
// question which one plays; a choice kept on the title's page is taken without asking.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session, type Item } from '../src/api';
import { setLang } from '../src/i18n';
import { router } from '../src/router';
import PosterCard from '../src/components/PosterCard.vue';
import VersionDialog from '../src/components/VersionDialog.vue';
import { answerVersion, keepVersion, keptVersion, playIdFor, versionAsk, versionName } from '../src/versions';
import { fakeServer } from './server';

const HEAT = { id: 7, type: 'movie', title: 'Heat', duration: 600_000, viewOffset: 150_000,
  Media: [{ id: 7, height: 1080, size: 12.1e9 }, { id: 9, height: 2160, size: 58.3e9 }, { id: 11 }] } as Item;
const global = { plugins: [router], stubs: { teleport: true, Icon: true, ItemMenu: true, EditDetails: true } };
const mounted: VueWrapper[] = [];
const mountIt = (c: object, props: Record<string, unknown> = {}) => { const w = mount(c as never, { props: props as never, global, attachTo: document.body }); mounted.push(w); return w; };

beforeEach(async () => { setLang('en'); localStorage.clear(); fakeServer({}); session.me = { id: 1, username: 'anna', admin: false, prefs: {} } as never; await router.push('/'); });
afterEach(() => { answerVersion(null); mounted.splice(0).forEach(w => w.unmount()); document.body.innerHTML = ''; });

describe('versions', () => {
  it('are named by height, edition and size', () => {
    expect(versionName({ height: 2160, size: 58.3e9 })).toBe('4K · 58.3 GB');
    expect(versionName({ height: 720, edition: 'Extended' })).toBe('720p · Extended');
    expect(versionName({})).toBe('');
  });

  it('one file, or a choice kept on the title\'s page: nothing is asked', async () => {
    expect(await playIdFor({ ...HEAT, Media: [{ id: 7 }] })).toBe(7);
    expect(keptVersion(7)).toBeNull();
    keepVersion(7, 1);
    expect(await playIdFor(HEAT)).toBe(9);
    keepVersion(7, 0);
    expect(await playIdFor(HEAT), 'the title\'s own file chosen on purpose').toBe(7);
    keepVersion(7, 8);
    expect(await playIdFor(HEAT), 'a version no longer there').toBe(7);
    expect(versionAsk.item).toBeNull();
  });

  it('a poster asks which version plays, and plays the one picked from where the title stopped', async () => {
    const d = mountIt(VersionDialog);
    const w = mountIt(PosterCard, { item: HEAT });
    await w.get('.play').trigger('click');
    await flushPromises();
    expect(d.text()).toContain('Which version?');
    const buttons = d.findAll('.versions button').map(b => b.text());
    expect(buttons).toEqual(['1080p · 12.1 GB', '4K · 58.3 GB', 'Version 3']);
    await d.findAll('.versions button')[1].trigger('click');
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/play/9?t=150'));
    expect(versionAsk.item).toBeNull();
  });

  it('closing the question plays nothing', async () => {
    const d = mountIt(VersionDialog);
    const w = mountIt(PosterCard, { item: HEAT });
    await w.get('.play').trigger('click');
    await flushPromises();
    await d.findAll('.actions button').find(b => b.text() === 'Cancel')!.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.fullPath).toBe('/');
    expect(d.find('.versions').exists()).toBe(false);
  });

  it('a second question replaces one left open: the first plays nothing', async () => {
    const first = playIdFor(HEAT);
    const second = playIdFor({ ...HEAT, id: 8 });
    expect(await first).toBeNull();
    answerVersion(0);
    expect(await second).toBe(8);
  });
});
