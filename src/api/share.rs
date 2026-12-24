//! Guest links: an admin makes a link to one movie or episode; whoever has it watches in the browser without
//! an account, until it ends (days) or was started as often as allowed. Starting it gives a viewing a key,
//! good for twelve hours, so loading the page again or pausing for dinner does not count anew.
//! A guest reaches only the addresses here: this title's text, poster, video and subtitles. The streams run
//! through the usual handlers with a list of allowed parameters (no download), as a person who is no admin,
//! so the limits for people outside the home network hold. Nothing a guest does changes anyone's watch state.

use crate::api::handlers;
use crate::data::db::{random_hex, Db, Item, ItemKind, Share, User};
use crate::playback::transcode::{self, Method};
use crate::server::*;
use serde_json::{json, Value};
use std::sync::Arc;

const VIEWING_SECS: u64 = 12 * 3600;
const MAX_DAYS: u64 = 90;
const MAX_PLAYS: u64 = 100;
const MAX_LINKS: usize = 200;
/// What a guest's player may ask of a stream; anything else in the address is dropped.
const STREAM_PARAMS: &[&str] = &["offset", "quality", "audio", "subtitle", "part", "videoCodecs", "from"];

fn now() -> u64 { crate::data::db::now() }

fn over() -> Resp { fail(404, "This link is no longer valid") }

pub(super) fn shareable(it: &Item) -> bool {
    matches!(it.kind, ItemKind::Movie | ItemKind::Episode) && it.file.is_some()
}

/// Links that ended and that nobody is watching through any more go.
fn tidy(db: &mut Db) {
    let t = now();
    for s in &mut db.shares { s.viewings.retain(|v| v.1 > t); }
    db.shares.retain(|s| s.expires_at > t || !s.viewings.is_empty());
}

fn title_of(db: &Db, it: &Item) -> (String, Option<(Option<u32>, Option<u32>)>, String) {
    if it.kind != ItemKind::Episode { return (it.title.clone(), None, String::new()); }
    let season = it.parent_id.and_then(|p| db.items.get(&p));
    let show = season.and_then(|s| if s.kind == ItemKind::Show { Some(s) } else { s.parent_id.and_then(|p| db.items.get(&p)) });
    (show.map(|s| s.title.clone()).unwrap_or_default(), Some((season.and_then(|s| s.index), it.index)), it.title.clone())
}

fn share_json(db: &Db, s: &Share, base: &str) -> Option<Value> {
    let it = db.items.get(&s.item)?;
    let (title, episode, episode_title) = title_of(db, it);
    let link = format!("{base}/#/watch/{}", s.code);
    Some(json!({"code": s.code, "item": s.item, "title": title, "season": episode.and_then(|e| e.0), "episode": episode.and_then(|e| e.1),
        "episodeTitle": episode_title, "note": s.note, "createdAt": s.created_at, "expiresAt": s.expires_at,
        "maxPlays": s.max_plays, "plays": s.plays, "active": s.expires_at > now() && (s.max_plays == 0 || s.plays < s.max_plays),
        "link": link, "qr": crate::accounts::totp::qr_svg(&link)}))
}

/// GET /api/shares: the links there are, the newest first. `publicUrl`: a public address is set, so the
/// links lead to the server from outside as well.
pub fn list(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    if !user.admin { return fail(403, "Only for admins"); }
    let mut db = app.db.lock().unwrap();
    if !db.settings.guest_links { return fail(404, "Guest links are switched off in the settings"); }
    tidy(&mut db);
    let base = base_url(&db, ctx);
    ok(json!({"shares": db.shares.iter().rev().filter_map(|s| share_json(&db, s, &base)).collect::<Vec<_>>(),
        "publicUrl": !db.settings.public_url.trim().is_empty()}))
}

/// POST /api/shares {item, days (3), plays (1; 0 = no limit), note}: a new link.
pub fn create(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    if !user.admin { return fail(403, "Only for admins"); }
    let b = &ctx.body;
    let Some(item) = b["item"].as_u64().or_else(|| b["item"].as_str().and_then(|s| s.parse().ok())) else { return fail(400, "item is needed") };
    let days = b["days"].as_u64().unwrap_or(3).clamp(1, MAX_DAYS);
    let plays = b["plays"].as_u64().unwrap_or(1).min(MAX_PLAYS) as u32;
    let note: String = b["note"].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(60).collect();
    let mut db = app.db.lock().unwrap();
    if !db.settings.guest_links { return fail(404, "Guest links are switched off in the settings"); }
    if !db.items.get(&item).is_some_and(shareable) { return fail(400, "Only a movie or an episode can be shared with a guest link"); }
    tidy(&mut db);
    if db.shares.len() >= MAX_LINKS { return fail(409, "There are too many guest links; end some first"); }
    let s = Share { code: random_hex(16), item, by: user.id, note, created_at: now(), expires_at: now() + days * 86400, max_plays: plays, plays: 0, viewings: vec![] };
    let v = share_json(&db, &s, &base_url(&db, ctx));
    db.shares.push(s);
    drop(db);
    app.save();
    ok(v.unwrap_or_default())
}

