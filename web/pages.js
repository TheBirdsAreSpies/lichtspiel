// Lichtspiel web app, part 2: playlists, smart playlist editor, admin pages, API page, router.
'use strict';

// ---------- playlists
const kindName = k => ({ manual: t('normal'), smart: t('smart'), default: t('default') }[k] || k);

async function playlistsPage(qs) {
  markNav('playlists');
  // Kind, owner and order are kept in this browser (shared with the Vue app): opened without them, the last ones.
  const p = new URLSearchParams(qs || store.get('playlistsFilter', ''));
  const st = { kind: p.get('kind') || '', owner: p.get('owner') || '', sort: p.get('sort') || 'pinned:desc,title', title: p.get('title') || '' };
  const go = () => {
    const n = new URLSearchParams(); for (const [k, v] of Object.entries(st)) if (v) n.set(k, v);
    const keep = new URLSearchParams(); for (const k of ['kind', 'owner', 'sort']) if (st[k] && st[k] !== 'pinned:desc,title') keep.set(k, st[k]);
    store.set('playlistsFilter', keep.toString());
    location.hash = '#/playlists?' + n;
  };
  const q = new URLSearchParams(); for (const [k, v] of Object.entries(st)) if (v) q.set(k, v);
  const wait = skeletonSoon(() => set(h('h1', {}, t('Playlists')), skeletonGrid(12)));
  const list = meta(await GET('/playlists?' + q));
  wait();
  const sel = (key, opts) => h('select', { onchange: e => { st[key] = e.target.value; go(); } }, opts.map(([v, l]) => h('option', { value: v, selected: st[key] === v }, l)));
  const pic = (pl, big) => {
    const th = pl.thumbs || [];
    return th.length >= 4 && big ? h('div', { class: 'mosaic' }, th.slice(0, 4).map(u => h('img', { src: smallTok(u, 200), loading: 'lazy', alt: '' })))
      : th.length ? h('img', { src: smallTok(th[0], big ? 360 : 120), loading: 'lazy', alt: '' }) : h('div', { class: 'initials' }, '♪');
  };
  const info = pl => [[kindName(pl.kind), t('{n} items', { n: pl.leafCount }), fmtDur(pl.duration)].filter(Boolean).join(' · '),
    pl.shared && pl.kind !== 'default' ? ' · ' + t('shared') : '', pl.pinned ? ' · ' + t('on home') : ''];
  const playBtn = (pl, cls) => pl.leafCount ? h('button', { class: cls, title: t('▶ Play'), 'aria-label': t('▶ Play'), onclick: e => { e.stopPropagation(); playPlaylist(pl.id); } }, cls === 'play' ? icon('play') : '▶') : null;
  // As posters (the default) or as a list; kept per browser.
  const box = h('div');
  const draw = () => {
    if (!list.length) return box.replaceChildren(h('div', { class: 'empty' }, t('No playlists match.')));
    if (store.get('playlistsView', 'grid') === 'list') {
      return box.replaceChildren(h('div', { class: 'list' }, list.map(pl => h('div', { class: 'li' },
        h('a', { href: '#/playlist/' + pl.id, class: 'pl-thumb' }, pic(pl, false)),
        h('div', { class: 'grow' }, h('a', { href: '#/playlist/' + pl.id }, h('b', {}, plTitle(pl))), h('div', { class: 'dim' }, info(pl))),
        playBtn(pl, 'primary small')))));
    }
    box.replaceChildren(h('div', { class: 'grid plgrid' }, list.map(pl => h('div', { class: 'card', onclick: () => { location.hash = '#/playlist/' + pl.id; } },
      h('div', { class: 'poster' }, pic(pl, true), playBtn(pl, 'play')),
      h('div', { class: 't', title: plTitle(pl) }, plTitle(pl)),
      h('div', { class: 's' }, info(pl))))));
  };
  set(h('h1', {}, t('Playlists')),
    h('div', { class: 'bar-tools' },
      sel('kind', [['', t('All kinds')], ['default', t('Default')], ['smart', t('Smart')], ['manual', t('Normal')]]),
      sel('owner', [['', t('Everyone\'s')], ['me', t('Mine')], ['others', t('Shared with me')], ['server', t('From the server')]]),
      sel('sort', [['pinned:desc,title', t('Pinned first')], ['title', t('Name A–Z')], ['title:desc', t('Name Z–A')], ['updated_at:desc', t('Recently changed')], ['created_at:desc', t('Newest')], ['item_count:desc', t('Most items')], ['duration:desc', t('Longest')]]),
      h('input', { placeholder: t('Find by name'), value: st.title, onchange: e => { st.title = e.target.value.trim(); go(); } }),
      viewSelect('playlistsView', () => draw(), 'grid'),
      h('span', { class: 'grow' }),
      h('button', { onclick: newManual }, t('+ New playlist')),
      h('button', { class: 'primary', onclick: () => smartEditor(null) }, t('+ New smart playlist'))),
    box);
  draw();
}

async function newManual() {
  const name = await ask(t('Name of the new playlist'));
  if (!name) return;
  const r = await api('POST', '/playlists', { title: name, kind: 'manual' });
  location.hash = '#/playlist/' + meta(r)[0].id;
}

// Random order that does not play the same show (or artist) twice in a row while others are left.
function smartShuffle(items) {
  const left = items.slice();
  for (let i = left.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [left[i], left[j]] = [left[j], left[i]]; }
  const group = it => it.grandparentRatingKey || null;
  // Each pick is the next one of another show that leaves the rest still without one show twice in a row
  // (taking just the next one of another show could leave several episodes of one show for the end): after
  // it, no show may have more than every other place of what is left, its own show one fewer.
  const count = new Map();
  for (const it of left) { const g = group(it); if (g) count.set(g, (count.get(g) || 0) + 1); }
  const fits = g => {
    const n = left.length - 1;
    for (const [h, c0] of count) { const c = c0 - (h === g ? 1 : 0); if (c > (h === g ? Math.floor(n / 2) : Math.ceil(n / 2))) return false; }
    return true;
  };
  const out = [];
  while (left.length) {
    const last = out.length ? group(out[out.length - 1]) : null;
    const other = it => !last || group(it) !== last;
    let k = left.findIndex(it => other(it) && fits(group(it)));
    // It cannot be helped any more: the show with most left first, so as few of it as can be come together.
    const most = i => count.get(group(left[i])) || 0;
    if (k < 0) k = left.reduce((b, it, i) => (other(it) && (b < 0 || most(i) > most(b)) ? i : b), -1);
    if (k < 0) k = 0;
    const g = group(left[k]);
    if (g) count.set(g, count.get(g) - 1);
    out.push(left.splice(k, 1)[0]);
  }
  return out;
}

async function playPlaylist(id, shuffle) {
  let items = meta(await GET(`/playlists/${id}/items`));
  if (shuffle) items = smartShuffle(items);
  if (!items.length) return toast(t('This playlist is empty'));
  const [first, ...rest] = items;
  play(first, first.viewOffset ? first.viewOffset / 1000 : 0, rest);
}

async function playlistPage(id, qs) {
  markNav('playlists');
  const pl = meta(await GET('/playlists/' + id))[0];
  const p = new URLSearchParams(qs || '');
  const st = { sort: p.get('sort') || '', type: p.get('type') || '', watched: p.get('watched') || '', q: p.get('q') || '' };
  const go = () => { const n = new URLSearchParams(); for (const [k, v] of Object.entries(st)) if (v) n.set(k, v); location.hash = `#/playlist/${id}?${n}`; };
  const q = new URLSearchParams();
  if (st.sort) q.set('sort', st.sort);
  if (st.type) q.set('kind', st.type);
  if (st.watched) q.set('watched', st.watched === 'watched' ? 'true' : 'false');
  if (st.q) q.set('q', st.q);
  // A page at a time: a smart playlist can hold tens of thousands of episodes.
  const listUrl = start => { const n = new URLSearchParams(q); n.set('start', String(start)); n.set('size', String(PAGE_SIZE)); return `/playlists/${id}/items?${n}`; };
  const res = (await GET(listUrl(0))).MediaContainer;
  const manual = pl.kind === 'manual';
  const reorder = manual && !st.sort && !st.type && !st.watched && !st.q && pl.editable;
  const sel = (key, opts) => h('select', { onchange: e => { st[key] = e.target.value; go(); } }, opts.map(([v, l]) => h('option', { value: v, selected: st[key] === v }, l)));
  const items = res.Metadata.slice(); // the ones loaded so far
  const reload = () => playlistPage(id, qs);
  const move = async (idx, dir) => {
    const target = idx + dir; if (target < 0 || target >= items.length) return;
    const after = dir < 0 ? (target === 0 ? 0 : items[target - 1].id) : items[target].id;
    await api('PUT', `/playlists/${id}/items/${items[idx].id}/move?after=${after}`); reload();
  };
  const ctx = { items, reorder, manual, pl, id, move, reload };
  // As a list (with ↑ ↓) or as posters; kept per browser.
  const posters = () => store.get('playlistView', 'list') === 'grid';
  const entry = (it, i) => (posters() ? playlistCard : playlistRow)(it, i, ctx);
  const list = h('div', { class: posters() ? 'grid' : 'list' }, items.map(entry));
  const draw = () => { list.className = posters() ? 'grid' : 'list'; list.replaceChildren(...items.map(entry)); };
  // More rows when the end of the list comes near, like the library pages.
  const end = h('div');
  let loading = false;
  const more = new IntersectionObserver(async es => {
    if (loading || !es.some(e => e.isIntersecting)) return;
    loading = true;
    try {
      const r = (await GET(listUrl(items.length))).MediaContainer;
      const from = items.length;
      items.push(...r.Metadata);
      // The row that was last can move down again now (its ↓ is the only switched-off button in a row).
      const down = list.lastElementChild && list.lastElementChild.querySelector('button[disabled]'); if (down) down.disabled = false;
      list.append(...r.Metadata.map((it, k) => entry(it, from + k)));
      more.unobserve(end);
      // Watched again, so a list end that is still in view loads the next page too.
      if (r.Metadata.length && items.length < r.totalSize) more.observe(end);
    } catch (e) { if (e.name !== 'AbortError') toast(e.message); } finally { loading = false; }
  }, { rootMargin: '900px' });
  set(h('div', { class: 'dim' }, h('a', { href: '#/playlists' }, t('Playlists')), ' ›'),
    h('h1', {}, plTitle(pl), ' ', h('span', { class: 'tag ' + pl.kind }, kindName(pl.kind))),
    pl.summary ? h('p', { class: 'dim' }, pl.default ? t(pl.summary) : pl.summary) : null,
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: () => playPlaylist(id) }, t('▶ Play all')),
      h('button', { title: t('Random order; the same show or artist does not come twice in a row while others are left'), onclick: () => playPlaylist(id, true) }, t('Shuffle')),
      pl.leafCount ? h('button', { title: t('What in this playlist is not watched yet and fits into the time you have'), onclick: () => shortDialog({ playlist: id, title: plTitle(pl) }) }, t('⏱ Something short')) : null,
      pl.smart && pl.editable ? h('button', { onclick: () => smartEditor(pl) }, t('Edit rules')) : null,
      pl.editable ? h('button', { onclick: async () => { const name = await ask(t('New name'), { value: plTitle(pl) }); if (name) { await api('PUT', '/playlists/' + id, { title: name }); reload(); } } }, t('Rename')) : null,
      pl.editable ? h('button', { onclick: async () => { await api('PUT', '/playlists/' + id, { pinned: !pl.pinned }); reload(); } }, pl.pinned ? t('Remove from home') : t('Show on home')) : null,
      pl.editable && !pl.default ? h('button', { onclick: async () => { await api('PUT', '/playlists/' + id, { shared: !pl.shared }); reload(); } }, pl.shared ? t('Stop sharing') : t('Share with everyone')) : null,
      pl.smart ? h('button', { onclick: async () => { const r = await api('POST', `/playlists/${id}/copy`, {}); location.hash = '#/playlist/' + r.id; } }, t('Save as normal playlist')) : null,
      pl.editable && !pl.default ? h('button', { class: 'danger', onclick: async () => { if (await sureTyped(t('Delete this playlist?'), pl.title)) { await api('DELETE', '/playlists/' + id); location.hash = '#/playlists'; } } }, t('Delete')) : null),
    h('div', { class: 'bar-tools' },
      sel('sort', [['', manual ? t('Playlist order') : t('Rule order')], ...SORTS, ['episode_order', t('Show, season, episode')]]),
      sel('type', [['', t('Movies and episodes')], ['movie', t('Movies')], ['episode', t('Episodes')]]),
      sel('watched', [['', t('Watched or not')], ['unwatched', t('Unwatched')], ['watched', t('Watched')]]),
      h('input', { placeholder: t('Filter by title'), value: st.q, onchange: e => { st.q = e.target.value.trim(); go(); } }),
      viewSelect('playlistView', draw),
      h('span', { class: 'grow' }), h('span', { class: 'dim' }, t('{shown} of {all} items · {length}', { shown: res.totalSize, all: pl.leafCount, length: fmtDur(pl.duration) }))),
    items.length ? [list, end] :
      h('div', { class: 'empty' }, manual ? t('Empty. Open a movie or episode and use "Add to playlist".') : t('Nothing matches these rules right now.')));
  if (items.length < res.totalSize) more.observe(end);
}

function playlistRow(it, i, { items, reorder, manual, pl, id, move, reload }) {
  return h('div', { class: 'li' },
    h('img', { src: smallTok(it.squareThumb || (it.type === 'episode' && it.grandparentThumb ? it.grandparentThumb : it.thumb), 120), loading: 'lazy', style: it.squareThumb || it.type === 'track' ? 'object-fit:cover' : '' }),
    h('div', { class: 'grow' }, h('a', { href: '#/item/' + it.id }, h('b', {}, it.type === 'episode' ? `${it.grandparentTitle} · ${t('S{n}', { n: it.parentIndex })}${t('E{n}', { n: it.index })} ${it.title}` : it.type === 'track' ? `${it.grandparentTitle || ''} · ${it.title}` : it.title)),
      h('div', { class: 'dim' }, [it.type === 'track' ? it.parentTitle : null, it.year, fmtDur(it.duration), it.viewCount ? t('✓ watched') : '', resumeAt(it) ? t('stopped at {time}', { time: fmtTime(resumeAt(it)) }) : ''].filter(Boolean).join(' · '))),
    reorder ? [h('button', { class: 'small', title: t('Move up'), onclick: () => move(i, -1) }, '↑'), h('button', { class: 'small', title: t('Move down'), disabled: i === items.length - 1, onclick: () => move(i, 1) }, '↓')] : null,
    manual && pl.editable ? h('button', { class: 'small danger', onclick: async () => { if (!(await sure(t('Remove “{title}” from this playlist?', { title: it.title }), { ok: t('Remove'), danger: true }))) return; await api('DELETE', `/playlists/${id}/items/${it.id}`); reload(); } }, t('Remove')) : null,
    // shortcut: the queue after ▶ holds only the rows loaded so far; "Play all" still fetches everything.
    h('button', { class: 'primary small', onclick: () => play(it, it.viewOffset ? it.viewOffset / 1000 : 0, items.slice(i + 1)) }, '▶'));
}

// One title of a playlist as a poster; moving and removing sit under it.
function playlistCard(it, i, { items, reorder, manual, pl, id, move, reload }) {
  const tools = [
    reorder ? [h('button', { class: 'small', title: t('Move up'), 'aria-label': t('Move up'), onclick: () => move(i, -1) }, '←'), h('button', { class: 'small', title: t('Move down'), 'aria-label': t('Move down'), disabled: i === items.length - 1, onclick: () => move(i, 1) }, '→')] : null,
    manual && pl.editable ? h('button', { class: 'small danger', onclick: async () => { if (!(await sure(t('Remove “{title}” from this playlist?', { title: it.title }), { ok: t('Remove'), danger: true }))) return; await api('DELETE', `/playlists/${id}/items/${it.id}`); reload(); } }, t('Remove')) : null].flat().filter(Boolean);
  // ▶ on the poster plays on with the rest of the playlist, like ▶ in the list.
  return h('div', {}, posterCard(it, { play: () => play(it, it.viewOffset ? it.viewOffset / 1000 : 0, items.slice(i + 1)) }),
    tools.length ? h('div', { class: 'pl-tools' }, tools) : null);
}

// "List" or "Posters" for a page, kept per browser under key; draw() shows the page the new way.
function viewSelect(key, draw, def = 'list') {
  return h('select', { title: t('Show as'), 'aria-label': t('Show as'), onchange: e => { store.set(key, e.target.value); draw(); } },
    [['list', t('List')], ['grid', t('Posters')]].map(([v, l]) => h('option', { value: v, selected: store.get(key, def) === v }, l)));
}

function smartEditor(pl) {
  const fields = ((S.filters && S.filters.fields) || []).filter(f => f.type !== 'sort');
  const ops = (S.filters && S.filters.operators) || [];
  const q = pl && pl.query ? JSON.parse(JSON.stringify(pl.query)) : { match_all: true, rules: [{ field: 'kind', op: 'is', value: 'movie' }], sort: 'title', limit: null, sections: [] };
  const rulesBox = h('div');
  const preview = h('div', { class: 'dim', style: 'margin-top:10px' });
  const OPS = { bool: ['is', 'is_not'], date: ['in_last_days', 'not_in_last_days', 'gt', 'lt'], number: ['is', 'is_not', 'gt', 'gte', 'lt', 'lte', 'between', 'in'], text: ['is', 'is_not', 'contains', 'not_contains', 'starts_with', 'ends_with', 'in'] };
  const opsFor = type => ops.filter(o => (OPS[type] || OPS.text).includes(o.op));
  let timer;
  const upd = () => { clearTimeout(timer); timer = setTimeout(async () => {
    try {
      const r = (await api('POST', '/playlists/preview', { query: q })).MediaContainer;
      preview.textContent = t('{n} items match: ', { n: r.totalSize }) + r.Metadata.slice(0, 6).map(m => m.type === 'episode' ? `${m.grandparentTitle} ${t('S{n}', { n: m.parentIndex })}${t('E{n}', { n: m.index })}` : m.type === 'track' ? `${m.grandparentTitle} · ${m.title}` : m.title).join(', ') + (r.totalSize > 6 ? ' …' : '');
    } catch (e) { preview.textContent = e.message; }
  }, 250); };
  const drawRules = () => {
    rulesBox.replaceChildren(...q.rules.map((r, i) => {
      const f = fields.find(x => x.field === r.field) || fields[0];
      const valEl = f.type === 'bool'
        ? h('select', { onchange: e => { r.value = e.target.value === 'true'; upd(); } }, h('option', { value: 'true', selected: r.value === true }, t('yes')), h('option', { value: 'false', selected: r.value === false }, t('no')))
        : h('input', { value: Array.isArray(r.value) ? r.value.join(',') : (r.value ?? ''), placeholder: r.op === 'between' ? t('low,high') : r.op.includes('days') ? t('days') : t('value'),
          onchange: e => { const v = e.target.value; r.value = r.op === 'between' ? v.split(',').map(Number) : (f.type === 'number' || r.op.includes('days')) && v !== '' && !isNaN(v) ? Number(v) : v; upd(); } });
      return h('div', { class: 'rule' },
        h('select', { onchange: e => { r.field = e.target.value; const nf = fields.find(x => x.field === r.field); r.op = opsFor(nf.type)[0].op; r.value = nf.type === 'bool' ? true : ''; drawRules(); upd(); } }, fields.map(x => h('option', { value: x.field, selected: x.field === r.field }, t(x.label)))),
        h('select', { onchange: e => { r.op = e.target.value; drawRules(); upd(); } }, opsFor(f.type).map(o => h('option', { value: o.op, selected: o.op === r.op }, t(o.label)))),
        valEl,
        h('button', { class: 'small danger', onclick: () => { q.rules.splice(i, 1); drawRules(); upd(); } }, '✕'));
    }));
  };
  const title = h('input', { value: pl ? plTitle(pl) : '', placeholder: t('e.g. Unwatched sci-fi from the 90s'), style: 'width:100%' });
  const shared = h('input', { type: 'checkbox', checked: pl ? pl.shared : false });
  const pinned = h('input', { type: 'checkbox', checked: pl ? pl.pinned : false });
  const box = modal(pl ? t('Edit smart playlist') : t('New smart playlist'), [
    formRow(t('Name'), title),
    formRow(t('Include items that match'),
      h('select', { onchange: e => { q.match_all = e.target.value === 'all'; upd(); } }, h('option', { value: 'all', selected: q.match_all }, t('all of these rules')), h('option', { value: 'any', selected: !q.match_all }, t('any of these rules')))),
    h('div', { style: 'margin-top:10px' }, rulesBox),
    h('button', { class: 'small', onclick: () => { q.rules.push({ field: 'genre', op: 'is', value: '' }); drawRules(); } }, t('+ Add rule')),
    formRow(t('Sort by'),
      h('select', { onchange: e => { q.sort = e.target.value; upd(); } }, [...SORTS, ['episode_order', t('Show, season, episode')]].map(([v, l]) => h('option', { value: v, selected: q.sort === v }, l)))),
    formRow(t('Limit (empty = no limit)'),
      h('input', { type: 'number', min: 1, value: q.limit || '', onchange: e => { q.limit = e.target.value ? Number(e.target.value) : null; upd(); } })),
    formRow(t('Libraries'), h('div', { class: 'checks' }, S.sections.map(s => h('label', {}, h('input', { type: 'checkbox', checked: (q.sections || []).includes(s.id), onchange: e => { q.sections = (q.sections || []).filter(x => x !== s.id); if (e.target.checked) q.sections.push(s.id); upd(); } }), s.title)), h('span', { class: 'dim' }, t('(none ticked = all)')))),
    pl && pl.default ? null : h('div', { class: 'checks', style: 'margin-top:10px' }, h('label', {}, shared, t('Share with everyone')), h('label', {}, pinned, t('Show on home'))),
    preview,
    h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: async () => {
      if (!title.value.trim()) return toast(t('Give it a name'));
      // A default playlist keeps its English name unless it was really renamed.
      const name = pl && pl.default && title.value === plTitle(pl) ? pl.title : title.value;
      try {
        if (pl) { await api('PUT', '/playlists/' + pl.id, { title: name, query: q, shared: shared.checked, pinned: pinned.checked }); box.remove(); playlistPage(pl.id); }
        else { const r = await api('POST', '/playlists', { title: name, kind: 'smart', query: q, shared: shared.checked, pinned: pinned.checked }); box.remove(); location.hash = '#/playlist/' + meta(r)[0].id; }
      } catch (e) { toast(e.message, 5000); }
    } }, t('Save')), h('button', { onclick: () => box.remove() }, t('Cancel')))]);
  drawRules(); upd();
}

// ---------- admin: libraries
const sectionKind = k => ({ movie: t('Movies'), show: t('TV shows'), music: t('Music'), other: t('Other videos') }[k] || k);

async function librariesPage() {
  const secs = (await GET('/library/sections')).MediaContainer.Directory;
  S.sections = secs; drawChrome(); markNav('libraries');
  const name = h('input', { placeholder: t('Movies'), style: 'width:100%;max-width:420px' });
  const type = h('select', {}, h('option', { value: 'movie' }, t('Movies')), h('option', { value: 'show' }, t('TV shows')), h('option', { value: 'music' }, t('Music')), h('option', { value: 'other' }, t('Other videos')));
  const paths = h('textarea', { placeholder: t('One folder per line, e.g. /media/Movies or /volume1/video/Movies'), style: 'min-height:70px;max-width:620px' });
  const st = await GET('/api/settings');
  const langs = st.languages;
  const serverLang = (langs.find(l => l.code === st.settings.metadata_language) || {}).name || st.settings.metadata_language;
  const langSel = (cur, list, onchange) => h('select', { onchange }, h('option', { value: '', selected: !cur }, t('Same as server ({lang})', { lang: serverLang })),
    list.map(l => h('option', { value: l.code, selected: cur === l.code }, l.name)));
  const newLang = langSel('', langs);
  // The list redraws on its own (the form below is left alone) and keeps checking
  // while a library is being scanned, so new and rescanned libraries show up without a reload.
  const listBox = h('div', {});
  let polling = false;
  // more: check again this many times even if nothing is scanning yet (the scan
  // starts on its own thread right after the request).
  const refreshList = async (more = 0) => {
    if (!listBox.isConnected) return;
    let fresh;
    try { fresh = (await GET('/library/sections')).MediaContainer.Directory; } catch (e) { return; }
    if (!listBox.isConnected) return;
    S.sections = fresh; drawChrome(); markNav('libraries');
    drawList(fresh);
    if ((more > 0 || fresh.some(s => s.scanning)) && !polling) {
      polling = true;
      setTimeout(() => { polling = false; refreshList(Math.max(0, more - 1)); }, 2000);
    }
  };
  // A library's details sources: each on or off; the order is the order they are asked in.
  const SOURCE_NAMES = { tmdb: 'TMDB (needs a TMDB key)', wikidata: 'Wikidata / Wikipedia', tvmaze: 'TVmaze', omdb: 'OMDb: plots from IMDb (needs an OMDb key)', musicbrainz: 'MusicBrainz / Cover Art Archive', plugins: 'Plugins' };
  const sourcesBox = s => {
    if (!s.sources?.length) return null;
    const box = h('div', { style: 'display:flex;flex-direction:column;gap:2px;max-width:520px' });
    const said = r => toast(r.refetching ? t('Downloading details for {n} movies and shows again — progress is shown at the top', { n: r.refetching }) : t('Saved'), 6000);
    const save = async list => {
      s.sources = list; s.sourcesOwn = true; draw();
      try { said(await api('PUT', '/library/sections/' + s.id, { sources: list.filter(x => x.on).map(x => x.id) })); } catch (er) { toast(er.message); refreshList(); }
    };
    const move = (i, by) => { const l = [...s.sources]; [l[i], l[i + by]] = [l[i + by], l[i]]; save(l); };
    const draw = () => box.replaceChildren(h('span', {}, t('Details sources')),
      ...s.sources.map((x, i) => h('div', { style: 'display:flex;gap:6px;align-items:center' },
        h('label', { style: 'display:flex;gap:6px;align-items:center;margin:0;color:var(--text);flex:1' },
          h('input', { type: 'checkbox', checked: x.on, onchange: e => save(s.sources.map((y, k) => k === i ? { ...y, on: e.target.checked } : y)) }), t(SOURCE_NAMES[x.id] || x.id)),
        h('button', { class: 'small', disabled: i === 0, title: t('Move up'), 'aria-label': t('Move up'), onclick: () => move(i, -1) }, '▲'),
        h('button', { class: 'small', disabled: i === s.sources.length - 1, title: t('Move down'), 'aria-label': t('Move down'), onclick: () => move(i, 1) }, '▼'))),
      s.sourcesOwn ? h('button', { class: 'small', style: 'align-self:flex-start', onclick: async () => {
        try { said(await api('PUT', '/library/sections/' + s.id, { sources: null })); refreshList(); } catch (er) { toast(er.message); }
      } }, t('Usual sources')) : null,
      h('div', { class: 'dim', style: 'font-size:13px' }, t('Switched off, a source is not asked for this library. The online sources are asked in this order: the first that knows a title gives its details. OMDb and plugins add to them. A change downloads the details again.')));
    draw();
    return box;
  };
  const drawList = secs => listBox.replaceChildren(...(secs.length ? [h('div', { class: 'list' }, secs.map(s => h('div', { class: 'li libcard' },
      h('div', { class: 'grow' }, h('b', {}, s.title), ' ', h('span', { class: 'tag' }, sectionKind(s.type)), s.scanning ? h('span', { class: 'tag smart' }, t('scanning…')) : null,
        h('div', { class: 'dim' }, (s.type === 'show' ? t('{n} shows', { n: s.count }) + ', ' : '') + t('{n} videos · last scan {when}', { n: s.videoCount, when: s.scannedAt ? fmtDateTime(s.scannedAt) : t('never') })),
        h('div', { class: 'dim', style: 'font-size:13px' }, s.paths.join(' · ')),
        h('div', { style: 'display:flex;gap:8px;flex-direction:column;align-items:flex-start;margin-top:8px' },
          h('label', { style: 'display:flex;gap:6px;align-items:center;margin:0;color:var(--text)', title: t('Detect credits and allow credits skipping for items in this library when enabled in server settings.') },
            h('input', { type: 'checkbox', checked: s.creditsDetection !== false, onchange: async e => { try { await api('PUT', '/library/sections/' + s.id, { credits_detection: e.target.checked }); toast(t('Saved')); } catch (er) { toast(er.message); } } }), t('Enable credits detection')),
          s.type === 'show' ? h('label', { style: 'display:flex;gap:6px;align-items:center;margin:0;color:var(--text)', title: t('Detect show intros, showing the "Skip intro" button in the player, when enabled in server settings.') },
            h('input', { type: 'checkbox', checked: s.introDetection !== false, onchange: async e => { try { await api('PUT', '/library/sections/' + s.id, { intro_detection: e.target.checked }); toast(t('Saved')); } catch (er) { toast(er.message); } } }), t('Enable intro detection')) : null,
          h('label', { class: 'pair', title: t('How often this library is looked at for new files. Folder watching and "Scan now" work independently.') }, h('span', {}, t('Scan interval')),
            h('select', { onchange: async e => { try { await api('PUT', '/library/sections/' + s.id, { scan_interval_minutes: e.target.value === '' ? null : Number(e.target.value) }); toast(t('Saved')); } catch (er) { toast(er.message); } } },
              h('option', { value: '', selected: s.scanIntervalMinutes == null }, t('Same as server')),
              h('option', { value: '0', selected: s.scanIntervalMinutes === 0 }, t('Never by itself')),
              [[15, 'every 15 minutes'], [30, 'every 30 minutes'], [60, 'hourly'], [120, 'every 2 hours'], [360, 'every 6 hours'], [720, 'every 12 hours'], [1440, 'daily']].map(([m, l]) => h('option', { value: String(m), selected: s.scanIntervalMinutes === m }, t(l))))),
          h('label', { class: 'pair', title: t('Language of titles, plots and episode names downloaded for this library') }, h('span', {}, t('Details language')),
            langSel(s.language || '', langs, async e => {
              try { const r = await api('PUT', '/library/sections/' + s.id, { language: e.target.value }); toast(r.refetching ? t('Downloading details for {n} movies and shows again — progress is shown at the top', { n: r.refetching }) : t('Saved'), 6000); }
              catch (er) { toast(er.message); }
            })),
          sourcesBox(s))),
      h('button', { onclick: async () => { await api('POST', `/library/sections/${s.id}/refresh`); toast(t('Scanning {name}', { name: s.title })); refreshList(2); pollActivity(); } }, t('Scan now')),
      h('button', { title: t('Look for end credits now in the videos of this library not looked at yet (from the chapters in the files)'), onclick: async () => {
        try { const r = await api('POST', `/library/sections/${s.id}/credits`); toast(t('Checking {n} videos for credits — progress is shown at the top', { n: r.videos }), 5000); pollActivity(); } catch (er) { toast(er.message, 6000); }
      } }, t('Detect credits')),
      s.type === 'show' ? h('button', { title: t('Compare the sound at the start of the episodes of each season not looked at yet and mark the part they share as the intro'), onclick: async () => {
        try { const r = await api('POST', `/library/sections/${s.id}/intros`); toast(t('Listening to {n} episodes for intros — progress is shown at the top', { n: r.episodes }), 5000); pollActivity(); } catch (er) { toast(er.message, 6000); }
      } }, t('Detect intros')) : null,
      h('button', { onclick: () => foldersDialog(s) }, t('Folders')),
      h('button', { title: t('More'), 'aria-label': t('More'), onclick: e => sectionMenu(s, e.currentTarget) }, '⋯'),
      h('button', { class: 'danger', onclick: async () => { if (await sureTyped(t('Remove the library "{name}"? Your files stay on disk.', { name: s.title }), s.title, { ok: t('Remove') })) { await api('DELETE', '/library/sections/' + s.id); refreshList(); } } }, t('Remove')))))] : []));
  drawList(secs);
  set(h('h1', {}, t('Libraries')),
    h('p', { class: 'dim' }, t('Movies and TV shows are kept in separate libraries. Name TV files like "Show/Season 01/Show - S01E02 - Title.mkv" and movies like "Title (Year).mkv". Every video container is picked up: '), h('code', {}, 'mkv mp4 avi mov ts m2ts wmv webm mpg vob flv ogv 3gp …')),
    listBox,
    h('div', { class: 'panel', style: 'margin-top:20px' }, h('h2', { style: 'margin-top:0' }, t('Add a library')),
      formRow(t('Name'), name), formRow(t('Kind'), type), formRow(t('Language of titles and plots'), newLang), formRow(t('Folders'), paths, null, true),
      h('div', { class: 'actions' }, h('button', { onclick: () => folderPicker(p => { paths.value = (paths.value.trim() ? paths.value.trim() + '\n' : '') + p; }) }, t('Browse folders…')),
        h('button', { class: 'primary', onclick: async () => {
          try { await api('POST', '/library/sections', { name: name.value, type: type.value, paths: paths.value, language: newLang.value }); toast(t('Library added; scanning')); name.value = ''; paths.value = ''; refreshList(2); pollActivity(); }
          catch (e) { toast(e.message, 5000); }
        } }, t('Add library')))),
    await importPanel(), await plexSyncPanel());
  if (secs.some(s => s.scanning)) refreshList();
}

