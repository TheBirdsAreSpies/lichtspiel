// The arrow keys from poster to poster (src/arrows.ts), the sign-in link of the self-test (src/api.ts), the
// classic web app's addresses (src/router.ts) and the German language pack (web/lang/de.js): no text twice.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { useArrows } from '../src/arrows';
import { linkToken } from '../src/api';
import { router } from '../src/router';
import pack from '../../web/lang/de.js?raw';

/** An element of the page at a place on the screen. */
function put(html: string, left: number, top: number, width = 100, height = 150): HTMLElement {
  const main = document.querySelector('.main')!;
  main.insertAdjacentHTML('beforeend', html);
  const outer = main.lastElementChild as HTMLElement, el = outer.matches('a, button') ? outer : outer.querySelector<HTMLElement>('a, button')!;
  el.getBoundingClientRect = () => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON() {} }) as DOMRect;
  el.scrollIntoView = vi.fn();
  return el;
}
const card = (left: number, top: number, width?: number) => put('<a href="#/item/1" class="card"></a>', left, top, width);
function press(key: string, more: KeyboardEventInit = {}) {
  const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...more });
  (document.activeElement || document.body).dispatchEvent(e);
  return e.defaultPrevented;
}

describe('arrow keys', () => {
  beforeAll(useArrows);
  beforeEach(() => { document.body.innerHTML = '<div class="main"></div>'; });
  afterEach(() => { document.body.innerHTML = ''; });

  it('across a row, not past its end, and into the nearest of the next line', () => {
    const a = card(0, 200), b = card(120, 200), c = card(20, 400), far = card(0, 700);
    a.focus();
    expect(press('ArrowRight')).toBe(true);
    expect(document.activeElement).toBe(b);
    expect(b.scrollIntoView).toHaveBeenCalled();
    expect(press('ArrowRight')).toBe(false); // the end of the row
    expect(document.activeElement).toBe(b);
    press('ArrowDown');
    expect(document.activeElement).toBe(c);
    press('ArrowDown');
    expect(document.activeElement).toBe(far);
    press('ArrowUp'); press('ArrowUp'); press('ArrowLeft');
    expect(document.activeElement).toBe(a);
  });

  it('up to the title’s buttons, past those not shown or switched off', () => {
    const play = put('<div class="detail"><div class="actions"><button>Play</button></div></div>', 0, 0, 100, 40);
    put('<div class="detail"><div class="actions"><button disabled>x</button></div></div>', 0, 100, 100, 40);
    card(0, 60, 0);
    card(0, 200).focus();
    press('ArrowUp');
    expect(document.activeElement).toBe(play);
  });

  it('left alone: with another key held, elsewhere on the page, and while a menu or dialog is open', () => {
    const a = card(0, 200); card(120, 200);
    expect(press('ArrowRight')).toBe(false);
    a.focus();
    expect(press('ArrowRight', { altKey: true })).toBe(false);
    document.body.insertAdjacentHTML('beforeend', '<div role="menu"></div>');
    expect(press('ArrowRight')).toBe(false);
    expect(document.activeElement).toBe(a);
  });
});

describe('a sign-in link (the self-test)', () => {
  it('is taken on this computer only', () => {
    expect(linkToken('http://127.0.0.1:8484/?token=abc#/item/1')).toBe('abc');
    expect(linkToken('http://127.0.0.1:8484/#/item/1')).toBe('');
    expect(linkToken('https://kino.example/?token=abc')).toBe('');
  });
});

describe('the classic web app’s addresses', () => {
  it('a library and a search lead to their pages here', () => {
    const to = (p: string) => { const r = router.resolve(p).matched[0].redirect; return typeof r === 'function' ? r(router.resolve(p), router.currentRoute.value) : r; };
    expect(to('/section/3?sort=year')).toMatchObject({ path: '/library/3' });
    expect(to('/search/heat')).toEqual({ path: '/search', query: { q: 'heat' } });
  });
});

describe('the German language pack', () => {
  it('has every text once (a second one would quietly win)', () => {
    const text = pack.split(/\bpatterns:/)[0];
    const keys = [...text.matchAll(/(?:^\s*|',\s+)'((?:[^'\\]|\\.)*)':/gm)].map(m => m[1]);
    expect(keys.length).toBeGreaterThan(2000);
    expect(keys.filter((k, i) => keys.indexOf(k) !== i)).toEqual([]);
  });
});