/// DELETE /api/shares/{code}: ends a link, also for whoever is watching (nothing more is sent on their next request).
pub fn end(app: &Arc<App>, user: &User, code: &str) -> Resp {
    if !user.admin { return fail(403, "Only for admins"); }
    let mut db = app.db.lock().unwrap();
    let before = db.shares.len();
    db.shares.retain(|s| s.code != code);
    if db.shares.len() == before { return fail(404, "Not found"); }
    drop(db);
    app.save();
    ok(json!({"ok": true}))
}

/// The person a guest's streams run as: `u` without an admin's rights and downloads.
pub(super) fn as_guest(u: &User) -> User {
    let mut u = u.clone();
    u.admin = false;
    u.allow_download = Some(false);
    u
}

/// The link with this code as it stands, its title and the person its streams run as: the admin who made it,
/// without an admin's rights. None: unknown, switched off, the title or the admin is gone.
fn find(db: &Db, code: &str) -> Option<(Share, Item, User)> {
    if !db.settings.guest_links { return None; }
    let s = db.shares.iter().find(|s| crate::accounts::auth::same(&s.code, code))?;
    let it = db.items.get(&s.item).filter(|i| shareable(i))?;
    let u = as_guest(db.user(s.by).filter(|u| u.admin)?);
    db.can_see_item(&u, it).then(|| (s.clone(), it.clone(), u))
}

fn watching(s: &Share, key: &str) -> bool {
    s.viewings.iter().any(|(k, until)| *until > now() && crate::accounts::auth::same(k, key))
}

fn startable(s: &Share) -> bool { s.expires_at > now() && (s.max_plays == 0 || s.plays < s.max_plays) }

/// GET /api/share/{code}?key=: what the guest sees; the tracks to choose from only while watching.
pub fn info(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let Some((s, it, user)) = find(&db, code) else { return over() };
    let playing = ctx.param("key").is_some_and(|k| watching(&s, k));
    if !playing && !startable(&s) { return over(); }
    ok(guest_json(&db, &s, &it, &user, playing))
}

fn guest_json(db: &Db, s: &Share, it: &Item, user: &User, playing: bool) -> Value {
    let mut v = title_json(db, it, user, playing);
    v["from"] = json!(db.user(s.by).map(|u| u.display_name()));
    v["expiresAt"] = json!(s.expires_at);
    v["playsLeft"] = json!((s.max_plays > 0).then(|| s.max_plays.saturating_sub(s.plays)));
    v["poster"] = json!(format!("/api/share/{}/poster", s.code));
    v["playing"] = json!(playing);
    v
}

/// A title for a guest's page; `playing`: with the audio tracks, subtitles and parts for the player.
pub(super) fn title_json(db: &Db, it: &Item, user: &User, playing: bool) -> Value {
    let (title, episode, episode_title) = title_of(db, it);
    let mut v = json!({"title": title, "season": episode.and_then(|e| e.0), "episode": episode.and_then(|e| e.1), "episodeTitle": episode_title,
        "year": it.year, "summary": it.summary, "duration": it.duration_ms, "genres": it.genres, "contentRating": it.content_rating});
    if playing {
        let full = item_json(db, user, it, true);
        let m = &full["Media"][0];
        let of = |x: &Value, keys: &[&str]| Value::Object(keys.iter().map(|k| (k.to_string(), x[*k].clone())).collect());
        v["audio"] = m["streams"].as_array().into_iter().flatten().filter(|x| x["kind"] == "audio").map(|x| of(x, &["index", "language", "codec", "channels", "title"])).collect();
        v["subtitles"] = m["subtitles"].as_array().into_iter().flatten().enumerate().map(|(i, x)| {
            let mut o = of(x, &["language", "title", "forced", "sdh"]);
            o["n"] = json!(x["key"].as_str().and_then(|k| k.rsplit('/').next()));
            // Made of pictures: burned into the video (?subtitle=index) instead of shown as text.
            o["picture"] = json!(x["embedded"] == true && transcode::is_picture_subtitle(x["codec"].as_str().unwrap_or("")));
            o["index"] = json!(i);
            o
        }).collect();
        v["parts"] = it.all_files().iter().map(|f| json!(f.duration_ms)).collect();
        v["height"] = m["height"].clone();
    }
    v
}