// ---------- admin: keep watched state in step with a running Plex server
async function plexSyncPanel() {
  const [st, users] = await Promise.all([GET('/api/plex-sync'), GET('/api/users')]);
  const url = h('input', { value: st.url, placeholder: 'http://192.168.1.10:32400', style: 'width:100%;max-width:420px' });
  const every = h('input', { type: 'number', min: 1, max: 1440, value: st.interval_minutes, style: 'width:90px' });
  const on = h('input', { type: 'checkbox', checked: st.enabled });
  const dir = h('select', {}, [['both', t('Both ways')], ['from_plex', t('Plex → here only (Plex is the master)')], ['to_plex', t('Here → Plex only (this server is the master)')]]
    .map(([v, l]) => h('option', { value: v, selected: (st.direction || 'both') === v }, l)));
  const what = {};
  const box = (k, label) => h('label', {}, (what[k] = h('input', { type: 'checkbox', checked: st[k] })), label);
  // Plex accounts → people here.
  const accBox = h('div', {});
  const rows = [];
  const addRow = a => {
    const token = h('input', { type: 'password', placeholder: a ? t('Token {hint} (leave empty to keep)', { hint: a.token_hint }) : 'X-Plex-Token', style: 'flex:1;min-width:300px', autocomplete: 'off' });
    const who = h('select', {}, users.users.map(u => h('option', { value: u.id, selected: a ? u.id === a.user_id : u.id === S.me.id }, shownName(u))));
    const row = { id: a && a.id, token, who };
    const el = h('div', { style: 'display:flex;gap:8px;align-items:center;margin-top:6px;flex-wrap:wrap' },
      h('span', { style: 'min-width:120px' }, a && a.plex_name ? a.plex_name : h('span', { class: 'dim' }, t('Plex account'))), token, '→', who,
      h('button', { class: 'small', onclick: () => { rows.splice(rows.indexOf(row), 1); el.remove(); } }, t('Remove')));
    rows.push(row); accBox.append(el);
  };
  st.accounts.forEach(addRow);
  // Folder translations.
  const mapBox = h('div', {});
  const maps = [];
  const addMap = (from, to) => {
    const f = h('input', { value: from || '', placeholder: t('Folder on the Plex server'), style: 'flex:1;min-width:200px' });
    const tt = h('input', { value: to || '', placeholder: t('Same folder here'), style: 'flex:1;min-width:200px' });
    const m = { f, tt };
    // The folders of the libraries set up here: the translation only helps when it ends in one of them.
    const folders = S.sections.flatMap(s => (s.Location || []).map(l => [l.path, s.title]));
    const pick = folders.length ? h('select', { title: t('Folder of a library'), onchange: e => { if (e.target.value) tt.value = e.target.value; e.target.value = ''; } },
      h('option', { value: '' }, t('Folder of a library…')), folders.map(([p, title]) => h('option', { value: p }, title + ' – ' + p))) : null;
    const el = h('div', { style: 'display:flex;gap:8px;align-items:center;margin-top:6px;flex-wrap:wrap' }, f, '→', tt, pick,
      h('button', { class: 'small', onclick: () => folderPicker(p => { tt.value = p; }) }, t('Other folder…')),
      h('button', { class: 'small', onclick: () => { maps.splice(maps.indexOf(m), 1); el.remove(); } }, t('Remove')));
    m.el = el;
    maps.push(m); mapBox.append(el);
  };
  st.path_map.forEach(r => addMap(r.from, r.to));
  const body = () => ({ enabled: on.checked, url: url.value.trim(), interval_minutes: Number(every.value) || 15,
    watched: what.watched.checked, resume: what.resume.checked, ratings: what.ratings.checked, markers: what.markers.checked, matches: what.matches.checked, playlists: what.playlists.checked, direction: dir.value,
    path_map: maps.map(m => ({ from: m.f.value.trim(), to: m.tt.value.trim() })).filter(m => m.from && m.to),
    accounts: rows.map(r => ({ id: r.id || undefined, token: r.token.value.trim() || undefined, user_id: Number(r.who.value) })) });
  // Saved tokens are kept by the server; the fields empty again.
  const save = async () => {
    const x = await api('PUT', '/api/plex-sync', body());
    x.accounts.forEach((a, i) => { const r = rows[i]; if (r) { r.id = a.id; r.token.value = ''; r.token.placeholder = t('Token {hint} (leave empty to keep)', { hint: a.token_hint }); } });
    return x;
  };
  const testOut = h('div', {});
  const test = async () => {
    testOut.replaceChildren(h('p', { class: 'dim' }, t('Asking Plex…')));
    const first = rows[0];
    let r;
    try { r = await api('POST', '/api/plex-sync/test', { url: url.value.trim(), token: (first && first.token.value.trim()) || undefined, account_id: (first && first.id) || undefined }); }
    catch (e) { return testOut.replaceChildren(h('p', { class: 'err' }, e.message)); }
    testOut.replaceChildren(h('div', { class: 'panel', style: 'background:var(--panel2)' },
      h('p', { style: 'margin-top:0' }, t('Connected to {server} (Plex {version})', { server: r.server || '?', version: r.version || '?' }), r.plex_name ? ' · ' + t('account {name}', { name: r.plex_name }) : ''),
      r.libraries.map(l => h('div', { style: 'margin:8px 0' }, h('b', {}, l.title), ' ', h('span', { class: 'tag' }, sectionKind(l.type)),
        l.folders.map(f => {
          const here = S.sections.flatMap(s => (s.Location || []).map(x => x.path));
          const cur = maps.find(m => m.f.value.trim() === f.plex);
          const same = f.in_a_library && f.here === f.plex;
          const sel = h('select', { onchange: e => {
            const m = maps.find(x => x.f.value.trim() === f.plex), v = e.target.value;
            if (!v) { if (m) { maps.splice(maps.indexOf(m), 1); m.el.remove(); } }
            else if (m) m.tt.value = v; else addMap(f.plex, v);
          } },
            h('option', { value: '' }, same ? t('Same folder here') : t('not assigned')),
            here.map(p => h('option', { value: p, selected: cur ? cur.tt.value.trim() === p : false }, p + (!cur && p === f.suggested ? ' (' + t('suggestion') + ')' : ''))));
          return h('div', { style: 'display:flex;gap:8px;align-items:center;margin-top:4px;flex-wrap:wrap;font-size:13px' },
            h('code', { style: 'word-break:break-all' }, f.plex), '→', sel,
            !cur && !same && !f.in_a_library ? h('span', { class: 'err' }, t('not in a library here')) : null);
        })))));
  };
  const lastBox = h('div', {});
  const name = id => shownName(users.users.find(u => u.id === id));
  const counts = c => c ? t('{w} watched, {u} unwatched, {r} resume points, {s} ratings', { w: c.watched, u: c.unwatched, r: c.resume, s: c.ratings }) : '';
  const showLast = (r, running) => lastBox.replaceChildren(running ? h('p', { class: 'dim' }, t('Syncing with Plex…')) : '', !r ? '' : h('div', { class: 'panel', style: 'background:var(--panel2)' },
    h('b', {}, t('Last sync')), ' ', h('span', { class: 'dim' }, fmtDateTime(r.finished_at)), r.error ? h('p', { class: 'err' }, t(r.error)) : null,
    (r.accounts || []).map(a => h('div', { style: 'margin-top:8px' },
      h('div', {}, h('b', {}, a.plex_name || t('Plex account')), ' → ', name(a.user_id)),
      a.error ? h('div', { class: 'err' }, t(a.error)) : null,
      a.plex_items != null ? h('div', { class: 'kv', style: 'margin-top:4px' },
        h('div', {}, t('Found here')), h('div', {}, t('{n} of {all}', { n: a.matched, all: a.plex_items })),
        h('div', {}, t('From Plex')), h('div', {}, counts(a.to_here)),
        h('div', {}, t('To Plex')), h('div', {}, counts(a.to_plex)),
        a.matches ? [h('div', {}, t('Matches from Plex')), h('div', {}, t('{n} items', { n: a.matches }))] : null,
        a.markers ? [h('div', {}, t('Markers from Plex')), h('div', {}, t('{n} items', { n: a.markers }))] : null,
        a.playlists ? [h('div', {}, t('Playlists from Plex')), h('div', { class: a.playlists.error ? 'err' : '' }, a.playlists.error ? t(a.playlists.error)
          : t('{c} new, {u} updated, {r} removed', { c: a.playlists.created, u: a.playlists.updated, r: a.playlists.removed }) + (a.playlists.smart_skipped ? ' · ' + t('{n} smart ones not taken (their rules are Plex’s own)', { n: a.playlists.smart_skipped }) : ''))] : null,
        a.watchlist ? [h('div', {}, t('Watchlist')), h('div', { class: a.watchlist.error ? 'err' : '' }, a.watchlist.error ? t(a.watchlist.error)
          : t('here: {a} added, {r} removed · on Plex: {pa} added, {pr} removed', { a: a.watchlist.added, r: a.watchlist.removed, pa: a.watchlist.plex_added, pr: a.watchlist.plex_removed }) + (a.watchlist.elsewhere ? ' · ' + t('{n} titles of the Plex list are not in the library', { n: a.watchlist.elsewhere }) : ''))] : null) : null,
      a.not_found ? h('details', { style: 'margin-top:6px' }, h('summary', { class: 'dim' }, t('{n} files were not found here — check the folder translation', { n: a.not_found })),
        h('pre', { style: 'white-space:pre-wrap;font-size:12px' }, (a.not_found_examples || []).join('\n'))) : null))));
  showLast(st.last, st.running);
  const wait = async () => {
    for (let i = 0; i < 1800; i++) {
      await new Promise(r => setTimeout(r, 2000));
      if (!lastBox.isConnected) return;
      const s = await GET('/api/plex-sync').catch(() => null);
      if (s && !s.running) { showLast(s.last); toast(t('Sync with Plex finished')); return; }
    }
  };
  if (st.running) wait();
  return h('div', { class: 'panel', style: 'margin-top:20px' },
    h('h2', { style: 'margin-top:0' }, t('Sync with Plex')),
    h('p', { class: 'dim' }, t('Keeps watched state, resume points and ratings the same here and on a running Plex server, by default both ways. Videos are matched by their file. When something changed on both sides, the side watched more recently wins; the first sync loses nothing (watched on either side stays watched).')),
    formRow(t('Plex server'), url, t('Its address with the port, usually 32400.')),
    formRow(t('Plex accounts'), h('div', {}, accBox, h('button', { class: 'small', style: 'margin-top:6px', onclick: () => addRow(null) }, t('Add a Plex account'))),
      t('One X-Plex-Token per person. Find it in Plex Web: ⋯ on any movie → Get info → View XML; the address ends in X-Plex-Token=….'), true),
    formRow(t('Folder translation'), h('div', {}, mapBox, h('button', { class: 'small', style: 'margin-top:6px', onclick: () => addMap('', '') }, t('Add a translation'))),
      t('Only needed when Plex sees the videos under other paths than this server (e.g. /data/Filme there, /media/Filme here). Test connection lists the folders of Plex, choose the matching folder here for each.'), true),
    formRow(t('Sync'), h('div', { class: 'checks' }, box('watched', t('Watched')), box('resume', t('Resume points')), box('ratings', t('Ratings')), box('markers', t('Intro and credits markers (from Plex)')), box('matches', t('Online match of titles (from Plex)')), box('playlists', t('Playlists (from Plex)')), box('watchlist', t('Watchlist')))),
    formRow(t('Direction'), dir, t('With one direction only, the master side is copied as it is: a video unwatched on the master becomes unwatched on the other side too, and nothing is ever sent the other way.')),
    formRow(t('Automatically'), h('label', { style: 'display:flex;gap:8px;align-items:center;margin:0' }, on, h('span', { class: 'nowrap' }, t('every')), every, h('span', { class: 'nowrap' }, t('minutes')))),
    h('div', { class: 'actions' },
      h('button', { onclick: test }, t('Test connection')),
      h('button', { onclick: async () => { try { await save(); await api('POST', '/api/plex-sync/run'); showLast(null, true); pollActivity(); wait(); } catch (e) { toast(e.message, 6000); } } }, t('Sync now')),
      h('button', { class: 'primary', onclick: async () => { try { await save(); toast(t('Saved')); } catch (e) { toast(e.message, 6000); } } }, t('Save'))),
    testOut, lastBox);
}

// ---------- admin: import from the old server
async function importPanel() {
  const st = await GET('/api/import/old-server');
  const where = h('input', { value: st.detected || '', placeholder: t('Data folder of the old server, or its library .db file'), style: 'width:100%;max-width:620px' });
  const out = h('div', {});
  const lastBox = h('div', {});
  const showLast = r => {
    if (!r) return lastBox.replaceChildren();
    const f = r.files || {}, w = r.watched || {}, p = r.playlists || {};
    lastBox.replaceChildren(h('div', { class: 'panel', style: 'background:var(--panel2)' },
      h('b', {}, t('Last import')), ' ', h('span', { class: 'dim' }, fmtDateTime(r.finished_at)),
      h('div', { class: 'kv', style: 'margin-top:8px' },
        h('div', {}, t('Files found here')), h('div', {}, t('{n} of {all}', { n: f.found_here, all: f.in_old_database })),
        h('div', {}, t('Libraries added')), h('div', {}, (r.libraries_created || []).map(l => l.name).join(', ') || t('none (existing ones used)')),
        h('div', {}, t('Watched / resume points / ratings')), h('div', {}, `${w.watched} / ${w.resume_points} / ${w.ratings}`),
        h('div', {}, t('Playlists')), h('div', {}, [...(p.created || []), ...(p.updated || [])].join(', ') || t('none')),
        h('div', {}, t('Credits markers')), h('div', {}, String(r.credits_markers)),
        h('div', {}, t('Titles and plots')), h('div', {}, t('{n} items', { n: r.details })),
        r.matches != null ? [h('div', {}, t('Online match from Plex')), h('div', {}, t('{n} of {all}', { n: r.matches, all: r.match_candidates || r.matches }))] : null,
        (p.smart_not_imported || []).length ? [h('div', {}, t('Not imported')), h('div', {}, t('smart playlists (their rules work differently here): ') + p.smart_not_imported.join(', '))] : null,
        (w.accounts_skipped || []).length ? [h('div', {}, t('Accounts skipped')), h('div', {}, w.accounts_skipped.join(', '))] : null),
      (r.match_examples_without_id || []).length ? h('details', { style: 'margin-top:8px' }, h('summary', { class: 'dim' }, t('Titles without an online number in the Plex database (examples)')),
        h('pre', { style: 'white-space:pre-wrap;font-size:12px' }, r.match_examples_without_id.join('\n'))) : null,
      f.not_found ? h('details', { style: 'margin-top:8px' }, h('summary', { class: 'dim' }, t('{n} files were not found here — check the folder translation', { n: f.not_found })),
        h('pre', { style: 'white-space:pre-wrap;font-size:12px' }, (f.not_found_examples || []).join('\n'))) : null));
  };
  showLast(st.last);
  const look = async () => {
    out.replaceChildren(h('p', { class: 'dim' }, t('Reading the old database (a copy; the old server is not changed)…')));
    const path = '/api/import/old-server/preview?db=' + encodeURIComponent(where.value);
    let pv, users;
    try {
      [pv, users] = await Promise.all([GET(path), GET('/api/users')]);
      // A large database takes minutes: the server says so, and is asked again.
      while (pv.reading) {
        await new Promise(r => setTimeout(r, 1000));
        if (!out.isConnected) return;
        pv = await GET(path);
      }
    }
    catch (e) { return out.replaceChildren(h('p', { class: 'err' }, e.message)); }
    const maps = [];
    const libs = pv.libraries.map(l => h('div', { style: 'margin:10px 0' },
      h('b', {}, l.name), ' ', h('span', { class: 'tag' }, sectionKind(l.type)), l.imported ? null : h('span', { class: 'dim' }, ' — ' + t('not imported (only movies and TV shows)')),
      l.imported ? l.folders.map(f => {
        const to = h('input', { value: f.suggested || f.old, style: 'flex:1;min-width:220px' });
        maps.push({ from: f.old, to });
        return h('div', { style: 'display:flex;gap:8px;align-items:center;margin-top:6px;flex-wrap:wrap' },
          h('code', { style: 'flex:1;min-width:220px;word-break:break-all' }, f.old), '→', to,
          h('button', { class: 'small', onclick: () => folderPicker(p => { to.value = p; }) }, t('Browse…')));
      }) : null));
    const acc = {};
    const accounts = pv.accounts.map(a => {
      const sel = h('select', {}, h('option', { value: '0' }, t('skip')), users.users.map(u => h('option', { value: u.id, selected: a.owner ? u.id === S.me.id : a.suggested_user === u.id }, shownName(u))));
      acc[a.id] = sel;
      return h('tr', {}, h('td', {}, a.name, a.owner ? h('span', { class: 'badge' }, t('owner')) : ''), h('td', { class: 'dim' }, t('{n} watched', { n: a.watched })), h('td', {}, '→ ', sel));
    });
    const opt = {};
    const box = (k, label) => h('label', {}, (opt[k] = h('input', { type: 'checkbox', checked: true })), label);
    const c = pv.counts;
    out.replaceChildren(
      h('p', {}, t('Found: {movies} movies, {shows} shows, {episodes} episodes, {watched} watched, {resume} resume points, {ratings} ratings, {playlists} playlists (+{smart} smart), {markers} credits markers.',
        { movies: c.movies, shows: c.shows, episodes: c.episodes, watched: c.watched_states, resume: c.resume_points, ratings: c.ratings, playlists: c.playlists, smart: c.smart_playlists, markers: c.credits_markers })),
      h('h3', {}, t('Folders')), h('p', { class: 'dim' }, t('Where each folder of the old server is on this server. In Docker your video share is usually under /media.')), ...libs,
      h('h3', {}, t('People')), h('p', { class: 'dim' }, t('Whose watched state, ratings and playlists go to which user here. Invite the others first to bring theirs over, then import again.')),
      h('table', {}, accounts),
      h('h3', {}, t('What to bring over')),
      h('div', { class: 'checks' }, box('libraries', t('Libraries (added and scanned)')), box('watched', t('Watched, resume points and ratings')), box('playlists', t('Playlists')), box('markers', t('Credits markers')), box('details', t('Titles, plots and genres (kept; online details add posters and cast)'))),
      h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: async e => {
        const body = { db: pv.db, path_map: maps.map(m => ({ from: m.from, to: m.to.value.trim() })), accounts: {} };
        for (const [id, s] of Object.entries(acc)) if (s.value !== '0') body.accounts[id] = Number(s.value);
        for (const [k, el] of Object.entries(opt)) body[k] = el.checked;
        try { await api('POST', '/api/import/old-server', body); e.target.disabled = true; toast(t('Import started — progress is shown at the top'), 5000); pollActivity(); waitDone(); }
        catch (er) { toast(er.message, 6000); }
      } }, t('Import'))),
      pv.warnings.length ? h('p', { class: 'dim', style: 'font-size:12px' }, t('Notes: ') + pv.warnings.map(w => t(w)).join('; ')) : '');
  };
  const waitDone = async () => {
    for (let i = 0; i < 2400; i++) {
      await new Promise(r => setTimeout(r, 1500));
      if (!lastBox.isConnected) return; // the page was left or drawn again (that one has its own loop)
      const s = await GET('/api/import/old-server').catch(() => null);
      if (s && !s.running) { showLast(s.last); toast(t('Import finished')); S.sections = (await GET('/library/sections')).MediaContainer.Directory; drawChrome(); return; }
    }
  };
  if (st.running) waitDone();
  return h('div', { class: 'panel', style: 'margin-top:20px' },
    h('h2', { style: 'margin-top:0' }, t('Import from your old server')),
    h('p', { class: 'dim' }, t('Brings over libraries, everyone’s watched state, resume points and ratings, playlists, credits markers and titles/plots from the server this one replaces. It reads a copy of its library database ('),
      h('code', {}, 'com.plexapp.plugins.library.db'), t('); the old server keeps working. You can run it again any time — nothing is counted twice.')),
    formRow(t('Old server’s data'), where, st.detected ? t('Found automatically.') : t('Not found automatically. On a Synology with Docker, add the old server’s data folder to docker-compose.yml (see the README) — it then appears under /oldserver.')),
    h('div', { class: 'actions' }, h('button', { onclick: look }, t('Look inside'))),
    out, lastBox);
}

// A library's folders: one row each, typed or picked. values() = the folders given.
function folderRows(paths) {
  const rows = h('div', {});
  const row = p => {
    const inp = h('input', { value: p, placeholder: '/media/Movies', style: 'flex:1;min-width:200px' });
    const r = h('div', { class: 'folder-row', style: 'display:flex;gap:8px;align-items:center;margin-bottom:8px;flex-wrap:wrap' }, inp,
      h('button', { class: 'small', onclick: () => folderPicker(x => { inp.value = x; }) }, t('Browse…')),
      h('button', { class: 'small danger', onclick: () => r.remove() }, t('Remove')));
    rows.append(r);
    return inp;
  };
  paths.forEach(row);
  const el = h('div', { style: 'width:100%' }, rows,
    h('div', { class: 'actions', style: 'margin-top:0' },
      h('button', { onclick: () => folderPicker(p => row(p)) }, t('Add folder…')),
      h('button', { onclick: () => row('').focus() }, t('Type a folder'))));
  return { el, values: () => [...rows.querySelectorAll('input')].map(i => i.value.trim()).filter(Boolean) };
}
// The folders of one library, saved together.
function foldersDialog(s) {
  const folders = folderRows(s.paths);
  const box = modal(t('Folders of {name}', { name: s.title }), [
    h('p', { class: 'dim' }, t('The library is scanned again after saving. Removing a folder takes its videos out of the library; the files stay on disk.')),
    folders.el,
    h('div', { class: 'actions', style: 'margin-top:14px' },
      h('button', { title: t('Look only at one folder of this library, which is quicker than a full scan'), onclick: () => folderPicker(async p => {
        try { await api('POST', `/library/sections/${s.id}/refresh?path=` + encodeURIComponent(p)); toast(t('Scanning {name}', { name: p })); box.remove(); librariesPage(); pollActivity(); }
        catch (e) { toast(e.message, 5000); }
      }) }, t('Scan one folder…')),
      h('button', { class: 'primary', onclick: async () => {
        const paths = folders.values();
        if (!paths.length) return toast(t('Give at least one folder in paths'));
        try { await api('PUT', '/library/sections/' + s.id, { paths }); toast(t('Saved')); box.remove(); librariesPage(); pollActivity(); }
        catch (e) { toast(e.message, 5000); }
      } }, t('Save')),
      h('button', { onclick: () => box.remove() }, t('Cancel')))]);
}

function folderPicker(done) {
  const list = h('div', { class: 'list', style: 'max-height:50vh;overflow:auto' });
  const here = h('div', { class: 'dim', style: 'margin-bottom:8px;word-break:break-all' });
  let cur = '';
  const box = modal(t('Pick a folder'), [here, list, h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: () => { if (cur) { done(cur); box.remove(); } } }, t('Use this folder')), h('button', { onclick: () => box.remove() }, t('Cancel')))]);
  const open = async p => {
    try {
      const r = await GET('/api/browse?path=' + encodeURIComponent(p));
      cur = r.path; here.textContent = (r.path || t('Drives')) + (r.videos_here ? ' — ' + t('{n} videos here', { n: r.videos_here }) : '');
      list.replaceChildren(...(r.parent !== null && r.parent !== undefined ? [h('div', { class: 'li', style: 'cursor:pointer', onclick: () => open(r.parent) }, '⬆ ' + t('Up'))] : []),
        ...r.dirs.map(d => h('div', { class: 'li', style: 'cursor:pointer', onclick: () => open(d.path) }, '📁 ' + d.name)));
    } catch (e) { toast(e.message); }
  };
  open('');
}

