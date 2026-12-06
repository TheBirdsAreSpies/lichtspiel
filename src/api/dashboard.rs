//! The watchlist (per person) and the owner's dashboard: what is playing,
//! bandwidth, processor and memory, who is active, and the play history
//! counted per day.

use crate::data::db::{now, Db, ItemKind, PlaySession, User, SESSION_MIN_MS};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

// ---------------------------------------------------------------- watchlist

/// Movies, shows, seasons and episodes on a person's watchlist, newest first
/// unless `sort` says otherwise (added, title, year, rating, added_at = when
/// the item came into the library).
pub fn watchlist_ids(db: &Db, user: &User, sort: &str, kind: Option<ItemKind>) -> Vec<u64> {
    let prefix = format!("{}:", user.id);
    let mut list: Vec<(u64, u64)> = db
        .views
        .iter()
        .filter(|(k, v)| v.watchlist_at > 0 && k.starts_with(&prefix))
        .filter_map(|(k, v)| Some((k[prefix.len()..].parse::<u64>().ok()?, v.watchlist_at)))
        .filter(|(id, _)| db.items.get(id).is_some_and(|i| db.can_see_item(user, i) && kind.is_none_or(|k| i.kind == k)))
        .collect();
    let it = |id: &u64| &db.items[id];
    match sort {
        "title" => list.sort_by(|a, b| it(&a.0).sort_title.cmp(&it(&b.0).sort_title)),
        "year" | "year:desc" => list.sort_by(|a, b| it(&b.0).year.cmp(&it(&a.0).year)),
        "rating" | "rating:desc" => list.sort_by(|a, b| it(&b.0).rating.unwrap_or(0.0).total_cmp(&it(&a.0).rating.unwrap_or(0.0))),
        "added_at" | "added_at:desc" => list.sort_by(|a, b| it(&b.0).added_at.cmp(&it(&a.0).added_at)),
        "oldest" => list.sort_by_key(|x| (x.1, x.0)),
        _ => list.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0))),
    }
    list.into_iter().map(|x| x.0).collect()
}

/// "Something short": what fits into `minutes`, from what this person is watching (titles begun and
/// the next episode of their shows) and from their watchlist (a show or season there gives its next
/// unseen episode). What is left to watch counts, so a movie half seen fits into less time.
/// What is being watched comes first, then the watchlist in its order; at most `limit`.
pub fn short_ids(db: &Db, user: &User, minutes: u64, limit: usize) -> Vec<u64> {
    let max_ms = minutes.saturating_mul(60_000);
    let next_of = |id: u64| -> Option<u64> {
        let it = db.items.get(&id)?;
        if it.kind.playable() { return Some(id); }
        let mut eps = db.leaves(id);
        crate::library::query::sort_items(db, user.id, &mut eps, "episode_order");
        eps.into_iter().find(|e| db.view(user.id, *e).view_count == 0)
    };
    let watching = continue_watching(db, user);
    let listed = watchlist_ids(db, user, "", None).into_iter().filter_map(next_of);
    let mut out = vec![];
    for id in watching.into_iter().chain(listed) {
        if out.contains(&id) { continue; }
        let Some(it) = db.items.get(&id) else { continue };
        if !matches!(it.kind, ItemKind::Movie | ItemKind::Episode | ItemKind::Video) || it.hidden() || it.duration_ms == 0 { continue; }
        let left = it.duration_ms.saturating_sub(db.view(user.id, id).view_offset_ms);
        if left == 0 || left > max_ms { continue; }
        out.push(id);
        if out.len() >= limit { break; }
    }
    out
}

/// Puts items on the watchlist or takes them off; returns how many changed.
pub fn set_watchlist(db: &mut Db, user: &User, ids: &[u64], on: bool) -> Result<usize, Resp> {
    for id in ids {
        let Some(it) = db.items.get(id) else { return Err(fail(404, "Not found")) };
        if !db.can_see_item(user, it) {
            return Err(fail(403, "You don't have access to this library"));
        }
    }
    let mut changed = 0;
    let t = now();
    for id in ids {
        let was = db.view(user.id, *id).watchlist_at;
        if on == (was > 0) {
            continue;
        }
        db.view_mut(user.id, *id).watchlist_at = if on { t } else { 0 };
        changed += 1;
    }
    Ok(changed)
}

/// Whether other people see what this person watches, rates and puts on their watchlist
/// (Settings → Your account; admins see everyone's).
pub fn shares_activity(user: &User) -> bool {
    user.prefs.get("shareActivity").is_none_or(|v| v != "0")
}

