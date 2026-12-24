// Several files of one movie or episode (4K and 1080p …) are versions of one title: its Media, the title's own
// file first. Each version is an item of its own; progress and "watched" count for the title. The title's page
// has its own choice, kept per title in this browser ("version:<id>", as in the classic app); started from a
// poster, a title with several versions and no choice kept asks which one plays (VersionDialog in App.vue).
import { reactive } from 'vue';
import type { Item, Media } from './api';
import { fmtSize } from './format';

/** "4K · 58.3 GB", "1080p · Director's Cut · 12.1 GB". */
export const versionName = (m: Media) => [m.height ? (m.height >= 2000 ? '4K' : m.height + 'p') : '', m.edition, m.size ? fmtSize(m.size) : ''].filter(Boolean).join(' · ');

/** The version chosen on the title's page and kept in this browser, or null when none was. */
export function keptVersion(id: number | string): number | null {
  try { const v = localStorage.getItem('version:' + id); return v === null ? null : Number(v) || 0; } catch { return null; }
}
export function keepVersion(id: number | string, v: number) {
  try { localStorage.setItem('version:' + id, String(v)); } catch { /* none */ }
}

/** The question open now: the title and what to do with the answer. */
export const versionAsk = reactive({ item: null as Item | null, done: null as ((id: number | null) => void) | null });

/** The id that plays when [it] is started from a poster: its own with one file, the kept choice, else what
 *  the person picks; null when the question was closed (nothing plays). */
export function playIdFor(it: Item): Promise<number | null> {
  const v = it.Media || [];
  if (v.length < 2) return Promise.resolve(it.id);
  const kept = keptVersion(it.id);
  if (kept !== null) return Promise.resolve((kept > 0 && kept < v.length && v[kept].id) || it.id);
  versionAsk.done?.(null);
  return new Promise(res => { versionAsk.item = it; versionAsk.done = res; });
}

/** The answer: the version at [i], or null for none. */
export function answerVersion(i: number | null) {
  const it = versionAsk.item, done = versionAsk.done;
  versionAsk.item = null; versionAsk.done = null;
  if (!it || !done) return;
  const v = it.Media || [];
  done(i === null ? null : (i > 0 && i < v.length && v[i].id) || it.id);
}