// ---------- admin: users and invites
async function usersPage() {
  markNav('users');
  const [users, invites] = await Promise.all([GET('/api/users'), GET('/api/invites')]);
  const secName = id => (S.sections.find(s => s.id === id) || {}).title || '#' + id;
  const email = h('input', { type: 'email', placeholder: t('friend@example.com'), style: 'width:100%;max-width:420px' });
  const note = h('input', { placeholder: t('A short message (optional)'), style: 'width:100%;max-width:420px' });
  const days = h('input', { type: 'number', min: 1, max: 365, value: 7, style: 'width:90px' });
  const asAdmin = h('input', { type: 'checkbox' });
  const byMail = h('input', { type: 'checkbox', checked: !!(S.status && S.status.mail) });
  const allLibs = h('input', { type: 'checkbox', checked: true });
  const libChecks = S.sections.map(s => ({ s, el: h('input', { type: 'checkbox', checked: true }) }));
  const result = h('div');
  const copy = url => { if (navigator.clipboard) navigator.clipboard.writeText(url); toast(t('Link copied')); };
  // A local user: made here with a name and password, no link to send.
  const lName = h('input', { autocomplete: 'off', style: 'width:100%;max-width:420px' });
  const lPass = h('input', { type: 'password', autocomplete: 'new-password', style: 'width:100%;max-width:420px' });
  const lAdmin = h('input', { type: 'checkbox' });
  const lHome = h('input', { type: 'checkbox' });
  const lPin = h('input', { type: 'password', inputmode: 'numeric', maxlength: 8, autocomplete: 'off', style: 'width:140px' });
  const lAll = h('input', { type: 'checkbox', checked: true });
  const lChecks = S.sections.map(s => ({ s, el: h('input', { type: 'checkbox', checked: true }) }));
  const lErr = h('div', { class: 'err' });
  set(h('h1', {}, t('Users & invites')),
    h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Add a local user')),
      h('p', { class: 'dim' }, t('For people in your home: you pick their user name and password, and they sign in with it right away. No invite link needed.')),
      formRow(t('User name'), lName), formRow(t('Password (at least 6 characters)'), lPass, t('May stay empty for a home profile: it is then only picked on the sign-in screen.')),
      formRow(t('Home profile'), lHome, t('Shown on the sign-in screen of browsers in your home network; a tap signs in.')),
      formRow(t('PIN (optional)'), lPin, t('4 to 8 digits, asked when the profile is picked. Admins need one.')),
      formRow(t('Libraries they may watch'), h('div', { class: 'checks' }, h('label', {}, lAll, h('b', {}, t('All, including future ones'))), lChecks.map(c => h('label', {}, c.el, c.s.title)))),
      formRow(t('Make them an admin'), lAdmin),
      h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: async () => {
        lErr.textContent = '';
        const body = { username: lName.value, password: lPass.value, admin: lAdmin.checked, home: lHome.checked, pin: lPin.value };
        if (!lAll.checked) body.allowed_sections = lChecks.filter(c => c.el.checked).map(c => c.s.id);
        try { await api('POST', '/api/users', body); toast(t('{name} was added', { name: lName.value.trim() })); usersPage(); } catch (x) { lErr.textContent = x.message; }
      } }, t('Add user'))), lErr),
    h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Invite someone')),
      h('p', { class: 'dim' }, t('You get a link to send them (by email, chat …). They open it, pick a user name and password, and can watch the libraries you tick.')),
      formRow(t('Their email'), email), formRow(t('Message'), note),
      S.status && S.status.mail ? formRow(t('Send by e-mail'), byMail, t('The server mails them the link and your message.'))
        : formRow(t('Send by e-mail'), h('span', { class: 'dim' }, t('Needs a mail server: '), h('a', { href: '#/settings/general' }, t('Settings → General')))),
      formRow(t('Link works for (days)'), days),
      formRow(t('Libraries they may watch'), h('div', { class: 'checks' }, h('label', {}, allLibs, h('b', {}, t('All, including future ones'))), libChecks.map(c => h('label', {}, c.el, c.s.title)))),
      formRow(t('Make them an admin'), asAdmin),
      h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: async () => {
        const sendIt = !!(S.status && S.status.mail) && byMail.checked && email.value.trim() !== '';
        const body = { email: email.value, note: note.value, days: Number(days.value) || 7, admin: asAdmin.checked, send_mail: sendIt, lang: I18N.lang };
        if (!allLibs.checked) body.allowed_sections = libChecks.filter(c => c.el.checked).map(c => c.s.id);
        let r;
        try { r = await api('POST', '/api/invites', body); } catch (e) { return toast(e.message, 6000); }
        const mail = `mailto:${encodeURIComponent(r.email)}?subject=${encodeURIComponent(t('Invitation to {server}', { server: S.status ? S.status.name : 'Lichtspiel' }))}&body=${encodeURIComponent((r.note ? r.note + '\n\n' : '') + t('Join here: {url}', { url: r.url }))}`;
        result.replaceChildren(h('div', { class: 'panel', style: 'background:var(--panel2)' },
          r.mailed ? h('div', { class: 'ok' }, t('The invite was sent to {email}. The link, in case you need it:', { email: r.email }))
            : r.mail_error ? [h('div', { class: 'err' }, t(r.mail_error)), h('div', {}, t('Send them this link yourself:'))]
            : h('div', { class: 'ok' }, t('Invite ready. Send this link:')),
          h('input', { value: r.url, style: 'width:100%;margin:8px 0', onclick: e => e.target.select() }),
          h('button', { onclick: () => copy(r.url) }, t('Copy link')), ' ', r.email ? h('a', { href: mail }, h('button', {}, t('Open in email'))) : null));
      } }, t('Create invite link'))), result),
    h('h2', {}, t('People')),
    h('table', {}, h('tr', {}, h('th', {}, t('User')), h('th', {}, t('Libraries')), h('th', {}, t('Admin')), h('th', {}, t('May convert')), h('th', {}, t('May delete files')), h('th', {}, t('May download')), h('th', { title: t('Hides movies and shows rated above this age') }, t('Parental controls')), h('th', { title: t('Shown on the sign-in screen') }, t('Home profile')), h('th', {}, '')),
      users.users.map(u => h('tr', {},
        h('td', {}, h('b', {}, shownName(u)), shownName(u) !== u.username ? h('div', { class: 'dim' }, u.username) : null, h('div', { class: 'dim' }, u.email || ''), u.two_factor ? h('div', { class: 'dim', style: 'font-size:12px' }, '🔐 ', t('Two-step sign-in'), ' ', h('a', { href: '#', onclick: async e => { e.preventDefault(); if (await sure(t('Switch off the two-step sign-in of {name}?', { name: u.username }), { ok: t('Switch off'), danger: true })) { await api('PATCH', '/api/users/' + u.id, { reset_2fa: true }); toast(t('Saved')); usersPage(); } } }, t('Reset'))) : null, h('div', { class: 'dim', style: 'font-size:12px' }, t('joined {date}', { date: fmtDate(u.created_at) }))),
        h('td', {}, u.admin ? t('all (admin)') : u.allowed_sections === null ? t('all') : u.allowed_sections.map(secName).join(', ') || t('none'), ' ',
          u.admin ? null : h('button', { class: 'small', onclick: () => accessEditor(u) }, t('Change'))),
        h('td', {}, h('input', { type: 'checkbox', checked: u.admin, disabled: u.id === S.me.id, onchange: async e => { try { await api('PATCH', '/api/users/' + u.id, { admin: e.target.checked }); } catch (x) { toast(x.message); } usersPage(); } })),
        h('td', {}, h('input', { type: 'checkbox', checked: u.allow_transcode, title: t('Allow converting video on the fly'), onchange: async e => { await api('PATCH', '/api/users/' + u.id, { allow_transcode: e.target.checked }); toast(t('Saved')); } })),
        h('td', {}, h('input', { type: 'checkbox', checked: u.admin || u.allow_delete, disabled: u.admin,
          title: u.admin ? t('Admins may always delete files (when media deletion is allowed in the settings)') : t('May delete movie and episode files from disk in the libraries they can see'),
          onchange: async e => { await api('PATCH', '/api/users/' + u.id, { allow_delete: e.target.checked }); toast(t('Saved')); } })),
        h('td', {}, h('input', { type: 'checkbox', checked: u.allow_download, disabled: u.admin,
          title: u.admin ? t('Admins may always download') : t('May download movies and episodes, as they are or converted to a smaller quality'),
          onchange: async e => { await api('PATCH', '/api/users/' + u.id, { allow_download: e.target.checked }); toast(t('Saved')); } })),
        h('td', {}, u.admin ? h('span', { class: 'dim' }, '–') : [
          h('select', { onchange: async e => { await api('PATCH', '/api/users/' + u.id, { max_age: e.target.value === '' ? null : Number(e.target.value) }); toast(t('Saved')); usersPage(); } },
            h('option', { value: '' }, t('No limit')), [0, 6, 12, 16, 18].map(a => h('option', { value: a, selected: u.max_age === a }, t('up to {age}', { age: a })))),
          u.max_age === null ? null : h('label', { class: 'dim', style: 'display:block;font-size:12px', title: t('Also hide titles without an age rating') },
            h('input', { type: 'checkbox', checked: u.block_unrated, onchange: async e => { await api('PATCH', '/api/users/' + u.id, { block_unrated: e.target.checked }); toast(t('Saved')); } }), ' ', t('Hide unrated'))]),
        h('td', {}, h('input', { type: 'checkbox', checked: u.home, title: t('Shown on the sign-in screen'),
          onchange: async e => { try { await api('PATCH', '/api/users/' + u.id, { home: e.target.checked }); toast(t('Saved')); } catch (x) { toast(x.message); e.target.checked = !e.target.checked; } } }),
          ' ', h('button', { class: 'small', title: u.has_pin ? t('PIN is set') : t('No PIN'), onclick: () => pinEditor(u) }, u.has_pin ? t('PIN') + ' 🔒' : t('PIN'))),
        h('td', {}, u.id === S.me.id ? h('span', { class: 'dim' }, t('you')) : [
          h('button', { class: 'small', onclick: async () => { const pw = await ask(t('New password for {name}', { name: u.username }), { password: true }); if (pw) { try { await api('PATCH', '/api/users/' + u.id, { password: pw }); toast(t('Password changed')); } catch (x) { toast(x.message); } } } }, t('Password')), ' ',
          h('button', { class: 'small danger', onclick: async () => { if (await sureTyped(t('Remove {name}?', { name: u.username }), u.username, { ok: t('Remove') })) { await api('DELETE', '/api/users/' + u.id); usersPage(); } } }, t('Remove'))])))),
    h('h2', {}, t('Invites')),
    invites.invites.length ? h('table', {}, h('tr', {}, h('th', {}, t('For')), h('th', {}, t('Status')), h('th', {}, t('Libraries')), h('th', {}, t('Link')), h('th', {}, '')),
      invites.invites.map(i => h('tr', {},
        h('td', {}, i.email || h('span', { class: 'dim' }, t('anyone with the link')), i.note ? h('div', { class: 'dim' }, i.note) : null),
        h('td', {}, i.status === 'used' ? t('used by {name}', { name: i.used_by }) : i.status === 'open' ? t('open until {date}', { date: fmtDate(i.expires_at) }) : t('expired')),
        h('td', {}, i.allowed_sections ? i.allowed_sections.map(secName).join(', ') : t('all')),
        h('td', {}, i.status === 'open' ? h('button', { class: 'small', onclick: () => copy(i.url) }, t('Copy link')) : ''),
        h('td', {}, h('button', { class: 'small danger', onclick: async () => { if (!(await sure(i.status === 'open' ? t('Cancel this invite?') : t('Delete this invite?'), { ok: i.status === 'open' ? t('Cancel') : t('Delete'), danger: true }))) return; await api('DELETE', '/api/invites/' + i.code); usersPage(); } }, i.status === 'open' ? t('Cancel') : t('Delete')))))) : h('p', { class: 'dim' }, t('No invites yet.')));
}

async function pinEditor(u) {
  const pin = await ask(t('PIN for {name}', { name: u.username }), { password: true, note: t('4 to 8 digits. Leave empty to remove the PIN.') });
  if (pin === null) return;
  try { await api('PATCH', '/api/users/' + u.id, { pin }); toast(pin ? t('PIN set') : t('PIN removed')); } catch (x) { toast(x.message); }
  usersPage();
}

function accessEditor(u) {
  const all = h('input', { type: 'checkbox', checked: u.allowed_sections === null });
  const checks = S.sections.map(s => ({ s, el: h('input', { type: 'checkbox', checked: u.allowed_sections === null || u.allowed_sections.includes(s.id) }) }));
  const box = modal(t('Libraries for {name}', { name: u.username }), [h('div', { class: 'checks' }, h('label', {}, all, h('b', {}, t('All, including future ones'))), checks.map(c => h('label', {}, c.el, c.s.title))),
    h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: async () => {
      await api('PATCH', '/api/users/' + u.id, { allowed_sections: all.checked ? null : checks.filter(c => c.el.checked).map(c => c.s.id) }); box.remove(); usersPage();
    } }, t('Save')), h('button', { onclick: () => box.remove() }, t('Cancel')))]);
}

// ---------- admin: plugins
// A plugin's settings as a form: one field per setting, chosen by its value — a tick box for
// true/false, a number box, a text box (hidden for passwords, tokens and keys), one line per entry
// for a list, a table for a list of flat objects (one line per entry, one column per field; the columns also come
// from the plugin's defaults, so an emptied list keeps them). Anything else nested stays JSON. "Edit as JSON" shows
// it all as JSON. `choices` (the plugin's setting_choices) offers values for a text box, by name or "list.field".
function pluginSettingsForm(settings, defaults = {}, choices = {}) {
  let fields = [], asJson = false;
  const formEl = h('div', {}), ta = h('textarea', { rows: 10, spellcheck: 'false', style: 'font-family:monospace' });
  const jsonEl = formRow(t('Settings'), ta, null, true), toggle = h('button', {});
  const draw = values => {
    fields = Object.entries(values || {}).map(([k, v]) => settingField(k, v, (defaults || {})[k], choices || {}));
    formEl.replaceChildren(...fields.map(f => f.row));
  };
  const fromForm = () => Object.fromEntries(fields.map(f => [f.k, f.get()]));
  const show = () => { formEl.style.display = asJson ? 'none' : ''; jsonEl.style.display = asJson ? '' : 'none'; toggle.textContent = asJson ? t('Edit as fields') : t('Edit as JSON'); };
  // The values carry over each way; coming back from JSON the fields are drawn again from it.
  toggle.onclick = () => {
    try {
      if (asJson) { const v = JSON.parse(ta.value); if (!v || typeof v !== 'object' || Array.isArray(v)) throw new Error(t('Send the settings as a JSON object')); draw(v); }
      else ta.value = JSON.stringify(fromForm(), null, 2);
      asJson = !asJson; show();
    } catch (e) { toast(e.message); }
  };
  draw(settings);
  ta.value = JSON.stringify(settings || {}, null, 2);
  asJson = !fields.length; show();
  return { el: h('div', {}, formEl, jsonEl), toggle, value: () => asJson ? JSON.parse(ta.value) : fromForm() };
}
const settingLabel = k => k.replace(/_/g, ' ').replace(/^./, c => c.toUpperCase());
// A list of offered values for a text box (strings, or {value, label}), or nothing.
let choiceListN = 0;
function choiceList(list) {
  if (!Array.isArray(list) || !list.length) return null;
  return h('datalist', { id: 'choices' + (++choiceListN) }, list.map(c => typeof c === 'object' && c ? h('option', { value: String(c.value), label: c.label || '' }) : h('option', { value: String(c) })));
}
const flatObject = x => !!x && typeof x === 'object' && !Array.isArray(x) && Object.values(x).every(y => ['string', 'number', 'boolean'].includes(typeof y));
function settingField(k, v, def, choices = {}) {
  const label = settingLabel(k);
  let el, get, help = null, top = false;
  const sample = Array.isArray(v) && v.length ? v : Array.isArray(def) ? def : [];
  if (Array.isArray(v) && sample.length && sample.every(flatObject) && v.every(flatObject)) {
    // A table: one line per entry. The type of each column comes from its first value.
    const cols = [...new Set([...sample, ...v].flatMap(o => Object.keys(o)))];
    const kind = c => { const x = [...v, ...sample].find(o => o[c] !== undefined); return x ? typeof x[c] : 'string'; };
    const lists = Object.fromEntries(cols.map(c => [c, choiceList(choices[k + '.' + c])]));
    const rows = [];
    const body = h('tbody');
    const addRow = o => {
      const cells = cols.map(c => {
        const ty = kind(c), val = o[c];
        const inp = ty === 'boolean' ? h('input', { type: 'checkbox', checked: !!val })
          : h('input', { type: ty === 'number' ? 'number' : 'text', step: 'any', value: val ?? '', spellcheck: 'false', style: 'width:100%', list: lists[c] ? lists[c].id : null, 'aria-label': settingLabel(c) });
        return { c, ty, inp };
      });
      const tr = h('tr', {}, cells.map(x => h('td', {}, x.inp)),
        h('td', { style: 'width:1%' }, h('button', { class: 'small danger', title: t('Remove'), onclick: () => { tr.remove(); rows.splice(rows.indexOf(entry), 1); } }, '✕')));
      const entry = { tr, cells };
      rows.push(entry); body.append(tr);
    };
    v.forEach(addRow);
    el = h('div', {}, h('table', {}, h('thead', {}, h('tr', {}, cols.map(c => h('th', { style: 'text-align:left' }, settingLabel(c))), h('th'))), body),
      ...Object.values(lists).filter(Boolean),
      h('button', { class: 'small', style: 'margin-top:6px', onclick: () => addRow({}) }, t('+ Add entry')));
    top = true;
    // Lines left empty are dropped; a number column takes numbers only.
    get = () => rows.map(({ cells }) => {
      const o = {};
      for (const { c, ty, inp } of cells) {
        if (ty === 'boolean') o[c] = inp.checked;
        else if (ty === 'number') { if (inp.value.trim() === '') continue; const n = Number(inp.value); if (!isFinite(n)) throw new Error(t('{name}: enter a number', { name: settingLabel(c) })); o[c] = n; }
        else o[c] = inp.value.trim();
      }
      return o;
    }).filter(o => cols.some(c => typeof o[c] === 'string' ? o[c] !== '' : typeof o[c] === 'number'));
  } else if (typeof v === 'boolean') {
    el = h('input', { type: 'checkbox', checked: v }); get = () => el.checked;
  } else if (typeof v === 'number') {
    el = h('input', { type: 'number', step: 'any', value: v });
    get = () => { const n = Number(el.value); if (el.value.trim() === '' || !isFinite(n)) throw new Error(t('{name}: enter a number', { name: label })); return n; };
  } else if (typeof v === 'string') {
    const secret = /pass|secret|token|key/i.test(k);
    const dl = choiceList(choices[k]);
    const inp = h('input', { type: secret ? 'password' : 'text', value: v, autocomplete: secret ? 'new-password' : 'off', spellcheck: 'false', list: dl ? dl.id : null });
    el = dl ? h('span', {}, inp, dl) : inp; get = () => inp.value.trim();
  } else if (Array.isArray(v) && v.every(x => typeof x === 'string' || typeof x === 'number')) {
    const numbers = v.length > 0 && v.every(x => typeof x === 'number');
    el = h('textarea', { rows: Math.max(2, Math.min(8, v.length + 1)), spellcheck: 'false' }, v.join('\n')); top = true; help = t('One per line.');
    // A line starting with { or [ is read as JSON, so an empty list of rules can be filled too.
    get = () => el.value.split('\n').map(s => s.trim()).filter(Boolean).map(s => /^[{[]/.test(s) ? JSON.parse(s) : numbers && isFinite(Number(s)) ? Number(s) : s);
  } else {
    el = h('textarea', { rows: 4, spellcheck: 'false', style: 'font-family:monospace' }, JSON.stringify(v, null, 2)); top = true; help = t('As JSON.');
    get = () => { try { return JSON.parse(el.value); } catch (e) { throw new Error(label + ': ' + e.message, { cause: e }); } };
  }
  return { k, get, row: formRow(label, el, help, top) };
}

// Admin: a plugin as a .zip (plugin.json at the top or in one folder). One that is there already is replaced after asking;
// its own files that the zip does not have (tokens, a cache) stay.
function pluginUpload(done) {
  const busy = h('span', { class: 'dim' });
  const file = h('input', { type: 'file', accept: '.zip,application/zip', style: 'display:none', onchange: async () => {
    const f = file.files[0]; file.value = '';
    if (!f) return;
    if (f.size > 35 * 1024 * 1024) return toast(t('The zip is too big (at most 35 MB).'), 5000);
    busy.textContent = t('Installing…'); button.disabled = true;
    try {
      const data = await new Promise((ok, no) => { const rd = new FileReader(); rd.onload = () => ok(String(rd.result).split(',')[1] || ''); rd.onerror = no; rd.readAsDataURL(f); });
      let x;
      try { x = await api('POST', '/api/plugins/upload', { data }); } catch (e) {
        if (!(e.data && e.data.exists)) throw e;
        const was = e.data.name ? `${e.data.name}${e.data.version ? ' v' + e.data.version : ''}` : e.data.id;
        if (!confirm(t('“{name}” is installed already. Replace it with the uploaded one? Its settings and its own files stay.', { name: was }))) return;
        x = await api('POST', '/api/plugins/upload', { data, replace: true });
      }
      toast(t(x.replaced ? '“{name}” replaced with version {v}.' : x.enabled ? '“{name}” installed.' : '“{name}” installed. Switch it on below.', { name: x.name, v: x.version || '?' }), 5000);
      done();
    } catch (e) { toast(e.message, 6000); } finally { busy.textContent = ''; button.disabled = false; }
  } });
  const button = h('button', { onclick: () => file.click() }, t('Upload plugin (.zip)'));
  return h('span', {}, button, file, ' ', busy);
}

// One plugin on the plugins page: switched on with a green edge, switched off greyed with its settings folded away.
function pluginPanel(p, again) {
  const form = pluginSettingsForm(p.settings, p.defaults, p.setting_choices);
  const rest = h('div', {},
    h('div', {}, t('Listens to: '), p.hooks.map(x => h('span', { class: 'tag' }, x))),
    p.user_panel ? formRow(t('Shown in'), h('select', { onchange: async e => {
      try { await api('PUT', `/api/plugins/${p.id}/placement`, { placement: e.target.value === p.suggested_placement ? '' : e.target.value }); toast(t('Saved')); refreshPluginNav(); } catch (x) { toast(x.message, 5000); }
    } }, [['sidebar', t('The left menu (a page of its own)')], ['settings', t('Settings → Account')], ['both', t('Both')]].map(([v, l]) =>
      h('option', { value: v, selected: p.placement === v }, l + (v === p.suggested_placement ? ' ' + t('(suggested by the plugin)') : '')))),
      t('Everyone can still unpin it from their own menu.')) : null,
    form.el,
    h('div', { class: 'actions' }, h('button', { onclick: async () => { try { await api('PUT', `/api/plugins/${p.id}/settings`, form.value()); toast(t('Saved')); } catch (e) { toast(e.message); } } }, t('Save settings')), form.toggle,
      h('button', { class: 'danger', style: 'margin-left:auto', onclick: async () => {
        if (!(await sure(t('Delete “{name}”? Its folder and its settings are removed; one shipped with the server does not come back.', { name: p.name }), { ok: t('Delete'), danger: true }))) return;
        try { await api('DELETE', `/api/plugins/${p.id}`); toast(t('“{name}” deleted', { name: p.name })); again(); } catch (e) { toast(e.message, 5000); }
      } }, t('Delete'))));
  rest.hidden = !p.enabled;
  const more = p.enabled ? null : h('button', { 'aria-expanded': 'false', onclick: e => {
    rest.hidden = !rest.hidden;
    e.currentTarget.setAttribute('aria-expanded', String(!rest.hidden));
    e.currentTarget.textContent = t('Settings') + (rest.hidden ? ' ▾' : ' ▴');
  } }, t('Settings') + ' ▾');
  return h('div', { class: 'panel ' + (p.enabled ? 'plugin-on' : 'plugin-off') },
    // On a phone the parts go on more lines instead of squeezing each other letter by letter.
    h('div', { style: 'display:flex;gap:6px 12px;align-items:center;flex-wrap:wrap' }, h('b', { class: 'plugin-name' }, p.name), h('span', { class: 'dim nowrap' }, 'v' + (p.version || '?')), p.author ? h('span', { class: 'dim nowrap' }, t('by {name}', { name: p.author })) : null,
      h('span', { style: 'display:flex;gap:12px;align-items:center;margin-left:auto' },
        h('span', { class: 'plugin-state' }, p.enabled ? '● ' + t('on') : '○ ' + t('off')), more,
        h('button', { class: p.enabled ? '' : 'primary', onclick: async () => { await api('POST', `/api/plugins/${p.id}/${p.enabled ? 'disable' : 'enable'}`); again(); } }, p.enabled ? t('Switch off') : t('Switch on')))),
    h('p', {}, p.description), rest);
}
async function pluginsPage() {
  markNav('plugins');
  const [r, log] = await Promise.all([GET('/api/plugins'), GET('/api/plugins/log')]);
  // Drawn again after a change, where it was: switching a plugin on no longer jumps to the top.
  const again = async () => { const y = window.scrollY; await pluginsPage(); window.scrollTo(0, y); refreshPluginNav(); };
  set(h('h1', {}, t('Plugins')),
    h('p', { class: 'dim' }, t('Plugins add features: fill in movie details, send notifications, react to playback, add their own API actions. Put each plugin in its own folder inside '), h('code', {}, r.folder), t(' with a '), h('code', {}, 'plugin.json'), t(' file, then press Reload, or upload the folder as a .zip. Any language works (Python, shell, Node …).')),
    h('div', { class: 'actions' }, h('button', { onclick: async () => { const x = await api('POST', '/api/plugins/reload'); toast(t('{n} plugin(s) found', { n: x.count })); again(); } }, t('Reload plugins')), pluginUpload(again)),
    r.errors.length ? h('div', { class: 'panel', style: 'color:var(--red)' }, r.errors.map(e => h('div', {}, e))) : null,
    // The ones switched on first, then the ones switched off (greyed, their settings folded away).
    r.plugins.length ? [[true, t('Switched on')], [false, t('Switched off')]].map(([on, title]) => {
      const list = r.plugins.filter(p => !!p.enabled === on);
      return list.length ? [h('h2', { class: 'plugin-group' }, title, h('span', { class: 'dim' }, ` · ${list.length}`)), list.map(p => pluginPanel(p, again))] : null;
    }) : h('div', { class: 'empty' }, t('No plugins installed yet.')),
    h('h2', {}, t('Recent plugin activity')),
    log.log.length ? h('table', {}, log.log.slice(0, 40).map(l => h('tr', {}, h('td', { class: 'dim' }, new Date(l.at * 1000).toLocaleTimeString(I18N.lang)), h('td', {}, l.plugin), h('td', {}, l.event), h('td', { class: l.ok ? 'ok' : 'err' }, l.ok ? t('ok') : t('failed')), h('td', { class: 'dim', style: 'word-break:break-all' }, l.detail)))) : h('p', { class: 'dim' }, t('Nothing yet.')),
    h('h2', {}, t('Events a plugin can listen to')), h('p', {}, r.events.map(e => h('code', { style: 'margin-right:6px' }, e))));
}

// ---------- admin: settings
// Every user can pick the app's language and change their password; the server settings are for admins.
function accountPanel(dataDir) {
  const me = S.me;
  const name = h('input', { value: me.full_name || '', style: 'width:100%;max-width:320px' });
  const mail = h('input', { type: 'email', value: me.email || '', placeholder: 'name@example.com', style: 'width:100%;max-width:320px' });
  const box = h('div');
  const drawTwo = async () => {
    const fresh = await GET('/api/me'); S.me.two_factor = fresh.two_factor;
    if (fresh.two_factor) {
      box.replaceChildren(h('p', { class: 'ok' }, t('Two-step sign-in is on.')),
        h('button', { class: 'danger', onclick: async () => {
          const pw = await ask(t('Your password'), { password: true }); if (!pw) return;
          const code = await ask(t('Code from your authenticator app')); if (!code) return;
          try { await api('POST', '/api/me/2fa/disable', { password: pw, code }); toast(t('Saved')); drawTwo(); } catch (e) { toast(e.message, 5000); }
        } }, t('Switch off')));
    } else {
      box.replaceChildren(h('p', { class: 'dim' }, t('Ask for a code from an authenticator app (Google Authenticator, Aegis, 1Password …) when you sign in with a password.')),
        h('button', { onclick: async () => {
          const x = await api('POST', '/api/me/2fa/setup');
          const code = h('input', { placeholder: '123456', inputmode: 'numeric', autocomplete: 'one-time-code', style: 'width:120px' });
          const qr = h('div', { style: 'width:220px;height:220px;border-radius:8px;overflow:hidden;background:#fff' });
          qr.innerHTML = x.qr; // (an SVG made by the server from the link)
          box.replaceChildren(h('p', {}, t('Scan this picture with your authenticator app:')), qr,
            h('p', { class: 'dim' }, t('Or type the key in, or open the link on your phone:')),
            h('p', {}, h('code', { style: 'user-select:all;font-size:16px' }, x.secret)), h('p', {}, h('a', { href: x.uri }, t('Open in authenticator app'))),
            h('p', {}, t('Then type the 6-digit code it shows:')), code, ' ',
            h('button', { class: 'primary', onclick: async () => { try { await api('POST', '/api/me/2fa/enable', { code: code.value }); toast(t('Two-step sign-in is on.')); drawTwo(); } catch (e) { toast(e.message, 5000); } } }, t('Switch on')));
        } }, t('Set up')));
    }
  };
  drawTwo();
  return [h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Your account')),
      formRow(t('User name'), h('b', {}, me.username)),
      formRow(t('Full name'), name, ''),
      formRow(t('E-mail address'), mail, t('For a new password when you forgot yours.')),
      shareBox(),
      h('div', { class: 'actions' }, h('button', { onclick: async () => {
        try { const x = await api('POST', '/api/me/profile', { full_name: name.value, email: mail.value }); S.me.full_name = x.full_name; S.me.email = x.email; S.me.display_name = S.me.full_name || S.me.username; toast(t('Saved')); } catch (e) { toast(e.message, 5000); }
      } }, t('Save')))),
    h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Two-step sign-in')), box),
    linkPanel(),
    accountPasswordPanel(dataDir)];
}
// Whether others see on a title what this person watched, rated or put on their watchlist (saved at once).
function shareBox() {
  const c = h('input', { type: 'checkbox' });
  c.checked = ((S.me.prefs || {}).shareActivity ?? '1') !== '0';
  c.onchange = async () => {
    const v = c.checked ? '1' : '0';
    try { await api('POST', '/api/me/prefs', { shareActivity: v }); S.me.prefs = { ...(S.me.prefs || {}), shareActivity: v }; toast(t('Saved')); } catch (e) { toast(e.message, 5000); c.checked = !c.checked; }
  };
  return checkRow(c, t('Show others what I watch'), t('On a title, others see who watched it, is watching it, rated it or put it on their watchlist. Admins always see it.'));
}
function accountPasswordPanel(dataDir) {
  return h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Password')),
    formRow(t('Language of this app'), langSelect(), t('Saved with your account.')),
    h('div', { style: 'margin-top:14px' }, h('button', { onclick: async () => { const old = await ask(t('Current password'), { password: true }); if (!old) return; const nw = await ask(t('New password (at least 6 characters)'), { password: true }); if (!nw) return; try { await api('POST', '/api/me/password', { old, new: nw }); toast(t('Password changed')); } catch (e) { toast(e.message); } } }, t('Change my password'))),
    dataDir ? h('p', { class: 'dim' }, t('Data folder on the server: '), h('code', {}, dataDir)) : null);
}