/// Who did what with a title (its episodes too, for a show or season), newest first: watched,
/// watching (how far), rated, put on the watchlist. The viewer always sees their own; other
/// people's only when they share it, an admin everyone's. Ratings from before the time was
/// kept have `at` 0 and come last.
pub fn item_activity(db: &Db, viewer: &User, id: u64) -> Value {
    if !db.items.contains_key(&id) { return json!({"entries": [], "people": []}) }
    let leaves: Vec<u64> = db.leaves(id).into_iter().filter(|l| *l != id).collect();
    let people: Vec<&User> = db.users.iter().filter(|u| u.id == viewer.id || viewer.admin || shares_activity(u)).collect();
    let what = |iid: u64| -> Value {
        if iid == id { return Value::Null; }
        let Some(it) = db.items.get(&iid) else { return Value::Null };
        let season = it.parent_id.and_then(|p| db.items.get(&p)).and_then(|s| s.index);
        json!({"id": iid, "type": it.kind.as_str(), "title": it.title, "index": it.index, "parentIndex": season})
    };
    let mut out: Vec<(u64, Value)> = vec![];
    let mut seen: std::collections::HashSet<(u64, u64)> = Default::default();
    let mine: std::collections::HashSet<u64> = leaves.iter().copied().chain([id]).collect();
    for e in db.counted_history() {
        if !mine.contains(&e.item_id) || !people.iter().any(|u| u.id == e.user_id) { continue; }
        seen.insert((e.user_id, e.item_id));
        out.push((e.at, json!({"user": e.user_id, "kind": "watched", "at": e.at, "item": what(e.item_id)})));
    }
    for u in &people {
        for &leaf in mine.iter() {
            let Some(v) = db.views.get(&format!("{}:{leaf}", u.id)) else { continue };
            // Watched without a line in the history (from before it was kept, or imported).
            if v.view_count > 0 && v.last_viewed_at > 0 && !seen.contains(&(u.id, leaf)) {
                out.push((v.last_viewed_at, json!({"user": u.id, "kind": "watched", "at": v.last_viewed_at, "item": what(leaf)})));
            }
            let len = db.items.get(&leaf).map_or(0, |i| i.duration_ms);
            if v.view_offset_ms > 0 && len > 0 {
                let pct = (v.view_offset_ms * 100 / len).min(99);
                out.push((v.last_viewed_at, json!({"user": u.id, "kind": "watching", "at": v.last_viewed_at, "progress": pct, "item": what(leaf)})));
            }
        }
        for &iid in mine.iter() {
            let Some(v) = db.views.get(&format!("{}:{iid}", u.id)) else { continue };
            if let Some(r) = v.rating {
                out.push((v.rated_at, json!({"user": u.id, "kind": "rated", "at": v.rated_at, "rating": r, "item": what(iid)})));
            }
            if v.watchlist_at > 0 {
                out.push((v.watchlist_at, json!({"user": u.id, "kind": "watchlist", "at": v.watchlist_at, "item": what(iid)})));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.truncate(300);
    // The people in it, the viewer first, then who did something last.
    let mut order: Vec<u64> = vec![];
    for (_, e) in &out { let u = e["user"].as_u64().unwrap_or(0); if !order.contains(&u) { order.push(u); } }
    order.sort_by_key(|u| *u != viewer.id);
    let people: Vec<Value> = order.iter().filter_map(|u| people.iter().find(|p| p.id == *u)).map(|u| json!({"id": u.id, "name": u.display_name(), "me": u.id == viewer.id})).collect();
    json!({"entries": out.into_iter().map(|(_, e)| e).collect::<Vec<_>>(), "people": people})
}

// ---------------------------------------------------------------- dashboard

/// Seconds since the last request after which a person no longer counts as active.
pub const ACTIVE_SECONDS: u64 = 300;

fn sample_json(s: &crate::admin::stats::Sample) -> Value {
    json!({"at": s.at, "cpu": s.cpu, "cpu_server": s.cpu_server, "mem_used": s.mem_used, "mem_total": s.mem_total,
        "mem_server": s.mem_server, "out_bps": s.out_bps, "out_remote_bps": s.out_remote_bps, "streams": s.streams, "transcodes": s.transcodes})
}

/// Everything playing right now, one entry per person and video: the player's
/// own reports (position, paused) joined with the stream the server sends.
fn now_playing(app: &Arc<App>, db: &Db) -> Vec<Value> {
    struct Entry {
        user: u64,
        item: u64,
        offset: u64,
        state: String,
        method: String,
        stream: &'static str,
        client: String,
        height: u32,
        audio: Option<u32>,
        viewer: Viewer,
        idle: u64,
        /// Seconds since the stream (not the player) last did something.
        stream_idle: Option<u64>,
    }
    let mut by: BTreeMap<(u64, u64), Entry> = BTreeMap::new();
    let mut put = |e: Entry| {
        let k = (e.user, e.item);
        match by.get_mut(&k) {
            None => {
                by.insert(k, e);
            }
            Some(o) => {
                // The player knows where it is; the stream knows how it is sent.
                if e.stream == "player" {
                    o.offset = e.offset;
                    o.state = e.state;
                    o.client = e.client;
                    o.idle = o.idle.min(e.idle);
                    if o.viewer.device.is_empty() { o.viewer = e.viewer; }
                } else {
                    o.method = e.method;
                    o.stream = e.stream;
                    o.height = o.height.max(e.height);
                    o.audio = o.audio.or(e.audio);
                    o.stream_idle = Some(o.stream_idle.unwrap_or(u64::MAX).min(e.idle));
                    // A stream's device and address are the ones that receive the picture.
                    if !e.viewer.device.is_empty() || !e.viewer.ip.is_empty() { o.viewer = e.viewer; }
                }
            }
        }
    };
    for p in app.progressive.lock().unwrap().values() {
        put(Entry { user: p.user_id, item: p.item_id, offset: p.offset_ms, state: p.state.clone(), method: p.method.clone(), stream: "progressive", client: p.client.clone(), height: p.height, audio: p.audio, viewer: p.viewer.clone(), idle: p.updated.elapsed().as_secs(), stream_idle: Some(p.updated.elapsed().as_secs()) });
    }
    for s in app.hls.lock().unwrap().values() {
        put(Entry { user: s.user_id, item: s.item_id, offset: 0, state: "playing".into(), method: format!("{:?}", s.method).to_lowercase(), stream: "hls", client: String::new(), height: s.height, audio: s.audio, viewer: s.viewer.clone(), idle: s.last_access.elapsed().as_secs(), stream_idle: Some(s.last_access.elapsed().as_secs()) });
    }
    let mut reported: HashMap<(u64, u64), u64> = HashMap::new();
    for p in app.playing.lock().unwrap().values() {
        let idle = p.updated.elapsed().as_secs();
        reported.insert((p.user_id, p.item_id), idle);
        put(Entry { user: p.user_id, item: p.item_id, offset: p.offset_ms, state: p.state.clone(), method: "direct".into(), stream: "player", client: p.client.clone(), height: 0, audio: None, viewer: p.viewer.clone(), idle, stream_idle: None });
    }
    // A converted stream started after the player's last "paused" (it jumped to
    // another point and plays again): it is playing.
    for (k, e) in by.iter_mut() {
        if e.state == "paused" && e.stream == "progressive" && e.stream_idle.zip(reported.get(k)).is_some_and(|(si, pi)| si < *pi) {
            e.state = "playing".into();
        }
    }
    let bps = app.stats.user_bps.lock().unwrap().clone();
    let seen = app.stats.seen.lock().unwrap().clone();
    // Converted pictures are made by the hardware when it works (see transcode::effective_hw).
    let hw = by.values().any(|e| e.method == "transcode") && matches!(crate::playback::transcode::effective_hw(&db.settings).as_str(), "vaapi" | "qsv" | "nvenc");
    // Streams converted on the transcode helper: its graphics chip (as it said last).
    let helper_hw = crate::playback::helper::last_known().is_some_and(|h| matches!(h.hw.as_str(), "vaapi" | "qsv" | "nvenc"));
    by.into_values()
        .map(|e| {
            let it = db.items.get(&e.item);
            let mut o = crate::api::actions::brief(it, e.item, db);
            let m = it.and_then(|i| i.file.as_ref());
            let who = seen.get(&e.user);
            o["thumb"] = json!(format!("/library/metadata/{}/thumb?v={}", e.item, it.map(|i| i.updated_at).unwrap_or(0)));
            o["year"] = json!(it.and_then(|i| i.year));
            o["duration"] = json!(it.map(|i| i.duration_ms));
            o["user"] = json!(db.user(e.user).map(|u| u.display_name()));
            o["user_id"] = json!(e.user);
            o["offset"] = json!(e.offset);
            o["state"] = json!(e.state);
            o["method"] = json!(e.method);
            o["stream"] = json!(e.stream);
            let device = if !e.viewer.device.is_empty() { e.viewer.device.clone() } else if e.client.is_empty() || e.client.starts_with("hls ") || e.client == "web" || e.client == "browser" { who.map(|w| w.agent.clone()).unwrap_or_default() } else { e.client.clone() };
            o["client"] = json!(device);
            let ip = if e.viewer.ip.is_empty() { who.map(|w| w.ip.clone()) } else { Some(e.viewer.ip.clone()) };
            let local = if e.viewer.ip.is_empty() { ip.as_deref().and_then(|a| a.parse().ok()).is_some_and(crate::server::ip_is_local) } else { e.viewer.local };
            o["ip"] = json!(ip);
            o["local"] = json!(local);
            o["height"] = json!(if e.height > 0 { Some(e.height) } else { None });
            o["source"] = json!(m.map(|f| json!({"container": f.container, "height": f.video().map(|v| v.height), "video_codec": f.video().map(|v| v.codec.clone()), "bitrate": f.bitrate})));
            // Picture and sound: what the file has and what is sent (as the transcoder does it).
            let transcode = e.method == "transcode";
            let on_helper = transcode && crate::playback::helper::serving(e.user, e.item);
            let direct = e.method == "direct";
            o["video"] = json!(m.and_then(|f| f.video()).map(|v| json!({
                "height": v.height, "codec": v.codec, "profile": v.profile,
                "hdr": !v.color_transfer.is_empty() && v.color_transfer != "bt709",
                "action": if transcode { "transcode" } else { "copy" },
                "out_codec": if transcode { "h264".to_string() } else { v.codec.clone() },
                "out_height": if transcode && e.height > 0 { e.height.min(v.height.max(1)) } else { v.height },
                "hw": transcode && if on_helper { helper_hw } else { hw },
                "helper": on_helper,
            })));
            o["audio"] = json!(m.and_then(|f| {
                let tracks: Vec<_> = f.streams.iter().filter(|s| s.kind == "audio").collect();
                let pick = e.audio.and_then(|i| tracks.iter().position(|s| s.index == i)).or_else(|| tracks.iter().position(|s| s.default)).unwrap_or(0);
                tracks.get(pick).map(|a| json!({
                    "language": a.language, "title": a.title, "codec": a.codec, "profile": a.profile, "channels": a.channels,
                    // Converted and repackaged streams always carry stereo AAC.
                    "action": if direct { "copy" } else { "transcode" },
                    "out_codec": if direct { a.codec.clone() } else { "aac".to_string() },
                    "out_channels": if direct { a.channels } else { crate::playback::transcode::TRANSCODE_AUDIO_CHANNELS },
                }))
            }));
            o["out_bps"] = json!(bps.get(&e.user).copied().unwrap_or(0));
            o["idle"] = json!(e.idle);
            o
        })
        .collect()
}

/// GET /api/dashboard: the owner's view of the server right now and over the last hour.
pub fn dashboard(app: &Arc<App>) -> Resp {
    let db = app.db.lock().unwrap();
    let playing = now_playing(app, &db);
    let samples: Vec<Value> = app.stats.samples.lock().unwrap().iter().map(sample_json).collect();
    let current = app.stats.last().map(|s| sample_json(&s)).unwrap_or(Value::Null);
    let seen = app.stats.seen.lock().unwrap().clone();
    let bps = app.stats.user_bps.lock().unwrap().clone();
    let t = now();
    let mut users: Vec<Value> = db
        .users
        .iter()
        .map(|u| {
            let s = seen.get(&u.id);
            let last_play = db.history.iter().rev().find(|e| e.user_id == u.id).map(|e| e.at);
            json!({"id": u.id, "username": u.username, "display_name": u.display_name(), "admin": u.admin,
                "last_seen": s.map(|s| s.at), "active": s.is_some_and(|s| t.saturating_sub(s.at) <= ACTIVE_SECONDS),
                "ip": s.map(|s| s.ip.clone()), "client": s.map(|s| s.agent.clone()),
                "playing": playing.iter().filter(|p| p["user_id"] == json!(u.id)).count(),
                "out_bps": bps.get(&u.id).copied().unwrap_or(0), "last_play": last_play})
        })
        .collect();
    users.sort_by_key(|u| (!u["active"].as_bool().unwrap_or(false), std::cmp::Reverse(u["last_seen"].as_u64().unwrap_or(0))));
    let sent = app.stats.bytes_out.load(std::sync::atomic::Ordering::Relaxed);
    ok(json!({
        "now": t,
        "started_at": app.started_at,
        "version": VERSION,
        "build": crate::server::BUILD,
        "cores": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        "sample_seconds": crate::admin::stats::SAMPLE_SECONDS,
        "active_seconds": ACTIVE_SECONDS,
        "bytes_sent": sent,
        "max_transcodes": db.settings.max_transcodes,
        "disks": app.disks.lock().unwrap().iter().map(|d| d.to_json()).collect::<Vec<_>>(),
        "disk_warn_percent": db.settings.disk_warn_percent,
        "current": current,
        "samples": samples,
        "playing": playing,
        "users": users,
    }))
}

fn kind_name(db: &Db, id: u64) -> &'static str {
    match db.items.get(&id).map(|i| i.kind) {
        Some(ItemKind::Movie) => "movie",
        Some(ItemKind::Episode) => "episode",
        _ => "other",
    }
}

/// The movie, or for an episode its show, so "most played" groups a show's episodes.
fn top_of(db: &Db, id: u64) -> u64 {
    let mut at = id;
    while let Some(p) = db.items.get(&at).and_then(|i| i.parent_id) {
        at = p;
    }
    at
}

/// The longest time the play history looks back (ten years: "everything").
pub const HISTORY_DAYS_MAX: u64 = 3660;

/// GET /api/dashboard/history?days=30&user=: plays over the last days, as
/// a compact list the browser counts per day in its own time zone
/// [[at, user id, kind, minutes], …], plus who and what was played most (all
/// titles, shows, movies and genres) and the latest plays. Also GET
/// /api/stats/plays, where everyone but an admin gets only their own.
///
/// A play is each time someone played a movie or episode for at least a minute,
/// with the time it really ran (`open`: the ones still going). Marked watched
/// by hand counts as a viewing without watch time. One imported or taken over
/// from Plex (the old server's history, Plex sync), every viewing to the end that
/// no play here led to, counts with the title's length.
pub fn history(db: &Db, open: &[PlaySession], days: u64, only_user: Option<u64>) -> Resp {
    ok(history_json(db, open, days, only_user))
}

/// One viewing counted for the statistics.
struct Play {
    at: u64,
    user: u64,
    item: u64,
    minutes: f64,
    manual: bool,
    live: bool,
}

/// The viewings from `from` up to (not including) `to`, oldest first; see `history`.
fn viewings(db: &Db, open: &[PlaySession], from: u64, to: u64, only_user: Option<u64>) -> Vec<Play> {
    // When each person started playing each title here (closed and open plays).
    let mut started: HashMap<(u64, u64), Vec<u64>> = HashMap::new();
    for s in db.sessions.iter().chain(open) {
        started.entry((s.user_id, s.item_id)).or_default().push(s.at);
    }
    // A viewing that came from a play here: one of the title by the same person started up to a day before.
    let played_here = |user: u64, item: u64, at: u64| started.get(&(user, item)).is_some_and(|v| v.iter().any(|&a| a <= at + 60 && a + 86400 >= at));
    let wanted = |at: u64, user: u64| at >= from && at < to && only_user.is_none_or(|u| user == u);
    let mut events: Vec<Play> = vec![];
    for (s, live) in db.sessions.iter().map(|s| (s, false)).chain(open.iter().filter(|s| s.watched_ms >= SESSION_MIN_MS).map(|s| (s, true))) {
        if wanted(s.at, s.user_id) {
            events.push(Play { at: s.at, user: s.user_id, item: s.item_id, minutes: s.watched_ms as f64 / 60000.0, manual: false, live });
        }
    }
    for e in db.counted_history() {
        // Watched to the end in a play here: that play is counted already.
        if (e.manual || !played_here(e.user_id, e.item_id, e.at)) && wanted(e.at, e.user_id) {
            // Watched to the end elsewhere (Plex: the import, Plex sync) counts with the title's length.
            // Marked watched by hand may be only ticked off: it adds nothing to the watch time.
            let minutes = if e.manual { 0.0 } else { db.items.get(&e.item_id).map_or(0.0, |i| i.duration_ms as f64 / 60000.0) };
            events.push(Play { at: e.at, user: e.user_id, item: e.item_id, minutes, manual: e.manual, live: false });
        }
    }
    events.sort_by_key(|e| e.at);
    events
}

fn history_json(db: &Db, open: &[PlaySession], days: u64, only_user: Option<u64>) -> Value {
    let days = days.clamp(1, HISTORY_DAYS_MAX);
    let from = now().saturating_sub(days * 86400);
    let events = viewings(db, open, from, u64::MAX, only_user);
    let round = |m: f64| (m * 10.0).round() / 10.0;
    let plays: Vec<Value> = events.iter().map(|e| json!([e.at, e.user, kind_name(db, e.item), round(e.minutes)])).collect();
    let mut by_user: HashMap<u64, (u64, f64)> = HashMap::new();
    let mut by_title: HashMap<u64, (u64, f64)> = HashMap::new();
    for e in &events {
        let u = by_user.entry(e.user).or_default();
        u.0 += 1;
        u.1 += e.minutes;
        let t = by_title.entry(top_of(db, e.item)).or_default();
        t.0 += 1;
        t.1 += e.minutes;
    }
    let mut users: Vec<(u64, u64, f64)> = by_user.into_iter().map(|(id, (n, m))| (id, n, m)).collect();
    users.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
    let users: Vec<Value> = users
        .into_iter()
        .map(|(id, n, m)| json!({"id": id, "username": db.user(id).map(|u| u.username.clone()), "display_name": db.user(id).map(|u| u.display_name()), "plays": n, "minutes": round(m)}))
        .collect();
    let mut titles: Vec<(u64, u64, f64)> = by_title.into_iter().map(|(id, (n, m))| (id, n, m)).collect();
    titles.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)));
    // Genres of what was watched (of the show for an episode), each viewing counted once per genre.
    let mut by_genre: HashMap<&str, (u64, f64)> = HashMap::new();
    for &(id, n, m) in &titles {
        for g in db.items.get(&id).map(|i| i.genres.as_slice()).unwrap_or_default() {
            let e = by_genre.entry(g.as_str()).or_default();
            e.0 += n;
            e.1 += m;
        }
    }
    let mut genres: Vec<(&str, u64, f64)> = by_genre.into_iter().map(|(g, (n, m))| (g, n, m)).collect();
    genres.sort_by(|a, b| b.2.total_cmp(&a.2).then(b.1.cmp(&a.1)).then(a.0.cmp(b.0)));
    let genres: Vec<Value> = genres.into_iter().take(10).map(|(g, n, m)| json!({"genre": g, "plays": n, "minutes": round(m)})).collect();
    let title_json = |&(id, n, m): &(u64, u64, f64)| {
        let it = db.items.get(&id);
        json!({"id": id, "title": it.map(|i| i.title.clone()), "type": it.map(|i| i.kind.as_str()), "year": it.and_then(|i| i.year),
            "thumb": format!("/library/metadata/{}/thumb?v={}", id, it.map(|i| i.updated_at).unwrap_or(0)), "plays": n, "minutes": round(m)})
    };
    let of_kind = |kind: ItemKind| -> Vec<Value> { titles.iter().filter(|t| db.items.get(&t.0).is_some_and(|i| i.kind == kind)).take(10).map(title_json).collect() };
    let (shows, movies) = (of_kind(ItemKind::Show), of_kind(ItemKind::Movie));
    let titles: Vec<Value> = titles.iter().take(10).map(title_json).collect();
    let recent: Vec<Value> = events
        .iter()
        .rev()
        .take(25)
        .map(|e| json!({"at": e.at, "manual": e.manual, "live": e.live, "minutes": round(e.minutes),
            "user": db.user(e.user).map(|u| u.display_name()), "item": crate::api::actions::brief(db.items.get(&e.item), e.item, db)}))
        .collect();
    let total_minutes = events.iter().fold(0.0, |n, e| n + e.minutes);
    json!({"days": days, "from": from, "size": plays.len(), "minutes": round(total_minutes),
        "plays": plays, "users": users, "titles": titles, "shows": shows, "movies": movies, "genres": genres, "recent": recent})
}