/// POST /api/share/{code}/start {key}: starts a viewing (counted) → {key, …}; with the key of one still
/// running, that one goes on and nothing is counted.
pub fn start(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let mut db = app.db.lock().unwrap();
    let Some((mut s, it, user)) = find(&db, code) else { return over() };
    let old = ctx.body["key"].as_str().filter(|k| watching(&s, k)).map(String::from);
    let key = match old {
        Some(k) => k,
        None => {
            if !startable(&s) { return over(); }
            let key = random_hex(16);
            let Some(x) = db.shares.iter_mut().find(|x| x.code == s.code) else { return over() };
            x.plays = x.plays.saturating_add(1);
            x.viewings.retain(|v| v.1 > now());
            x.viewings.push((key.clone(), now() + VIEWING_SECS));
            s = x.clone();
            key
        }
    };
    let mut v = guest_json(&db, &s, &it, &user, true);
    drop(db);
    app.save();
    v["key"] = json!(key);
    ok(v)
}

/// GET /api/share/{code}/poster: only this title's (an episode's: its show's).
pub fn poster(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let (it, user) = {
        let db = app.db.lock().unwrap();
        let Some((s, it, user)) = find(&db, code) else { return over() };
        if !startable(&s) && s.viewings.iter().all(|v| v.1 <= now()) { return over(); }
        (it, user)
    };
    poster_of(app, ctx, &it, &user)
}

/// A title's poster; an episode's: its show's.
pub(super) fn poster_of(app: &Arc<App>, ctx: &Ctx, it: &Item, user: &User) -> Resp {
    let id = {
        let db = app.db.lock().unwrap();
        let mut top = it;
        while let Some(p) = top.parent_id.and_then(|p| db.items.get(&p)) { top = p; }
        top.id
    };
    handlers::thumb(app, user, &id.to_string(), ctx.num("w").map(|w| w.min(1000) as u32), 1)
}

/// GET /api/share/{code}/{key}/stream/{what}: while a viewing runs, how the title plays here ("decision"), the
/// file itself ("file"), converted ("video.mp4") or a text subtitle ("subtitles", {n}).
pub fn stream(app: &Arc<App>, ctx: &Ctx, code: &str, key: &str, what: &[&str]) -> Resp {
    let (it, user) = {
        let db = app.db.lock().unwrap();
        let Some((s, it, user)) = find(&db, code) else { return over() };
        if !watching(&s, key) { return over(); }
        (it, user)
    };
    stream_item(app, ctx, &it, &user, what)
}

/// The video of a title for a guest, run as `user` (see as_guest).
pub(super) fn stream_item(app: &Arc<App>, ctx: &Ctx, it: &Item, user: &User, what: &[&str]) -> Resp {
    let (limit, boost, converting) = { let st = app.settings(); (st.remote_max_mbps, st.boost_dialogue, st.transcoding_enabled) };
    let params = ctx.params.iter().filter(|(k, _)| STREAM_PARAMS.iter().any(|p| p.eq_ignore_ascii_case(k))).cloned().collect();
    let c = Ctx { method: ctx.method.clone(), path: ctx.path.clone(), params, body: Value::Null, user: None, host: ctx.host.clone(), range: ctx.range.clone(), token: None,
        remote: ctx.remote, remote_trusted: ctx.remote_trusted, lan_extra: ctx.lan_extra, device: ctx.device.clone() };
    let id = it.id.to_string();
    match what {
        ["decision"] => {
            let Some(f) = it.part(c.num("part").unwrap_or(0) as usize) else { return fail(404, "No such part") };
            let req = handlers::transcode_request(limit, boost, &c);
            let d = transcode::decide(f, &req);
            let offset = c.param("offset").and_then(|o| o.parse::<f64>().ok()).unwrap_or(0.0).max(0.0);
            let start = if d.method == Method::Direct { offset } else { transcode::stream_start(&app.settings(), f, &d, &req, offset) };
            let allowed = d.method != Method::Transcode || (converting && user.allow_transcode != Some(false));
            ok(json!({"method": d.method, "allowed": allowed, "start": start}))
        }
        // Only what plays as it is goes out as the file; the rest is converted for the browser (and so the
        // bitrate limit for people outside the home network holds).
        ["file"] => {
            let Some(f) = it.part(c.num("part").unwrap_or(0) as usize) else { return fail(404, "No such part") };
            if transcode::decide(f, &handlers::transcode_request(limit, boost, &c)).method != Method::Direct { return fail(403, "This file is converted for guests"); }
            handlers::direct_file(app, &c, user, &id)
        }
        ["video.mp4"] => handlers::progressive(app, &c, user, &id),
        ["subtitles", n] => handlers::subtitles(app, &c, user, &id, n),
        _ => fail(404, "Not found"),
    }
}