// Trakt: connect your account, what is sent, and (for admins) the Trakt app and the sync settings.
function traktPanel() {
  const slot = h('div', { class: 'panel' }, h('p', { class: 'dim' }, t('Loading…')));
  let timer = null;
  const when = ts => ts ? new Date(ts * 1000).toLocaleString() : t('never');
  const draw = async () => {
    clearTimeout(timer);
    let p;
    try { p = await GET('/api/trakt'); } catch (e) { return slot.replaceChildren(h('p', { class: 'err' }, e.message)); }
    const kids = [h('h2', { style: 'margin-top:0' }, 'Trakt', p.connected ? h('span', { class: 'ok', style: 'font-size:14px;margin-left:10px' }, t('connected')) : null)];
    const check = (key, label, hint) => {
      const c = h('input', { type: 'checkbox' });
      c.checked = !!p[key];
      c.onchange = async () => { try { await api('PUT', '/api/trakt', { [key]: c.checked }); } catch (e) { toast(e.message, 5000); } draw(); };
      return checkRow(c, label, hint);
    };
    if (!p.configured) {
      kids.push(h('p', {}, t('Trakt is not set up yet') + '. ' + (S.me.admin
        ? t('Create a Trakt app at {url} (redirect URI {redirect}) and enter its Client ID and Client Secret below.', { url: p.app_url, redirect: p.redirect_uri })
        : t('An admin needs to create a Trakt app first.'))));
    } else if (!p.connected) {
      kids.push(h('p', {}, t('Not connected. Connect your Trakt account and what you watch here shows up on Trakt.')),
        h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: connect }, t('Connect Trakt'))));
    } else {
      const r = p.report;
      const sum = r && r.error ? h('span', { class: 'err' }, ' · ' + r.error)
        : r && r.at ? ' · ' + t('from Trakt: {w} watched, {r} ratings, {l} on the watchlist; to Trakt: {w2} watched, {r2} ratings, {l2} on the watchlist',
          { w: r.pulled_watched, r: r.pulled_ratings, l: r.pulled_watchlist, w2: r.pushed_watched, r2: r.pushed_ratings, l2: r.pushed_watchlist }) : '';
      kids.push(h('p', {}, t('Connected as {name}.', { name: p.name || '?' })),
        p.last_sent ? h('p', { class: 'dim' }, t('Last sent: {what}', { what: p.last_sent })) : null,
        p.sync_enabled || p.last_sync ? h('p', { class: 'dim' }, t('Last sync: {when}', { when: when(p.last_sync) }), sum) : null,
        h('div', { class: 'actions' },
          h('button', { class: 'primary', disabled: p.syncing, onclick: async () => { try { await api('POST', '/api/trakt/sync'); toast(t('Syncing with Trakt…')); timer = setTimeout(draw, 3000); } catch (e) { toast(e.message, 5000); } } }, p.syncing ? t('Syncing…') : t('Sync now')),
          h('button', { class: 'danger', onclick: async () => { if (!(await sure(t('Disconnect your Trakt account?'), { ok: t('Disconnect'), danger: true }))) return; await api('POST', '/api/trakt/disconnect'); draw(); } }, t('Disconnect'))));
      if (p.syncing) timer = setTimeout(draw, 3000);
    }
    if (S.me.admin) {
      const id = h('input', { type: 'text', value: p.client_id || '', autocomplete: 'off', style: 'width:100%' });
      const secret = h('input', { type: 'password', placeholder: p.client_secret_hint ? t('kept ({hint})', { hint: p.client_secret_hint }) : '', autocomplete: 'new-password', style: 'width:100%' });
      const every = h('input', { type: 'number', min: 10, max: 1440, value: p.interval_minutes, style: 'width:90px' });
      const save = body => async () => { try { await api('PUT', '/api/trakt', body()); toast(t('Saved')); } catch (e) { toast(e.message, 5000); } draw(); };
      kids.push(h('h3', {}, t('For admins')),
        formRow(t('Client ID'), id, ''), formRow(t('Client Secret'), secret, ''),
        h('div', { class: 'actions' }, h('button', { onclick: save(() => ({ client_id: id.value, client_secret: secret.value })) }, t('Save'))),
        check('scrobble', t('Show "watching now" and add finished titles to the history')),
        check('send_marked_watched', t('Send titles marked as watched by hand')),
        check('sync_enabled', t('Sync automatically'), t('Everyone who is connected is brought in step with Trakt regularly. Nothing is removed on either side.')),
        check('sync_watched', t('Sync watched titles')), check('sync_ratings', t('Sync ratings')), check('sync_watchlist', t('Sync the watchlist')),
        formRow(t('Sync every (minutes)'), every, ''),
        h('div', { class: 'actions' }, h('button', { onclick: save(() => ({ interval_minutes: Number(every.value) })) }, t('Save'))));
    }
    slot.replaceChildren(...kids);
  };
  // The device login: a code to type in at trakt.tv/activate; asks again until it was entered.
  const connect = async () => {
    let r;
    try { r = await api('POST', '/api/trakt/connect'); } catch (e) { return toast(e.message, 6000); }
    let stopped = false, tm = null;
    const box = modal(t('Connect Trakt'), [h('p', {}, t('Open {url} and enter this code:', { url: r.url })),
      h('div', { style: 'font-size:32px;font-weight:700;letter-spacing:4px;margin:12px 0;user-select:all' }, r.code),
      h('p', {}, h('a', { href: r.url, target: '_blank', rel: 'noopener', class: 'primary' }, r.url)), h('p', { class: 'dim' }, t('Waiting until the code is entered…')),
      h('div', { class: 'actions' }, h('button', { onclick: () => box.remove() }, t('Cancel')))], () => { stopped = true; clearTimeout(tm); draw(); });
    const ask = async () => {
      if (stopped) return;
      try {
        const s = (await api('POST', '/api/trakt/poll')).status;
        if (s === 'waiting') { tm = setTimeout(ask, Math.max(2, r.interval) * 1000); return; }
        box.remove();
        toast(s === 'connected' ? t('Connected to Trakt.') : s === 'denied' ? t('Trakt was told no.') : t('The code has expired. Try again.'), 5000);
      } catch (e) { box.remove(); toast(e.message, 6000); }
    };
    tm = setTimeout(ask, Math.max(2, r.interval) * 1000);
  };
  draw();
  return slot;
}