/// Names in a list of the online details: plain names (directors, countries) or people ({"name", …}).
fn names_in(v: Option<&Value>) -> Vec<&str> {
    v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().or(x["name"].as_str())).filter(|n| !n.trim().is_empty()).collect()).unwrap_or_default()
}

/// The top entries of a count (key → viewings, minutes): the most watched by time and the most watched by
/// viewings (the page sorts by what it shows), by time first.
fn top_counts<K: Clone + Eq + std::hash::Hash + Ord>(m: &HashMap<K, (u64, f64)>, n: usize) -> Vec<(K, u64, f64)> {
    let mut v: Vec<(K, u64, f64)> = m.iter().map(|(k, &(p, mi))| (k.clone(), p, mi)).collect();
    v.sort_by(|a, b| b.2.total_cmp(&a.2).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
    let mut out: Vec<(K, u64, f64)> = v.iter().take(n).cloned().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)));
    for x in v.into_iter().take(n) {
        if !out.iter().any(|o| o.0 == x.0) { out.push(x); }
    }
    out
}

/// A show not finished is given up when nothing of it was watched for this long.
const DROPPED_AFTER: u64 = 120 * 86400;

/// GET /api/stats/plays?days=365&user=: the statistics page. Everything of `history` (for `only_user`, or
/// everyone), and besides:
/// - `prev`: the viewings in the same length of time before ([[at, kind, minutes]]; not for "everything"),
///   to compare with;
/// - `rewatched`: movies and episodes one person watched more than once in the time (`plays`: the most
///   times by one person);
/// - `decades`, `countries`, `cast`, `directors`: what was watched by when it came out, where it was made,
///   who is in it (the first ten billed) and who made it (for a show its creators), of the show for an episode;
/// - `marathon`: the longest run of one person's viewings one after the other (at most half an hour between
///   the end of one and the start of the next);
/// - `progress`: of the shows watched in the time (per person), how many are finished, still going or given
///   up (nothing of them for four months), and the ones still going;
/// - `library`: how much of the library (what the one person, or else `viewer`, may see) was ever watched
///   (by that person, or by anyone), and the movies there the longest without being watched.
pub fn stats(db: &Db, open: &[PlaySession], days: u64, only_user: Option<u64>, viewer: &User) -> Resp {
    let mut out = history_json(db, open, days, only_user);
    let days = days.clamp(1, HISTORY_DAYS_MAX);
    let t = now();
    let from = t.saturating_sub(days * 86400);
    let events = viewings(db, open, from, u64::MAX, only_user);
    let round = |m: f64| (m * 10.0).round() / 10.0;
    if days < HISTORY_DAYS_MAX {
        let before = viewings(db, open, from.saturating_sub(days * 86400), from, only_user);
        out["prev"] = json!(before.iter().map(|e| json!([e.at, kind_name(db, e.item), round(e.minutes)])).collect::<Vec<_>>());
    }
    let item_json = |id: u64| {
        let it = db.items.get(&id);
        let mut o = json!({"id": id, "title": it.map(|i| i.title.clone()), "type": it.map(|i| i.kind.as_str()), "year": it.and_then(|i| i.year)});
        // An episode: its show (and the show's poster), season and episode.
        let top = top_of(db, id);
        let pic = if top != id && it.is_some_and(|i| i.kind == ItemKind::Episode) {
            o["show"] = json!(db.items.get(&top).map(|s| s.title.clone()));
            o["season"] = json!(it.and_then(|i| i.parent_id).and_then(|p| db.items.get(&p)).and_then(|s| s.index));
            o["episode"] = json!(it.and_then(|i| i.index));
            top
        } else {
            id
        };
        o["thumb"] = json!(format!("/library/metadata/{}/thumb?v={}", pic, db.items.get(&pic).map(|i| i.updated_at).unwrap_or(0)));
        o
    };

    // Watched more than once by one person (ticked off by hand does not count).
    let mut times: HashMap<(u64, u64), (u64, f64)> = HashMap::new();
    for e in events.iter().filter(|e| !e.manual) {
        let x = times.entry((e.user, e.item)).or_default();
        x.0 += 1;
        x.1 += e.minutes;
    }
    let mut again: HashMap<u64, (u64, f64)> = HashMap::new();
    for (&(_, item), &(n, m)) in times.iter().filter(|x| x.1 .0 > 1) {
        let x = again.entry(item).or_default();
        x.0 = x.0.max(n);
        x.1 += m;
    }
    out["rewatched"] = json!(top_counts(&again, 10).into_iter().map(|(id, n, m)| {
        let mut o = item_json(id);
        o["plays"] = json!(n);
        o["minutes"] = json!(round(m));
        o
    }).collect::<Vec<_>>());

    // By decade, country and people: each viewing counts once for each.
    let mut decades: BTreeMap<u32, (u64, f64)> = BTreeMap::new();
    let mut countries: HashMap<&str, (u64, f64)> = HashMap::new();
    let mut directors: HashMap<&str, (u64, f64)> = HashMap::new();
    let mut cast: HashMap<String, (u64, f64)> = HashMap::new();
    let mut who: HashMap<String, &Value> = HashMap::new();
    // For people also the different movies and shows they are in, each with its viewings and minutes.
    let mut director_in: HashMap<&str, HashMap<u64, (u64, f64)>> = HashMap::new();
    let mut cast_in: HashMap<String, HashMap<u64, (u64, f64)>> = HashMap::new();
    let count = |x: &mut (u64, f64), m: f64| {
        x.0 += 1;
        x.1 += m;
    };
    for e in &events {
        let top = db.items.get(&top_of(db, e.item));
        let year = db.items.get(&e.item).and_then(|i| i.year).or(top.and_then(|i| i.year));
        if let Some(y) = year.filter(|y| *y > 1800) { count(decades.entry(y / 10 * 10).or_default(), e.minutes); }
        let Some(top) = top else { continue };
        for c in names_in(top.extra.get("countries")) { count(countries.entry(c).or_default(), e.minutes); }
        let made_by = if top.kind == ItemKind::Show { top.extra.get("creators").or(top.extra.get("directors")) } else { top.extra.get("directors") };
        for d in names_in(made_by) {
            count(directors.entry(d).or_default(), e.minutes);
            count(director_in.entry(d).or_default().entry(top.id).or_default(), e.minutes);
        }
        // The first ten billed: the leads, not everyone who was in it once.
        for c in top.extra.get("cast").and_then(|c| c.as_array()).into_iter().flatten().take(10) {
            let Some(name) = c["name"].as_str().filter(|n| !n.trim().is_empty()) else { continue };
            let k = crate::server::name_key(name);
            count(cast.entry(k.clone()).or_default(), e.minutes);
            count(cast_in.entry(k.clone()).or_default().entry(top.id).or_default(), e.minutes);
            who.entry(k).or_insert(c);
        }
    }
    out["decades"] = json!(decades.into_iter().map(|(d, (n, m))| json!({"decade": d, "plays": n, "minutes": round(m)})).collect::<Vec<_>>());
    let named = |l: Vec<(&str, u64, f64)>| l.into_iter().map(|(c, n, m)| json!({"name": c, "plays": n, "minutes": round(m)})).collect::<Vec<_>>();
    out["countries"] = json!(named(top_counts(&countries, 10)));
    // How many movies and how many shows of a person were watched, and which (the most watched first).
    let titles = |o: &mut Value, ids: Option<&HashMap<u64, (u64, f64)>>| {
        let Some(ids) = ids else { return };
        let shows = ids.keys().filter(|id| db.items.get(id).is_some_and(|i| i.kind == ItemKind::Show)).count();
        o["movies"] = json!(ids.len() - shows);
        o["shows"] = json!(shows);
        let mut l: Vec<(&u64, &(u64, f64))> = ids.iter().collect();
        l.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1).then(b.1 .0.cmp(&a.1 .0)).then(a.0.cmp(b.0)));
        o["titles"] = json!(l.into_iter().take(50).map(|(&id, &(n, m))| {
            let mut t = item_json(id);
            t["plays"] = json!(n);
            t["minutes"] = json!(round(m));
            t
        }).collect::<Vec<_>>());
    };
    out["directors"] = json!(top_counts(&directors, 10).into_iter().map(|(d, n, m)| {
        let mut o = json!({"name": d, "plays": n, "minutes": round(m)});
        titles(&mut o, director_in.get(d));
        o
    }).collect::<Vec<_>>());
    out["cast"] = json!(top_counts(&cast, 10).into_iter().filter_map(|(k, n, m)| {
        let c = who.get(&k)?;
        let key = c["key"].as_str().map(String::from).unwrap_or_else(|| crate::server::person_key(c));
        let mut o = json!({"name": c["name"], "key": key, "thumb": c["thumb"], "photo": c["photo"], "plays": n, "minutes": round(m)});
        titles(&mut o, cast_in.get(&k));
        Some(o)
    }).collect::<Vec<_>>());

    // The longest marathon of one person.
    let mut by_user: BTreeMap<u64, Vec<&Play>> = BTreeMap::new();
    for e in events.iter().filter(|e| !e.manual && e.minutes > 0.0) { by_user.entry(e.user).or_default().push(e); }
    let mut best: Option<(u64, u64, f64, u64)> = None; // person, start, minutes, viewings
    for (&u, list) in &by_user {
        let (mut start, mut end, mut mins, mut n) = (0u64, 0u64, 0.0f64, 0u64);
        for e in list {
            let stop = e.at + (e.minutes * 60.0) as u64;
            if n > 0 && e.at <= end + 1800 {
                mins += e.minutes;
                n += 1;
                end = end.max(stop);
            } else {
                (start, end, mins, n) = (e.at, stop, e.minutes, 1);
            }
            if n > 1 && best.is_none_or(|b| mins > b.2) { best = Some((u, start, mins, n)); }
        }
    }
    if let Some((u, at, m, n)) = best {
        out["marathon"] = json!({"at": at, "minutes": round(m), "plays": n, "user": db.user(u).map(|u| u.display_name())});
    }

    // How far along the shows watched in the time are, for each person who watched them.
    let kids = db.children_of_all();
    let missing = |i: &crate::data::db::Item| i.extra.contains_key(crate::library::scanner::MISSING);
    let mut episodes_of: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut eps_of = |show: u64| -> Vec<u64> {
        episodes_of.entry(show).or_insert_with(|| {
            let mut v = vec![];
            for s in kids.get(&show).into_iter().flatten() {
                if s.kind == ItemKind::Episode && !missing(s) { v.push(s.id); }
                // Specials (season 0) are left out: a show is finished without them.
                if s.kind == ItemKind::Season && s.index != Some(0) {
                    v.extend(kids.get(&s.id).into_iter().flatten().filter(|e| e.kind == ItemKind::Episode && !missing(e)).map(|e| e.id));
                }
            }
            v
        }).clone()
    };
    // Each person and show, with when they last played it.
    let mut pairs: BTreeMap<(u64, u64), u64> = BTreeMap::new();
    for e in &events {
        let top = top_of(db, e.item);
        if top != e.item && db.items.get(&top).is_some_and(|i| i.kind == ItemKind::Show) {
            let x = pairs.entry((e.user, top)).or_default();
            *x = (*x).max(e.at);
        }
    }
    let (mut done, mut going, mut dropped) = (0u64, 0u64, 0u64);
    let mut still: Vec<(u64, Value)> = vec![];
    for ((u, show), played) in pairs {
        let eps = eps_of(show);
        if eps.is_empty() { continue; }
        let (mut seen, mut last) = (0usize, played);
        for id in &eps {
            let v = db.view(u, *id);
            if v.view_count > 0 { seen += 1; }
            last = last.max(v.last_viewed_at);
        }
        if seen >= eps.len() {
            done += 1;
        } else if last + DROPPED_AFTER < t {
            dropped += 1;
        } else {
            going += 1;
            let mut o = item_json(show);
            o["watched"] = json!(seen);
            o["total"] = json!(eps.len());
            if only_user.is_none() { o["user"] = json!(db.user(u).map(|u| u.display_name())); }
            still.push((last, o));
        }
    }
    still.sort_by(|a, b| b.0.cmp(&a.0));
    out["progress"] = json!({"done": done, "going": going, "dropped": dropped, "shows": still.into_iter().take(10).map(|x| x.1).collect::<Vec<_>>()});

    // The library the one person may see (everyone: the viewer), and what of it was ever watched.
    let person = only_user.and_then(|u| db.user(u)).unwrap_or(viewer);
    let people: Vec<u64> = match only_user { Some(u) => vec![u], None => db.users.iter().map(|u| u.id).collect() };
    let seen = |id: u64| people.iter().any(|&u| db.view(u, id).view_count > 0);
    let (mut movies, mut movies_seen, mut eps, mut eps_seen) = (0u64, 0u64, 0u64, 0u64);
    let mut never: Vec<&crate::data::db::Item> = vec![];
    for i in db.items.values().filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Episode) && !i.hidden() && !missing(i) && db.can_see_item(person, i)) {
        let w = seen(i.id);
        if i.kind == ItemKind::Movie {
            movies += 1;
            if w { movies_seen += 1; } else { never.push(i); }
        } else {
            eps += 1;
            if w { eps_seen += 1; }
        }
    }
    let (mut shows, mut shows_done) = (0u64, 0u64);
    for i in db.items.values().filter(|i| i.kind == ItemKind::Show && db.can_see_item(person, i)) {
        let e = eps_of(i.id);
        if e.is_empty() { continue; }
        shows += 1;
        if e.iter().all(|&id| seen(id)) { shows_done += 1; }
    }
    never.sort_by_key(|i| (i.added_at, i.id));
    out["library"] = json!({"movies": movies, "movies_seen": movies_seen, "episodes": eps, "episodes_seen": eps_seen, "shows": shows, "shows_done": shows_done,
        "never": never.into_iter().take(8).map(|i| {
            let mut o = item_json(i.id);
            o["added_at"] = json!(i.added_at);
            o
        }).collect::<Vec<_>>()});
    ok(out)
}

