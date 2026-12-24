// What plays after the current video: the rest of a playlist ("Play all", "Shuffle", ▶ on one of its rows).
// The player goes on with it at the end instead of with the next episode. Starting anything else empties it
// (the player opens with ?queue=1 only when it comes from here).
import { reactive } from 'vue';
import type { Router } from 'vue-router';
import { get, list, type Item } from './api';
import { t } from './i18n';
import { toast } from './toast';
import { resumeAt } from './format';

export const queue = reactive({ items: [] as Item[] });

/** How many videos in a row went on by themselves, without anyone touching anything (the player asks
 * "Are you still watching?" after a few), and the sleep timer (at = when it pauses, end = at the end of the
 * title). Both last from one video to the next. */
export const watching = reactive({ autoRun: 0, sleep: null as { at?: number, end?: boolean } | null });

/** Both are episodes in the same file (S01E04E06): playing one plays the other too. */
export const sameFile = (a: Item, b: Item) => !!a.sharedFile && a.sharedFile.id === b.sharedFile?.id;
/** Without the further episodes of a file that is in the list already. */
export const eachFileOnce = (items: Item[]) => items.filter((x, i) => !x.sharedFile || items.findIndex(y => sameFile(x, y)) === i);

/** An episode's neighbours among all of its show's (in order): across seasons, the specials (season 0) only among
 * themselves, without missing ones and without the other episodes of the same file. */
export function episodeNeighbours(it: Item, all: Item[]): { prev: Item | null, next: Item | null } {
  const special = (e: Item) => !((e.parentIndex || 0) > 0);
  const eps = all.filter(e => e.id === it.id || (!e.missing && special(e) === special(it)));
  const i = eps.findIndex(e => e.id === it.id);
  if (i < 0) return { prev: null, next: null };
  return { prev: eps.slice(0, i).reverse().find(e => !sameFile(e, it)) || null, next: eps.slice(i + 1).find(e => !sameFile(e, it)) || null };
}

/** Plays the first of `items` and keeps the rest for afterwards. */
export function playAll(router: Router, items: Item[]) {
  const [first, ...rest] = eachFileOnce(items);
  if (!first) return;
  queue.items = rest;
  router.push({ name: 'play', params: { id: first.id }, query: { t: String(Math.floor(resumeAt(first))), queue: '1' } });
}

/** The next one from the queue (taken off it), or null. */
export function nextInQueue(): Item | null {
  return queue.items.shift() || null;
}

/** Random order that does not play the same show twice in a row wherever that can be helped. Each pick is
 * the next one of another show that leaves the rest still laid out that way (taking just the next one of
 * another show could leave several episodes of one show for the end). */
export function smartShuffle(items: Item[]): Item[] {
  const left = items.slice();
  for (let i = left.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [left[i], left[j]] = [left[j], left[i]]; }
  const group = (it: Item) => it.grandparentRatingKey || null;
  const count = new Map<string, number>();
  for (const it of left) { const g = group(it); if (g) count.set(g, (count.get(g) || 0) + 1); }
  // n left after one of g is taken: no show may have more than every other place, g (it would come next) one fewer.
  const fits = (g: string | null) => {
    const n = left.length - 1;
    for (const [h, c0] of count) { const c = c0 - (h === g ? 1 : 0); if (c > (h === g ? Math.floor(n / 2) : Math.ceil(n / 2))) return false; }
    return true;
  };
  const out: Item[] = [];
  while (left.length) {
    const last = out.length ? group(out[out.length - 1]) : null;
    const other = (it: Item) => !last || group(it) !== last;
    let k = left.findIndex(it => other(it) && fits(group(it)));
    // It cannot be helped any more: the show with most left first, so as few of it as can be come together.
    const most = (i: number) => count.get(group(left[i]) || '') || 0;
    if (k < 0) k = left.reduce((b, it, i) => (other(it) && (b < 0 || most(i) > most(b)) ? i : b), -1);
    if (k < 0) k = 0;
    const g = group(left[k]);
    if (g) count.set(g, (count.get(g) || 0) - 1);
    out.push(left.splice(k, 1)[0]);
  }
  return out;
}

// ---- "Add to queue": what plays after whatever is playing now, one after the other. Kept in this browser
// under the classic app's key ("queue"), so both apps share it. The player takes from it after a playlist's
// rest and before the next episode.
export type Queued = Pick<Item, 'id' | 'type' | 'title' | 'grandparentTitle' | 'parentIndex' | 'index' | 'thumb' | 'duration'>;
export const upQueue = reactive({ list: ((): Queued[] => { try { return JSON.parse(localStorage.getItem('queue') || '[]'); } catch { return []; } })() });
export function saveQueue() { try { localStorage.setItem('queue', JSON.stringify(upQueue.list)); } catch { /* private window */ } }
// (Another tab changed it.)
window.addEventListener('storage', e => { if (e.key === 'queue') { try { upQueue.list = JSON.parse(e.newValue || '[]'); } catch { upQueue.list = []; } } });

/** Adds a title (a show or season: all its episodes) to the end of the queue; says how many. */
export async function addToQueue(it: Item) {
  const leaves = ['movie', 'episode', 'clip', 'track'].includes(it.type) ? [it]
    : list<Item>(await get(`/library/metadata/${it.id}/allLeaves`).catch(() => null));
  const ok = eachFileOnce(leaves.filter(x => !x.missing));
  if (!ok.length) { toast(t('Nothing to add')); return; }
  upQueue.list.push(...ok.map(x => ({ id: x.id, type: x.type, title: x.title, grandparentTitle: x.grandparentTitle, parentIndex: x.parentIndex, index: x.index, thumb: x.thumb, duration: x.duration })));
  saveQueue();
  toast(ok.length === 1 ? t('Added to the queue') : t('{n} episodes added to the queue', { n: ok.length }));
}
export const queueTitle = (x: Queued) => (x.type === 'episode' ? `${x.grandparentTitle || ''} · ${t('S{n}', { n: x.parentIndex || 0 })}${t('E{n}', { n: x.index || 0 })} ${x.title}` : x.type === 'track' ? `${x.grandparentTitle || ''} · ${x.title}` : x.title);