// Plugins that give each person a panel of their own.
// The plugin draws it: api.call "panel" answers {title, text, link, buttons: [{label, action, args, primary, confirm}],
// input: {placeholder, action, label, value}, upload: {label, action, accept}, items: [{title, subtitle, status, image,
// href (#/… in the app or https://…), buttons}]}. A button's action gets {args} in its body, the input's action {query} (and its {args}, if it has some), the upload's {file (base64), name}.
// While a button's action runs it turns and says so ({working}: its own words for that, e.g. "Checking the library…").
// An answer may carry {panel} (drawn at once, e.g. search results), {message, code, link, wait, poll: {action, seconds}}
// (shown in a box that asks again until the answer says done), {error}, and the counts of what was brought in.
// `only`: just this plugin's panel (its page in the left menu); else the ones shown in Settings → Account.
function pluginPanels(only) {
  const box = h('div');
  const call = (id, action, extra) => api('POST', `/api/plugins/${id}/call/${action}`, Object.assign({ lang: I18N.lang }, extra || {}));
  let on = new Set(); // the plugins switched on that show something here: a button of another one needs it
  const draw = async (id, name, slot, given) => {
    let p = given;
    if (!p) { try { p = await call(id, 'panel'); } catch (e) { p = { title: name, text: e.message, buttons: [] }; } }
    const after = (r, label) => {
      if (r.poll) return pollBox(id, label, r, () => draw(id, name, slot));
      const counts = (r.marked !== undefined ? ' ' + t('{found} found in your libraries, {marked} newly marked as watched.', { found: r.matched, marked: r.marked }) : '')
        + (r.rated !== undefined ? ' ' + t('{n} ratings set.', { n: r.rated }) : '')
        + (r.watchlisted !== undefined ? ' ' + t('{n} put on your watchlist.', { n: r.watchlisted }) : '')
        + (r.playlist_items !== undefined ? ' ' + t('Playlist with {n} titles saved.', { n: r.playlist_items }) : '');
      if (r.error) toast(r.error, 6000); else if (r.message || counts) toast((r.message || '') + counts, 8000);
      draw(id, name, slot, r.panel);
    };
    const run = async (b, btn) => {
      if (b.confirm && !(await sure(b.confirm, { danger: b.action === 'disconnect' || b.danger }))) return;
      let r;
      const label = btn ? btn.textContent : '';
      if (btn) { btn.disabled = true; btn.replaceChildren(h('span', { class: 'bspin', 'aria-hidden': 'true' }), b.working || t('Working…')); }
      // A button with `plugin` calls that other plugin's action (e.g. the wish list's "Wish for it"): only its message shows.
      const other = b.plugin && b.plugin !== id;
      try { r = await call(other ? encodeURIComponent(b.plugin) : id, b.action, b.args ? { args: b.args } : null); } catch (e) { if (btn) { btn.disabled = false; btn.textContent = label; } return toast(e.message, 6000); }
      if (other) { if (btn) { btn.disabled = false; btn.textContent = label; } return toast(r.error || r.message || '', 6000); }
      after(r, b.label);
    };
    const buttons = (list, small) => (list || []).filter(b => !b.plugin || b.plugin === id || on.has(b.plugin)).map(b => { const el = h('button', { class: (b.primary ? 'primary' : '') + (small ? ' small' : ''), onclick: () => run(b, el) }, b.label); return el; });
    let search = null;
    if (p.input && p.input.action) {
      const q = h('input', { type: p.input.secret ? 'password' : 'search', autocomplete: p.input.secret ? 'new-password' : 'off', placeholder: p.input.placeholder || '', value: p.input.value || '', style: 'flex:1;min-width:0' });
      const go = h('button', { class: 'primary', type: 'submit' }, p.input.label || t('Search'));
      search = h('form', { class: 'pp-search', onsubmit: async e => {
        e.preventDefault();
        if (!q.value.trim()) return;
        go.disabled = true;
        try { after(await call(id, p.input.action, Object.assign({ query: q.value.trim() }, p.input.args ? { args: p.input.args } : {})), p.input.label); } catch (er) { toast(er.message, 6000); }
        go.disabled = false;
      } }, q, go);
    }
    // A file (an export from elsewhere) goes to the plugin as base64.
    let upload = null;
    if (p.upload && p.upload.action) {
      const file = h('input', { type: 'file', accept: p.upload.accept || '', style: 'flex:1;min-width:0' });
      const go = h('button', { class: 'primary', type: 'submit' }, p.upload.label || t('Upload'));
      upload = h('form', { class: 'pp-search', onsubmit: async e => {
        e.preventDefault();
        const f = file.files[0];
        if (!f) return;
        if (f.size > 2.5 * 1024 * 1024) return toast(t('The file is too big (at most 2.5 MB).'), 6000);
        go.disabled = true;
        try {
          const data = await new Promise((ok, no) => { const rd = new FileReader(); rd.onload = () => ok(String(rd.result).split(',')[1] || ''); rd.onerror = no; rd.readAsDataURL(f); });
          after(await call(id, p.upload.action, { file: data, name: f.name }), p.upload.label);
        } catch (er) { toast(er.message, 6000); }
        go.disabled = false;
      } }, file, go);
    }
    // Pictures only from the web (https) or the server itself (with the ticket, or the server turns them away).
    const pic = src => typeof src === 'string' && /^(https:\/\/|\/(?!\/))/.test(src) ? h('img', { src: src[0] === '/' ? smallTok(src, 120) : src, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer', onerror: e => e.target.replaceWith(h('div', { class: 'pp-noimg' })) }) : h('div', { class: 'pp-noimg' });
    // A list where no entry has a picture gets no picture column; a title may link to a page of the app,
    // or to a page on the web (https, in a new tab).
    const pics = (p.items || []).some(it => 'image' in it);
    const name_ = it => typeof it.href !== 'string' ? h('b', {}, it.title || '')
      : /^#\/[\w/-]+$/.test(it.href) ? h('a', { href: it.href }, h('b', {}, it.title || ''))
      : /^https:\/\/[^\s"<>]+$/.test(it.href) ? h('a', { href: it.href, target: '_blank', rel: 'noopener noreferrer' }, h('b', {}, it.title || ''))
      : h('b', {}, it.title || '');
    const items = (p.items || []).length ? h('div', { class: 'pp-items' }, p.items.map(it => h('div', { class: 'pp-item' }, pics ? ('image' in it ? pic(it.image) : h('div', { class: 'pp-nopic' })) : null,
      h('div', { class: 'grow' }, name_(it), it.status ? h('span', { class: 'tag' + (it.status_kind ? ' ' + it.status_kind : '') }, it.status) : null,
        it.subtitle ? h('div', { class: 'dim' }, it.subtitle) : null),
      (it.buttons || []).length ? h('div', { class: 'actions' }, buttons(it.buttons, true)) : null))) : null;
    // (replaceChildren would write a missing part as the word "null")
    slot.replaceChildren(...[h('h2', { style: 'margin-top:0' }, p.title || name,
        p.status === 'on' ? h('span', { class: 'ok', style: 'font-size:14px;margin-left:10px' }, t('connected')) : null),
      p.text ? h('p', {}, p.text) : null,
      p.link ? h('p', {}, h('a', { href: p.link, target: '_blank', rel: 'noopener' }, p.link)) : null,
      search, upload, items,
      (p.buttons || []).length ? h('div', { class: 'actions' }, buttons(p.buttons)) : null].filter(Boolean));
  };
  // A code to type in somewhere else (a device login): asks the plugin again until it is done.
  const pollBox = (id, title, first, done) => {
    let timer = null, stopped = false;
    const msg = h('p'), code = h('div', { style: 'font-size:32px;font-weight:700;letter-spacing:4px;margin:12px 0;user-select:all' });
    const link = h('p'), wait = h('p', { class: 'dim' });
    const show = r => {
      if (r.message) msg.textContent = r.message;
      if (r.code) code.textContent = r.code;
      if (r.link) link.replaceChildren(h('a', { href: r.link, target: '_blank', rel: 'noopener', class: 'primary' }, r.link));
    };
    const box = modal(title, [msg, code, link, wait, h('div', { class: 'actions' }, h('button', { onclick: () => box.remove() }, t('Cancel')))],
      () => { stopped = true; clearTimeout(timer); done(); });
    const next = r => {
      show(r);
      if (stopped) return;
      if (!r.poll) { box.remove(); if (r.error) toast(r.error, 6000); else if (r.message) toast(r.message, 5000); return; }
      wait.textContent = r.wait || t('Waiting until the code is entered…');
      timer = setTimeout(async () => {
        try { next(await call(id, r.poll.action)); } catch (e) { box.remove(); toast(e.message, 6000); }
      }, Math.max(2, r.poll.seconds || 5) * 1000);
    };
    next(first);
  };
  GET('/api/plugins/panels').then(r => {
    on = new Set(r.panels.map(p => p.id));
    const list = r.panels.filter(p => only ? p.id === only : p.settings);
    if (only && !list.length) return box.replaceChildren(h('div', { class: 'empty' }, t('This plugin is switched off or not shown to you.')));
    box.replaceChildren(...list.map(p => { const slot = h('div', { class: 'panel' }, h('p', { class: 'dim' }, t('Loading…'))); draw(p.id, p.name, slot); return slot; }));
  }).catch(() => {});
  return box;
}

// A plugin's own page, reached from the left menu.
function pluginPage(id) {
  markNav('plugin/' + id);
  set(h('div', { class: 'pluginpage' }, pluginPanels(id)));
}
// The plugin pages in the left menu again (after a plugin was switched on or off, or moved).
async function refreshPluginNav() {
  try { S.pluginPages = (await GET('/api/plugins/panels')).panels.filter(p => p.sidebar); } catch (e) { return; }
  drawNav();
}

// The settings, in order: your account, the web app, the server's settings, and management.
/** @type {Array<[string, string[][]]>} */
const SETTINGS_TABS = [
  ['Account', [['account', 'Account'], ['devices', 'Devices'], ['watched', 'Watched indicator'], ['watchlist', 'Watchlist feed'], ['webhooks', 'Webhooks']]],
  ['Web', [['web', 'General']]],
  ['Settings', [['general', 'General'], ['network', 'Network settings'], ['library', 'Library settings'], ['metadata', 'Metadata agents'], ['transcoder', 'Transcoder'], ['tasks', 'Scheduled tasks'], ['extras', 'Extras']]],
  ['Manage', [['libraries', 'Libraries', '#/libraries'], ['users', 'Users & invites', '#/users'], ['plugins', 'Plugins', '#/plugins'], ['reports', 'Reported problems', '#/reports'], ['api', 'API', '#/api'], ['manage', 'Maintenance']]],
];
const USER_TABS = ['account', 'devices', 'watched', 'watchlist', 'web'];
// Two rows: the groups on top, the pages of the group you are in below.
function settingsNav(cur) {
  /** @param {string[]} tab */
  const to = ([k, , href]) => href || '#/settings/' + k;
  const mine = SETTINGS_TABS.map(([grp, items]) => /** @type {[string, string[][]]} */ ([grp, items.filter(([k]) => S.me.admin || USER_TABS.includes(k))])).filter(([, items]) => items.length);
  const here = mine.find(([, items]) => items.some(([k]) => k === cur)) || mine[0];
  const search = S.me.admin ? h('input', { type: 'search', placeholder: t('Search the settings…'), style: 'margin-left:auto;width:220px',
    value: cur === 'search' ? (new URLSearchParams((location.hash.split('?')[1]) || '').get('q') || '') : '',
    onchange: e => { const v = e.target.value.trim(); location.hash = v ? '#/settings/search?q=' + encodeURIComponent(v) : '#/settings'; } }) : null;
  return h('div', {},
    h('div', { class: 'tabs', style: 'align-items:center' }, mine.map(([grp, items]) => h('a', { href: to(items[0]), class: grp === here[0] ? 'on' : '' }, t(grp))), search),
    here[1].length > 1 ? h('div', { class: 'tabs', style: 'font-size:.92em;opacity:.9' }, here[1].map(it => h('a', { href: to(it), class: it[0] === cur ? 'on' : '' }, t(it[1])))) : null);
}
async function settingsPage(tab, qs) {
  markNav('settings');
  const nav = settingsNav;
  if (!tab || (!S.me.admin && !USER_TABS.includes(tab))) tab = 'account';
  if (tab === 'account') return set(h('h1', {}, t('Settings')), nav(tab), accountPanel(), traktPanel(), pluginPanels());
  if (tab === 'devices') {
    const box = h('div');
    const draw = async () => {
      const tk = (await GET('/api/tokens')).tokens.sort((a, b) => (b.last_used || b.created_at) - (a.last_used || a.created_at));
      box.replaceChildren(tk.length ? h('table', {},
        h('tr', {}, [t('Device'), t('Last used'), t('Address'), t('Signed in'), ''].map(x => h('th', {}, x))),
        tk.map(k => h('tr', {},
          // One block: on a phone the cell is a row of its parts, and three parts squeeze each other mid-word.
          h('td', {}, h('div', {}, h('b', {}, k.last_device || k.device || t('Web app')), k.current ? h('span', { class: 'badge', style: 'margin-left:8px' }, t('this device')) : null, k.device && k.last_device && k.device !== k.last_device ? h('div', { class: 'dim' }, k.device) : null)),
          h('td', { class: 'dim' }, k.last_used ? fmtDateTime(k.last_used) : '–'), h('td', { class: 'dim' }, k.last_ip || '–'), h('td', { class: 'dim' }, fmtDateTime(k.created_at)),
          h('td', {}, k.current ? '' : h('button', { class: 'small danger', onclick: async () => {
            if (!(await sure(t('Sign this device out? It has to sign in again.'), { ok: t('Sign out'), danger: true }))) return;
            await api('DELETE', '/api/tokens/' + k.id); toast(t('Device signed out')); draw();
          } }, t('Sign out')))))) : h('p', { class: 'dim' }, t('No devices.')));
    };
    await draw();
    return set(h('h1', {}, t('Settings')), nav(tab), h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Active devices')),
      h('p', { class: 'dim' }, t('Browsers, apps and scripts that are signed in to your account.')), box));
  }
  if (tab === 'web') {
    const pref = (key, def, label, opts, help, after) => formRow(label, h('select', { onchange: e => { store.set(key, e.target.value); if (after) after(); toast(t('Saved')); } },
      opts.map(([v, l]) => h('option', { value: v, selected: store.get(key, def) === String(v) }, l))), help);
    const langs = [['', t('Not set')], ...['en', 'de', 'fr', 'es', 'it', 'pt', 'nl', 'sv', 'da', 'no', 'fi', 'pl', 'ru', 'tr', 'ja', 'ko', 'zh'].map(c => [c, langName(c)])];
    // How long the animations take: a slider, saved once it is let go.
    const msOut = h('span', { class: 'dim', style: 'min-width:64px' }, t('{n} ms', { n: motionMs() }));
    const msRow = formRow(t('Length of the animations'), h('div', { style: 'display:flex;align-items:center;gap:12px' },
      h('input', { type: 'range', min: MOTION_MS.min, max: MOTION_MS.max, step: 20, value: motionMs(), 'aria-label': t('Length of the animations'), style: 'flex:1',
        oninput: e => { msOut.textContent = t('{n} ms', { n: e.target.value }); },
        onchange: e => { store.set('motionMs', e.target.value); toast(t('Saved')); } }), msOut), t('How long a poster takes to come in (320 ms as standard).'));
    msRow.style.display = store.get('motion', '1') === '0' ? 'none' : '';
    const color = h('input', { type: 'color', value: store.get('subColor', '#ffffff'), onchange: e => { store.set('subColor', e.target.value); applySubStyle(); toast(t('Saved')); } });
    return set(h('h1', {}, t('Settings')), nav(tab),
      h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Web')),
        formRow(t('Language of this app'), langSelect(), t('Saved with your account.')),
        pref('theme', 'system', t('Appearance'), [['system', t('System')], ['light', t('Light')], ['dark', t('Dark')], ['oled', t('OLED (pure black)')]], t('Follows the device’s setting. Saved with your account.'), () => window.applyTheme()),
        pref('accent', 'rose', t('Accent color'), [['rose', t('Rose')], ['amber', t('Amber')], ['blue', t('Blue')], ['green', t('Green')], ['red', t('Red')], ['violet', t('Violet')]], t('Saved with your account.'), () => window.applyTheme()),
        pref('timeFormat', 'auto', t('Time format'), [['auto', t('Automatic')], ['24', t('24-hour')], ['12', t('12-hour')]], t('Saved with your account.')),
        pref('autoLogin', '1', t('Sign in automatically'), [['1', t('Yes')], ['0', t('No')]], t('No: you are signed out when the browser is closed.'), () => { saveToken(S.token); }),
        pref('levelVolume', '0', t('Level the volume'), [['0', t('No')], ['1', t('Yes')]], t('Quiet and loud videos are brought to a similar loudness. Works for videos the server has measured (Settings → Scheduled tasks).')),
        pref('themeMusic', '1', t('Play theme music'), [['0', t('No')], ['1', t('Yes')]], t('Plays theme music quietly on a movie’s or show’s page: a theme.mp3 from its folder, or for shows the music cut from the intro. Browsers may need one click on the page first.'), () => { if (store.get('themeMusic', '1') !== '1') stopTheme(); }),
        pref('themeLoop', '1', t('Theme music repeats'), [['1', t('Over and over')], ['0', t('Once')]], t('Over and over: until you leave the page or start playing. Once: it stops at its end.'), () => { if (THEME.audio) THEME.audio.loop = store.get('themeLoop', '1') === '1'; }),
        pref('rememberTab', '0', t('Remember the last page'), [['0', t('No')], ['1', t('Yes')]], t('When the app is opened without an address, it continues where you left off.')),
        pref('motion', '1', t('Animations'), [['1', t('On')], ['0', t('Off')]], t('When a page opens, its posters come in one after the other. Saved with your account; off as well when the device asks for less motion.'), () => { msRow.style.display = store.get('motion', '1') === '0' ? 'none' : ''; }),
        msRow),
      h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Quality')),
        pref('quality', 'original', t('Video quality'), QUALITIES, t('The quality used when a video starts; you can still change it in the player. Saved with your account.'), () => { P.quality = store.get('quality', 'original'); }),
        pref('keepSmall', '1', t('Play smaller videos in original quality'), [['1', t('Yes')], ['0', t('No')]], t('A video that is not bigger than the chosen quality is not converted.')),
        pref('directPlay', '1', t('Direct play'), [['1', t('Allowed')], ['0', t('Always convert')]], t('Direct play sends the file as it is. Turn it off to always have the server convert, e.g. when a browser plays a file badly.'))),
      h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Audio and subtitles')),
        pref('audioLang', '', t('Preferred audio language'), langs, t('Used when a video has that audio track. Saved with your account.')),
        pref('subPrefLang', '', t('Preferred subtitle language'), langs),
        pref('subSdh', 'any', t('Subtitles for the hard of hearing (SDH)'), [['any', t('No preference')], ['prefer', t('Prefer them')], ['avoid', t('Avoid them')]], t('SDH subtitles also describe sounds. Needs a library that was read again after this version.')),
        pref('subForced', '1', t('Forced subtitles'), [['1', t('Show with audio in the preferred language')], ['0', t('Off')]], t('Forced subtitles only translate foreign lines, e.g. when characters speak another language.')),
        pref('burnSubs', 'auto', t('Burn in subtitles'), [['auto', t('Only picture-based (Blu-ray, DVD)')], ['never', t('Never')]], t('Picture-based subtitles can’t be shown as text, so the server paints them into the video (the video is converted for that).')),
        pref('subMode', 'manual', t('Subtitle mode'), [['manual', t('Manually selected')], ['foreign', t('Shown with foreign audio')], ['always', t('Always on')]], t('“Shown with foreign audio” turns subtitles on when the audio is not in your preferred subtitle language.')),
        pref('subSize', '100', t('Subtitle size'), SUB_SIZES, '', () => setSubSize(store.get('subSize', '100'))),
        formRow(t('Subtitle color'), color),
        pref('subBg', '1', t('Subtitle background'), [['1', t('Dark box')], ['0', t('None')]], '', applySubStyle),
        pref('subLift', '0', t('Subtitle position'), [['0', t('Bottom')], ['2', t('Slightly higher')], ['4', t('Higher')], ['7', t('Much higher')]], t('Applies to the next subtitle line shown.'))));
  }
  if (tab === 'watchlist') {
    const r = await GET('/api/rss');
    const copy = url => { if (navigator.clipboard) navigator.clipboard.writeText(url); toast(t('Link copied')); };
    const box = h('div');
    const draw = x => {
      box.replaceChildren(...(
        x.enabled ? [h('input', { value: x.url, style: 'width:100%;margin:8px 0', onclick: e => e.target.select() }),
          h('button', { onclick: () => copy(x.url) }, t('Copy link')), ' ',
          h('button', { onclick: async () => { if (await sure(t('Make a new address? The old one stops working.'))) draw(await api('POST', '/api/rss', { regenerate: true })); } }, t('New address')), ' ',
          h('button', { class: 'danger', onclick: async () => draw(await api('POST', '/api/rss', { enabled: false })) }, t('Switch off'))]
          : [h('button', { class: 'primary', onclick: async () => draw(await api('POST', '/api/rss', { enabled: true })) }, t('Switch on'))]));
    };
    draw(r);
    return set(h('h1', {}, t('Settings')), nav(tab), h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Watchlist feed')),
      h('p', { class: 'dim' }, t('Your watchlist as an RSS feed for a feed reader or an automation. Anyone with the address can read the list, so keep it private.')), box));
  }
  if (tab === 'webhooks') {
    if (!S.me.admin) return set(h('h1', {}, t('Settings')), nav(tab), h('div', { class: 'empty' }, t('Only admins can set up webhooks.')));
    const plugins = (await GET('/api/plugins')).plugins;
    const pl = plugins.find(p => p.id === 'webhook-notify');
    if (!pl) return set(h('h1', {}, t('Settings')), nav(tab), h('div', { class: 'panel' }, t('The “Webhook notify” plugin is not installed. See Plugins.')));
    const cfg = pl.settings || {};
    const urls = h('textarea', { rows: 4, style: 'width:100%', placeholder: 'https://example.com/hook' }, (cfg.urls || []).join('\n'));
    const EVENTS = [['library.item.added', t('New movies and episodes')], ['playback.started', t('Playback started')], ['playback.watched', t('Playback finished')], ['user.invited', t('Someone was invited')], ['user.joined', t('Someone joined')], ['library.scan.finished', t('A scan finished')]];
    const checks = EVENTS.map(([k, l]) => ({ k, el: h('input', { type: 'checkbox', checked: (cfg.events || []).includes(k) }), l }));
    const discord = h('input', { type: 'checkbox', checked: !!cfg.discord_style });
    const save = async () => {
      await api('PUT', '/api/plugins/webhook-notify/settings', { urls: urls.value.split(/\s+/).filter(Boolean), events: checks.filter(c => c.el.checked).map(c => c.k), discord_style: discord.checked });
      toast(t('Saved'));
    };
    return set(h('h1', {}, t('Settings')), nav(tab), h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Webhooks')),
      formRow(t('Send messages'), h('input', { type: 'checkbox', checked: pl.enabled, onchange: async e => { await api('POST', `/api/plugins/webhook-notify/${e.target.checked ? 'enable' : 'disable'}`); toast(t('Saved')); } }), t('Switches the “Webhook notify” plugin on or off.')),
      formRow(t('Addresses'), urls, t('One per line. Each gets a JSON message.'), true),
      formRow(t('Events'), h('div', {}, checks.map(c => h('label', { style: 'display:block' }, c.el, ' ', c.l))), '', true),
      formRow(t('Discord style'), discord, t('Sends a message with “content”, which Discord and similar services understand.')),
      h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: save }, t('Save')), ' ',
        h('button', { onclick: async () => { await save(); try { const x = await api('POST', '/api/plugins/webhook-notify/call/test'); toast(x.error || t('Test message sent'), 4000); } catch (e) { toast(e.message, 5000); } } }, t('Send a test message')))));
  }
  if (tab === 'watched') return set(h('h1', {}, t('Settings')), nav(tab), h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Watched indicator')),
    formRow(t('Show the watched mark on'), h('select', { onchange: e => { store.set('watchedMark', e.target.value); toast(t('Saved')); } },
      [['all', t('Movies and shows')], ['movies', t('Movies')], ['shows', t('Shows')], ['none', t('Nothing')]].map(([v, l]) => h('option', { value: v, selected: store.get('watchedMark', 'all') === v }, l))),
      t('The check mark and dimming on posters of personal media. Saved with your account.')),
    ...[['watchedDim', '1', t('Darken watched posters'), t('Watched posters are shown darker (as usual under the mouse). Saved with your account.')],
      ['watchedGray', '0', t('Watched posters in black and white'), t('Watched posters lose their colour (as usual under the mouse). Saved with your account.')]].map(([k, def, label, help]) =>
      formRow(label, h('select', { onchange: e => { store.set(k, e.target.value); window.applyTheme(); toast(t('Saved')); } },
        [['1', t('Yes')], ['0', t('No')]].map(([v, l]) => h('option', { value: v, selected: store.get(k, def) === v }, l))), help))));
  if (tab === 'manage') {
    const size = n => n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB';
    const link = (path, name) => h('button', { onclick: () => saveFile(path) }, name === 'report' ? t('Download report') : t('Download library file'));
    return set(h('h1', {}, t('Settings')), nav(tab),
      await backupPanel(size),
      await optimizedPanel(size),
      logPanel(),
      h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Troubleshooting')),
        formRow(t('Optimize library file'), h('button', { onclick: async () => { try { const x = await api('POST', '/api/maintenance/optimize'); toast(t('Optimized: {a} → {b}', { a: size(x.before), b: size(x.after) }), 5000); } catch (e) { toast(e.message, 5000); } } }, t('Optimize')), t('Compacts the library file. Safe to do while the server runs.')),
        formRow(t('Clean up bundles'), h('button', { onclick: async () => { try { const x = await api('POST', '/api/maintenance/cleanup'); toast(t('{n} freed', { n: size(x.freed) }) + (x.transcodes_kept ? ' — ' + t('conversions in use were kept') : ''), 5000); } catch (e) { toast(e.message, 5000); } } }, t('Clean up')), t('Removes leftover conversions and cache files older than a week.')),
        formRow(t('Theme music from show intros'), h('button', { onclick: async () => {
          try { const x = await api('POST', '/api/maintenance/themes'); toast(x.started ? t('Cutting the theme music of {n} shows — a message comes when it is done', { n: x.shows }) : t('Every show with a found intro has its theme music already'), 5000); if (x.started) pollActivity(); } catch (e) { toast(t(e.message), 6000); }
        } }, t('Cut now')), t('Cuts the theme music of every show still waiting for it now, instead of 3 shows a minute in the maintenance window. One show again: “Cut theme music” in its menu.')),
        formRow(t('Report'), link('/api/maintenance/report', 'report'), t('Version, system, libraries, settings (without keys) and plugin messages as a text file.')),
        formRow(t('Library file'), link('/api/maintenance/database', 'library'), t('A copy of the whole library: items, watch states, users and settings.'))));
  }
  const [r, tc] = await Promise.all([GET('/api/settings'), GET('/api/transcoder')]);
  const s = r.settings;
  const f = {};
  const inp = (k, label, type, help) => formRow(label, (f[k] = h('input', { type: type || 'text', value: s[k], style: 'width:100%;max-width:420px' })), help);
  const sel = (k, label, opts, help) => formRow(label, (f[k] = h('select', {}, opts.map(([v, l]) => h('option', { value: v, selected: String(s[k]) === String(v) }, l)))), help);
  const chk = (k, label, help) => formRow(label, (f[k] = h('input', { type: 'checkbox', checked: !!s[k] })), help);
  const hours = Array.from({ length: 24 }, (_, i) => [i, String(i).padStart(2, '0') + ':00']);
  const days = (...list) => list.map(d => [d, d === 1 ? t('Every day') : t('Every {n} days', { n: d })]);
  const panels = {
    general: [
      inp('server_name', t('Server name')),
      inp('port', t('Port'), 'number', t('Default 8484. Takes effect after a restart; right now the server listens on {port}. With Docker, change the port mapping in docker-compose.yml instead.', { port: r.port_in_use })),
      inp('public_url', t('Address used in invite links'), 'text', t('e.g. http://my-nas.example.com:8484 — leave empty to use the address you opened this page with')),
      inp('invite_default_days', t('Invite links last (days)'), 'number'),
      chk('home_profiles', t('Profiles on the sign-in screen'), t('Home profiles (set under Users & invites) can be picked with a tap and their PIN — only from your home network.')),
      chk('channels', t('Own channels'), t('The Channels page: programmes that run on their own from a show, a collection or a genre, made by admins. Nothing runs while nobody watches.')),
      chk('channels_mark_watched', t('Channels mark watched'), t('A title watched on a channel from (nearly) its beginning to its end is marked watched. Off: channels mark nothing watched.')),
      chk('kids_mode', t('Kids mode'), t('Profiles set to kids mode under Users & invites get a simpler app: big posters, the libraries and Continue Watching, without settings, downloads or deleting.')),
      chk('movie_night', t('Movie night'), t('Someone signed in starts a vote on movies; the others on the couch join on their phones with the link or QR code and just a name, no account. Everyone swipes; the first movie all like is the match.')),
      chk('guest_links', t('Guest links'), t('People without an account watch with a link: an admin makes one to a movie or an episode (its “⋯” menu), and guests can be asked into a “Watch together” room. Off: no guest link works.')),
      chk('guest_rooms_all', t('Everyone may invite guests to watch together'), t('Everyone may invite people without an account into a “Watch together” room they are in, to what they may see themselves (not kids’ profiles). Off: only admins. Needs “Guest links”.')),
      chk('notifications', t('Notifications'), t('A bell tells each person about new episodes of shows they watch or have on their watchlist, downloads that are ready, wishes that arrived and what plugins report.')),
      chk('offline_episodes', t('Episodes for on the go'), t('In the app, people who may download can keep the next unwatched episodes of a show on their device and watch them without a connection. Watched ones are deleted, new ones come over Wi-Fi.')),
      chk('screen_time', t('Screen time'), t('The daily limits and bedtimes set for profiles under Users & invites are kept: nothing starts after them and what plays stops. Off: they stay set but are not checked.')),
      h('h3', {}, t('E-mail')),
      h('p', { class: 'dim' }, t('With a mail server the server sends invites itself, people can ask for a new password when they forgot theirs, and plugins such as “New on Lichtspiel” send their mail through it.')),
      inp('smtp_host', t('Mail server (SMTP)'), 'text', t('e.g. smtp.gmail.com, smtp.office365.com or mail.gmx.net. Empty = no e-mail.')),
      inp('smtp_port', t('Port'), 'number', t('587 with STARTTLS, 465 with SSL/TLS.')),
      sel('smtp_security', t('Encryption'), [['starttls', 'STARTTLS'], ['ssl', 'SSL/TLS'], ['none', t('None')]]),
      inp('smtp_user', t('User name for the mail server'), 'text', t('Usually your e-mail address. Empty = no sign-in.')),
      inp('smtp_password', t('Password for the mail server'), 'password', t('With Gmail, Outlook and two-step sign-in: an app password.')),
      inp('smtp_from', t('Sender'), 'text', t('e.g. kino@example.com or Kino <kino@example.com>. Empty = the user name.')),
      formRow('', h('button', { class: 'small', onclick: async () => {
        const to = await ask(t('Send the test mail to'), { value: S.me.email || '', ok: t('Send') }); if (to === null) return;
        const body = {}; for (const k of ['smtp_host', 'smtp_port', 'smtp_security', 'smtp_user', 'smtp_password', 'smtp_from']) body[k] = k === 'smtp_port' ? Number(f[k].value) : f[k].value;
        try {
          await api('PUT', '/api/settings', body);
          try { S.status = await GET('/api/status'); } catch (e) { /* the next start asks again */ }
          const x = await api('POST', '/api/settings/mail-test', { to, lang: I18N.lang });
          toast(t('Test mail sent to {to}', { to: x.to }), 5000);
        } catch (e) { toast(e.message, 9000); }
      } }, t('Save and send a test mail'))),
    ],
    network: [
      sel('max_remote_plays', t('Videos per person outside the home network'), [[0, t('No limit')], ...[1, 2, 3, 4, 6].map(n => [n, String(n)])], t('How many different videos one person may play at once from outside. Admins are not limited.')),
      sel('paused_stop_minutes', t('End paused playback after'), [[0, t('Never')], ...[5, 10, 15, 30, 60, 120].map(n => [n, t('{n} minutes', { n })])], t('Frees the converter when someone leaves a video paused.')),
      formRow(t('Address in the home network'), h('b', {}, r.lan_url || ''), t('Where devices at home reach the server. For access from outside, forward this port on your router and enter the address people use below.')),
      inp('no_auth_networks', t('Networks that need no sign-in'), 'text', t('Addresses or ranges separated by commas, e.g. 192.168.1.0/24. People coming from there are signed in as the first admin without a password — only add networks you fully trust. Needs a believed address (see trusted proxies).')),
      sel('remote_max_mbps', t('Limit streams over the internet'), [[0, t('No limit')], ...[1, 2, 3, 4, 8, 10, 12, 20].map(n => [n, t('{n} Mbit/s', { n })])], t('Videos watched from outside your home network are converted to stay below this. Home network viewers are not limited.')),
      inp('lan_networks', t('More networks counted as home network'), 'text', t('Addresses or ranges separated by commas, e.g. 100.64.0.0/10 for a VPN. People there are not limited like people on the internet.')),
      inp('bind_address', t('Network card address'), 'text', t('Empty = listen on every network card. Enter one address such as 192.168.1.10 to listen only there. Takes effect after a restart.')),
      inp('tls_cert', t('HTTPS certificate file'), 'text', t('Path of the certificate file (PEM, with its chain), e.g. /config/fullchain.pem. With the key below the server answers on https:// instead of http://. Takes effect after a restart.')),
      inp('tls_key', t('HTTPS key file'), 'text', t('Path of the private key (PEM) that belongs to the certificate, e.g. /config/privkey.pem. Empty again = plain http://. Both files are checked when you save.')),
      inp('http_redirect_port', t('Pass http:// on to https:// from port'), 'number', t('With HTTPS: this extra port (e.g. 80) answers plain http:// by sending visitors to the https:// address. 0 = off. Takes effect after a restart.')),
      inp('relay_server', t('Relay (address)'), 'text', t('To be reachable from outside without a port forward: the address of a computer on the internet that runs "lichtspiel --relay", e.g. relay.example.com:8485. Empty = off. Use HTTPS here (certificate for the relay\'s name), else the traffic is not private.')),
      inp('relay_secret', t('Relay (secret)'), 'password', t('The secret you gave the relay with --relay-secret (at least 8 characters).')),
      chk('gdm_enabled', t('Let apps find this server on the home network'), t('Answers searches from apps on the same network (GDM), so they list the server without typing an address.')),
      inp('trusted_proxies', t('Trusted reverse proxies'), 'text', [t('Addresses or ranges of your reverse proxy, e.g. 127.0.0.1 or 172.16.0.0/12 for Docker. Only then is the caller’s address it passes on (X-Forwarded-For) believed; requests passed on by any other machine never count as your home network.'), ' ',
        h('b', {}, r.your_address ? t('The server sees you as {ip} — {where}.', { ip: r.your_address, where: !r.your_address_trusted ? t('passed on by a proxy that isn’t trusted') : r.you_are_local ? t('home network') : t('from outside') }) : '')]),
    ],
    library: [
      chk('group_recent_episodes', t('Show new episodes on the home page as their show')),
      chk('sort_ignore_articles', t('Ignore articles when sorting titles'), t('“The Matrix” is then sorted under M.')),
      inp('sort_articles', t('Articles to ignore'), 'text', t('Separated by commas, e.g. the, a, an, der, die, das. Sorting is updated when you save.')),
      inp('collection_min_items', t('Make a collection from … movies'), 'number', t('A film series becomes a collection once this many of its movies are in the library (2 = every series).')),
      chk('scheduled_scans_enabled', t('Scan my library periodically'), t('Off by default. Turn it on so new files show up without pressing "Scan".')),
      sel('scan_interval_minutes', t('Library scan interval'), r.scan_intervals.map(x => [x.minutes, t(x.label)]), t('Each scan only looks at folder listings and file dates, not inside the files; videos that did not change are not read again. Disks still wake up, so choose a long interval for a NAS that should sleep.')),
      sel('watched_threshold_percent', t('Video played threshold'), r.played_thresholds.map(p => [p, t('{n}%', { n: p })]), t('Set the progress percentage for video playback at which point the video will be marked as played.')),
      chk('watch_folders', t('Scan my library automatically'), t('Your library will be updated automatically when files are added to, changed in or removed from library folders (checked every 60 seconds; a file is added once copying has finished).')),
      sel('played_at_behaviour', t('Mark videos as watched'), r.played_at_choices.map(c => [c.value, t(c.label)]), t('Credits markers come from chapters named "Credits" / "Abspann" in the file, or are set by hand on the movie or episode page. Without markers the threshold is used.')),
      inp('continue_watching_weeks', t('Weeks to consider for Continue Watching'), 'number'), inp('continue_watching_limit', t('Maximum Continue Watching items'), 'number'),
      chk('continue_watching_include_premieres', t('Include season premieres in Continue Watching'), t('New season premieres always appear no matter how many weeks have passed since watching.')),
      chk('empty_trash_automatically', t('Empty trash automatically after every scan'), t('Files gone from disk leave the library right away. Off: they stay as unavailable (with their watched state and details) until you choose "Empty trash" in the library’s menu. A library folder that cannot be read never empties anything.')),
      chk('allow_media_deletion', t('Allow media deletion'), t('Admins, and people you allow under Users & invites, may delete movie and episode files from disk with "Delete" in the "⋯" menu.')),
      chk('duplicate_cleanup', t('Clean up duplicates'), t('A page for admins (a library’s “⋯” menu) that sets the copies of a movie or episode side by side and deletes the worse ones; their watched state, ratings and playlist places go to the copy kept. Needs media deletion allowed.')),
      inp('disk_warn_percent', t('Warn when a disk is nearly full (percent free)'), 'number', t('Checked every 30 minutes for the disks of the libraries and of the data folder. Below this much free space plugins are told once (the Telegram / Pushover plugin sends a message), and the dashboard shows it red. 0 = never.')),
      inp('download_keep_days', t('Keep converted downloads (days)'), 'number', t('Copies converted for “Download…” are kept in the server’s data folder (downloads) and deleted this many days after they were made. 0 = until they are removed from the Downloads page.')),
    ],
    metadata: [
      chk('metadata_enabled', t('Download plot, cast, posters and episode titles from the internet')),
      h('h3', {}, t('What is downloaded')),
      chk('meta_cast', t('Cast and crew'), t('Actors with their roles and photos, directors, writers and producers.')),
      sel('cast_photos_limit', t('Actor photos per movie or show'), [[0, t('None')], [10, '10'], [20, '20'], [40, '40'], [100, '100']], t('The cast list itself is kept; only this many photos are saved on the server.')),
      chk('meta_person_details', t('Details about people'), t('Biography, birth, more photos and the filmography on an actor’s page. Needs a TMDB key; loaded when the page is opened.')),
      chk('meta_artwork', t('Posters and backgrounds'), t('Pictures of movies, shows and seasons. Off: only pictures from your folders are used.')),
      chk('local_pictures', t('Pictures from your folders'), t('Posters, backgrounds (fanart.jpg), logos (clearlogo.png), season posters (season01-poster.jpg) and episode pictures (…-thumb.jpg) next to the videos, as tinyMediaManager or Kodi leave them. Read at every scan.')),
      chk('local_pictures_first', t('Pictures from your folders before online ones'), t('Off: a picture downloaded online replaces the one from the folder. Pictures chosen by hand always stay.')),
      chk('nfo_read', t('Read .nfo files'), t('Details in .nfo files next to the videos (movie.nfo, tvshow.nfo or one named like the video, as Kodi, Jellyfin or tinyMediaManager write them) come before the online ones, and their IMDb, TMDB or TheTVDB id decides the match.')),
      chk('nfo_write', t('Write .nfo files'), t('After every lookup and every edit the details are written next to the videos, so Kodi or a new installation finds them. Where the media folder is read-only they go into the server’s data folder (nfo). .nfo files of other programs are never written over.')),
      formRow('', h('button', { class: 'small', onclick: async () => {
        try { await api('POST', '/api/nfo/write'); toast(t('Writing .nfo files — progress is shown at the top'), 5000); pollActivity(); } catch (e) { toast(e.message, 6000); }
      } }, t('Write .nfo files now')), t('Writes them for every movie and show with their episodes, also while writing is off.')),
      h('details', { open: tab === 'search' || !!(s.pictures_dir || s.nfo_dir), style: 'margin:10px 0' }, h('summary', { class: 'dim', style: 'cursor:pointer' }, t('Advanced')),
        inp('pictures_dir', t('Folder for pictures'), 'text', t('Only for pictures of your own (from tinyMediaManager or Kodi, for example) that do not lie next to the videos; they are only read. What Lichtspiel downloads is always in its data folder. Empty = next to the videos. Otherwise the folders of the videos are mirrored below it, and pictures there come first.')),
        inp('nfo_dir', t('Folder for .nfo files'), 'text', t('Empty = next to the videos, or in the server’s data folder (nfo) where the media folder is read-only. Otherwise the folders of the videos are mirrored below it (/media/Movies/Heat → this folder/media/Movies/Heat): .nfo files are written there and looked for there first. Kodi and Jellyfin only find them next to the videos.'))),
      chk('meta_episodes', t('Seasons and episodes'), t('Episode names, plots, air dates and stills.')),
      chk('meta_ratings', t('Ratings'), t('Scores from the online source (IMDb ratings from the ratings file are set below).')),
      chk('music_details', t('Music details online'), t('Artist pictures and biographies, album covers, release dates and kinds from MusicBrainz, the Cover Art Archive and Wikipedia. Covers in the album folders stay.')),
      sel('metadata_language', t('Language of titles, plots and episode names'), r.languages.map(l => [l.code, l.name]), t('Used by every library that is set to "Same as server" on the Libraries page (each library can have its own). Changing it downloads the details again in the background — watch the progress at the top of the page. Show episode names are only translated with a TMDB key.')),
      chk('imdb_ratings_file', t('Show IMDb ratings from IMDb’s ratings file'), t('Downloads IMDb’s free ratings list (about 9 MB) once a week. Rotten Tomatoes and Metacritic scores come from Wikidata; the TMDB score needs a TMDB key.')),
      formRow('', h('button', { class: 'small', onclick: async () => {
        try { await api('POST', '/api/imdb-ratings/refresh'); toast(t('Downloading IMDb ratings — progress is shown at the top'), 5000); pollActivity(); } catch (e) { toast(e.message, 6000); }
      } }, t('Update IMDb ratings now')), t('Downloads the ratings file again right away and updates every movie and show that has an IMDb id.')),
      inp('tmdb_api_key', t('TMDB API key (optional)'), 'text', t('Without a key, movies come from Wikipedia/Wikidata and TV shows from TVmaze. A free key from themoviedb.org gives better matches, cast photos and translated plots.')),
      inp('omdb_api_key', t('OMDb API key for IMDb plots (optional)'), 'text', t('With a free key from omdbapi.com, movie and show plots are taken from IMDb (in English) instead of Wikipedia. Press Refresh details on a movie, or change the language, to load them for movies you already have.')),
    ],
    extras: [
      chk('trailers_online', t('Show online trailers'), t('Trailers and other videos from TMDB or Wikidata, played from YouTube. Nothing is downloaded.')),
      chk('trailers_english', t('Also look for English trailers'), t('When there is none in the library language. Applies to titles when their details are loaded again.')),
      chk('trailers_red_band', t('Allow red band trailers'), t('Trailers marked for adults only. Applies to titles when their details are loaded again.')),
      sel('preroll_mode', t('Pre-roll: which to play'), [['random', t('One, picked at random')], ['all', t('All of them, in the order listed')], ['first', t('Always the first')]], t('Used when several pre-roll videos are listed below. Pre-roll videos are not the online trailers: those appear on the movie’s page.')),
      formRow(t('Pre-roll videos'), (f.preroll_paths = h('textarea', { rows: 4, style: 'width:100%;max-width:520px', placeholder: 'D:\\Videos\\intro.mp4' }, s.preroll_paths)),
        t('Played before every movie. One path per line (or separated by semicolons). MP4 or WebM files that the browser plays directly work best; the video can be skipped.'), true),
    ],
    tasks: [
      sel('maintenance_start_hour', t('Maintenance starts at'), hours, t('Scheduled tasks only start between these two times (your local time).')),
      sel('maintenance_end_hour', t('Maintenance ends at'), hours),
      sel('credits_markers_behaviour', t('Generate credits video markers'), r.credits_marker_choices.map(c => [c.value, t(c.label)]), t('Detects movie and episode end credits: from chapters named "Credits" in the file, otherwise by looking at the end of the video. Can also be switched off per library; the Libraries page has a "Detect credits" button to run it now.')),
      sel('intro_markers_behaviour', t('Generate intro video markers'), r.credits_marker_choices.map(c => [c.value, t(c.label)]), t('Detects show intros, showing the "Skip intro" button in the player: the first 10 minutes of sound of every episode in a season are compared, and the part most episodes share is the intro. Can also be switched off per TV library; the Libraries page has a "Detect intros" button to run it now. Needs ffmpeg.')),
      chk('credits_from_picture', t('Look at the picture to find credits'), t('When a file has no "Credits" chapter, the last part of the video is checked for the typical credits look (dark screen with text). Needs ffmpeg.')),
      sel('loudness_behaviour', t('Measure the loudness of videos'), r.credits_marker_choices.map(c => [c.value, t(c.label)]), t('For “Level the volume”. 5 videos per minute inside the maintenance window until all are measured; when media is added, new videos also right away. Needs ffmpeg.')),
      sel('subtitle_sync_behaviour', t('Synchronize subtitle files with the sound'), r.credits_marker_choices.map(c => [c.value, t(c.label)]), t('Listens to the sound of a video once and moves the lines of each subtitle file next to it onto the speech, also when the file was made for another frame rate. Only moves a file when it is sure, never one whose timing was set by hand. One video per minute inside the maintenance window; when media is added, those of new videos also right away. Files a plugin downloads are always done right away. Needs ffmpeg.')),
      sel('thumbnails_behaviour', t('Create preview pictures'), r.credits_marker_choices.map(c => [c.value, t(c.label)]), t('Makes the pictures on the seek bar and the chapter pictures ahead of time, 2 videos per minute inside the maintenance window; when media is added, new videos also right away. Needs ffmpeg.')),
      chk('backup_enabled', t('Back up the library file every 3 days'), t('Back up now and restore a backup: Maintenance.')),
      inp('backup_dir', t('Backup folder'), 'text', t('Empty = the “backups” folder in the data folder.')),
      inp('backups_keep', t('Backups to keep'), 'number'),
      inp('db_cache_mb', t('Database cache (MB)'), 'number', t('Memory the library file may keep ready. More makes big libraries faster. Applies right away.')),
      chk('optimize_weekly', t('Optimize the library file every week')),
      chk('cleanup_weekly', t('Remove old cache files and leftover conversions every week')),
      chk('deep_analysis', t('Run deep analysis'), t('The bitrate of a file is only its average. Deep analysis reads the whole file to find out how fast a connection really has to be for it to play without stopping, also in its busiest scenes; with a speed limit, this decides whether a video is sent as it is or converted. One video at a time inside the maintenance window, and it reads every file completely, so disks stay busy for a long time. Needs ffprobe.')),
      chk('theme_from_intros', t('Theme music from show intros'), t('Cuts the intro of one episode per show once, 3 shows per minute inside the maintenance window, and plays it as the show’s theme music. Needs found intros; a theme.mp3 in the show’s folder comes first. Needs ffmpeg.')),
      chk('refresh_metadata', t('Read all libraries again regularly'), t('Finds what the folder watching missed. Only new and changed files are read. Starts inside the maintenance window.')),
      sel('refresh_metadata_days', t('How often the libraries are read again'), days(1, 3, 7, 14, 30)),
      chk('refresh_details', t('Download the online details of movies and shows again'), t('Ratings, plot, pictures (also the logo) and new episodes stay up to date. Once a night inside the maintenance window, the titles waiting longest first; one that could not be loaded goes to the back. What was changed or chosen by hand stays.')),
      sel('refresh_details_new_days', t('New titles and running shows again'), days(1, 3, 7, 14, 30), t('New: out in the last year.')),
      sel('refresh_details_old_days', t('All other titles again'), days(30, 60, 90, 180, 365)),
      sel('refresh_details_max', t('At most per night'), [50, 100, 200, 500, 1000].map(n => [n, t('{n} titles', { n })])),
    ],
    transcoder: [
      h('p', { class: tc.ffmpeg_found ? 'ok' : 'err' }, tc.ffmpeg_found ? t('ffmpeg found: {version}', { version: tc.ffmpeg_version }) : t('ffmpeg was not found. Install it (the Docker image includes it) or enter its path below; without it only browser-friendly files play.')),
      tc.hardware_encoders.length ? h('p', { class: 'dim' }, t('Hardware encoders in this ffmpeg: ') + tc.hardware_encoders.join(', ') + (tc.render_device ? ' · ' + t('/dev/dri/renderD128 present') : '')) : null,
      tc.hardware_encoders.length ? h('p', { class: (tc.hardware_working || []).length ? 'ok' : 'dim' }, (tc.hardware_working || []).length ? t('Working on this computer: ') + tc.hardware_working.join(', ') : t('None of them works on this computer, so the processor converts.')) : null,
      h('p', { class: 'dim' }, t('Converting with: ') + (tc.hw_in_use === 'none' ? t('the processor (software)') : tc.hw_in_use)),
      sel('transcoder_quality', t('Transcoder quality'), [['automatic', t('Automatic')], ['speed', t('Prefer higher speed encoding')], ['quality', t('Prefer higher quality encoding')], ['max', t('Make my CPU hurt')]], t('Applies to Intel Quick Sync and NVIDIA hardware encoding.')),
      chk('boost_dialogue', t('Lift dialogue when mixing surround sound down to stereo'), t('Voices stay clear when 5.1 or 7.1 sound is converted for browsers and phones, also in optimized versions and downloads made from now on. Takes effect with the next video you start.')),
      chk('transcoding_enabled', t('Allow video conversion'), t('Off: the server never converts video; only files the player can play as they are will play.')),
      inp('transcode_dir', t('Folder for live conversions'), 'text', t('Empty = the “transcode” folder in the data folder. Pick a fast disk.')),
      inp('downloads_dir', t('Folder for converted downloads'), 'text', t('Empty = the “downloads” folder in the data folder. Copies already made stay where they are.')),
      sel('hw_accel', t('Hardware acceleration'), [['auto', t('Automatic (use the graphics chip when it works)')], ['none', t('Off (software)')], ['vaapi', t('Intel/AMD VAAPI (most Synology Plus models)')], ['qsv', 'Intel Quick Sync'], ['nvenc', 'NVIDIA']]),
      (tc.devices || []).length
        ? sel('hw_device', t('Graphics device'), [['', t('Automatic (the first one)')], ...tc.devices.map(d => [d.value, (d.backend === 'nvenc' ? 'NVIDIA ' : 'VAAPI ') + d.name]), ...(s.hw_device && !tc.devices.some(d => d.value === s.hw_device) ? [[s.hw_device, s.hw_device]] : [])], t('Found on this computer. Pick one if you have more than one graphics chip.'))
        : inp('hw_device', t('Graphics device'), 'text', t('Empty = the first one. VAAPI: the device file, such as /dev/dri/renderD129. NVIDIA: the card number, such as 1.')),
      chk('hdr_tone_mapping', t('Convert HDR video to normal colours'), t('When HDR video has to be converted for a browser it is tone mapped to normal (SDR) colours, else it looks grey and washed out. Costs processor time. Needs an ffmpeg with the zscale and tonemap filters.')),
      chk('hw_constant_quality', t('Graphics chip: convert by quality instead of bitrate'), t('Off: the graphics chip gets a fixed bitrate (safe on every model). On: it gets a quality number from 15 (best) to 25, like the software encoder does. Try it if hardware-converted video looks blocky.')),
      sel('h264_preset', t('Software encoder speed (x264 preset)'), r.h264_presets.map(p => [p, p])),
      inp('h264_minimum_crf', t('Best allowed x264 quality (minimum CRF)'), 'number', t('Lower = better picture and bigger stream. The quality the player asks for is mapped between this and 24.')),
      inp('max_transcodes', t('Maximum simultaneous video transcodes (0 = no limit)'), 'number'),
      inp('max_gpu_transcodes', t('Maximum simultaneous video transcodes with the graphics chip (0 = no limit)'), 'number'),
      inp('max_cpu_transcodes', t('Maximum simultaneous video transcodes with the processor (0 = no limit)'), 'number'),
      inp('hls_segment_seconds', t('HLS segment length (seconds)'), 'number'), inp('segmented_transcoder_timeout_seconds', t('Segmented transcoder timeout (seconds)'), 'number'),
      inp('ffmpeg', t('ffmpeg program')), inp('ffprobe', t('ffprobe program')),
      h('h3', {}, t('Transcode helper')),
      !tc.helper ? h('p', { class: 'dim' }, t('No transcode helper is set: this server converts.'))
        : tc.helper.ok ? [h('p', { class: 'ok' }, t('Transcode helper {address}: reachable, converting with {hw}', { address: tc.helper.address, hw: tc.helper.hw === 'none' ? t('the processor (software)') : tc.helper.hw })),
          h('p', { class: 'dim' }, tc.helper.ffmpeg_version || ''),
          tc.helper.same_version ? null : h('p', { class: 'err' }, t('The helper runs another version of Lichtspiel ({version}); update it, so both make the same command lines.', { version: tc.helper.version || '?' }))]
        : h('p', { class: 'err' }, t('Transcode helper {address}: {error}. This server converts until it is back.', { address: tc.helper.address, error: tc.helper.error })),
      inp('transcode_helper', t('Transcode helper (address)'), 'text', t('Another computer that converts video for playback with its graphics chip, so this server does not have to: start “lichtspiel --transcode-helper --helper-secret …” there and enter its address, e.g. http://192.168.1.50:8486. Empty = this server converts; when the helper can’t be reached, this server converts too.')),
      inp('transcode_helper_secret', t('Transcode helper (secret)'), 'password', t('The secret given to the helper with --helper-secret (at least 8 characters).')),
      inp('transcode_helper_source', t('Address of this server for the helper'), 'text', t('Where the helper reads the videos from, e.g. http://192.168.1.10:8484. Empty = found by itself. Set it when the helper can’t reach this server that way (Docker with another port, a proxy).')),
    ],
  };
  // Without ffmpeg these do nothing: they are switched off and say why.
  if (!tc.ffmpeg_found) for (const k of ['credits_from_picture', 'loudness_behaviour', 'deep_analysis', 'thumbnails_behaviour', 'theme_from_intros', 'subtitle_sync_behaviour', 'boost_dialogue', 'transcoder_quality', 'hw_accel', 'hw_device', 'hw_constant_quality', 'hdr_tone_mapping', 'h264_preset', 'h264_minimum_crf',
    'max_transcodes', 'max_gpu_transcodes', 'max_cpu_transcodes', 'hls_segment_seconds', 'segmented_transcoder_timeout_seconds']) {
    const el = f[k]; if (!el) continue;
    el.disabled = true; el.title = t('Needs ffmpeg');
    const row = el.closest('.field'); if (row) row.style.opacity = '.5';
  }
  const saveSettings = async () => {
    const body = { utc_offset_minutes: -new Date().getTimezoneOffset() }; // on every save, so a change of clocks is picked up
    for (const [k, el] of Object.entries(f)) body[k] = typeof s[k] === 'boolean' ? el.checked : typeof s[k] === 'number' ? Number(el.value) : el.value;
    try {
      const x = await api('PUT', '/api/settings', body);
      S.status = null; // asked again by boot(): "Forgot password" on the sign-in page follows the mail server
      toast([t('Saved'), x.refetching ? t('details for {n} movies and shows are being downloaded again in the new language', { n: x.refetching }) : '', x.restart_needed ? t(x.restart_needed) : ''].filter(Boolean).join(' · '), 6000);
      boot();
    } catch (e) { toast(e.message, 5000); }
  };
  const titles = { general: 'Server', network: 'Network settings', library: 'Library settings', metadata: 'Movie and show details', transcoder: 'Transcoder', tasks: 'Scheduled tasks', extras: 'Extras' };
  const saveBar = h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: saveSettings }, t('Save settings')));
  if (tab === 'search') {
    const q = (new URLSearchParams(qs || '').get('q') || '').trim().toLowerCase();
    const found = Object.keys(panels).map(k => [k, (panels[k] || []).filter(el => el && el.textContent && q && el.textContent.toLowerCase().includes(q))]).filter(([, rows]) => rows.length);
    // Plugins too, by name, id and description: they live on pages of their own (Manage → Plugins, their panel).
    /** @type {any[]} */
    let plugins = [];
    try { plugins = q ? (await GET('/api/plugins')).plugins.filter(p => [p.name, p.id, p.description].some(s => (s || '').toLowerCase().includes(q))) : []; } catch (e) { /* only the settings then */ }
    const pluginHits = plugins.length ? h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, h('a', { href: '#/plugins' }, t('Plugins'))),
      plugins.map(p => h('div', { style: 'margin:10px 0' },
        h('div', { style: 'display:flex;gap:12px;align-items:center;flex-wrap:wrap' }, h('b', {}, p.name), h('span', { class: p.enabled ? 'ok' : 'dim' }, p.enabled ? t('on') : t('off')),
          h('a', { href: '#/plugins' }, t('Plugin settings')),
          p.enabled && p.user_panel && p.placement !== 'settings' ? h('a', { href: '#/plugin/' + p.id }, t('Open its page')) : null,
          p.enabled && p.user_panel && p.placement !== 'sidebar' ? h('a', { href: '#/settings/account' }, t('Settings → Account')) : null),
        p.description ? h('div', { class: 'dim' }, p.description) : null))) : null;
    return set(h('h1', {}, t('Settings')), nav(tab),
      found.length ? found.map(([k, rows]) => h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, h('a', { href: '#/settings/' + k }, t(titles[k]))), rows)) : null,
      pluginHits,
      found.length || pluginHits ? null : h('div', { class: 'empty' }, t('No setting matches “{q}”.', { q })),
      found.length ? saveBar : null);
  }
  set(h('h1', {}, t('Settings')), nav(tab),
    h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t(titles[tab])), panels[tab]),
    saveBar,
    tab === 'general' ? h('p', { class: 'dim' }, t('Data folder on the server: '), h('code', {}, r.data_dir)) : null);
}