/// GET /api/dashboard/stats?range=realtime|12h|24h|7d|30d|90d|365d|all: bandwidth
/// (with the part sent outside the local network), processor, memory and streams
/// on an even grid; a time without values is only {"at"}.
pub fn stats_range(app: &Arc<App>, range: &str) -> Resp {
    let range = match range { "12h" | "24h" | "7d" | "30d" | "90d" | "365d" | "all" => range, _ => "realtime" };
    let (step, values) = app.stats.range(range, now());
    let samples: Vec<Value> = values.iter().map(|(at, s)| s.as_ref().map(sample_json).unwrap_or_else(|| json!({"at": at}))).collect();
    ok(json!({"range": range, "step": step, "samples": samples}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::db::{Item, ItemKind};

    fn item(id: u64, kind: ItemKind, parent: Option<u64>) -> Item {
        let mut it: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind.as_str(), "title": format!("t{id}"), "added_at": 1, "updated_at": 1})).unwrap();
        it.parent_id = parent;
        it
    }

    fn setup() -> (Db, User) {
        let mut db = Db::default();
        for it in [item(10, ItemKind::Movie, None), item(20, ItemKind::Show, None), item(21, ItemKind::Season, Some(20)), item(22, ItemKind::Episode, Some(21)), item(23, ItemKind::Episode, Some(21))] {
            db.items.insert(it.id, it);
        }
        let user: User = serde_json::from_value(json!({"id": 1, "username": "a", "password_hash": "", "salt": "", "admin": true, "created_at": 0})).unwrap();
        db.users.push(user.clone());
        (db, user)
    }

    #[test]
    fn plays_count_with_the_time_really_watched() {
        let (mut db, _) = setup();
        db.items.get_mut(&10).unwrap().duration_ms = 90 * 60000;
        db.items.get_mut(&22).unwrap().duration_ms = 45 * 60000;
        db.items.get_mut(&23).unwrap().duration_ms = 45 * 60000;
        let t = now();
        // Watched to the end with no play here before it (from Plex): the movie's length.
        db.history.push(crate::data::db::PlayEvent { user_id: 1, item_id: 10, at: t - 5000, manual: false });
        assert!(db.record_session(PlaySession { user_id: 1, item_id: 10, at: t - 4000, watched_ms: 20 * 60000 }));
        // Too short: not counted.
        assert!(!db.record_session(PlaySession { user_id: 1, item_id: 22, at: t - 3000, watched_ms: 30_000 }));
        // Watched to the end during a recorded play: counted once (by the play).
        db.history.push(crate::data::db::PlayEvent { user_id: 1, item_id: 10, at: t - 3500, manual: false });
        // Marked watched by hand: counts, without watch time.
        db.history.push(crate::data::db::PlayEvent { user_id: 1, item_id: 23, at: t - 2000, manual: true });
        // Watched in Plex (Plex sync) after plays were recorded here: counts too, with its length.
        db.history.push(crate::data::db::PlayEvent { user_id: 1, item_id: 22, at: t - 1500, manual: false });
        let open = [PlaySession { user_id: 1, item_id: 22, at: t - 600, watched_ms: 5 * 60000 }];
        let r = history(&db, &open, 30, None);
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut r.into_reader(), &mut b).unwrap(); b }).unwrap();
        assert_eq!(v["size"], 5, "{v}");
        assert_eq!(v["minutes"].as_f64().unwrap(), 90.0 + 20.0 + 45.0 + 5.0);
        assert_eq!(v["recent"][0]["live"], true);
        assert_eq!(v["recent"][0]["minutes"].as_f64().unwrap(), 5.0);
    }

    #[test]
    fn a_viewing_from_plex_told_twice_counts_once() {
        let (mut db, _) = setup();
        db.items.get_mut(&10).unwrap().duration_ms = 120 * 60000;
        let t = now();
        // Plex's history: 00:04, then 22:21 and 23:59 (98 minutes apart, the movie runs 120).
        for at in [t - 86000, t - 7000, t - 1120] {
            db.history.push(crate::data::db::PlayEvent { user_id: 1, item_id: 10, at, manual: false });
        }
        // Marked by hand right after: counts all the same.
        db.history.push(crate::data::db::PlayEvent { user_id: 1, item_id: 10, at: t - 1000, manual: true });
        let r = history(&db, &[], 30, None);
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut r.into_reader(), &mut b).unwrap(); b }).unwrap();
        assert_eq!(v["size"], 3, "{v}");
        assert_eq!(v["minutes"].as_f64().unwrap(), 240.0);
    }

    #[test]
    fn shows_movies_and_genres_watched_most() {
        let (mut db, _) = setup();
        db.items.get_mut(&10).unwrap().genres = vec!["Drama".into()];
        db.items.get_mut(&20).unwrap().genres = vec!["Comedy".into(), "Drama".into()];
        let t = now();
        for (item, at, min) in [(10, 5000, 100), (22, 4000, 20), (23, 3000, 20)] {
            assert!(db.record_session(PlaySession { user_id: 1, item_id: item, at: t - at, watched_ms: min * 60000 }));
        }
        let r = history(&db, &[], 30, None);
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut r.into_reader(), &mut b).unwrap(); b }).unwrap();
        // The episodes count for their show.
        assert_eq!(v["shows"][0]["id"], 20, "{v}");
        assert_eq!(v["shows"][0]["plays"], 2);
        assert_eq!(v["movies"][0]["id"], 10);
        assert_eq!(v["movies"].as_array().unwrap().len(), 1);
        // By time watched: Drama has the movie and the show.
        assert_eq!(v["genres"][0]["genre"], "Drama");
        assert_eq!(v["genres"][0]["minutes"].as_f64().unwrap(), 140.0);
        assert_eq!(v["genres"][1]["genre"], "Comedy");
    }

    #[test]
    fn the_statistics_page_compares_counts_people_and_progress() {
        let (mut db, user) = setup();
        db.items.get_mut(&10).unwrap().year = Some(1994);
        db.items.get_mut(&10).unwrap().extra = json!({"countries": ["France"], "directors": ["Dee"], "cast": [{"name": "Ann", "key": "k-ann"}]}).as_object().unwrap().clone();
        db.items.get_mut(&20).unwrap().year = Some(2008);
        db.items.get_mut(&20).unwrap().extra = json!({"creators": ["Cy"], "cast": [{"name": "Ann", "key": "k-ann"}, {"name": "Bob"}]}).as_object().unwrap().clone();
        let t = now();
        // The month before: the movie. This month: episode 23, 22 right after it (a marathon), 22 once more, the movie.
        assert!(db.record_session(PlaySession { user_id: 1, item_id: 10, at: t - 40 * 86400, watched_ms: 90 * 60000 }));
        for (item, at) in [(22, 10_000), (23, 10_000 + 45 * 60 + 600), (22, 5000), (10, 3000)] {
            assert!(db.record_session(PlaySession { user_id: 1, item_id: item, at: t - at, watched_ms: 40 * 60000 }));
        }
        let r = stats(&db, &[], 30, None, &user);
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut r.into_reader(), &mut b).unwrap(); b }).unwrap();
        assert_eq!(v["size"], 4, "{v}");
        assert_eq!(v["prev"].as_array().unwrap().len(), 1);
        assert_eq!(v["rewatched"][0]["id"], 22);
        assert_eq!(v["rewatched"][0]["plays"], 2);
        assert_eq!(v["rewatched"][0]["show"], "t20");
        // Ann is in the movie and the show: every viewing.
        assert_eq!(v["cast"][0]["name"], "Ann");
        assert_eq!(v["cast"][0]["key"], "k-ann");
        assert_eq!(v["cast"][0]["plays"], 4);
        assert_eq!(v["cast"][0]["movies"], 1);
        assert_eq!(v["cast"][0]["shows"], 1);
        // The show first: three viewings of 40 minutes against one of the movie.
        assert_eq!(v["cast"][0]["titles"][0]["id"], 20);
        assert_eq!(v["cast"][0]["titles"][0]["plays"], 3);
        assert_eq!(v["cast"][0]["titles"][1]["id"], 10);
        assert_eq!(v["directors"].as_array().unwrap().len(), 2);
        assert_eq!(v["countries"][0]["name"], "France");
        assert_eq!(v["decades"][0]["decade"], 1990);
        assert_eq!(v["decades"][1]["decade"], 2000);
        assert_eq!(v["decades"][1]["plays"], 3);
        assert_eq!(v["marathon"]["plays"], 2);
        assert_eq!(v["marathon"]["minutes"].as_f64().unwrap(), 80.0);
        // Nothing marked watched yet: the show is going (played just now), nothing of the library is seen.
        assert_eq!(v["progress"]["going"], 1);
        assert_eq!(v["progress"]["shows"][0]["watched"], 0);
        assert_eq!(v["library"]["movies"], 1);
        assert_eq!(v["library"]["movies_seen"], 0);
        assert_eq!(v["library"]["never"][0]["id"], 10);
        db.view_mut(1, 22).view_count = 1;
        db.view_mut(1, 22).last_viewed_at = t;
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut stats(&db, &[], 30, None, &user).into_reader(), &mut b).unwrap(); b }).unwrap();
        assert_eq!(v["progress"]["going"], 1, "{v}");
        assert_eq!(v["progress"]["shows"][0]["watched"], 1);
        assert_eq!(v["progress"]["shows"][0]["total"], 2);
        db.view_mut(1, 23).view_count = 1;
        db.view_mut(1, 10).view_count = 1;
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut stats(&db, &[], 3660, Some(1), &user).into_reader(), &mut b).unwrap(); b }).unwrap();
        assert_eq!(v["progress"]["done"], 1, "{v}");
        assert!(v["prev"].is_null(), "everything: nothing to compare with");
        assert_eq!(v["library"]["episodes_seen"], 2);
        assert_eq!(v["library"]["shows_done"], 1);
    }

    #[test]
    fn watching_takes_things_off_the_watchlist() {
        let (mut db, user) = setup();
        assert_eq!(set_watchlist(&mut db, &user, &[10, 20], true).ok(), Some(2));
        assert_eq!(set_watchlist(&mut db, &user, &[10], true).ok(), Some(0));
        assert_eq!(watchlist_ids(&db, &user, "", None).len(), 2);
        db.view_mut(1, 10).view_count = 1;
        db.record_play(1, 10, false);
        // The show stays until every episode is watched.
        db.view_mut(1, 22).view_count = 1;
        db.record_play(1, 22, false);
        assert_eq!(watchlist_ids(&db, &user, "", None), vec![20]);
        db.view_mut(1, 23).view_count = 1;
        db.record_play(1, 23, false);
        assert!(watchlist_ids(&db, &user, "", None).is_empty());
    }

    #[test]
    fn activity_shows_who_did_what_unless_they_keep_it_to_themselves() {
        let (mut db, admin) = setup();
        let mut other: User = serde_json::from_value(json!({"id": 2, "username": "b", "full_name": "Lizzie", "password_hash": "", "salt": "", "admin": false, "created_at": 0})).unwrap();
        db.users.push(other.clone());
        db.items.get_mut(&22).unwrap().duration_ms = 1000;
        db.items.get_mut(&23).unwrap().duration_ms = 1000;
        db.items.get_mut(&21).unwrap().index = Some(2);
        db.history.push(crate::data::db::PlayEvent { user_id: 2, item_id: 22, at: 100, manual: false });
        { let v = db.view_mut(1, 23); v.view_offset_ms = 400; v.last_viewed_at = 300; }
        { let v = db.view_mut(2, 20); v.rating = Some(8.0); v.rated_at = 200; }
        db.view_mut(2, 10).watchlist_at = 50;
        let a = item_activity(&db, &admin, 20);
        let kinds: Vec<(u64, &str)> = a["entries"].as_array().unwrap().iter().map(|e| (e["user"].as_u64().unwrap(), e["kind"].as_str().unwrap())).collect();
        assert_eq!(kinds, vec![(1, "watching"), (2, "rated"), (2, "watched")]);
        assert_eq!(a["entries"][0]["progress"], 40);
        assert_eq!(a["entries"][2]["item"]["parentIndex"], 2);
        assert_eq!(a["people"][0]["me"], true);
        assert_eq!(a["people"][1]["name"], "Lizzie");
        // Lizzie keeps hers to herself: another (not an admin) sees only their own, an admin all.
        other.prefs.insert("shareActivity".into(), "0".into());
        db.users[1] = other;
        let third: User = serde_json::from_value(json!({"id": 3, "username": "c", "password_hash": "", "salt": "", "admin": false, "created_at": 0})).unwrap();
        db.users.push(third.clone());
        assert_eq!(item_activity(&db, &third, 20)["entries"].as_array().unwrap().len(), 1);
        assert_eq!(item_activity(&db, &admin, 20)["entries"].as_array().unwrap().len(), 3);
        assert_eq!(item_activity(&db, &admin, 10)["entries"][0]["kind"], "watchlist");
    }

    #[test]
    fn something_short_from_what_is_watched_and_the_watchlist() {
        let (mut db, user) = setup();
        db.items.get_mut(&10).unwrap().duration_ms = 90 * 60000;
        for (id, ix) in [(22, 1), (23, 2)] {
            let e = db.items.get_mut(&id).unwrap();
            e.duration_ms = 25 * 60000;
            e.index = Some(ix);
        }
        let t = now();
        db.view_mut(1, 20).watchlist_at = 1;
        db.view_mut(1, 10).watchlist_at = 2;
        // Nothing begun: the show on the watchlist gives its first episode; the movie is too long.
        assert_eq!(short_ids(&db, &user, 30, 10), vec![22]);
        // Episode 1 seen, the movie seen up to 20 minutes before its end.
        { let v = db.view_mut(1, 22); v.view_count = 1; v.last_viewed_at = t - 100; }
        { let v = db.view_mut(1, 10); v.view_offset_ms = 70 * 60000; v.last_viewed_at = t - 10; }
        assert_eq!(short_ids(&db, &user, 30, 10), vec![10, 23]);
        assert_eq!(short_ids(&db, &user, 22, 10), vec![10]);
        assert_eq!(short_ids(&db, &user, 30, 1), vec![10]);
        assert!(short_ids(&db, &user, 15, 10).is_empty());
    }
}

