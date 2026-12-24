// A made-up server for the tests: fetch answers from a table ("GET /api/me": the answer, or a function of the
// request), and every request is noted. A request the table does not know gets a 404.
import { vi } from 'vitest';

export interface Call { method: string, path: string, body?: unknown }
export type Answer = unknown | ((c: Call) => unknown);

export const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

/** Stubs fetch; the answer is looked up by "METHOD /path?query", then by "METHOD /path". A Response is sent as it is. */
export function fakeServer(routes: Record<string, Answer>): Call[] {
  const calls: Call[] = [];
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method || 'GET';
    const c: Call = { method, path: url, body: typeof init?.body === 'string' ? JSON.parse(init.body) : undefined };
    calls.push(c);
    const key = [`${method} ${url}`, `${method} ${url.split('?')[0]}`].find(k => k in routes);
    if (!key) return json({ error: 'Not found' }, 404);
    const a = routes[key];
    const v = typeof a === 'function' ? await (a as (c: Call) => unknown)(c) : a;
    return v instanceof Response ? v.clone() : json(v ?? {});
  }));
  return calls;
}

/** What a signed-in person's start asks for. */
export const signedIn = (me: Record<string, unknown> = {}) => ({
  'GET /api/status': { name: 'Kino', version: '1', setup_needed: false },
  'GET /api/me': { id: 1, username: 'anna', admin: false, prefs: {}, ...me },
  'GET /library/sections': { MediaContainer: { Directory: [{ id: 1, key: '1', title: 'Filme', type: 'movie' }] } },
  'GET /api/ticket': { ticket: 'tk', expires: Date.now() / 1000 + 3600 },
});

/** Lets the promises that are waiting run (fetch answers, then what follows them). */
export const settle = async () => { for (let i = 0; i < 10; i++) await new Promise(r => setTimeout(r, 0)); };