// ---------- API page
async function apiPage() {
  markNav('api');
  const d = await GET('/api/docs');
  const shown = h('code', {}, '••••••••');
  const search = h('input', { type: 'search', placeholder: t('Find an address…'), style: 'width:260px' });
  const groups = d.groups.map(g => {
    const rows = g.routes.map(r => {
      const tr = h('tr', {}, h('td', { style: 'width:70px' }, h('code', { class: 'm-' + r.method.toLowerCase() }, r.method)), h('td', { style: 'width:36%' }, h('code', {}, r.path)), h('td', { class: 'dim' }, r.description));
      tr.dataset.text = (r.method + ' ' + r.path + ' ' + r.description).toLowerCase();
      return tr;
    });
    const box = h('details', { class: 'panel apigroup', id: 'g-' + g.name.replace(/\W+/g, '-') },
      h('summary', {}, h('b', {}, g.name), h('span', { class: 'dim' }, ` · ${g.routes.length}`)),
      h('table', {}, rows));
    return { box, rows };
  });
  search.oninput = () => {
    const q = search.value.trim().toLowerCase();
    for (const g of groups) {
      let n = 0;
      for (const r of g.rows) { const hit = !q || r.dataset.text.includes(q); r.style.display = hit ? '' : 'none'; n += hit; }
      g.box.style.display = n ? '' : 'none';
      if (q) g.box.open = true;
    }
  };
  const tokens = h('div', {});
  const loadTokens = async () => {
    const tk = await GET('/api/tokens');
    tokens.replaceChildren(h('table', {}, tk.tokens.map(k => h('tr', {},
      h('td', {}, h('code', {}, k.id)), h('td', {}, h('span', {}, k.device || t('Web app'), k.current ? h('span', { class: 'badge' }, t('this device')) : '')),
      h('td', { class: 'dim' }, fmtDateTime(k.created_at)),
      h('td', {}, k.current ? '' : h('button', { class: 'small', onclick: async () => { if (!(await sure(t('Revoke this token? The device using it is signed out.'), { ok: t('Revoke'), danger: true }))) return; await api('DELETE', '/api/tokens/' + k.id); toast(t('Token revoked')); loadTokens(); } }, t('Revoke')))))));
  };
  const rotate = async all => {
    if (!await sure(all ? t('Make a new token and sign out every other device and script?') : t('Make a new token? Scripts using the old one stop working.'))) return;
    const r = await api('POST', '/api/tokens/rotate', { all });
    S.token = r.token; saveToken(r.token); shown.textContent = '••••••••'; TK = {}; ticket().catch(() => {});
    toast(all ? t('New token made; {n} other sign-in(s) ended', { n: r.revoked - 1 }) : t('New token made; the old one no longer works'));
    loadTokens();
  };
  set(h('h1', {}, t('API')),
    h('p', {}, t('Everything this app does goes through this JSON API, so other apps and scripts can do the same. '), d.auth, '.'),
    h('div', { class: 'panel' }, t('Your token: '), shown, ' ',
      h('button', { class: 'small', onclick: () => { shown.textContent = S.token; } }, t('Show')), ' ',
      h('button', { class: 'small', onclick: () => rotate(false) }, t('Rotate token')), ' ',
      h('button', { class: 'small', onclick: () => rotate(true) }, t('Rotate and sign out everywhere else')), ' ',
      h('button', { class: 'small', onclick: async () => { const n = await ask(t('Name for the new token (e.g. "backup script")')); if (n === null) return; const r = await api('POST', '/api/tokens', { device: n }); await ask(t('Copy the new token now; it is not shown again:'), { value: r.token, ok: t('Done') }); loadTokens(); } }, t('New token for a script')),
      h('p', { class: 'dim' }, t('Example: '), h('code', {}, `curl -H "X-Token: <token>" ${location.origin}/library/sections`)),
      tokens),
    h('div', { class: 'panel' }, h('b', {}, t('Filters')), h('p', { class: 'dim' }, t('Browsing, playlist contents and smart playlists share the same fields: '), S.filters.fields.map((f, i) => [i ? ' ' : '', h('code', {}, f.field)]), t('. In addresses: '), Object.entries(S.filters.url_shortcuts).map(([k, v]) => [h('code', {}, k), ` ${v}; `]))),
    h('div', { style: 'display:flex;gap:8px;flex-wrap:wrap;align-items:center;margin:10px 0' }, search,
      h('button', { class: 'small', onclick: () => groups.forEach(g => g.box.open = true) }, t('Open all')),
      h('button', { class: 'small', onclick: () => groups.forEach(g => g.box.open = false) }, t('Close all'))),
    groups.map(g => g.box));
  loadTokens();
}

// ---------- an actor and everything they are in
// The photos of a person, large on the page: click or Esc closes, the arrow keys (or the sides) go to the next.
function photoViewer(photos, at) {
  const img = h('img', { alt: '', referrerpolicy: 'no-referrer', style: 'max-width:92vw;max-height:92vh;border-radius:6px;box-shadow:0 8px 40px #000a' });
  const box = h('div', { style: 'position:fixed;inset:0;z-index:60;background:rgba(0,0,0,.88);display:flex;align-items:center;justify-content:center;cursor:zoom-out' }, img);
  const show = n => { at = (n + photos.length) % photos.length; img.src = photos[at].full; };
  const close = () => { box.remove(); document.removeEventListener('keydown', key, true); };
  const key = e => {
    if (e.key === 'Escape') close();
    else if (e.key === 'ArrowRight') show(at + 1);
    else if (e.key === 'ArrowLeft') show(at - 1);
    else return;
    e.preventDefault(); e.stopImmediatePropagation();
  };
  box.addEventListener('click', e => { if (e.target === img && photos.length > 1) show(at + 1); else close(); });
  document.addEventListener('keydown', key, true);
  show(at);
  document.body.append(box);
}

async function personPage(key, qs) {
  markNav('');
  const name = new URLSearchParams(qs || '').get('name') || '';
  const r = await GET(`/library/people/${encodeURIComponent(key)}?name=${encodeURIComponent(name)}`);
  const initials = () => h('div', { class: 'initials', style: 'width:160px;height:220px;font-size:42px' }, (r.name || '?').split(' ').map(w => w[0]).slice(0, 2).join(''));
  const src = r.thumb ? withTok(r.thumb) : r.photo;
  const pic = src ? h('img', { src, alt: '', referrerpolicy: 'no-referrer', style: 'width:160px;height:220px;object-fit:cover;border-radius:8px', onerror: e => e.target.replaceWith(initials()) }) : initials();
  const facts = h('div', { class: 'dim', style: 'margin:6px 0' });
  const bio = h('p', { style: 'max-width:760px;white-space:pre-line' });
  const more = h('div', {});
  const head = h('div', { class: 'detail', style: 'margin-bottom:24px' }, h('div', {}, pic),
    h('div', { class: 'info' }, h('h1', {}, r.name || t('Unknown')), h('p', { class: 'dim' }, r.size === 1 ? t('In 1 movie or show in your libraries') : t('In {n} movies and shows in your libraries', { n: r.size })), facts, bio));
  set(head,
    r.Metadata.length ? h('div', { class: 'grid' }, r.Metadata.map(it => h('div', {}, posterCard(it), it.role ? h('div', { class: 'dim', style: 'font-size:12px;margin-top:2px' }, t('as {role}', { role: it.role })) : null)))
      : h('div', { class: 'empty' }, t('Nothing in your libraries.')),
    more);
  // From TMDB: biography, birth, more photos and the whole filmography (with what you have).
  const load = async refresh => {
    let d;
    try { d = await GET(`/library/people/${encodeURIComponent(key)}/details?name=${encodeURIComponent(r.name || name)}${refresh ? '&refresh=1' : ''}`); }
    catch (e) { more.replaceChildren(h('p', { class: 'dim' }, e.message)); return; }
    const day = s => s ? new Date(s + 'T00:00').toLocaleDateString(I18N.lang || undefined, { dateStyle: 'long' }) : '';
    const age = d.birthday ? Math.floor(((d.deathday ? new Date(d.deathday) : new Date()).getTime() - new Date(d.birthday).getTime()) / 31557600000) : null;
    facts.replaceChildren(...[
      d.birthday ? t('Born {date}', { date: day(d.birthday) }) + (age != null && !d.deathday ? ` (${age})` : '') : '',
      d.deathday ? t('Died {date}', { date: day(d.deathday) }) + (age != null ? ` (${age})` : '') : '',
      d.place_of_birth || '',
    ].filter(Boolean).map(x => h('div', {}, x)));
    bio.textContent = d.biography || '';
    const mine = d.credits.filter(c => c.item), others = d.credits.filter(c => !c.item);
    // A title you don't have opens on TMDB, IMDb (a search: the credits carry no IMDb id) or Letterboxd (movies only).
    const away = c => {
      const links = [['TMDB', `https://www.themoviedb.org/${c.type === 'show' ? 'tv' : 'movie'}/${c.tmdb_id}`],
        ['IMDb', `https://www.imdb.com/find/?s=tt&q=${encodeURIComponent([c.title, c.year].filter(Boolean).join(' '))}`],
        ...(c.type === 'show' ? [] : [['Letterboxd', `https://letterboxd.com/tmdb/${c.tmdb_id}/`]])];
      const m = modal([c.title, c.year].filter(Boolean).join(' · '), [h('p', { class: 'dim' }, t('Not in your libraries')),
        h('div', { class: 'actions', style: 'justify-content:flex-start' }, ...links.map(([l, u]) => h('a', { class: 'btn', href: u, target: '_blank', rel: 'noreferrer', onclick: () => m.remove() }, l + ' ↗')))]);
    };
    const card = c => c.item
      ? h('div', {}, posterCard(c.item), c.role ? h('div', { class: 'dim', style: 'font-size:12px;margin-top:2px' }, c.role) : null)
      : h('div', { class: 'card', style: 'opacity:.55;cursor:pointer', title: t('Not in your libraries'), role: 'button', tabindex: 0, onclick: () => away(c), onkeydown: e => { if (e.key === 'Enter') away(c); } },
          h('div', { class: 'poster' }, c.poster ? h('img', { src: c.poster, loading: 'lazy', alt: '', referrerpolicy: 'no-referrer' }) : null),
          h('div', { class: 't', title: c.title }, c.title), h('div', { class: 's' }, [c.year, c.role].filter(Boolean).join(' · ')));
    const row = c => {
      const img = c.item ? withTok(c.item.thumb) : c.poster;
      const title = c.item ? h('a', { href: '#/item/' + c.item.id }, h('b', {}, c.title)) : h('a', { href: '#', onclick: e => { e.preventDefault(); away(c); } }, h('b', {}, c.title));
      return h('div', { class: 'li', style: c.item ? '' : 'opacity:.6' },
        img ? h('img', { src: img, loading: 'lazy', alt: '', referrerpolicy: 'no-referrer' }) : h('div', { style: 'width:44px;height:66px' }),
        h('div', { class: 'grow' }, title, h('div', { class: 'dim' }, [c.year, c.type === 'show' ? t('TV show') : t('Movie'), c.role].filter(Boolean).join(' · '))),
        h('span', { class: 'dim' }, c.item ? t('In your libraries') : t('Not in your libraries')));
    };
    const all = [...mine, ...others];
    const filmo = h('div', {});
    const drawFilmo = () => {
      const list = store.get('filmoView', 'grid') === 'list';
      filmo.className = list ? 'list' : 'grid';
      filmo.replaceChildren(...all.map(list ? row : card));
    };
    const viewSwitch = () => h('p', {}, ['grid', 'list'].map(v => h('button', { class: 'small', style: 'margin-right:6px', onclick: () => { store.set('filmoView', v); drawFilmo(); } }, v === 'list' ? t('List') : t('Grid'))));
    drawFilmo();
    more.replaceChildren(...[
      d.photos.length > 1 ? [h('h2', {}, t('Photos')), scroller('row', d.photos.map((p, i) => h('a', { href: p.full, onclick: e => { e.preventDefault(); photoViewer(d.photos, i); } }, h('img', { src: p.url, loading: 'lazy', alt: '', referrerpolicy: 'no-referrer', style: 'height:200px;border-radius:6px;display:block' }))))] : null,
      d.credits.length ? [h('h2', {}, t('Filmography') + ` (${mine.length}/${d.credits.length} ${t('in your libraries')})`), viewSwitch(), filmo] : null,
      h('p', {}, h('button', { class: 'small', onclick: () => load(true) }, t('Reload details')), d.imdb_id ? [' ', h('a', { href: `https://www.imdb.com/name/${d.imdb_id}/`, target: '_blank', rel: 'noreferrer' }, 'IMDb')] : null)].flat().filter(Boolean));
  };
  load(false);
}

// ---------- the "…" menu on posters and on a movie's page
// The item menu: watch together, share, queue, add to …, watched,
// and for the owner refresh, analyze, fix match, optimize, access; then
// download, play history, report a problem and media info.
const PLAYABLE = ['movie', 'episode', 'video', 'clip', 'track'];
const isPlayable = it => PLAYABLE.includes(it.type);
// The whole item (lists leave out the streams and the online details).
const fullItem = async it => (it.Media && it.Media[0].streams) || it._full ? it : Object.assign(meta(await GET('/library/metadata/' + it.id))[0], { _full: true });
// Episodes of a show or season, or the video itself.
const leavesOf = async it => isPlayable(it) ? [it] : meta(await GET(`/library/metadata/${it.id}/allLeaves`));

function closeMenus() { document.querySelectorAll('.menu').forEach(m => m.remove()); }
// (Not for the mouse events a phone sends after a finger held on a poster: that just opened its menu.)
document.addEventListener('mousedown', e => { const c = e.target.closest('a.card'); if (!e.target.closest('.menu') && !(c && c._held)) closeMenus(); }, true);
window.addEventListener('hashchange', closeMenus);
window.addEventListener('resize', closeMenus);
document.addEventListener('keydown', e => { if (e.key === 'Escape' && document.querySelector('.menu')) { e.stopImmediatePropagation(); closeMenus(); } }, true);

// A list of entries next to `anchor`. Entries: {label, run, sub: async () => entries, danger, checked, hint}
// or '-' (a line). checked (true/false) gives the menu a column of ticks; hint is shown dim on the right (a count).
// align 'left': the menu starts at the button's left edge (default: ends at its right edge).
function openMenu(anchor, entries, parent, align) {
  if (!parent) closeMenus();
  const box = h('div', { class: 'menu', role: 'menu' });
  let subOpen = null;
  const closeSub = () => { if (subOpen) { subOpen._from.classList.remove('sub-open'); subOpen.remove(); subOpen = null; } };
  const list = entries.filter(Boolean);
  if (list.some(e => e !== '-' && e.checked !== undefined)) box.classList.add('ticks');
  for (const e of list) {
    if (e === '-') { if (box.lastChild && !box.lastChild.classList.contains('sep')) box.append(h('div', { class: 'sep' })); continue; }
    // A group's small heading (or, with name: true, who is signed in); not a row to choose.
    if (e.heading) { box.append(h('div', { class: e.name ? 'mh nm' : 'mh', role: 'presentation' }, e.heading)); continue; }
    const row = h('button', { class: 'mi' + (e.sub ? ' has-sub' : '') + (e.danger ? ' danger' : '') + (e.checked ? ' on' : ''), role: e.checked !== undefined ? 'menuitemcheckbox' : 'menuitem', 'aria-checked': e.checked === undefined ? null : String(!!e.checked), disabled: e.disabled },
      h('span', { class: 'tick', 'aria-hidden': 'true' }), h('span', { class: 'lbl' }, e.label), e.hint != null ? h('span', { class: 'hint' }, e.hint) : null, e.sub ? h('span', { class: 'arrow', 'aria-hidden': 'true' }) : null);
    const openSub = async () => {
      if (subOpen && subOpen._from === row) return;
      closeSub();
      let kids;
      try { kids = await e.sub(); } catch (x) { return toast(x.message, 6000); }
      if (!box.isConnected) return;
      subOpen = openMenu(row, kids, box); subOpen._from = row; row.classList.add('sub-open');
    };
    if (e.sub) { row.onmouseenter = openSub; row.onclick = openSub; }
    else {
      row.onmouseenter = closeSub;
      row.onclick = async () => { closeMenus(); try { await e.run(); } catch (x) { toast(x.message, 6000); } };
    }
    box.append(row);
  }
  if (box.lastChild && box.lastChild.classList.contains('sep')) box.lastChild.remove();
  document.body.append(box);
  // Below the button (a submenu: beside its row), kept inside the window.
  const r = anchor.getBoundingClientRect(), w = box.offsetWidth, ht = box.offsetHeight;
  let x = parent ? r.right + 2 : align === 'left' ? r.left : r.right - w, y = parent ? r.top - 6 : r.bottom + 4;
  if (parent && x + w > innerWidth - 8) x = r.left - w - 2;
  // Too tall for below the button: above it if it fits there, else below and scrolling.
  if (!parent && y + ht > innerHeight - 8) {
    if (r.top - ht - 4 >= 8) y = r.top - ht - 4;
    else if (innerHeight - y - 8 >= 200) box.style.maxHeight = (innerHeight - y - 8) + 'px';
    else y = 8;
  }
  if (parent && y + ht > innerHeight - 8) y = Math.max(8, innerHeight - ht - 8);
  box.style.left = Math.max(8, Math.min(x, innerWidth - w - 8)) + 'px';
  box.style.top = y + 'px';
  if (!parent) { const first = box.querySelector('.mi:not([disabled])'); if (first) first.focus({ preventScroll: true }); }
  return box;
}
// Arrow keys move through a menu.
document.addEventListener('keydown', e => {
  const m = document.activeElement && document.activeElement.closest('.menu');
  if (!m || !['ArrowDown', 'ArrowUp'].includes(e.key)) return;
  e.preventDefault();
  const rows = [...m.querySelectorAll('.mi:not([disabled])')], i = rows.indexOf(/** @type {HTMLElement} */ (document.activeElement));
  rows[(i + (e.key === 'ArrowDown' ? 1 : rows.length - 1)) % rows.length].focus();
});

// changed() runs after something on the item changed (watched, details …).
// opts.detail: opened on the item's own page, which keeps its admin tools in this menu.
function itemMenu(it, anchor, changed = () => {}, opts = {}) {
  const admin = S.me.admin;
  const watched = it.leafCount ? it.viewedLeafCount === it.leafCount : it.viewCount > 0;
  const matchable = it.type === 'movie' || it.type === 'show';
  const play = isPlayable(it);
  // Extras (trailers …) are left out: they belong to their movie.
  const deletable = S.me.can_delete && it.type !== 'clip' && !(it.extra || {}).extra_type;
  openMenu(anchor, [
    // A season's tab on its show's page: the season's own page.
    opts.openSeason ? { label: t('Open season'), run: () => { location.hash = '#/item/' + it.id; } } : null,
    opts.openSeason ? '-' : null,
    opts.play ? { label: t('Play'), run: opts.play } : null,
    opts.select ? { label: t('Select'), run: opts.select } : null,
    opts.play || opts.select ? '-' : null,
    { label: t('Watch together'), run: () => watchTogether(it) },
    { label: t('Share'), run: () => shareItem(it) },
    { label: t('Add to queue'), run: () => addToQueue(it) },
    opts.cont ? { label: t('Remove from Continue Watching'), run: async () => {
      await api('POST', '/api/continue/remove', { ids: [it.id] }); if (opts.removed) opts.removed(); toast(t('Removed from Continue Watching'));
    } } : null,
    it.type === 'clip' ? null : { label: it.watchlist ? t('Remove from watchlist') : t('Add to watchlist'), run: async () => { await toggleWatchlist(it); changed(); } },
    { label: t('Add to …'), run: () => addToDialog(it, changed) },
    { label: watched ? t('Mark as unwatched') : t('Mark as watched'), run: () => markWatched([it], !watched, changed) },
    // Started (part watched, some episodes seen): it can also go back to not watched at all.
    !watched && (it.viewOffset > 0 || it.viewedLeafCount > 0) ? { label: t('Mark as unwatched'), run: () => markWatched([it], false, changed) } : null,
    '-',
    admin ? { label: t('Refresh metadata'), run: async () => {
      toast(t('Downloading details…'));
      const r = await api('POST', `/library/metadata/${it.id}/refresh`); toast(t(r.message), 4000); changed();
    } } : null,
    admin ? { label: t('Analyze'), run: async () => { await api('POST', `/library/metadata/${it.id}/analyze`); toast(t('Analyzing — progress is shown at the top')); pollActivity(); } } : null,
    admin ? { label: t('Deep analysis'), run: async () => { await api('POST', `/library/metadata/${it.id}/deepanalyze`); toast(t('Analyzing — progress is shown at the top')); pollActivity(); } } : null,
    admin ? { label: t('Edit details'), run: async () => editItem(await fullItem(it)) } : null,
    admin && matchable ? { label: (it.extra || {}).metadata_source ? t('Fix match…') : t('Match…'), run: async () => fixMatch(await fullItem(it), changed) } : null,
    admin && matchable && (it.extra || {}).metadata_source ? { label: t('Unmatch'), run: async () => {
      if (!await sure(t('Remove the online details of "{title}"? It goes back to the file name and is not matched automatically again until you pick a match.', { title: it.title }), { ok: t('Unmatch'), danger: true })) return;
      const r = await api('DELETE', `/library/metadata/${it.id}/match`); toast(t(r.message), 4000); changed();
    } } : null,
    admin ? { label: t('Optimize…'), run: () => optimizeDialog(it) } : null,
    admin && it.type === 'show' ? { label: t('Cut theme music'), run: async () => {
      toast(t('Cutting the theme music…'));
      try { const r = await api('POST', `/library/metadata/${it.id}/theme`); toast(r.folder_theme ? t('Theme music cut. The theme file in the show’s folder is played instead: {path}', { path: r.folder_theme }) : t('Theme music cut'), r.folder_theme ? 8000 : 3000);
        // On the show's page: play what was just cut (or the folder's theme) at once.
        stopTheme(); THEME.id = null;
        if (location.hash.slice(1).split('?')[0] === `/item/${it.id}`) startTheme(String(it.id));
      } catch (e) { toast(t(e.message), 6000); }
    } } : null,
    admin && opts.detail && (it.Media || []).length > 1 ? { label: t('Split the merged versions'), run: async () => {
      const r = await api('POST', `/library/metadata/${it.id}/split`); toast(t('{n} versions are separate titles again', { n: r.split })); changed();
    } } : null,
    S.me.can_download && it.type !== 'clip' ? { label: t('Download…'), run: () => downloadDialog([it]) } : null,
    admin && it.librarySectionID ? { label: t('Grant access…'), run: () => grantAccess(it) } : null,
    '-',
    { label: t('View play history'), run: () => historyDialog(it) },
    { label: t('Report a problem'), run: () => reportDialog(it) },
    play ? { label: t('Media info'), run: () => mediaInfo(it) } : null,
    deletable ? '-' : null,
    deletable ? { label: t('Delete…'), danger: true, run: () => deleteItem(it) } : null,
  ]);
}

// ---------- deleting files from disk (for whoever may: the server setting and the person's right)
async function deleteItem(it) {
  const name = it.type === 'episode' && it.grandparentTitle ? `${it.grandparentTitle} · ${it.title}` : it.type === 'season' ? `${it.parentTitle || ''} · ${seasonTitle(it.title)}` : it.title;
  const n = isPlayable(it) ? 1 : (it.leafCount || (await leavesOf(it)).length);
  const also = it.sharedFile ? ' ' + t('The file holds episodes {a}–{b}; all of them go with it.', { a: it.sharedFile.first, b: it.sharedFile.last }) : '';
  const msg = isPlayable(it) ? t('Delete “{title}” from disk? The file is deleted for good; this cannot be undone.', { title: name }) + also
    : t('Delete all {n} episodes of “{title}” from disk? The files are deleted for good; this cannot be undone.', { n, title: name });
  if (!(await sureTyped(msg, it.type === 'episode' ? it.title : name))) return;
  const r = await api('DELETE', '/library/metadata/' + it.id);
  toast(t('{n} file(s) deleted', { n: r.deleted }), 4000);
  // Its own page (or that of a season or show it took along) no longer exists.
  const here = location.hash.match(/^#\/item\/(\d+)/);
  if (here && (Number(here[1]) === it.id || !(await GET('/library/metadata/' + here[1]).catch(() => null)))) location.hash = '#/section/' + it.librarySectionID;
  else render();
  reloadSections(false);
}

// "Add to …": playlists (and for the owner the collections of a movie or show).
// "Add to …": a search over the playlists and (for movies and shows, admins) the library's collections,
// so a long list is never drawn at once. Both lists load in parallel.
async function addToDialog(it, changed) {
  const canCol = S.me.admin && (it.type === 'movie' || it.type === 'show');
  const [pls, cols, full] = await Promise.all([
    GET('/playlists?kind=manual&owner=me&sort=title').then(meta),
    canCol ? GET(`/library/sections/${it.librarySectionID}/collections`).then(r => r.MediaContainer.Metadata.map(c => c.title)) : [],
    canCol ? fullItem(it) : null]);
  const mine = full ? ((full.extra || {}).collections || []) : [];
  const setCols = async (names, msg) => { await api('PUT', '/library/metadata/' + it.id, { collections: names }); toast(msg); changed(); };
  const rows = [
    ...pls.map(p => ({ name: p.title, kind: t('Playlist'), run: async () => { const r = await api('POST', `/playlists/${p.id}/items`, { ids: [it.id] }); toast(r.added ? t('Added to {name}', { name: p.title }) : t('Already in that playlist')); } })),
    ...cols.filter(c => !mine.includes(c)).map(c => ({ name: c, kind: t('Collection'), run: () => setCols([...mine, c], t('Added to {name}', { name: c })) }))];
  const q = h('input', { type: 'search', placeholder: t('Search'), style: 'width:100%' });
  const list = h('div', { class: 'list', style: 'max-height:50vh;overflow:auto;margin-top:10px' });
  const LIMIT = 40;
  const draw = () => {
    const w = q.value.trim().toLowerCase();
    const hit = rows.filter(r => !w || r.name.toLowerCase().includes(w));
    list.replaceChildren(...hit.slice(0, LIMIT).map(r => h('div', { class: 'li', style: 'cursor:pointer', onclick: async () => {
      try { await r.run(); box.remove(); } catch (e) { toast(e.message, 5000); }
    } }, h('div', { class: 'grow' }, r.name), h('span', { class: 'dim' }, r.kind))),
      hit.length > LIMIT ? h('div', { class: 'dim', style: 'padding:8px' }, t('{n} more — type to narrow down', { n: hit.length - LIMIT })) : '', // '' adds nothing; null would read "null"
      !hit.length ? h('div', { class: 'dim', style: 'padding:8px' }, t('Nothing found.')) : '');
  };
  q.oninput = draw;
  const newPl = async () => { const name = await ask(t('Name of the new playlist')); if (name) { await api('POST', '/playlists', { title: name, kind: 'manual', ids: [it.id] }); toast(t('Added to {name}', { name })); box.remove(); } };
  const newCol = async () => { const name = (await ask(t('Name of the new collection')) || '').trim(); if (name) { await setCols([...mine, name], t('Added to {name}', { name })); box.remove(); } };
  const box = modal(t('Add to …'), [q, list,
    h('div', { class: 'actions' }, h('button', { onclick: newPl }, t('New playlist…')), canCol ? h('button', { onclick: newCol }, t('New collection…')) : null, h('button', { onclick: () => box.remove() }, t('Close')))]);
  draw(); q.focus();
}

// A link to the item's page, for someone with an account here.
async function shareItem(it) {
  const url = location.origin + '/' + '#/item/' + it.id;
  const name = it.type === 'episode' && it.grandparentTitle ? `${it.grandparentTitle} · ${it.title}` : it.title;
  if (navigator.share && matchMedia('(pointer:coarse)').matches) { try { await navigator.share({ title: name, url }); return; } catch (e) { if (e.name === 'AbortError') return; } }
  copyBox(t('Share “{title}”', { title: name }), url, t('Anyone with an account on this server who may see this library can open it.'));
}
// Shows a link to copy (the clipboard needs https, so the text is selected as well).
// Copies the link in the field (selected, so Ctrl+C works where copying is not allowed).
async function copyLink(inp) {
  inp.select();
  let done = false;
  try { if (navigator.clipboard && isSecureContext) { await navigator.clipboard.writeText(inp.value); done = true; } } catch (e) { /* not allowed */ }
  if (!done) { try { done = document.execCommand('copy'); } catch (e) { /* old browser */ } }
  toast(done ? t('Link copied') : t('Press Ctrl+C to copy the link'));
}
function copyBox(title, url, note) {
  const inp = h('input', { value: url, readonly: true, style: 'width:100%', onclick: e => e.target.select() });
  const copy = () => copyLink(inp);
  const box = modal(title, [note ? h('p', { class: 'dim' }, note) : null, inp,
    h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: copy }, t('Copy link')), h('button', { onclick: () => box.remove() }, t('Close')))]);
  inp.select();
  return box;
}

