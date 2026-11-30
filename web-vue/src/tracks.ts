// The sound and subtitles a video starts with, as in the classic app (web/player.js chooseTracks): what was chosen
// for its movie or show (the detail page's "Audio" / "Subtitles", or switched in the player; kept on the server
// as item.trackPick) where the file has that language, else Settings → Playback.
import { api, pref, type Item, type Stream, type Subtitle } from './api';
import { lang2, langName } from './format';
import { t } from './i18n';

export const subName = (s: Subtitle, i: number) => [s.language ? langName(s.language) : '', s.title, s.forced ? t('forced') : '', s.sdh ? 'SDH' : '', !s.language && s.file ? s.file : ''].filter(Boolean).join(' · ') || t('Subtitles {n}', { n: i + 1 });
export const audioName = (a: Stream) => [a.language ? langName(a.language) : '', String(a.codec || '').toUpperCase(), a.channels === 6 ? '5.1' : a.channels === 8 ? '7.1' : a.channels === 2 ? t('Stereo') : '', a.title || ''].filter(Boolean).join(' · ');

/** How a track is kept as a choice: its language ("de"), subtitles with ":forced" / ":sdh"; none: "off". */
export const audioCode = (a?: Stream) => lang2(a?.language);
export const subCode = (s?: Subtitle | null) => (s ? lang2(s.language) + (s.forced ? ':forced' : s.sdh ? ':sdh' : '') : 'off');

/** The subtitle to switch on for a language: forced ones only when asked for (else skipped unless they are all
 * there is); `sdh` is 'any', 'prefer' or 'avoid'. `usable` leaves out what cannot be shown. -1 = none. */
export function pickSub(subs: Subtitle[], lang: string, sdh: string, forced: boolean, usable: (s: Subtitle) => boolean = () => true) {
  const all = subs.map((s, i) => ({ s, i })).filter(x => lang2(x.s.language) === lang && usable(x.s));
  let pool = forced ? all.filter(x => x.s.forced) : all.filter(x => !x.s.forced);
  if (!forced && !pool.length) pool = all;
  if (!pool.length) return -1;
  const rank = (x: { s: Subtitle }) => (sdh === 'prefer' ? (x.s.sdh ? 0 : 1) : sdh === 'avoid' ? (x.s.sdh ? 1 : 0) : 0);
  return pool.map(x => [rank(x), x.i]).sort((p, q) => p[0] - q[0] || p[1] - q[1])[0][1];
}

/** Which audio track (index among the file's audio tracks, -1 none) and subtitles (index among its subtitles,
 * -1 none) the item starts with. */
export function chooseTracks(it: Item, usable: (s: Subtitle) => boolean = () => true): { audio: number, sub: number } {
  const m = it.Media?.[0];
  const auds = (m?.streams || []).filter(s => s.kind === 'audio'), subs = m?.subtitles || [];
  const pick = it.trackPick || { audio: '', subtitle: '' };
  let audio = pick.audio ? auds.findIndex(a => lang2(a.language) === pick.audio) : -1;
  const prefAudio = pref('audioLang');
  if (audio < 0 && prefAudio) audio = auds.findIndex(a => lang2(a.language) === prefAudio);
  if (audio < 0) audio = auds.length ? 0 : -1;
  if (pick.subtitle === 'off') return { audio, sub: -1 };
  if (pick.subtitle) {
    const [l, kind] = pick.subtitle.split(':');
    const s = pickSub(subs, l, kind === 'sdh' ? 'prefer' : 'avoid', kind === 'forced', usable);
    if (s >= 0) return { audio, sub: s };
  }
  const last = pref('subLang');
  let sub = last ? subs.findIndex(s => (s.language || '') === last && !s.forced) : -1;
  const mode = pref('subMode', 'manual'), want = pref('subPrefLang');
  if (sub < 0 && want) {
    const playing = auds[Math.max(audio, 0)];
    const foreign = !playing || !playing.language || lang2(playing.language) !== want;
    if (mode !== 'manual' && (mode === 'always' || foreign)) sub = pickSub(subs, want, pref('subSdh', 'any'), false, usable);
    else if (!foreign && pref('subForced', '1') === '1') sub = pickSub(subs, want, 'any', true, usable);
  }
  return { audio, sub };
}

/** Keeps a choice for the item's movie or show (for every app); a track without a language is not kept (it
 * could not be found again in another episode). */
export function rememberTracks(it: Item | null | undefined, pick: { audio?: string, subtitle?: string }) {
  if (!it?.id) return;
  if ((pick.audio !== undefined && !/^[a-z]{2,3}$/.test(pick.audio)) || (pick.subtitle !== undefined && !/^(off|[a-z]{2,3}(:forced|:sdh)?)$/.test(pick.subtitle))) return;
  it.trackPick = { audio: '', subtitle: '', ...it.trackPick, ...pick };
  api('PUT', `/api/items/${it.id}/tracks`, pick).catch(() => { /* kept for this time only */ });
}