/// The owner's dashboard against an app with plays going on.
#[cfg(test)]
mod dashboard_tests {
    use super::*;
    use crate::server::{Playing, Viewer};
    use std::io::Read;
    use std::time::{Duration, Instant};

    fn json_of(r: Resp) -> Value {
        let mut b = vec![];
        let _ = r.into_reader().read_to_end(&mut b);
        serde_json::from_slice(&b).unwrap()
    }

    fn playing(user: u64, state: &str, method: &str, client: &str, height: u32, audio: Option<u32>, viewer: Viewer, ago: u64) -> Playing {
        Playing { user_id: user, item_id: 1, offset_ms: 600_000, state: state.into(), method: method.into(), updated: Instant::now().checked_sub(Duration::from_secs(ago)).unwrap(),
            client: client.into(), height, audio, viewer, session_at: 0, watched_ms: 0 }
    }

    /// Heat in 4K HDR with English 5.1 (the default) and German stereo. The admin paused it in the browser
    /// and then jumped: a converted stream to 1080p with the German sound runs since. The kid plays it as it
    /// is on a TV from far away. Each play is one entry joining what the player said and how the stream goes.
    #[test]
    fn the_dashboard_joins_each_play_with_its_stream_and_lists_who_is_about() {
        let (app, root) = crate::server::tests::test_app("dashboard-now");
        {
            let mut db = app.db.lock().unwrap();
            let mut it: crate::data::db::Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat", "year": 1995,
                "duration_ms": 6_000_000, "added_at": 0, "updated_at": 7})).unwrap();
            it.file = Some(crate::data::db::MediaFile { path: "/m/heat.mkv".into(), container: "mkv".into(), bitrate: 40_000_000, streams: vec![
                serde_json::from_value(json!({"kind": "video", "index": 0, "codec": "hevc", "height": 2160, "width": 3840, "color_transfer": "smpte2084"})).unwrap(),
                serde_json::from_value(json!({"kind": "audio", "index": 1, "codec": "ac3", "channels": 6, "language": "eng", "default": true})).unwrap(),
                serde_json::from_value(json!({"kind": "audio", "index": 2, "codec": "aac", "channels": 2, "language": "ger"})).unwrap()], ..Default::default() });
            db.items.insert(1, it);
            db.record_play_at(2, 1, false, 123);
            // Converted by the graphics chip (not looked for in tests).
            db.settings.hw_accel = "nvenc".into();
        }
        let home = Viewer { device: "Chrome on Windows".into(), ip: "192.168.1.5".into(), local: true };
        app.playing.lock().unwrap().insert("a".into(), playing(1, "paused", "direct", "web", 0, None, Viewer::default(), 10));
        app.progressive.lock().unwrap().insert("b".into(), playing(1, "playing", "transcode", "", 1080, Some(2), home, 0));
        app.playing.lock().unwrap().insert("c".into(), playing(2, "playing", "direct", "Plex for Samsung", 0, None, Viewer::default(), 0));
        let t = now();
        {
            let mut seen = app.stats.seen.lock().unwrap();
            seen.insert(1, crate::admin::stats::Seen { at: t, ip: "192.168.1.5".into(), agent: "Chrome".into() });
            seen.insert(2, crate::admin::stats::Seen { at: t - 1000, ip: "8.8.8.8".into(), agent: "Firefox".into() });
        }
        app.stats.user_bps.lock().unwrap().insert(1, 5000);
        app.stats.samples.lock().unwrap().push_back(crate::admin::stats::Sample { at: t, out_bps: 5000, streams: 2, transcodes: 1, ..Default::default() });
        let d = json_of(dashboard(&app));
        let realtime = json_of(stats_range(&app, "bogus"));
        let week = json_of(stats_range(&app, "7d"));
        let _ = std::fs::remove_dir_all(&root);

        let p = d["playing"].as_array().unwrap();
        assert_eq!(p.len(), 2, "{d}");
        let a = &p[0];
        assert_eq!([&a["user_id"], &a["state"], &a["offset"], &a["method"], &a["stream"], &a["client"], &a["ip"], &a["local"], &a["height"], &a["year"], &a["out_bps"]],
            [&json!(1), &json!("playing"), &json!(600_000), &json!("transcode"), &json!("progressive"), &json!("Chrome on Windows"), &json!("192.168.1.5"), &json!(true), &json!(1080), &json!(1995), &json!(5000)],
            "a stream started after the last pause plays");
        assert_eq!(a["thumb"], json!("/library/metadata/1/thumb?v=7"));
        assert_eq!(a["video"], json!({"height": 2160, "codec": "hevc", "profile": "", "hdr": true, "action": "transcode", "out_codec": "h264", "out_height": 1080, "hw": true, "helper": false}));
        assert_eq!((&a["audio"]["language"], &a["audio"]["action"], &a["audio"]["out_codec"], &a["audio"]["out_channels"]), (&json!("ger"), &json!("transcode"), &json!("aac"), &json!(2)));
        assert_eq!(a["source"], json!({"container": "mkv", "height": 2160, "video_codec": "hevc", "bitrate": 40_000_000}));
        let k = &p[1];
        assert_eq!([&k["user_id"], &k["method"], &k["stream"], &k["client"], &k["ip"], &k["local"], &k["height"]],
            [&json!(2), &json!("direct"), &json!("player"), &json!("Plex for Samsung"), &json!("8.8.8.8"), &json!(false), &Value::Null]);
        assert_eq!((&k["video"]["action"], &k["video"]["out_height"]), (&json!("copy"), &json!(2160)));
        assert_eq!((&k["audio"]["language"], &k["audio"]["action"], &k["audio"]["out_channels"]), (&json!("eng"), &json!("copy"), &json!(6)), "the default track as it is");
        let users = d["users"].as_array().unwrap();
        assert_eq!(users.iter().map(|u| (u["id"].as_u64().unwrap(), u["active"].as_bool().unwrap(), u["playing"].as_u64().unwrap())).collect::<Vec<_>>(), [(1, true, 1), (2, false, 1)]);
        assert_eq!((&users[1]["last_play"], &users[1]["client"], &users[0]["out_bps"]), (&json!(123), &json!("Firefox"), &json!(5000)));
        assert_eq!((&d["current"]["streams"], &d["samples"].as_array().unwrap().len(), &d["active_seconds"]), (&json!(2), &1, &json!(ACTIVE_SECONDS)));
        assert_eq!((&realtime["range"], &week["range"]), (&json!("realtime"), &json!("7d")));
        assert!(week["step"].as_u64().unwrap() > realtime["step"].as_u64().unwrap());
    }
}