// Several movies (or episodes) that are really one: the first stays, the others become its versions.
function mergeDialog(list, done) {
  let main = 0;
  const box = modal(t('Merge into one'), [
    h('p', { class: 'dim' }, t('The one you pick stays with its details. The others are left out of the lists and offered on its page as other versions to play. Taking them apart again is possible.')),
    list.map((x, i) => h('label', { class: 'row', style: 'display:flex;gap:8px;align-items:center;margin:6px 0' },
      h('input', { type: 'radio', name: 'mainitem', checked: i === 0, onchange: () => { main = i; } }),
      h('span', {}, `${x.title}${x.year ? ' (' + x.year + ')' : ''}${x.editionTitle ? ' · ' + x.editionTitle : ''}${x.Media && x.Media[0] && x.Media[0].height ? ' · ' + x.Media[0].height + 'p' : ''}`))),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: async () => {
        const ids = [list[main].id, ...list.filter((_, i) => i !== main).map(x => x.id)];
        try { const r = await api('POST', '/api/merge', { ids }); box.remove(); toast(t('{n} merged into one', { n: r.merged + 1 })); done(); } catch (e) { toast(e.message); }
      } }, t('Merge')),
      h('button', { onclick: () => box.remove() }, t('Cancel')))]);
}

// ---------- queue: plays after what is playing now (kept per browser)
const Q = { list: [] };
try { Q.list = JSON.parse(localStorage.getItem('queue') || '[]'); } catch (e) { Q.list = []; }
function saveQueue() { try { localStorage.setItem('queue', JSON.stringify(Q.list)); } catch (e) { /* private window */ } drawQueueChip(); }
async function addToQueue(it) {
  // (A file with several episodes once.)
  const list = (await leavesOf(it)).filter((x, i, all) => !x.sharedFile || all.findIndex(y => sameFile(x, y)) === i);
  if (!list.length) return toast(t('Nothing to add'));
  Q.list.push(...list.map(x => ({ id: x.id, type: x.type, title: x.title, grandparentTitle: x.grandparentTitle, parentIndex: x.parentIndex, index: x.index, thumb: x.thumb, duration: x.duration })));
  saveQueue();
  toast(list.length === 1 ? t('Added to the queue') : t('{n} episodes added to the queue', { n: list.length }));
}
const queueTitle = x => x.type === 'episode' ? `${x.grandparentTitle || ''} · ${t('S{n}', { n: x.parentIndex || 0 })}${t('E{n}', { n: x.index || 0 })} ${x.title}` : x.type === 'track' ? `${x.grandparentTitle || ''} · ${x.title}` : x.title;
function drawQueueChip() {
  let chip = $('#qchip');
  if (!chip) { chip = h('button', { id: 'qchip', class: 'small', onclick: queueDialog }); $('#top').insertBefore(chip, $('#who')); }
  chip.textContent = t('Queue ({n})', { n: Q.list.length });
  chip.style.display = Q.list.length && S.me ? '' : 'none';
}
function queueDialog() {
  const body = h('div', { class: 'list', style: 'max-height:55vh;overflow:auto' });
  const draw = () => {
    if (!Q.list.length) { box.remove(); return; }
    body.replaceChildren(...Q.list.map((x, i) => h('div', { class: 'li' },
      h('img', { src: withTok(x.thumb), loading: 'lazy', alt: '' }),
      h('div', { class: 'grow' }, h('b', {}, queueTitle(x)), h('div', { class: 'dim' }, fmtDur(x.duration))),
      i ? h('button', { class: 'small', title: t('Move up'), onclick: () => { Q.list.splice(i - 1, 0, Q.list.splice(i, 1)[0]); saveQueue(); draw(); } }, '↑') : null,
      h('button', { class: 'small', title: t('Remove'), onclick: () => { Q.list.splice(i, 1); saveQueue(); draw(); } }, '✕'))));
  };
  const box = modal(t('Queue'), [h('p', { class: 'dim' }, t('Plays one after the other, after whatever is playing now.')), body,
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: () => { box.remove(); if (P.it) return toast(t('The queue plays after this video')); const first = Q.list.shift(); saveQueue(); play(first, 0); } }, t('▶ Play the queue')),
      h('button', { class: 'danger', onclick: () => { Q.list = []; saveQueue(); box.remove(); } }, t('Clear the queue')),
      h('button', { onclick: () => box.remove() }, t('Close')))]);
  draw();
}

// ---------- optimize: a version every browser plays as it is
async function optimizeDialog(it) {
  const full = await fullItem(it);
  const has = (full.extra || {}).optimized;
  const kinds = [['tv', t('Optimized for TV (1080p, 8 Mbps)')], ['mobile', t('Optimized for mobile (720p, 2 Mbps)')], ['original', t('Original quality (same size, up to 20 Mbps)')]];
  const sel = h('select', {}, kinds.map(([v, l]) => h('option', { value: v }, l)));
  const box = modal(t('Optimize “{title}”', { title: it.title }), [
    h('p', { class: 'dim' }, t('Saves a copy as MP4 (H.264 video, stereo AAC sound) that browsers, phones and TVs play directly. It is played instead of the original whenever the original would have to be converted, which saves the server work while watching. Copies are kept in the server’s data folder (optimized).')),
    !isPlayable(it) ? h('p', { class: 'dim' }, t('Every episode is optimized, one after the other.')) : null,
    has ? h('p', {}, t('Already optimized: {kind}, {size}.', { kind: (kinds.find(k => k[0] === has.quality) || [0, has.quality])[1], size: fmtSize(has.size || 0) })) : null,
    formRow(t('Quality'), sel),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: async () => {
        try { const r = await api('POST', `/library/metadata/${it.id}/optimize`, { quality: sel.value }); toast(t('Optimizing {n} video(s) — progress is shown at the top', { n: r.videos }), 5000); box.remove(); pollActivity(); } catch (e) { toast(e.message, 6000); }
      } }, t('Optimize')),
      has || !isPlayable(it) ? h('button', { class: 'danger', onclick: async () => { if (!(await sure(t('Delete the optimized versions of this video?'), { ok: t('Delete'), danger: true }))) return; const r = await api('DELETE', `/library/metadata/${it.id}/optimize`); toast(t('{n} optimized version(s) deleted', { n: r.removed })); box.remove(); } }, t('Delete optimized versions')) : null,
      h('button', { onclick: () => box.remove() }, t('Cancel')))]);
}

// ---------- access: who may see the library this is in (or a library itself)
const grantAccess = it => grantSectionAccess(Number(it.librarySectionID), true);
async function grantSectionAccess(sid, forItem) {
  const sec = S.sections.find(s => s.id === sid) || { title: '#' + sid };
  const users = (await GET('/api/users')).users.filter(u => !u.admin);
  const may = u => u.allowed_sections === null || u.allowed_sections.includes(sid);
  const checks = users.map(u => ({ u, el: h('input', { type: 'checkbox', checked: may(u) }) }));
  const box = modal(t('Grant access'), [
    h('p', { class: 'dim' }, forItem ? t('Access is given per library: ticked people may see everything in “{name}”, including this title.', { name: sec.title })
      : t('Ticked people may see everything in “{name}”.', { name: sec.title })),
    users.length ? h('div', { class: 'checks' }, checks.map(c => h('label', {}, c.el, shownName(c.u)))) : h('p', {}, t('No other users yet. Invite someone under Users & invites.')),
    h('div', { class: 'actions' },
      users.length ? h('button', { class: 'primary', onclick: async () => {
        for (const { u, el } of checks) {
          if (el.checked === may(u)) continue;
          const now = u.allowed_sections === null ? S.sections.map(s => s.id) : u.allowed_sections;
          await api('PATCH', '/api/users/' + u.id, { allowed_sections: el.checked ? [...new Set([...now, sid])] : now.filter(x => x !== sid) });
        }
        toast(t('Saved')); box.remove();
      } }, t('Save')) : h('button', { class: 'primary', onclick: () => { box.remove(); location.hash = '#/users'; } }, t('Users & invites')),
      h('button', { onclick: () => box.remove() }, t('Cancel')))]);
}

// ---------- play history
async function historyDialog(it) {
  const r = await GET(`/library/metadata/${it.id}/history`);
  const what = x => x.type === 'episode' ? `${t('S{n}', { n: x.parentIndex || 0 })}${t('E{n}', { n: x.index || 0 })} · ${x.title}` : x.title;
  const box = modal(t('Play history: {title}', { title: it.title }), [
    r.history.length ? h('table', {}, h('tr', {}, h('th', {}, t('When')), S.me.admin ? h('th', {}, t('Who')) : null, isPlayable(it) ? null : h('th', {}, t('Episode')), h('th', {}, '')),
      r.history.map(e => h('tr', {}, h('td', {}, fmtDateTime(e.at)), S.me.admin ? h('td', {}, e.user || '–') : null,
        isPlayable(it) ? null : h('td', {}, h('a', { href: '#/item/' + e.item.id, onclick: () => box.remove() }, what(e.item))),
        h('td', { class: 'dim' }, e.manual ? t('marked as watched') : t('watched')))))
      : h('p', { class: 'dim' }, t('Not watched yet.')),
    h('div', { class: 'actions' }, h('button', { onclick: () => box.remove() }, t('Close')))]);
}

// ---------- report a problem
const PROBLEMS = [['playback', 'Does not play / stops'], ['video', 'Picture problem'], ['audio', 'Sound problem'], ['subtitles', 'Subtitle problem'], ['metadata', 'Wrong details or poster'], ['other', 'Something else']];
function reportDialog(it) {
  const kind = h('select', {}, PROBLEMS.map(([v, l]) => h('option', { value: v }, t(l))));
  const note = h('textarea', { placeholder: t('What happens? (optional)'), style: 'font-family:inherit;font-size:14px;min-height:90px' });
  const box = modal(t('Report a problem'), [
    h('p', { class: 'dim' }, t('The owner of this server sees your report.')),
    formRow(t('Problem'), kind), formRow(t('Details'), note, null, true),
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: async () => { await api('POST', `/library/metadata/${it.id}/report`, { kind: kind.value, note: note.value }); toast(t('Thanks — the problem was reported')); box.remove(); } }, t('Send')),
      h('button', { onclick: () => box.remove() }, t('Cancel')))]);
}
async function reportsPage() {
  markNav('reports');
  const r = await GET('/api/reports');
  const kindName = k => t((PROBLEMS.find(p => p[0] === k) || [k, k])[1]);
  const what = x => x.type === 'episode' ? `${x.grandparentTitle || ''} · ${t('S{n}', { n: x.parentIndex || 0 })}${t('E{n}', { n: x.index || 0 })} ${x.title}` : (x.title || t('(removed)'));
  set(h('h1', {}, t('Reported problems')),
    r.reports.length ? h('table', {}, h('tr', {}, h('th', {}, t('What')), h('th', {}, t('Problem')), h('th', {}, t('Who')), h('th', {}, t('When')), h('th', {}, '')),
      r.reports.map(p => h('tr', { style: p.resolved ? 'opacity:.55' : '' },
        h('td', {}, p.item.title ? h('a', { href: '#/item/' + p.item.id }, h('b', {}, what(p.item))) : what(p.item)),
        h('td', {}, kindName(p.kind), p.note ? h('div', { class: 'dim', style: 'white-space:pre-wrap' }, p.note) : null),
        h('td', {}, p.user || '–'), h('td', {}, fmtDateTime(p.at)),
        h('td', { style: 'white-space:nowrap' },
          h('button', { class: 'small', onclick: async () => { await api('PUT', '/api/reports/' + p.id, { resolved: !p.resolved }); reportsPage(); } }, p.resolved ? t('Reopen') : t('Done')), ' ',
          h('button', { class: 'small danger', onclick: async () => { if (!(await sure(t('Delete this report?'), { ok: t('Delete'), danger: true }))) return; await api('DELETE', '/api/reports/' + p.id); reportsPage(); } }, t('Delete'))))))
      : h('div', { class: 'empty' }, t('No problems reported.')));
}

// ---------- media info: every stream of the file
// What deep analysis found: from the slowest connection level to the fastest.
function neededSpeed(m) {
  const k = String(m.requiredBandwidths || '').split(',').map(Number).filter(x => x > 0 && x < 2147483647);
  if (!k.length) return t('Not measured yet — use Deep analysis');
  const mbit = x => fmtNum(x / 1000, 1);
  const [a, b] = [Math.max(...k), Math.min(...k)];
  return a === b ? mbit(a) + ' Mbit/s' : `${mbit(b)}–${mbit(a)} Mbit/s`;
}

async function mediaInfo(it) {
  const full = await fullItem(it);
  const m = (full.Media || [])[0];
  if (!m) return toast(t('This entry has no video file'));
  const kv = rows => h('div', { class: 'kv' }, rows.filter(r => r && r[1] !== undefined && r[1] !== null && r[1] !== '' && r[1] !== 0).map(([k, v]) => [h('div', { class: 'dim' }, k), h('div', { style: 'word-break:break-all' }, String(v))]));
  const kinds = { video: t('Video'), audio: t('Audio'), subtitle: t('Subtitles') };
  const streams = (m.streams || []).map(s => [h('h3', { style: 'margin:14px 0 4px' }, `${kinds[s.kind] || s.kind} #${s.index}${s.default ? ' · ' + t('default') : ''}`), kv([
    [t('Codec'), s.codec + (s.profile ? ` (${s.profile})` : '')], [t('Language'), s.language], [t('Title'), s.title],
    s.width ? [t('Resolution'), `${s.width}×${s.height}`] : null, [t('Bit depth'), s.bit_depth ? t('{n}-bit', { n: s.bit_depth }) : ''],
    [t('HDR'), s.dovi ? 'Dolby Vision' : s.hdr10plus ? 'HDR10+' : s.color_transfer === 'smpte2084' ? 'HDR10' : s.color_transfer === 'arib-std-b67' ? 'HLG' : ''],
    [t('Channels'), s.channels ? `${s.channels}${s.channel_layout ? ' (' + s.channel_layout + ')' : ''}` : '']])]);
  const opt = (full.extra || {}).optimized;
  const box = modal(t('Media info'), [
    kv([[t('File'), m.file], [t('File type'), friendlyContainer(m)], [t('Size'), m.size ? fmtSize(m.size) : ''],
      [t('Length'), fmtDur(full.duration)], [t('Bitrate'), m.bitrate ? fmtNum(m.bitrate / 1000, 1) + ' Mbit/s' : ''],
      [t('Connection speed needed'), neededSpeed(m)],
      (m.Part || []).length > 1 ? [t('Parts'), t('{n} files, played one after the other', { n: m.Part.length })] : null,
      opt ? [t('Optimized version'), `${opt.quality}, ${fmtSize(opt.size || 0)}`] : null,
      [t('Subtitle files'), (m.subtitles || []).filter(s => !s.embedded).map(s => s.file).join(', ')]]),
    m.probed === false ? h('p', { class: 'dim' }, t('The file has not been read with ffprobe yet — use Analyze.')) : null,
    streams,
    h('div', { class: 'actions' }, h('button', { onclick: () => box.remove() }, t('Close')))]);
}

// ---------- watch together: everyone in a room plays the same thing at the same place
const TG = { code: null, seq: 0, timer: null, quiet: 0, members: [] };
async function watchTogether(it) {
  const list = await leavesOf(it);
  const target = list.find(x => !x.viewCount) || list[0];
  if (!target) return toast(t('Nothing to play'));
  const r = await api('POST', '/api/together', { item: target.id, position: target.viewOffset || 0 });
  const url = location.origin + '/' + '#/together/' + r.code;
  const inp = h('input', { value: url, readonly: true, style: 'width:100%', onclick: e => e.target.select() });
  const people = h('div', {}, h('p', { class: 'dim' }, t('Loading…')));
  const box = modal(t('Watch together'), [
    h('p', { class: 'dim' }, t('Whoever plays, pauses or jumps moves everyone.')),
    h('h3', {}, t('People here')), people,
    h('h3', {}, t('Or send the link')), h('p', { class: 'dim' }, t('For someone with an account here that may see this library.')), inp,
    h('div', { class: 'actions' }, h('button', { class: 'primary', onclick: () => { box.remove(); joinTogether(r.code); } }, t('▶ Start watching')),
      h('button', { onclick: () => copyLink(inp) }, t('Copy link')), h('button', { onclick: () => box.remove() }, t('Close')))]);
  tgPeople(r.code).then(el => people.replaceChildren(el));
}
// The people registered here who may see the room's video, to tick and ask in; they get the invitation in the app.
async function tgPeople(code) {
  let r;
  try { r = await GET(`/api/together/${code}/people`); } catch (e) { return h('p', { class: 'err' }, e.message); }
  const free = r.people.filter(p => !p.in_room);
  if (!free.length) return h('p', { class: 'dim' }, t('Nobody else here may see this title.'));
  const rows = free.map(p => {
    const note = h('span', { class: 'dim' }, p.invited ? ' · ' + t('invited') : p.online ? ' · ' + t('online') : '');
    return { p, note, el: h('input', { type: 'checkbox', disabled: p.invited }) };
  });
  const ask = h('button', { onclick: async () => {
    const picked = rows.filter(x => x.el.checked);
    if (!picked.length) return toast(t('Tick who you want to watch with'));
    try {
      await api('POST', `/api/together/${code}/invite`, { users: picked.map(x => x.p.id) });
      for (const x of picked) { x.el.checked = false; x.el.disabled = true; x.note.textContent = ' · ' + t('invited'); }
      toast(t('Invited: {names}', { names: picked.map(x => x.p.name).join(', ') }));
    } catch (e) { toast(e.message, 5000); }
  } }, t('Invite the ticked'));
  return h('div', {}, h('div', { class: 'checks' }, rows.map(x => h('label', {}, x.el, x.p.name, x.note))), h('div', { style: 'margin-top:8px' }, ask));
}
// Invites more people while already watching together.
function tgInviteMore() {
  if (!TG.code) return;
  const people = h('div', {}, h('p', { class: 'dim' }, t('Loading…')));
  const box = modal(t('Watch together'), [h('h3', {}, t('People here')), people, h('div', { class: 'actions' }, h('button', { onclick: () => box.remove() }, t('Close')))]);
  tgPeople(TG.code).then(el => people.replaceChildren(el));
}
// Invitations from others here: looked for every 15 seconds and each shown once.
const TGI = { seen: new Set(), timer: null };
async function tgCheckInvites() {
  clearTimeout(TGI.timer);
  TGI.timer = setTimeout(tgCheckInvites, 15000);
  if (!S.me || TG.code || document.hidden) return;
  let r;
  try { r = await GET('/api/together/invites'); } catch (e) { return; }
  const inv = r.invites.find(i => !TGI.seen.has(i.code));
  // Not over another open window: it comes again on the next look.
  if (!inv || document.querySelector('.modal')) return;
  TGI.seen.add(inv.code);
  const others = inv.members.filter(n => n !== inv.by);
  const box = modal(t('Watch together'), [
    h('p', {}, t('{by} asks you to watch “{title}” together.', { by: inv.by, title: inv.title })),
    others.length ? h('p', { class: 'dim' }, t('Also there: {names}', { names: others.join(', ') })) : null,
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: () => { box.remove(); joinTogether(inv.code); } }, t('▶ Join')),
      h('button', { onclick: () => { box.remove(); api('DELETE', `/api/together/${inv.code}/invite`).catch(() => {}); } }, t('No, thanks')))]);
}
async function joinTogether(code) {
  let st;
  try { st = await GET('/api/together/' + code); } catch (e) { return set(h('div', { class: 'empty' }, e.message)); }
  history.replaceState(null, '', location.pathname + location.search + '#/item/' + st.item);
  TG.code = code; TG.seq = st.seq; TG.quiet = Date.now() + 3000;
  await play({ id: st.item }, st.position / 1000, [], true);
  if (st.paused) video.pause();
  tgDraw(st.members);
  clearInterval(TG.timer);
  TG.timer = setInterval(tgPoll, 2000);
  const others = st.members.filter(m => m.id !== S.me.id).map(m => m.name);
  toast(others.length ? t('Joined — watching with {names}', { names: others.join(', ') }) : t('Waiting for the others — playing starts for everyone when you press play'), 5000);
}
function tgDraw(members) {
  TG.members = members || TG.members;
  const others = TG.members.filter(m => m.id !== S.me.id).map(m => m.name);
  $('#ptogether').replaceChildren(...(TG.code ? [' · ' + (others.length ? t('together with {names}', { names: others.join(', ') }) : t('together (waiting for others)')) + ' · ',
    h('a', { href: '#', onclick: e => { e.preventDefault(); tgInviteMore(); } }, t('Invite more'))] : []));
}
async function tgPoll() {
  if (!TG.code || !P.it) return tgLeave();
  let st;
  try { st = await GET('/api/together/' + TG.code); } catch (e) { if (e.name === 'AbortError') return; toast(e.message, 5000); return tgLeave(); }
  const before = TG.members.map(m => m.name).join();
  tgDraw(st.members);
  const now = TG.members.map(m => m.name).join();
  if (before && before !== now) toast(t('Watching together: {names}', { names: TG.members.map(m => m.name).join(', ') }));
  if (st.seq <= TG.seq) return;
  TG.seq = st.seq;
  TG.quiet = Date.now() + 2000;
  if (String(st.item) !== String(P.it.id)) { await play({ id: st.item }, st.position / 1000, [], true); if (st.paused) video.pause(); return; }
  const want = st.position / 1000;
  if (Math.abs(position() - want) > 2) await seekTo(want);
  if (st.paused && !video.paused) video.pause();
  if (!st.paused && video.paused) video.play().catch(() => toast(t('{who} pressed play — click the video to play along', { who: st.by }), 5000));
}
// Something changed here: tell the others (not while following a change of theirs).
function tgSend(extra) {
  if (!TG.code || !P.it || Date.now() < TG.quiet) return;
  api('POST', '/api/together/' + TG.code, { position: Math.round(position() * 1000), paused: video.paused, ...extra })
    .then(st => { TG.seq = Math.max(TG.seq, st.seq); }).catch(() => {});
}
function tgLeave() {
  clearInterval(TG.timer);
  if (TG.code) api('DELETE', '/api/together/' + TG.code).catch(() => {});
  TG.code = null; TG.members = [];
  const el = $('#ptogether'); if (el) el.textContent = '';
}
video.addEventListener('play', () => tgSend());
video.addEventListener('pause', () => { if (!video.ended) tgSend(); });
video.addEventListener('seeked', () => { if (P.method === 'direct' && !split()) tgSend(); });

// ---------- the left menu: libraries, Playlists and plugin pages in the order each person chose
// (kept on the server per person), unpinned ones under "More"; "⋯" edits it.
const NAV = { edit: false, cur: '', more: false };
NAV.more = store.get('navMore', '0') === '1';
function navList() {
  const all = [...S.sections.map(s => ({ key: 's' + s.id, sec: s, title: s.title, nav: 'section/' + s.id })), { key: 'playlists', title: t('Playlists'), nav: 'playlists' },
    { key: 'stats', title: t('Statistics'), nav: 'stats' },
    ...(S.pluginPages || []).map(p => ({ key: 'p:' + p.id, title: p.name, nav: 'plugin/' + p.id }))];
  const sb = (S.me && S.me.sidebar) || {};
  const order = sb.order || [], hidden = new Set(sb.hidden || []);
  // New libraries come after the ones already placed, in the server's order.
  const pos = new Map(all.map((e, i) => [e.key, order.includes(e.key) ? order.indexOf(e.key) : order.length + i]));
  return all.sort((a, b) => pos.get(a.key) - pos.get(b.key)).map(e => Object.assign(e, { hidden: hidden.has(e.key) }));
}
async function putNav(sb) {
  S.me.sidebar = sb; drawNav();
  try { await api('PUT', '/api/me/sidebar', sb); } catch (e) { toast(e.message, 5000); }
}
const saveNav = list => putNav({ order: list.map(e => e.key), hidden: list.filter(e => e.hidden).map(e => e.key) });
function setPinned(key, pinned) {
  const list = navList();
  const e = list.find(x => x.key === key); if (!e) return;
  list.splice(list.indexOf(e), 1);
  e.hidden = !pinned;
  // Pinned again: after the last pinned entry. Unpinned: at the end (under "More").
  if (pinned) { let at = 0; list.forEach((x, i) => { if (!x.hidden) at = i + 1; }); list.splice(at, 0, e); } else list.push(e);
  saveNav(list);
  toast(pinned ? t('Pinned to the menu') : t('Unpinned — it is under “More” in the menu'));
}
const moreBtn = (title, onclick) => h('button', { class: 'more', title, 'aria-label': title, onclick: e => { e.preventDefault(); e.stopPropagation(); onclick(e.currentTarget); } }, '⋯');
// Each entry's icon: a library's by its kind, then Playlists, Statistics and the plugins' pages.
const navIcon = e => e.sec ? ({ movie: 'movie', show: 'tv', music: 'music', artist: 'music', photo: 'photo' })[e.sec.type] || 'folder'
  : ({ playlists: 'playlists', stats: 'stats' })[e.key] || 'plugin';
function navLink(e) {
  const s = e.sec;
  return h('a', { href: '#/' + e.nav, 'data-nav': e.nav, title: e.title },
    icon(navIcon(e)), h('span', {}, e.title), s ? h('small', s.type === 'show' ? { title: t('{n} shows', { n: s.count }) } : {}, s.type === 'show' ? s.count : s.videoCount) : null,
    moreBtn(t('More'), b => s ? sectionMenu(s, b) : openMenu(b, [{ label: e.hidden ? t('Pin') : t('Unpin'), run: () => setPinned(e.key, e.hidden) }])));
}
function drawNav() {
  const box = $('#navsections');
  if (!S.me) return box.replaceChildren();
  const list = navList();
  const sb = S.me.sidebar || {};
  const head = h('div', { class: 'head navhead' }, h('span', {}, t('LIBRARIES')),
    NAV.edit ? h('button', { class: 'small primary', onclick: () => { NAV.edit = false; drawNav(); } }, t('Done'))
      : moreBtn(t('Edit the menu'), b => openMenu(b, [
        { label: t('Edit the menu'), run: () => { NAV.edit = true; drawNav(); } },
        list.some(e => e.hidden) ? { label: t('Pin all'), run: () => putNav({ order: sb.order || [], hidden: [] }) } : null,
        (sb.order || []).length || (sb.hidden || []).length ? { label: t('Back to the standard order'), run: () => putNav({ order: [], hidden: [] }) } : null,
        S.me.admin ? '-' : null,
        S.me.admin ? { label: t('Add a library…'), run: () => { location.hash = '#/libraries'; } } : null])));
  const pinned = list.filter(e => !e.hidden), off = list.filter(e => e.hidden);
  if (NAV.edit) {
    box.replaceChildren(head, h('p', { class: 'dim navhint' }, t('Drag to sort, or use the arrows. ✕ unpins, + pins again.')),
      ...pinned.map(e => editRow(e, list)), off.length ? h('div', { class: 'edit-sep' }, t('NOT PINNED')) : '', ...off.map(e => editRow(e, list)));
  } else {
    // "More" opens by itself while one of its libraries is shown.
    const open = NAV.more || off.some(e => e.nav === NAV.cur);
    box.replaceChildren(head, ...pinned.map(navLink),
      off.length ? h('a', { href: '#', class: 'morehead', title: t('More'), onclick: ev => {
        ev.preventDefault(); NAV.more = !open;
        store.set('navMore', NAV.more ? '1' : '0');
        drawNav();
      } }, icon('more'), h('span', {}, t('More')), h('small', {}, (open ? '▾ ' : '▸ ') + off.length)) : '',
      ...(open ? off.map(navLink) : []));
  }
  document.querySelectorAll('#side a').forEach(a => a.classList.toggle('on', a.dataset.nav === NAV.cur));
}
// One line of the menu while it is being edited: drag it, move it up or down, (un)pin it.
function editRow(e, list) {
  const group = list.filter(x => x.hidden === e.hidden), i = group.indexOf(e);
  const move = d => { const a = list.indexOf(e), b = list.indexOf(group[i + d]); [list[a], list[b]] = [list[b], list[a]]; saveNav(list); };
  const clear = () => row.classList.remove('over-top', 'over-bottom');
  const below = ev => ev.clientY > row.getBoundingClientRect().top + row.offsetHeight / 2;
  const row = h('div', { class: 'edit-row' + (e.hidden ? ' off' : ''), draggable: 'true',
    ondragstart: ev => { ev.dataTransfer.setData('text/plain', e.key); ev.dataTransfer.effectAllowed = 'move'; row.classList.add('drag'); },
    ondragend: () => row.classList.remove('drag'),
    ondragover: ev => { ev.preventDefault(); clear(); row.classList.add(below(ev) ? 'over-bottom' : 'over-top'); },
    ondragleave: clear,
    ondrop: ev => {
      ev.preventDefault(); clear();
      const from = list.find(x => x.key === ev.dataTransfer.getData('text/plain'));
      if (!from || from === e) return;
      list.splice(list.indexOf(from), 1);
      // Dropped among the pinned entries it is pinned, among the others unpinned.
      from.hidden = e.hidden;
      list.splice(list.indexOf(e) + (below(ev) ? 1 : 0), 0, from);
      saveNav(list);
    } },
    h('span', { class: 'grip', 'aria-hidden': 'true' }, '⠿'), h('span', { class: 'n', title: e.title }, e.title),
    h('button', { title: t('Move up'), 'aria-label': t('Move up'), disabled: i === 0, onclick: () => move(-1) }, '↑'),
    h('button', { title: t('Move down'), 'aria-label': t('Move down'), disabled: i === group.length - 1, onclick: () => move(1) }, '↓'),
    h('button', { title: e.hidden ? t('Pin') : t('Unpin'), 'aria-label': e.hidden ? t('Pin') : t('Unpin'), onclick: () => setPinned(e.key, e.hidden) }, e.hidden ? '+' : '✕'));
  return row;
}

