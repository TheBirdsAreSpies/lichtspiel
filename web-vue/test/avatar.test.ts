// Profile pictures: the picture, the emoji or the initial; choosing one sends it and says what came back.
import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../src/i18n';
import Avatar from '../src/components/Avatar.vue';
import AvatarDialog from '../src/components/AvatarDialog.vue';
import { fakeServer } from './server';

beforeEach(() => setLang('en'));
afterEach(() => { vi.unstubAllGlobals(); document.body.innerHTML = ''; });

describe('profile pictures', () => {
  it('the picture wins over the emoji, the emoji over the initial', () => {
    expect(mount(Avatar, { props: { name: 'anna' } }).text()).toBe('A');
    expect(mount(Avatar, { props: { name: 'anna', avatar: '🦊' } }).text()).toBe('🦊');
    const w = mount(Avatar, { props: { name: 'anna', avatar: '🦊', url: '/api/avatar/2?v=1' } });
    expect(w.get('img').attributes('src')).toBe('/api/avatar/2?v=1');
    expect(w.text()).toBe('');
  });
  it('an emoji is sent where it goes, and what came back is passed on', async () => {
    const calls = fakeServer({ 'PUT /api/users/2/avatar': { ok: true, avatar: '🐻', avatar_url: null } });
    const w = mount(AvatarDialog, { props: { path: '/api/users/2/avatar', name: 'Ben' }, global: { stubs: { teleport: true } } });
    await w.findAll('.emoji-grid button').find(b => b.text() === '🐻')!.trigger('click');
    await flushPromises();
    expect(calls[0].body).toEqual({ emoji: '🐻' });
    expect(w.emitted('saved')![0]).toEqual([{ ok: true, avatar: '🐻', avatar_url: null }]);
    expect(w.emitted('close')).toBeTruthy();
  });
});