// ---------- a library's "⋯" menu (in the left menu, on its page and under Libraries)
// Reads the libraries again; on the Libraries page or a library's page that page is drawn again too.
async function reloadSections(rerender = true) {
  try { S.sections = (await GET('/library/sections')).MediaContainer.Directory; } catch (e) { return; }
  drawChrome();
  if (rerender && /^#\/(libraries|section\/)/.test(location.hash)) render();
}
function sectionMenu(sec, anchor) {
  const key = 's' + sec.id;
  const e = navList().find(x => x.key === key);
  const hidden = !!(e && e.hidden);
  const admin = S.me.admin;
  openMenu(anchor, [
    admin ? { label: t('Scan library files'), run: async () => {
      await api('POST', `/library/sections/${sec.id}/refresh`); toast(t('Scanning {name}', { name: sec.title })); pollActivity();
      setTimeout(() => reloadSections(location.hash === '#/libraries'), 800);
    } } : null,
    admin ? { label: t('Grant access…'), run: () => grantSectionAccess(sec.id) } : null,
    admin ? { label: t('Manage library'), sub: async () => {
      const fresh = await GET('/library/sections/' + sec.id);
      return [
        { label: t('Edit…'), run: () => editSection(fresh) },
        { label: t('Refresh all metadata'), run: async () => {
          const r = await api('POST', `/library/sections/${sec.id}/refreshMetadata`);
          toast(t('Downloading details for {n} movies and shows again — progress is shown at the top', { n: r.queued }), 5000); pollActivity();
        } },
        { label: fresh.trash ? t('Empty trash ({n})', { n: fresh.trash }) : t('Empty trash'), run: () => emptyTrash(fresh) },
        { label: t('Deep analysis'), run: async () => {
          const r = await api('POST', `/library/sections/${sec.id}/deepanalyze`);
          toast(t('Analyzing {n} videos — progress is shown at the top', { n: r.videos }), 5000); pollActivity();
        } },
        { label: t('Analyze'), run: async () => {
          const r = await api('POST', `/library/sections/${sec.id}/analyze`);
          toast(t('Analyzing {n} videos — progress is shown at the top', { n: r.videos }), 5000); pollActivity();
        } },
        // The buttons on the Libraries page take only what still waits; these look at everything again.
        { label: t('Detect credits again (all videos)'), run: async () => {
          if (!(await sure(t('Look for the end credits of every video in “{name}” again, also of those already done? This can take a long time.', { name: sec.title }), { ok: t('Start') }))) return;
          const r = await api('POST', `/library/sections/${sec.id}/credits?all=1`);
          toast(t('Checking {n} videos for credits — progress is shown at the top', { n: r.videos }), 5000); pollActivity();
        } },
        sec.type === 'show' ? { label: t('Detect intros again (all seasons)'), run: async () => {
          if (!(await sure(t('Listen to every season of “{name}” again, also those already done? This reads the whole sound of every episode and can take days.', { name: sec.title }), { ok: t('Start') }))) return;
          const r = await api('POST', `/library/sections/${sec.id}/intros?all=1`);
          toast(t('Listening to {n} episodes for intros — progress is shown at the top', { n: r.episodes }), 5000); pollActivity();
        } } : null,
        '-',
        { label: t('Delete library…'), danger: true, run: () => removeSection(fresh) },
      ];
    } } : null,
    admin ? '-' : null,
    { label: hidden ? t('Pin') : t('Unpin'), run: () => setPinned(key, hidden) },
  ]);
}
async function emptyTrash(sec) {
  if (!sec.trash) return toast(t('The trash of “{name}” is empty', { name: sec.title }));
  if (!(await sure(t('Take {n} unavailable items out of “{name}” for good? Their watched state and details go with them.', { n: sec.trash, name: sec.title }), { ok: t('Empty trash'), danger: true }))) return;
  const r = await api('POST', `/library/sections/${sec.id}/emptyTrash`);
  toast(t('{n} items taken out', { n: r.removed })); reloadSections();
}
async function removeSection(sec) {
  if (!(await sure(t('Remove the library "{name}"? Your files stay on disk.', { name: sec.title }), { ok: t('Remove'), danger: true }))) return;
  await api('DELETE', '/library/sections/' + sec.id);
  toast(t('Library removed'));
  if (location.hash.startsWith('#/section/' + sec.id)) { location.hash = '#/'; reloadSections(false); } else reloadSections();
}
// "Edit…": name, details language, credits detection and folders in one window.
async function editSection(sec) {
  const st = await GET('/api/settings');
  const serverLang = (st.languages.find(l => l.code === st.settings.metadata_language) || {}).name || st.settings.metadata_language;
  const name = h('input', { value: sec.title, style: 'width:100%' });
  const lang = h('select', {}, h('option', { value: '', selected: !sec.language }, t('Same as server ({lang})', { lang: serverLang })),
    st.languages.map(l => h('option', { value: l.code, selected: sec.language === l.code }, l.name)));
  const credits = h('input', { type: 'checkbox', checked: sec.creditsDetection !== false });
  const folders = folderRows(sec.paths);
  const box = modal(t('Edit library'), [
    formRow(t('Name'), name), formRow(t('Kind'), h('span', {}, sectionKind(sec.type))),
    formRow(t('Language of titles and plots'), lang, t('Changing it downloads this library’s details again.')),
    formRow(t('Enable credits detection'), credits),
    formRow(t('Folders'), folders.el, t('Removing a folder takes its videos out of the library; the files stay on disk.'), true),
    h('div', { class: 'actions', style: 'margin-top:14px' },
      h('button', { class: 'primary', onclick: async () => {
        const paths = folders.values();
        if (!paths.length) return toast(t('Give at least one folder in paths'));
        if (!name.value.trim()) return toast(t('Give the library a name'));
        const body = { name: name.value.trim(), language: lang.value, credits_detection: credits.checked };
        if (paths.join('\n') !== sec.paths.join('\n')) body.paths = paths;
        try {
          const r = await api('PUT', '/library/sections/' + sec.id, body);
          toast(r.refetching ? t('Downloading details for {n} movies and shows again — progress is shown at the top', { n: r.refetching }) : body.paths ? t('Saved; scanning') : t('Saved'), 5000);
          box.remove(); reloadSections(); pollActivity();
        } catch (e) { toast(e.message, 5000); }
      } }, t('Save')),
      h('button', { onclick: () => box.remove() }, t('Cancel')))]);
  name.focus();
}

// ---------- router
// Theme music (Settings -> Web): plays over and over, at half volume, on a movie's or show's page, and
// fades out over 2 seconds when leaving the page or when the player opens.
const THEME = { audio: null, id: null };
const THEME_VOLUME = 0.5, THEME_FADE_MS = 2000;
function fadeTheme(a) {
  if (a.fading) return;
  a.fading = true;
  const from = a.volume, start = Date.now();
  const step = () => {
    const v = from - from * (Date.now() - start) / THEME_FADE_MS;
    if (v > 0) { a.volume = v; setTimeout(step, 100); } else { a.pause(); a.removeAttribute('src'); }
  };
  step();
}
// The speaker button in the top bar, shown while a page's theme music plays: mutes it and unmutes it again.
// Muted stays for the next pages too (this browser), until it is unmuted.
function themeButton(show) {
  const b = document.getElementById('themebtn');
  if (!b) return;
  if (!b.onclick) b.onclick = () => {
    const muted = store.get('themeMuted', '0') !== '1';
    store.set('themeMuted', muted ? '1' : '0');
    if (THEME.audio) THEME.audio.muted = muted;
    themeButton(true);
  };
  b.style.display = show ? '' : 'none';
  const muted = store.get('themeMuted', '0') === '1', label = muted ? t('Theme music on') : t('Mute theme music');
  b.replaceChildren(icon(muted ? 'mute' : 'vol')); b.title = label; b.setAttribute('aria-label', label);
}
// THEME.id stays: the theme has had its turn on this page (a redraw or closing the player does not start it again).
function stopTheme() {
  const a = THEME.audio; THEME.audio = null;
  themeButton(false);
  if (a) fadeTheme(a);
}
async function startTheme(id) {
  if (store.get('themeMusic', '1') !== '1' || player.style.display === 'flex' || document.pictureInPictureElement) return;
  if (THEME.id === id) return;
  THEME.id = id;
  const tk = await ticket('item=' + id).catch(() => null);
  // No ticket (offline for a moment): let the next visit or redraw try again.
  if (!tk && THEME.id === id) THEME.id = null;
  // (Left the page, or the player opened, while the ticket was on its way.)
  if (!tk || THEME.id !== id || player.style.display === 'flex' || document.pictureInPictureElement) return;
  const a = new Audio(withTicket(`/library/metadata/${id}/theme`, tk));
  a.volume = THEME_VOLUME; a.loop = store.get('themeLoop', '1') === '1'; a.muted = store.get('themeMuted', '0') === '1';
  THEME.audio = a; THEME.id = id;
  a.addEventListener('error', () => { if (THEME.audio === a) { THEME.audio = null; THEME.id = null; themeButton(false); } });
  // Played once: done on this page (THEME.id stays, so a redraw does not start it again).
  a.addEventListener('ended', () => { if (THEME.audio === a) { THEME.audio = null; themeButton(false); } });
  // The button only once it really plays (not while the browser waits for a click: that click would also mute it).
  a.addEventListener('playing', () => { if (THEME.audio === a) themeButton(true); });
  a.play().catch(e => {
    // The browser wants a click first (a page opened by a link or reloaded): the first click or key on the page starts it.
    // (Any other failure: there is no theme, see 'error' above.)
    if (e && e.name !== 'NotAllowedError') return;
    const go = () => {
      document.removeEventListener('pointerdown', go, true); document.removeEventListener('keydown', go, true);
      if (THEME.audio === a && player.style.display !== 'flex' && !document.pictureInPictureElement) a.play().catch(() => {});
    };
    document.addEventListener('pointerdown', go, true); document.addEventListener('keydown', go, true);
  });
}
window.addEventListener('hashchange', () => { if (!location.hash.startsWith('#/item/')) { stopTheme(); THEME.id = null; } });
// ---------- going back: the page as it was left
// Every history entry gets a key (history.state.k). Leaving a page keeps where it was scrolled to and, for
// the light pages (home, search, playlists, a person), the page itself: going back shows it at once, where
// it was, and draws it again quietly, swapping it only when what the server says has changed meanwhile.
const BACK = { cur: null, n: 0, scroll: new Map(), pages: new Map(), recs: new Map() };
const BACK_KEEP = { '': 'home', search: '', playlists: 'playlists', person: '' };
function leavePage() {
  BACK.nav = true; // the next render() is a change of page (not a redraw after a change on it)
  const k = BACK.cur; if (!k) return;
  BACK.scroll.set(k, window.scrollY);
  const kind = BACK.cur_kind;
  if (kind in BACK_KEEP && BACK.recs.has(k) && !main().querySelector('.skel')) {
    BACK.pages.delete(k);
    BACK.pages.set(k, { nodes: [...main().childNodes], rec: BACK.recs.get(k), at: Date.now() });
    // Only the last few: each holds a whole page.
    while (BACK.pages.size > 6) BACK.pages.delete(BACK.pages.keys().next().value);
  }
}
async function render() {
  const hash = location.hash.slice(1) || '/';
  const [path, qs] = hash.split('?');
  const parts = path.split('/').filter(Boolean);
  if (S.nav) S.nav.abort();
  S.nav = new AbortController();
  S.offscreen = null; S.rec = null; clearTimeout(S.skel);
  let k = history.state && history.state.k;
  const again = !!k && BACK.nav && BACK.scroll.has(k); // an entry seen before: back (or forward) to it
  BACK.nav = false;
  MOTION.back = again; MOTION.stagger = 0; // back to a page seen before: no posters coming in one by one
  if (!k) { k = 'p' + Date.now().toString(36) + (BACK.n++); history.replaceState(Object.assign({}, history.state, { k }), ''); }
  BACK.cur = k; BACK.cur_kind = parts[0] || '';
  if (!S.status) { try { S.status = await GET('/api/status'); } catch (e) { return set(errorPage(e)); } }
  const draw = async () => {
    if (parts[0] === 'invite' && parts[1]) return await invitePage(parts[1]);
    if (parts[0] === 'reset' && parts[1]) return await resetPage(parts[1]);
    if (S.status.setup_needed) return setupPage();
    // Not signed in: the page asked for is kept and opened right after the sign-in (a device link, an item).
    if (!S.me) { S.after = parts[0] && !['login', 'invite', 'reset'].includes(parts[0]) ? location.hash : ''; return loginPage(); }
    switch (parts[0]) {
      case undefined: return await homePage();
      case 'section': return await sectionPage(parts[1], qs);
      case 'item': {
        if (THEME.id !== parts[1]) { stopTheme(); THEME.id = null; }
        const r = await itemPage(parts[1]);
        if (location.hash.slice(1).split('?')[0] === path) startTheme(parts[1]); // still on this page
        return r;
      }
      // A link that starts playing (?t= seconds in); closing the player leaves the title's page.
      case 'play': {
        history.replaceState({ k }, '', '#/item/' + parts[1]);
        await itemPage(parts[1]);
        return await play({ id: parts[1] }, Number(new URLSearchParams(qs || '').get('t')) || 0);
      }
      case 'person': return await personPage(parts[1], qs);
      case 'search': return await searchPage(decodeURIComponent(parts[1] || ''));
      case 'playlists': return await playlistsPage(qs);
      case 'plugin': return await pluginPage(parts[1]);
      case 'playlist': return await playlistPage(parts[1], qs);
      case 'libraries': return await librariesPage();
      // The QR code on a TV leads here: the home page with the sign-in box over it.
      case 'link': {
        history.replaceState({ k }, '', '#/');
        await homePage();
        linkDialog(parts[1] || '');
        return;
      }
      case 'users': return await usersPage();
      case 'plugins': return await pluginsPage();
      case 'settings': return await settingsPage(parts[1], qs);
      case 'api': return await apiPage();
      case 'reports': return await reportsPage();
      case 'watchlist': return await watchlistPage(qs);
      case 'calendar': return await calendarPage();
      case 'stats': return await statsPage();
      case 'downloads': return await downloadsPage();
      case 'dashboard': return await dashboardPage();
      case 'together': return await joinTogether(parts[1]);
      case 'login': location.hash = '#/'; return;
      default: return set(h('div', { class: 'empty' }, t('Page not found.')));
    }
  };
  const kept = again && S.me && BACK.pages.get(k);
  if (kept && Date.now() - kept.at < 10 * 60 * 1000) {
    main().replaceChildren(...kept.nodes);
    MOTION.enter = 0; MOTION.from = null; // back where it was: at once, no motion
    markNav(BACK_KEEP[parts[0] || '']);
    window.scrollTo(0, BACK.scroll.get(k) || 0);
    const box = h('div'), rec = [];
    S.offscreen = box; S.rec = rec;
    try { await draw(); } catch (e) { return; } finally { if (S.offscreen === box) { S.offscreen = null; S.rec = null; } }
    if (BACK.cur !== k) return;
    BACK.recs.set(k, rec);
    if (rec.join(' ') === kept.rec.join(' ')) return;
    const y = window.scrollY;
    main().replaceChildren(...box.childNodes); window.scrollTo(0, y);
    return;
  }
  const rec = [];
  S.rec = rec;
  try {
    const r = await draw();
    if (BACK.cur === k) {
      BACK.recs.set(k, rec);
      // Back to a page drawn anew: where it was. (A library keeps its own place, also across reloads.)
      if (again && parts[0] !== 'section') window.scrollTo(0, BACK.scroll.get(k) || 0);
    }
    return r;
  } catch (e) { if (e.name !== 'AbortError') set(errorPage(e)); }
  finally { if (S.rec === rec) S.rec = null; }
}
// (Before the new page is drawn: the old one is still on screen.)
window.addEventListener('hashchange', leavePage);
window.addEventListener('hashchange', () => { if (!P.it && !S.signingIn) render(); });
boot();

// Settings → Manage → Optimized versions: what is saved, how much room it takes, and a way to clear it.
async function optimizedPanel(size) {
  const body = h('div', {});
  const draw = async () => {
    const r = await GET('/api/optimized'), total = r.items.reduce((a, i) => a + i.size, 0);
    body.replaceChildren(...[
      h('p', { class: 'dim' }, r.items.length ? t('{n} optimized version(s), {size} in all.', { n: r.items.length, size: size(total) }) : t('Nothing has been optimized yet. Open a title and choose More → Optimize.')),
      ...r.items.slice(0, 30).map(i => h('p', {}, h('a', { href: '#/item/' + i.id }, i.title), ' ', h('span', { class: 'dim' }, `${i.quality || ''} · ${size(i.size)}`))),
      r.items.length > 30 ? h('p', { class: 'dim' }, t('… and {n} more', { n: r.items.length - 30 })) : null,
      r.items.length ? h('button', { class: 'danger', onclick: async () => { if (!(await sure(t('Delete all optimized versions?'), { ok: t('Delete'), danger: true }))) return; const x = await api('DELETE', '/api/optimized'); toast(t('{n} optimized version(s) deleted', { n: x.removed })); draw(); } }, t('Delete all optimized versions')) : null].filter(Boolean));
  };
  try { await draw(); } catch (e) { body.textContent = e.message; }
  return h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Optimized versions')), body);
}

// Settings → Manage → Server log: the server's own messages (problems with files, downloads, backups …).
function logPanel() {
  const pre = h('pre', { style: 'max-height:320px;overflow:auto;white-space:pre-wrap;font-size:12px;margin:8px 0' });
  const load = async () => {
    try {
      const r = await GET('/api/log');
      pre.textContent = r.lines.length ? r.lines.slice(-200).map(l => new Date(l.t * 1000).toLocaleString() + '  ' + l.msg).join('\n') : t('Nothing has been logged yet.');
      pre.scrollTop = pre.scrollHeight;
    } catch (e) { pre.textContent = e.message; }
  };
  load();
  const save = gz => saveFile('/api/log/download' + (gz ? '?gz=1' : ''));
  return h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Server log')), pre,
    h('button', { onclick: load }, t('Refresh')), ' ', h('button', { onclick: () => save(false) }, t('Export as text')), ' ', h('button', { onclick: () => save(true) }, t('Export compressed (.gz)')));
}

// Settings → Maintenance → Backups: back up now, and put a backup back.
async function backupPanel(size) {
  const body = h('div', {});
  const draw = async () => {
    const [st, r] = await Promise.all([GET('/api/settings'), GET('/api/maintenance/backups')]);
    const last = st.settings.maintenance_last && st.settings.maintenance_last.backup;
    body.replaceChildren(
      h('p', { class: 'dim' }, last ? t('Last backup: {date}', { date: fmtDateTime(last) }) : t('No backup yet.')),
      h('button', { class: 'primary', onclick: async () => { try { const x = await api('POST', '/api/maintenance/backup'); toast(t('Backup saved: {path}', { path: x.path }), 6000); draw(); } catch (e) { toast(e.message, 5000); } } }, t('Back up now')),
      r.backups.length ? h('table', { style: 'margin-top:10px' }, r.backups.map(b => h('tr', {},
        h('td', {}, h('code', {}, b.name)), h('td', { class: 'dim' }, fmtDateTime(b.time)), h('td', { class: 'dim' }, size(b.size)),
        h('td', {}, h('button', { class: 'small danger', onclick: async () => {
          if (!(await sure(t('Put this backup back? Libraries, users, settings and watch history return to how they were then. The current state is backed up first.'), { ok: t('Restore'), danger: true }))) return;
          try { await api('POST', '/api/maintenance/restore', { name: b.name }); toast(t('Backup restored')); boot(); } catch (e) { toast(e.message, 6000); }
        } }, t('Restore')))))) : h('p', { class: 'dim' }, t('There are no backups in the backup folder yet.')));
  };
  await draw();
  return h('div', { class: 'panel' }, h('h2', { style: 'margin-top:0' }, t('Backups')), body);
}

// ---------- the command palette (Ctrl+K or ⌘K) and the keyboard shortcuts of the frame
// Type to find a page, a setting to switch or a title; Enter runs it. "/" goes to the search, "g" then a
// letter to a page, "?" lists them. None of them while typing in a field, in the player or with a box open.
// (The same as web-vue/src/components/CommandPalette.vue.)
const KEY_GOTO = [['h', '#/', 'Home'], ['w', '#/watchlist', 'Watchlist'], ['p', '#/playlists', 'Playlists'], ['s', '#/settings', 'Settings']];
const MAC = /Mac|iPhone|iPad/.test(navigator.platform);
$('#q').after(h('kbd', { class: 'search-kbd', 'aria-hidden': 'true' }, MAC ? '⌘K' : t('Ctrl') + ' K'));
function paletteCommands() {
  const me = S.me, go = to => () => { location.hash = to; };
  const keysOf = to => { const g = KEY_GOTO.find(x => x[1] === to); return g ? 'g ' + g[0] : null; };
  const page = (label, to, ic) => ({ label, hint: t('Go to'), icon: ic, keys: keysOf(to), run: go(to) });
  const setPref = (k, v, said) => { store.set(k, v); window.applyTheme(); toast(said); };
  const gray = store.get('watchedGray', '0') === '1', dim = store.get('watchedDim', '1') === '1';
  const looks = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark'], ['oled', 'OLED (pure black)']];
  const accents = [['rose', 'Rose'], ['amber', 'Amber'], ['blue', 'Blue'], ['green', 'Green'], ['red', 'Red'], ['violet', 'Violet']];
  return [
    page(t('Home'), '#/', 'home'),
    page(t('Watchlist'), '#/watchlist', 'markOff'),
    ...navList().map(e => page(e.title, '#/' + e.nav, navIcon(e))),
    page(t('Calendar'), '#/calendar', 'stats'),
    me.can_download ? page(t('Downloads'), '#/downloads', 'download') : null,
    page(t('Settings'), '#/settings', 'gear'),
    ...(me.admin ? [page(t('Dashboard'), '#/dashboard', 'stats'), page(t('Server settings'), '#/settings/general', 'gear'), page(t('Libraries'), '#/libraries', 'folder'),
      page(t('Users & invites'), '#/users', 'gear'), page(t('Reported problems'), '#/reports', 'gear'), page(t('Plugins'), '#/plugins', 'plugin')] : []),
    { label: gray ? t('Watched posters in colour') : t('Watched posters in black and white'), hint: t('Setting'), icon: 'photo', words: 'grey gray black white colour color bw',
      run: () => setPref('watchedGray', gray ? '0' : '1', gray ? t('Watched posters are in colour') : t('Watched posters are in black and white')) },
    { label: dim ? t('Do not darken watched posters') : t('Darken watched posters'), hint: t('Setting'), icon: 'photo', words: 'dim dark',
      run: () => setPref('watchedDim', dim ? '0' : '1', dim ? t('Watched posters are no longer darkened') : t('Watched posters are darkened')) },
    ...looks.filter(([v]) => v !== store.get('theme', 'system')).map(([v, l]) => ({ label: t('Appearance: {name}', { name: t(l) }), hint: t('Setting'), icon: 'gear', words: 'theme',
      run: () => setPref('theme', v, t('Appearance: {name}', { name: t(l) })) })),
    ...accents.filter(([v]) => v !== store.get('accent', 'rose')).map(([v, l]) => ({ label: t('Accent color: {name}', { name: t(l) }), hint: t('Setting'), icon: 'gear', words: 'accent colour color',
      run: () => setPref('accent', v, t('Accent color: {name}', { name: t(l) })) })),
    { label: t('Keyboard shortcuts'), hint: t('Help'), icon: 'more', keys: '?', words: 'help keys', run: shortcutsDialog },
  ].filter(Boolean);
}
const PAL = { box: null };
function openPalette() {
  if (PAL.box) return;
  const norm = s => s.toLocaleLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
  const cmds = paletteCommands();
  const kinds = { movie: 'Movie', show: 'Show', season: 'Season', episode: 'Episode', collection: 'Collection', artist: 'Artist', album: 'Album', track: 'Song' };
  let shown = [], sel = 0, hits = [], timer = 0, seq = 0;
  const input = h('input', { type: 'text', placeholder: t('Type a command, a page or a title …'), 'aria-label': t('Command palette'), autocomplete: 'off', spellcheck: 'false',
    role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'cmdk-list' });
  const list = h('ul', { id: 'cmdk-list', class: 'cmdk-list', role: 'listbox' });
  const close = () => { if (PAL.box) PAL.box.remove(); };
  const run = c => { if (!c) return; close(); c.run(); };
  const mark = () => {
    [...list.children].forEach((li, i) => { li.classList.toggle('on', i === sel); li.setAttribute('aria-selected', String(i === sel)); });
    const on = list.children[sel]; if (on) { on.scrollIntoView({ block: 'nearest' }); input.setAttribute('aria-activedescendant', on.id); }
  };
  const draw = () => {
    const q = input.value.trim(), words = norm(q).split(/\s+/).filter(Boolean);
    shown = words.length ? cmds.filter(c => { const hay = norm(c.label + ' ' + (c.words || '')); return words.every(w => hay.includes(w)); }) : cmds.slice();
    if (q) {
      shown.push(...hits.map(it => ({ label: it.title, item: it, run: () => { location.hash = '#/item/' + it.id; },
        hint: [kinds[it.type] ? t(kinds[it.type]) : '', it.type === 'episode' ? it.grandparentTitle : it.type === 'season' ? it.parentTitle : '', it.year || ''].filter(Boolean).join(' · ') })));
      shown.push({ label: t('Search for “{q}”', { q }), hint: t('Search'), icon: 'filter', keys: '/', run: () => { $('#q').value = q; location.hash = '#/search/' + encodeURIComponent(q); } });
    }
    if (sel >= shown.length) sel = Math.max(0, shown.length - 1);
    list.replaceChildren(...shown.map((c, i) => h('li', { id: 'cmdk-' + i, role: 'option', onmousemove: () => { if (sel !== i) { sel = i; mark(); } }, onclick: () => run(c) },
      c.item && c.item.thumb ? h('img', { class: 'cmdk-pic', alt: '', loading: 'lazy', src: withTok(c.item.thumb + (c.item.thumb.includes('?') ? '&' : '?') + 'w=80') })
        : h('span', { class: 'cmdk-ic' }, c.icon && ICONS[c.icon] ? icon(c.icon) : null),
      h('span', { class: 'cmdk-t' }, c.label), c.hint ? h('span', { class: 'cmdk-h' }, c.hint) : null, c.keys ? h('kbd', {}, c.keys) : null)));
    if (!shown.length) list.append(h('li', { class: 'cmdk-none' }, t('Nothing found.')));
    mark();
  };
  input.addEventListener('input', () => {
    sel = 0; hits = []; clearTimeout(timer); draw();
    const q = input.value.trim(); if (q.length < 2) return;
    const mine = ++seq;
    timer = setTimeout(async () => {
      try { const r = meta(await GET('/hubs/search?query=' + encodeURIComponent(q))); if (mine === seq) { hits = r.slice(0, 8); draw(); } } catch (e) { /* on without titles */ }
    }, 250);
  });
  input.addEventListener('keydown', e => {
    const n = shown.length;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (n) { sel = (sel + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; mark(); } }
    else if (e.key === 'Enter') { e.preventDefault(); run(shown[sel]); }
  });
  // A .modal: Escape and a click beside it close it (app.js), and the arrow keys leave the posters alone.
  const box = h('div', { class: 'modal cmdk-back', onmousedown: e => { if (e.target === box) close(); } },
    h('div', { class: 'cmdk', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('Command palette') },
      h('div', { class: 'cmdk-in' }, icon('filter'), input, h('kbd', {}, 'Esc')), list));
  const remove = box.remove.bind(box);
  box.remove = () => { remove(); PAL.box = null; };
  PAL.box = box;
  document.body.append(box);
  draw();
  input.focus();
}
function shortcutsDialog() {
  const rows = [[(MAC ? '⌘' : t('Ctrl') + '+') + 'K', t('Open the command palette')], ['/', t('Search')],
    ...KEY_GOTO.map(([k, , l]) => ['g ' + k, t('Go to {page}', { page: t(l) })]),
    ['← → ↑ ↓', t('From poster to poster (with a poster focused)')], ['?', t('This list')]];
  const box = modal(t('Keyboard shortcuts'), [
    h('table', { class: 'cmdk-keys' }, rows.map(([k, l]) => h('tr', {}, h('td', {}, h('kbd', {}, k)), h('td', {}, l)))),
    h('p', { class: 'dim', style: 'font-size:13px' }, t('In the player, “?” shows its own keys.')),
    h('div', { class: 'actions' }, h('button', { onclick: () => box.remove() }, t('Close')))]);
}
const isTyping = el => !!el && (el.isContentEditable || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || (el.tagName === 'INPUT' && !['checkbox', 'radio', 'range', 'button'].includes(el.type)));
let keyGAt = 0;
document.addEventListener('keydown', e => {
  if (!S.me || P.it) return;
  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    if (PAL.box) PAL.box.remove(); else openPalette();
    return;
  }
  if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented || isTyping(e.target) || document.querySelector('.modal, .menu')) return;
  if (keyGAt && Date.now() - keyGAt < 1500) {
    keyGAt = 0;
    const g = KEY_GOTO.find(x => x[0] === e.key.toLowerCase());
    if (g) { e.preventDefault(); location.hash = g[1]; }
    return;
  }
  keyGAt = 0;
  if (e.key === 'g') keyGAt = Date.now();
  else if (e.key === '/') { e.preventDefault(); const q = $('#q'); if (q && q.offsetParent) { q.focus(); q.select(); } else openPalette(); }
  else if (e.key === '?') { e.preventDefault(); shortcutsDialog(); }
});
