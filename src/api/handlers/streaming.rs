//! Playback: progress and sessions, direct play with seeking, transcoding (progressive MP4 and HLS) and subtitles.

use super::*;
use crate::playback::helper;

/// Progress from a player. Passing the watched point (by default the earlier of
/// 90 % and the first credits marker) counts one viewing and
/// clears the resume point.
/// On a channel: how much of a title's beginning may be missed for it to count as watched.
const CHANNEL_LATE_MS: u64 = 3 * 60_000;

pub fn timeline(app: &Arc<App>, user: &User, iid: u64, time_ms: u64, state: &str, client: String, viewer: Viewer, channel: bool) -> Resp {
    let mut watched_now = false;
    let mut also_watched: Vec<u64> = vec![];
    // Stopped from the dashboard: the player hears it now (and may start again).
    let stopped_by_owner = app.stop_seen(user.id, iid).filter(|_| state != "stopped");
    // Screen time: up, or bedtime, stops the player (said as the owner's stop is); else the minutes left.
    let screen = if state == "stopped" { None } else { Some(app.screen_verdict(user)) };
    let screen_stop = screen.as_ref().and_then(|v| v.refused.clone());
    // How long this play has played so far (a channel's title counts as watched only when seen nearly whole).
    let played_ms = if channel { app.playing.lock().unwrap().get(&format!("{}:{}", user.id, iid)).map(|p| p.session().watched_ms).unwrap_or(0) } else { 0 };
    {
        let mut db = app.db.lock().unwrap();
        let channel_marks = db.settings.channels_mark_watched;
        let Some(it) = db.items.get(&iid) else { return fail(404, "Not found") };
        if !db.can_see_item(user, it) { return fail(403, "You don't have access to this library"); }
        let duration = it.duration_ms;
        let watched_at = db::watched_at_ms(db.settings.played_at_behaviour, db.settings.watched_threshold_percent, duration, &db.credits_markers(it));
        let v = db.view_mut(user.id, iid);
        v.last_viewed_at = now();
        if channel {
            // On a channel (api::channels) no resume point. Watched only with "Channels mark watched" on, and when
            // it played to its end from (nearly) its beginning: switched on at most CHANNEL_LATE_MS in.
            if channel_marks && duration > 0 && time_ms >= watched_at && played_ms + CHANNEL_LATE_MS >= watched_at && !v.finished {
                v.view_count += 1;
                v.finished = true;
                v.view_offset_ms = 0;
                watched_now = true;
            }
        } else if duration > 0 && time_ms >= watched_at {
            if !v.finished {
                v.view_count += 1;
                v.finished = true;
                watched_now = true;
            }
            v.view_offset_ms = 0;
        } else {
            v.finished = false;
            // Less than a minute in (a look in, a wrong click) leaves no resume point: the title has not begun.
            v.view_offset_ms = if time_ms < db::SESSION_MIN_MS { 0 } else { time_ms };
        }
        if watched_now {
            db.record_play(user.id, iid, false);
            // A file with several episodes was watched to its end: the others are seen too.
            for m in db.file_mates(iid) {
                let m = db.items.get(&m).and_then(|i| i.version_of()).unwrap_or(m);
                let v = db.view_mut(user.id, m);
                let first = v.view_count == 0;
                v.view_count = v.view_count.max(1);
                v.last_viewed_at = now();
                v.view_offset_ms = 0;
                if first { db.record_play(user.id, m, true); also_watched.push(m); }
            }
        }
    }
    // Which player it is, so a plugin can act per device (dim only the living room).
    let player = json!({"device": viewer.device, "ip": viewer.ip, "local": viewer.local, "client": client});
    let key = format!("{}:{}", user.id, iid);
    // The play so far (for the statistics): carried from report to report,
    // counting the time between two while it was playing.
    let (before, entry) = {
        let map = app.playing.lock().unwrap();
        let before = map.get(&key).cloned();
        let (session_at, mut watched_ms) = before.as_ref().map(|b| (b.session_at, b.watched_ms)).unwrap_or((now(), 0));
        if let Some(b) = before.as_ref().filter(|b| b.state == "playing") {
            watched_ms += (b.updated.elapsed().as_millis() as u64).min(30_000);
        }
        (before.map(|b| b.state), Playing { user_id: user.id, item_id: iid, offset_ms: time_ms, state: state.into(), method: "player".into(), updated: Instant::now(), client, height: 0, audio: None, viewer, session_at, watched_ms })
    };
    if let Some(message) = screen_stop {
        let ended = app.playing.lock().unwrap().remove(&key);
        app.close_sessions(ended.into_iter().chain([entry]).collect());
        app.save();
        app.fire("playback.stopped", json!({"id": iid, "user": user.username, "time": time_ms, "screen_time": true, "player": player}));
        return ok(json!({"ok": false, "stopped": true, "screenTime": true, "message": message, "watched": watched_now}));
    }
    if let Some(message) = stopped_by_owner {
        let ended = app.playing.lock().unwrap().remove(&key);
        app.close_sessions(ended.into_iter().chain([entry]).collect());
        app.save();
        app.fire("playback.stopped", json!({"id": iid, "user": user.username, "time": time_ms, "by_owner": true, "player": player}));
        return ok(json!({"ok": false, "stopped": true, "message": message, "watched": watched_now}));
    }
    if state == "stopped" {
        app.playing.lock().unwrap().remove(&key);
        app.close_sessions(vec![entry]);
    } else {
        app.playing.lock().unwrap().insert(key, entry);
        match before {
            None => app.fire("playback.started", json!({"id": iid, "user": user.username, "time": time_ms, "state": state, "player": player})),
            // Paused or playing again (not every 10-second report).
            Some(b) if b != state => app.fire("playback.progress", json!({"id": iid, "user": user.username, "time": time_ms, "state": state, "player": player})),
            _ => {}
        }
    }
    app.save();
    if state == "stopped" { app.fire("playback.stopped", json!({"id": iid, "user": user.username, "time": time_ms, "player": player})); }
    if watched_now { app.fire("playback.watched", json!({"id": iid, "user": user.username, "time": time_ms, "player": player})); }
    for m in also_watched { app.fire("playback.watched", json!({"id": m, "user": user.username, "manual": true})); }
    let mut out = json!({"ok": true, "watched": watched_now});
    if let Some(left) = screen.and_then(|v| v.minutes_left) { out["minutesLeft"] = json!(left); }
    ok(out)
}

pub fn sessions(app: &Arc<App>, user: &User) -> Resp {
    let db = app.db.lock().unwrap();
    let mut all: Vec<(Playing, &str)> = vec![];
    for p in app.playing.lock().unwrap().values() { all.push((p.clone(), "player")); }
    for p in app.progressive.lock().unwrap().values() { all.push((p.clone(), "progressive")); }
    for s in app.hls.lock().unwrap().values() {
        all.push((Playing { user_id: s.user_id, item_id: s.item_id, offset_ms: 0, state: "playing".into(), method: format!("{:?}", s.method).to_lowercase(), updated: s.last_access, client: format!("hls {}", s.id), height: s.height, audio: s.audio, viewer: s.viewer.clone(), session_at: 0, watched_ms: 0 }, "hls"));
    }
    let list: Vec<Value> = all.iter().filter(|(p, _)| user.admin || p.user_id == user.id).map(|(p, kind)| {
        let it = db.items.get(&p.item_id);
        json!({"user": db.user(p.user_id).map(|u| u.display_name()), "item": p.item_id, "title": it.map(|i| i.title.clone()),
            "type": it.map(|i| i.kind.as_str()), "offset": p.offset_ms, "duration": it.map(|i| i.duration_ms), "state": p.state,
            "method": p.method, "stream": kind, "client": p.client})
    }).collect();
    ok(json!({"MediaContainer": {"size": list.len(), "Metadata": list, "transcodes": app.active_transcodes()}}))
}


/// The player's request, held to the bitrate limit for people outside the home network.
/// (Takes the limit instead of the app: callers may already hold the library lock.)
pub fn transcode_request(limit: u32, boost_dialogue: bool, ctx: &Ctx) -> transcode::Request {
    let mut req = transcode_request_plain(ctx);
    req.boost_dialogue = boost_dialogue;
    if limit > 0 && !ctx.is_local() {
        let cap = limit.saturating_mul(1000);
        if req.max_kbps == 0 || req.max_kbps > cap { req.max_kbps = cap; }
    }
    req
}

fn transcode_request_plain(ctx: &Ctx) -> transcode::Request {
    let (mut h, mut kb) = transcode::quality(ctx.param("quality").unwrap_or("original"));
    if let Some(x) = ctx.num("maxVideoHeight").or(ctx.num("height")) { h = x as u32; }
    if let Some(x) = ctx.num("maxVideoBitrate").or(ctx.num("bitrate")) { kb = x as u32; }
    let list = |k: &str| ctx.param(k).map(|s| s.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    transcode::Request {
        max_height: h,
        max_kbps: kb,
        force_transcode: ctx.param("transcode") == Some("1") || ctx.num("subtitle").is_some(),
        audio_stream: ctx.num("audio").map(|a| a as u32),
        extra_video: list("videoCodecs"),
        extra_containers: list("containers"),
        video_quality: ctx.num("videoQuality").map(|q| q.min(99) as u32),
        h264_level: ctx.param("level").and_then(transcode::parse_level),
        burn_subtitle: ctx.num("subtitle").map(|n| n as u32),
        boost_dialogue: false,
        native: ctx.param("native") == Some("1"),
    }
}

/// The item and one of its files: `part` 0 is the file, 1 … the further parts
/// of a split movie (?part= on the streaming addresses).
pub(super) fn playable_file(app: &Arc<App>, user: &User, iid: &str, part: usize) -> Result<(Item, db::MediaFile), Resp> {
    let db = app.db.lock().unwrap();
    let it = iid.parse::<u64>().ok().and_then(|i| db.items.get(&i)).ok_or_else(|| fail(404, "Not found"))?;
    if !db.can_see_item(user, it) { return Err(fail(403, "You don't have access to this library")); }
    if it.file.is_none() { return Err(fail(400, "This entry has no video file")); }
    let f = it.part(part).cloned().ok_or_else(|| fail(404, "No such part"))?;
    let it = it.clone();
    drop(db);
    if !app.may_send(Path::new(&f.path), false) { return Err(fail(403, "This file is outside the library folders")); }
    Ok((it, f))
}

fn part_of(ctx: &Ctx) -> usize {
    ctx.num("part").map(|n| n as usize).unwrap_or(0)
}

/// Sends the original file, honouring Range requests so players can seek.
/// The owner stopped this playback a moment ago: no new stream for it yet.
fn remote_refusal(app: &Arc<App>, ctx: &Ctx, user: &User, item: u64) -> Option<Resp> {
    if user.admin || !app.remote_plays_over_limit(user.id, item, !ctx.is_local()) { return None; }
    Some(js(403, json!({"error": "You are already playing as many videos outside the home network as is allowed", "status": 403})))
}

/// Screen time is up or it is bedtime (accounts::screen_time): nothing starts.
pub fn screen_refusal(app: &Arc<App>, user: &User) -> Option<Resp> {
    if user.admin { return None; }
    let m = app.screen_verdict(user).refused?;
    Some(js(403, json!({"error": m, "status": 403, "screenTime": true})))
}

fn stop_refusal(app: &Arc<App>, user: &User, item: u64) -> Option<Resp> {
    let m = app.stopped(user.id, item)?;
    Some(js(403, json!({"error": if m.is_empty() { "The owner stopped this playback".to_string() } else { m.clone() }, "status": 403, "stopped": true, "message": m})))
}

pub fn direct_file(app: &Arc<App>, ctx: &Ctx, user: &User, iid: &str) -> Resp {
    let (it, f) = match playable_file(app, user, iid, part_of(ctx)) { Ok(x) => x, Err(r) => return r };
    if ctx.param("download") != Some("1") {
        if let Some(r) = stop_refusal(app, user, it.id) { return r; }
        if let Some(r) = remote_refusal(app, ctx, user, it.id) { return r; }
        if let Some(r) = screen_refusal(app, user) { return r; }
    }
    if ctx.param("download") == Some("1") && !crate::playback::downloads::may_download(user) { return decision_fail(403, 2011); }
    if ctx.param("optimized") == Some("1") {
        let Some(p) = crate::api::actions::optimized_file(app, &it) else { return fail(404, "There is no optimized version") };
        return serve_file(&p, "video/mp4", ctx.range.as_deref(), ctx.param("download") == Some("1"));
    }
    serve_file(Path::new(&f.path), transcode::content_type(&f.container), ctx.range.as_deref(), ctx.param("download") == Some("1"))
}

pub fn serve_file(path: &Path, ctype: &str, range: Option<&str>, download: bool) -> Resp {
    let name = download.then(|| path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    serve_file_as(path, ctype, range, name.as_deref())
}

/// "attachment; filename=…" for any name: a plain fallback plus the UTF-8 one.
pub fn attachment(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() && c != '"' && c != '\\' { c } else { '_' }).collect();
    let mut enc = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { enc.push(b as char) } else { enc.push_str(&format!("%{b:02X}")) }
    }
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{enc}")
}

/// Sends a file; with `download` the browser saves it under that name.
pub fn serve_file_as(path: &Path, ctype: &str, range: Option<&str>, download: Option<&str>) -> Resp {
    let Ok(mut file) = std::fs::File::open(path) else { return decision_fail(404, 2012) };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut h = base_headers();
    h.push(header("Content-Type", ctype));
    h.push(header("Accept-Ranges", "bytes"));
    if let Some(name) = download {
        h.push(header("Content-Disposition", &attachment(name)));
    }
    if let Some(r) = range {
        match parse_range(r, size) {
            Some((start, end)) if start < size && end >= start => {
                let _ = file.seek(SeekFrom::Start(start));
                let len = end - start + 1;
                h.push(header("Content-Range", &format!("bytes {start}-{end}/{size}")));
                return Response::new(StatusCode(206), h, Box::new(file.take(len)) as Box<dyn Read + Send>, Some(len as usize), None);
            }
            _ => {
                let mut h = base_headers();
                h.push(header("Content-Range", &format!("bytes */{size}")));
                return Response::new(StatusCode(416), h, Box::new(std::io::empty()) as Box<dyn Read + Send>, Some(0), None);
            }
        }
    }
    Response::new(StatusCode(200), h, Box::new(file) as Box<dyn Read + Send>, Some(size as usize), None)
}

pub fn parse_range(r: &str, size: u64) -> Option<(u64, u64)> {
    let r = r.trim().strip_prefix("bytes=")?;
    let first = r.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    if size == 0 {
        return None;
    }
    if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        return Some((size.saturating_sub(n), size - 1));
    }
    let start: u64 = a.parse().ok()?;
    let end = if b.is_empty() { size - 1 } else { b.parse::<u64>().ok()?.min(size - 1) };
    Some((start, end))
}

/// Kills ffmpeg when the player goes away.
struct ChildStream {
    child: helper::Runner,
    out: Box<dyn Read + Send>,
    app: Arc<App>,
    key: String,
    user: u64,
    item: u64,
    reads: u32,
}

impl Read for ChildStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // Stopped from the dashboard? (Looked at every 64 reads, not on each one.)
        self.reads = self.reads.wrapping_add(1);
        if self.reads % 64 == 0 && self.app.stopped(self.user, self.item).is_some() {
            return Err(std::io::Error::new(std::io::ErrorKind::ConnectionAborted, "stopped by the owner"));
        }
        self.out.read(buf)
    }
}

impl Drop for ChildStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.app.progressive.lock().unwrap().remove(&self.key);
    }
}

/// An error carrying a playback decision code and its message.
pub fn decision_fail(status: u16, code: u32) -> Resp {
    js(status, json!({"error": transcode::decision_text(code), "status": status, "decisionCode": code}))
}

/// Held from the limit check until the new stream is counted, so streams started at the same moment
/// can't all pass the check before any of them is running.
static STARTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn check_transcode_allowed(app: &Arc<App>, user: &User, method: &Method) -> Option<Resp> {
    if *method != Method::Transcode {
        return None;
    }
    if user.allow_transcode == Some(false) || !app.settings().transcoding_enabled {
        // Direct play isn't possible and this account may not convert.
        return Some(decision_fail(403, 2000));
    }
    let settings = app.settings();
    let mut max = settings.max_transcodes;
    // Separate limits for the graphics chip and the processor (every conversion uses the same one).
    if settings.max_gpu_transcodes > 0 || settings.max_cpu_transcodes > 0 {
        let own = if transcode::effective_hw(&settings) == "none" { settings.max_cpu_transcodes } else { settings.max_gpu_transcodes };
        if own > 0 && (max == 0 || own < max) { max = own; }
    }
    if max > 0 && app.active_transcodes() >= max {
        return Some(decision_fail(503, 4010));
    }
    None
}

/// Any container in, fragmented MP4 (H.264 + AAC) out, streamed while ffmpeg works.
pub fn progressive(app: &Arc<App>, ctx: &Ctx, user: &User, iid: &str) -> Resp {
    let (it, f) = match playable_file(app, user, iid, part_of(ctx)) { Ok(x) => x, Err(r) => return r };
    let req = { let st = app.settings(); transcode_request(st.remote_max_mbps, st.boost_dialogue, ctx) };
    let mut d = transcode::decide(&f, &req);
    if d.method == Method::Direct {
        d.method = Method::Remux;
    }
    if let Some(r) = stop_refusal(app, user, it.id) { return r; }
    if let Some(r) = remote_refusal(app, ctx, user, it.id) { return r; }
    if let Some(r) = screen_refusal(app, user) { return r; }
    let _turn = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = check_transcode_allowed(app, user, &d.method) {
        return r;
    }
    let settings = app.settings();
    let offset = ctx.param("offset").and_then(|o| o.parse::<f64>().ok()).unwrap_or(0.0).max(0.0);
    let args = transcode::progressive_args(&settings, &f, &d, &req, offset);
    // A conversion goes to the transcode helper when one is set and answers (made for its hardware).
    let on_helper = helper::usable(&settings).filter(|_| helper::converts(&args)).and_then(|h| {
        let args = transcode::progressive_args(&helper::settings_for(&settings, &h), &f, &d, &req, offset);
        helper::start_pipe(&settings, &h, *app.port.lock().unwrap(), &f.path, &args, (user.id, it.id))
            .map_err(|e| elog!("transcode helper: {e}; converting here")).ok()
    });
    let (child, out) = match on_helper {
        Some((job, out)) => (helper::Runner::Helper(job), out),
        None => {
            let child = Command::new(&settings.ffmpeg).args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let mut child = match child {
                Ok(c) => c,
                Err(e) => return fail(500, &format!("ffmpeg could not be started ({e}). Install ffmpeg or set its path in the settings.")),
            };
            let out = child.stdout.take().unwrap();
            (helper::Runner::Local(child), Box::new(out) as Box<dyn Read + Send>)
        }
    };
    let key = db::random_hex(8);
    let method = format!("{:?}", d.method).to_lowercase();
    app.progressive.lock().unwrap().insert(key.clone(), Playing { user_id: user.id, item_id: it.id, offset_ms: (offset * 1000.0) as u64, state: "playing".into(), method: method.clone(), updated: Instant::now(), client: "browser".into(), height: d.height, audio: req.audio_stream, viewer: ctx.viewer(), session_at: 0, watched_ms: 0 });
    let mut h = base_headers();
    h.push(header("Content-Type", "video/mp4"));
    h.push(header("X-Transcode-Method", &method));
    h.push(header("Cache-Control", "no-store"));
    let stream = ChildStream { child, out, app: app.clone(), key, user: user.id, item: it.id, reads: 0 };
    Response::new(StatusCode(200), h, Box::new(stream) as Box<dyn Read + Send>, None, None)
}

/// HLS streams one person can have running at once (on all their devices).
pub const HLS_PER_USER: usize = 4;

pub fn hls_start(app: &Arc<App>, ctx: &Ctx, user: &User, iid: &str) -> Resp {
    let (it, f) = match playable_file(app, user, iid, part_of(ctx)) { Ok(x) => x, Err(r) => return r };
    let req = { let st = app.settings(); transcode_request(st.remote_max_mbps, st.boost_dialogue, ctx) };
    let mut d = transcode::decide(&f, &req);
    if d.method == Method::Direct {
        d.method = Method::Remux;
    }
    if let Some(r) = stop_refusal(app, user, it.id) { return r; }
    if let Some(r) = remote_refusal(app, ctx, user, it.id) { return r; }
    if let Some(r) = screen_refusal(app, user) { return r; }
    let _turn = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = check_transcode_allowed(app, user, &d.method) {
        return r;
    }
    // A player that retries, or quick switching between episodes, leaves streams running for 90 s:
    // one person keeps at most a few, and the one used longest ago makes room. A stream fetched in the
    // last 20 s is still being watched (one account on several devices), so then the start just goes ahead.
    let oldest = {
        let mut map = app.hls.lock().unwrap();
        let mine: Vec<(Instant, String)> = map.values().filter(|s| s.user_id == user.id).map(|s| (s.last_access, s.id.clone())).collect();
        if mine.len() >= HLS_PER_USER { mine.into_iter().filter(|(t, _)| t.elapsed() > Duration::from_secs(20)).min().and_then(|(_, k)| map.remove(&k)) } else { None }
    };
    // Not while other starts wait: deleting a long stream's folder can take a while on a NAS.
    if let Some(mut s) = oldest {
        std::thread::spawn(move || {
            let _ = s.child.kill();
            let _ = s.child.wait();
            let _ = std::fs::remove_dir_all(&s.dir);
        });
    }
    let settings = app.settings();
    let sid = db::random_hex(16);
    let dir = app.transcode_dir().join(&sid);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return fail(500, &format!("Could not make the transcode folder: {e}"));
    }
    let offset = ctx.param("offset").and_then(|o| o.parse::<f64>().ok()).unwrap_or(0.0).max(0.0);
    let args = transcode::hls_args(&settings, &f, &d, &req, offset, &dir.to_string_lossy().replace('\\', "/"));
    // A conversion goes to the transcode helper when one is set and answers; it writes into its own folder.
    let on_helper = helper::usable(&settings).filter(|_| helper::converts(&args)).and_then(|h| {
        let args = transcode::hls_args(&helper::settings_for(&settings, &h), &f, &d, &req, offset, helper::DIR);
        helper::start_hls(&settings, &h, *app.port.lock().unwrap(), &f.path, &args, (user.id, it.id))
            .map_err(|e| elog!("transcode helper: {e}; converting here")).ok()
    });
    let child = match on_helper {
        Some(job) => helper::Runner::Helper(job),
        None => match Command::new(&settings.ffmpeg).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(c) => helper::Runner::Local(c),
            Err(e) => return fail(500, &format!("ffmpeg could not be started ({e}). Install ffmpeg or set its path in the settings.")),
        },
    };
    app.hls.lock().unwrap().insert(sid.clone(), HlsSession { id: sid.clone(), item_id: it.id, user_id: user.id, dir, child, last_access: Instant::now(), started_at: now(), method: d.method.clone(), height: d.height, audio: req.audio_stream, viewer: ctx.viewer() });
    let v = ctx.viewer();
    app.fire("playback.started", json!({"id": it.id, "user": user.username, "stream": "hls", "player": {"device": v.device, "ip": v.ip, "local": v.local, "client": "hls"}}));
    let playlist = format!("/video/transcode/hls/{sid}/index.m3u8");
    let mut h = base_headers();
    h.push(header("Location", &playlist));
    h.push(header("X-Session", &sid));
    h.push(header("Content-Type", "application/json"));
    let body = json!({"session": sid, "playlist": playlist, "method": d.method}).to_string();
    let len = body.len();
    let status = if ctx.param("redirect") == Some("0") { 200 } else { 302 };
    Response::new(StatusCode(status), h, Box::new(std::io::Cursor::new(body.into_bytes())) as Box<dyn Read + Send>, Some(len), None)
}

/// Serves the HLS playlist and segments, waiting for ffmpeg to write them.
pub fn hls_file(app: &Arc<App>, sid: &str, file: &str) -> Resp {
    let ok_name = file == "index.m3u8" || (file.starts_with("seg") && file.ends_with(".ts") && file.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'));
    if !ok_name || !sid.chars().all(|c| c.is_ascii_hexdigit()) {
        return fail(404, "No such file");
    }
    let timeout = Duration::from_secs(app.settings().segmented_transcoder_timeout_seconds.max(5));
    let start = Instant::now();
    loop {
        let (dir, finished, on_helper) = {
            let mut map = app.hls.lock().unwrap();
            let Some(s) = map.get_mut(sid) else { return fail(404, "This stream has ended") };
            s.last_access = Instant::now();
            let finished = matches!(s.child.try_wait(), Ok(Some(_)));
            (s.dir.clone(), finished, s.child.helper())
        };
        // Converted on the helper: it waits for the file itself, and this server passes it on.
        if let Some(job) = on_helper {
            let (code, _, body) = job.fetch(file, timeout);
            if let Some(s) = app.hls.lock().unwrap().get_mut(sid) { s.last_access = Instant::now(); }
            if code == 200 { return bytes(200, if file == "index.m3u8" { "application/vnd.apple.mpegurl" } else { "video/mp2t" }, body); }
            let why = serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["ffmpeg"].as_str().filter(|s| !s.is_empty()).map(String::from));
            if let Some(w) = &why { elog!("transcode helper: ffmpeg said: {w}"); }
            return fail(code, "The transcoder did not write this part in time");
        }
        let index = std::fs::read_to_string(dir.join("index.m3u8")).unwrap_or_default();
        let ready = if file == "index.m3u8" { index.contains(".ts") } else { index.lines().any(|l| l.trim() == file) };
        if ready || (finished && dir.join(file).exists()) {
            if file == "index.m3u8" {
                return bytes(200, "application/vnd.apple.mpegurl", index.into_bytes());
            }
            return serve_file(&dir.join(file), "video/mp2t", None, false);
        }
        if finished || start.elapsed() > timeout {
            return fail(if finished { 404 } else { 504 }, "The transcoder did not write this part in time");
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// A subtitle track as WebVTT, as it is in the file (n: "2" for the third embedded track, "x0" for the first side file).
pub fn subtitle_vtt(app: &Arc<App>, f: &db::MediaFile, n: &str) -> Result<Vec<u8>, Resp> {
    let (source, embedded) = if let Some(x) = n.strip_prefix('x') {
        let Some(p) = x.parse::<usize>().ok().and_then(|i| f.external_subtitles.get(i)) else { return Err(fail(404, "No such subtitle")) };
        if !app.may_send(Path::new(p), false) { return Err(fail(403, "This file is outside the library folders")); }
        if p.to_lowercase().ends_with(".vtt") {
            return std::fs::read(p).map_err(|_| fail(404, "No such subtitle"));
        }
        (p.clone(), None)
    } else {
        let Some(i) = n.parse::<u32>().ok() else { return Err(fail(404, "No such subtitle")) };
        (f.path.clone(), Some(i))
    };
    let ffmpeg = app.settings().ffmpeg;
    match Command::new(&ffmpeg).args(transcode::subtitle_args(&source, embedded)).stdin(Stdio::null()).stderr(Stdio::null()).output() {
        Ok(o) if o.status.success() && !o.stdout.is_empty() => Ok(o.stdout),
        Ok(_) => Err(fail(415, "This subtitle can't be turned into text (picture-based subtitles need burning in)")),
        Err(e) => Err(fail(500, &format!("ffmpeg could not be started: {e}"))),
    }
}

/// The timing set for a subtitle track (by synchronizing or by hand), if any.
pub fn subtitle_timing(it: &Item, n: &str) -> Option<crate::library::subsync::Timing> {
    it.extra.get("subsync").and_then(|s| s.get(n)).and_then(crate::library::subsync::Timing::from_json).filter(|t| !t.is_none())
}

/// A subtitle track as WebVTT, with its timing set by hand or by listening. `?from=<seconds>`: for a
/// converted stream that starts there (a Chromecast can't move the lines itself), the lines are moved
/// back by that much. Any page may read it (a Chromecast's player is a page of Google's): the address
/// only opens with a ticket, never with a cookie.
pub fn subtitles(app: &Arc<App>, ctx: &Ctx, user: &User, iid: &str, n: &str) -> Resp {
    let (it, f) = match playable_file(app, user, iid, 0) { Ok(x) => x, Err(r) => return r };
    let n = n.trim_end_matches(".vtt");
    let vtt = match subtitle_vtt(app, &f, n) { Ok(v) => v, Err(r) => return r };
    let from_ms = ctx.param("from").and_then(|s| s.parse::<f64>().ok()).filter(|s| s.is_finite() && *s > 0.0).map(|s| (s * 1000.0).round() as i64).unwrap_or(0);
    let timing = subtitle_timing(&it, n).unwrap_or(crate::library::subsync::Timing { offset_ms: 0, scale: 1.0 });
    let timing = crate::library::subsync::Timing { offset_ms: timing.offset_ms - from_ms, ..timing };
    let body = if timing.is_none() { vtt } else { crate::library::subsync::shift_vtt(&String::from_utf8_lossy(&vtt), timing).into_bytes() };
    let mut r = bytes(200, "text/vtt; charset=utf-8", body);
    r.add_header(header("Access-Control-Allow-Origin", "*"));
    r
}

/// Listens to the sound of the video and moves the subtitle track so its lines fall on the speech.
/// Slow (the whole audio is read): the answer says what was found, and it is only kept when it is certain.
pub fn subtitle_sync(app: &Arc<App>, user: &User, iid: &str, n: &str) -> Resp {
    let (it, f) = match playable_file(app, user, iid, 0) { Ok(x) => x, Err(r) => return r };
    let vtt = match subtitle_vtt(app, &f, n) { Ok(v) => v, Err(r) => return r };
    let cues = crate::library::subsync::cues(&String::from_utf8_lossy(&vtt));
    if cues.len() < 20 { return fail(422, "This subtitle has too few lines to synchronize"); }
    if !f.streams.iter().any(|s| s.kind == "audio") { return fail(422, "The video has no sound to listen to"); }
    let ffmpeg = app.settings().ffmpeg;
    let curve = match crate::library::subsync::loudness_curve(&ffmpeg, &f.path) { Ok(c) => c, Err(e) => return fail(502, &e) };
    let signal = crate::library::subsync::speech_signal(&curve);
    let Some((timing, sure)) = crate::library::subsync::find_timing(&cues, &signal) else {
        return js(200, json!({"ok": true, "applied": false, "message": "The subtitle could not be matched to the speech with certainty; nothing was changed"}));
    };
    {
        let mut db = app.db.lock().unwrap();
        let Some(item) = db.items.get_mut(&it.id) else { return fail(404, "Not found") };
        let sync = item.extra.entry("subsync").or_insert_with(|| json!({}));
        if let Some(o) = sync.as_object_mut() { o.insert(n.to_string(), timing.to_json()); }
    }
    app.save();
    js(200, json!({"ok": true, "applied": true, "offsetMs": timing.offset_ms, "scale": timing.scale, "confidence": (sure * 10.0).round() / 10.0}))
}

/// Sets the timing of a subtitle track by hand: `offset_ms` (and `scale`), `delta_ms` to move it further,
/// or `reset` to go back to the file's own timing.
pub fn subtitle_set_timing(app: &Arc<App>, user: &User, iid: &str, n: &str, body: &Value) -> Resp {
    let (it, f) = match playable_file(app, user, iid, 0) { Ok(x) => x, Err(r) => return r };
    let known = if let Some(x) = n.strip_prefix('x') { x.parse::<usize>().is_ok_and(|i| i < f.external_subtitles.len()) } else { n.parse::<usize>().is_ok() };
    if !known { return fail(404, "No such subtitle"); }
    let cur = subtitle_timing(&it, n).unwrap_or(crate::library::subsync::Timing { offset_ms: 0, scale: 1.0 });
    let next = if body["reset"].as_bool() == Some(true) {
        crate::library::subsync::Timing { offset_ms: 0, scale: 1.0 }
    } else {
        let offset = match (body["offset_ms"].as_i64(), body["delta_ms"].as_i64()) { (Some(o), _) => o, (None, Some(d)) => cur.offset_ms + d, _ => return fail(400, "Give offset_ms, delta_ms or reset") };
        let scale = body["scale"].as_f64().unwrap_or(cur.scale);
        if offset.abs() > 3_600_000 || !(0.5..=2.0).contains(&scale) { return fail(400, "That timing is out of range"); }
        crate::library::subsync::Timing { offset_ms: offset, scale }
    };
    {
        let mut db = app.db.lock().unwrap();
        let Some(item) = db.items.get_mut(&it.id) else { return fail(404, "Not found") };
        let sync = item.extra.entry("subsync").or_insert_with(|| json!({}));
        if let Some(o) = sync.as_object_mut() { if next.is_none() { o.remove(n); } else { o.insert(n.to_string(), next.to_json()); } }
    }
    app.save();
    js(200, json!({"ok": true, "offsetMs": next.offset_ms, "scale": next.scale}))
}



#[cfg(all(test, unix))]
mod session_tests {
    use super::*;

    /// An app with one movie in a library, a stand-in "ffmpeg" that just keeps running, and these settings.
    fn app(name: &str, max_transcodes: usize) -> (Arc<App>, PathBuf, User) {
        let root = std::env::temp_dir().join(format!("lichtspiel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("movies")).unwrap();
        std::fs::write(root.join("movies/x.mp4"), b"x").unwrap();
        let ff = root.join("ffmpeg.sh");
        // Hardware checks (a lavfi test picture) just fail; a stream keeps going.
        std::fs::write(&ff, "#!/bin/sh\ncase \"$*\" in *lavfi*) exit 1;; esac\nsleep 30\n").unwrap();
        std::fs::set_permissions(&ff, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let app = App::open(&root.join("data"));
        {
            let mut db = app.db.lock().unwrap();
            db.settings.ffmpeg = ff.to_string_lossy().to_string();
            db.settings.max_transcodes = max_transcodes;
            db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": [root.join("movies").to_string_lossy()], "created_at": 0})).unwrap());
            let mut i: Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
            i.file = Some(db::MediaFile { path: root.join("movies/x.mp4").to_string_lossy().to_string(), container: "mp4".into(), duration_ms: 1000, ..Default::default() });
            db.items.insert(1, i);
        }
        let user: User = serde_json::from_value(json!({"id": 1, "username": "o", "admin": true, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
        (app, root, user)
    }

    fn ctx(params: &[(&str, &str)]) -> Ctx {
        Ctx { method: "GET".into(), path: "/video/start.m3u8".into(), params: params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), body: Value::Null,
            user: None, host: String::new(), range: None, token: None, remote: Some([127, 0, 0, 1].into()), remote_trusted: true, lan_extra: false, device: "test".into() }
    }

    fn end_all(app: &App, root: &Path) {
        for (_, mut s) in std::mem::take(&mut *app.hls.lock().unwrap()) { let _ = s.child.kill(); let _ = s.child.wait(); }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn starts_at_the_same_moment_keep_to_the_transcode_limit() {
        let (app, root, user) = app("transcode-race", 1);
        let go = Arc::new(std::sync::Barrier::new(8));
        let starts: Vec<_> = (0..8).map(|_| {
            let (app, user, go) = (app.clone(), user.clone(), go.clone());
            std::thread::spawn(move || { go.wait(); hls_start(&app, &ctx(&[("transcode", "1"), ("redirect", "0")]), &user, "1").status_code().0 })
        }).collect();
        let codes: Vec<u16> = starts.into_iter().map(|s| s.join().unwrap()).collect();
        let running = app.active_transcodes();
        end_all(&app, &root);
        assert_eq!(running, 1, "{running} conversions run with a limit of one (answers {codes:?})");
    }

    #[test]
    fn a_crash_while_starting_or_making_a_picture_does_not_block_the_next_ones() {
        let (app, root, user) = app("poisoned-locks", 0);
        // A thread that panics while it holds the locks.
        let _ = std::thread::spawn(|| { let _a = STARTING.lock(); let _b = PICTURES.0.lock(); panic!("boom") }).join();
        assert!(STARTING.is_poisoned() && PICTURES.0.is_poisoned());
        let code = std::panic::catch_unwind(|| hls_start(&app, &ctx(&[("redirect", "0")]), &user, "1").status_code().0);
        let pic = std::panic::catch_unwind(|| make_picture("false", &root.join("p.jpg"), |_| vec![]));
        end_all(&app, &root);
        assert_eq!(code.ok(), Some(200), "a video could not start after an earlier crash");
        assert_eq!(pic.ok(), Some(false), "pictures could not be made after an earlier crash");
    }

    #[test]
    fn one_person_cannot_pile_up_remux_streams() {
        let (app, root, user) = app("remux-pile", 0);
        for _ in 0..6 {
            assert_eq!(hls_start(&app, &ctx(&[("redirect", "0")]), &user, "1").status_code().0, 200);
            // Left behind by a player that moved on half a minute ago.
            for s in app.hls.lock().unwrap().values_mut() { s.last_access = Instant::now() - Duration::from_secs(30); }
        }
        let mine = app.hls.lock().unwrap().values().filter(|s| s.user_id == user.id).count();
        end_all(&app, &root);
        assert!(mine <= HLS_PER_USER, "{mine} streams kept running for one person");
    }

    #[test]
    fn the_seek_bar_picture_of_a_part_outside_the_libraries_is_refused() {
        let (app, root, user) = app("frame-outside", 0);
        std::fs::write(root.join("secret.mp4"), b"x").unwrap();
        // A stand-in "ffmpeg" that writes a picture to the last name it is given.
        let ff = root.join("picture.sh");
        std::fs::write(&ff, "#!/bin/sh\nfor a; do last=$a; done\necho x > \"$last\"\n").unwrap();
        std::fs::set_permissions(&ff, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        {
            let mut db = app.db.lock().unwrap();
            db.settings.ffmpeg = ff.to_string_lossy().to_string();
            let path = root.join("secret.mp4").to_string_lossy().to_string();
            db.items.get_mut(&1).unwrap().parts.push(db::MediaFile { path, container: "mp4".into(), duration_ms: 1000, ..Default::default() });
        }
        let at = |t: &str| frame(&app, &ctx(&[("t", t), ("exact", "1")]), &user, "1").status_code().0;
        let (inside, outside) = (at("0"), at("1"));
        end_all(&app, &root);
        assert_eq!(inside, 200, "the picture of the first part was refused");
        assert_eq!(outside, 403, "a picture of a file outside the libraries was made");
    }

    #[test]
    fn a_stream_that_is_still_watched_is_not_stopped_for_another_device() {
        let (app, root, user) = app("shared-account", 0);
        for _ in 0..HLS_PER_USER + 1 {
            assert_eq!(hls_start(&app, &ctx(&[("redirect", "0")]), &user, "1").status_code().0, 200);
        }
        let running = app.hls.lock().unwrap().len();
        end_all(&app, &root);
        assert_eq!(running, HLS_PER_USER + 1, "a device that is playing was stopped");
    }
}

/// What needs no ffmpeg (or one that cannot start), on every system: progress and sessions, sending the file
/// with seeking, refusals, subtitle timing, the HLS files of a stream and the bitrate held for people far away.
#[cfg(test)]
mod everywhere_tests {
    use super::*;
    use crate::server::tests::test_app;

    /// Admin 1, kid 2; a library with Heat (1, 100 minutes, a side subtitle "x0" as .vtt) and a file outside it.
    fn app(name: &str) -> (Arc<App>, PathBuf) {
        let (app, root) = test_app(name);
        std::fs::create_dir_all(root.join("movies")).unwrap();
        std::fs::write(root.join("movies/heat.mp4"), b"0123456789").unwrap();
        std::fs::write(root.join("movies/heat.de.vtt"), "WEBVTT\n\n00:00:10.000 --> 00:00:12.000\nHallo\n").unwrap();
        std::fs::write(root.join("secret.mp4"), b"x").unwrap();
        let mut db = app.db.lock().unwrap();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": [root.join("movies").to_string_lossy()], "created_at": 0})).unwrap());
        let mut i: Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat", "duration_ms": 6_000_000, "added_at": 0, "updated_at": 0})).unwrap();
        i.file = Some(db::MediaFile { path: root.join("movies/heat.mp4").to_string_lossy().to_string(), container: "mp4".into(), duration_ms: 6_000_000,
            external_subtitles: vec![root.join("movies/heat.de.vtt").to_string_lossy().to_string()], ..Default::default() });
        db.items.insert(1, i);
        let mut empty: Item = serde_json::from_value(json!({"id": 2, "section_id": 1, "kind": "movie", "title": "Nothing", "sort_title": "Nothing", "added_at": 0, "updated_at": 0})).unwrap();
        empty.file = None;
        db.items.insert(2, empty);
        drop(db);
        (app, root)
    }

    fn user(app: &App, id: u64) -> User { app.db.lock().unwrap().user(id).cloned().unwrap() }

    fn ctx(params: &[(&str, &str)], ip: [u8; 4]) -> Ctx {
        Ctx { method: "GET".into(), path: "/".into(), params: params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), body: Value::Null,
            user: None, host: String::new(), range: None, token: None, remote: Some(ip.into()), remote_trusted: true, lan_extra: false, device: "test".into() }
    }
    const HOME: [u8; 4] = [192, 168, 1, 5];
    const AWAY: [u8; 4] = [8, 8, 8, 8];

    fn body(r: Resp) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let code = r.status_code().0;
        let heads = r.headers().iter().map(|h| (h.field.as_str().to_string(), h.value.to_string())).collect();
        let mut b = vec![];
        let _ = r.into_reader().read_to_end(&mut b);
        (code, heads, b)
    }
    fn json_of(r: Resp) -> (u16, Value) { let (c, _, b) = body(r); (c, serde_json::from_slice(&b).unwrap_or(Value::Null)) }
    fn head<'a>(h: &'a [(String, String)], k: &str) -> Option<&'a str> { h.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()) }
    fn viewer() -> Viewer { Viewer { device: "TV".into(), ip: "192.168.1.5".into(), local: true } }

    #[test]
    fn progress_keeps_the_resume_point_and_counts_a_viewing_once_past_the_watched_point() {
        let (app, root) = app("stream-timeline");
        let (admin, kid) = (user(&app, 1), user(&app, 2));
        let tl = |u: &User, t: u64, state: &str| json_of(timeline(&app, u, 1, t, state, "web".into(), viewer(), false));
        assert_eq!(tl(&admin, 30_000, "playing"), (200, json!({"ok": true, "watched": false})));
        assert_eq!(app.db.lock().unwrap().view(1, 1).view_offset_ms, 0, "under a minute leaves no resume point");
        tl(&admin, 3_000_000, "paused");
        assert_eq!(app.db.lock().unwrap().view(1, 1).view_offset_ms, 3_000_000);
        // Both see the admin's play in the sessions; the kid sees only their own.
        let (_, s) = json_of(sessions(&app, &admin));
        assert_eq!((s["MediaContainer"]["size"].clone(), s["MediaContainer"]["Metadata"][0]["state"].clone()), (json!(1), json!("paused")));
        assert_eq!(json_of(sessions(&app, &kid)).1["MediaContainer"]["size"], 0);
        assert_eq!(tl(&admin, 5_500_000, "playing").1["watched"], true);
        assert_eq!(tl(&admin, 5_600_000, "playing").1["watched"], false, "one viewing counts once");
        let v = app.db.lock().unwrap().view(1, 1);
        assert_eq!((v.view_count, v.view_offset_ms), (1, 0));
        tl(&admin, 5_700_000, "stopped");
        assert!(app.playing.lock().unwrap().is_empty());
        // Stopped by the owner from the dashboard: the player hears it once, with the message.
        tl(&admin, 100_000, "playing");
        app.stop_playback(1, 1, "Zeit fürs Bett");
        assert_eq!(tl(&admin, 110_000, "playing").1, json!({"ok": false, "stopped": true, "message": "Zeit fürs Bett", "watched": false}));
        assert_eq!(tl(&admin, 120_000, "playing").1["ok"], true);
        assert_eq!(json_of(timeline(&app, &admin, 99, 0, "playing", String::new(), viewer(), false)).0, 404);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_file_is_sent_with_seeking_and_refused_where_it_must_be() {
        let (app, root) = app("stream-direct");
        let admin = user(&app, 1);
        let mut c = ctx(&[], HOME);
        c.range = Some("bytes=2-5".into());
        let (code, h, b) = body(direct_file(&app, &c, &admin, "1"));
        assert_eq!((code, b.as_slice(), head(&h, "Content-Range")), (206, &b"2345"[..], Some("bytes 2-5/10")));
        c.range = Some("bytes=-3".into());
        assert_eq!(body(direct_file(&app, &c, &admin, "1")).2, b"789");
        c.range = Some("bytes=20-".into());
        let (code, h, _) = body(direct_file(&app, &c, &admin, "1"));
        assert_eq!((code, head(&h, "Content-Range")), (416, Some("bytes */10")));
        let (code, h, b) = body(direct_file(&app, &ctx(&[("download", "1")], HOME), &admin, "1"));
        assert_eq!((code, b.len()), (200, 10));
        assert_eq!(head(&h, "Content-Disposition"), Some("attachment; filename=\"heat.mp4\"; filename*=UTF-8''heat.mp4"));
        let code = |r: Resp| r.status_code().0;
        assert_eq!(code(direct_file(&app, &ctx(&[("optimized", "1")], HOME), &admin, "1")), 404);
        assert_eq!(code(direct_file(&app, &ctx(&[], HOME), &admin, "2")), 400, "no file");
        assert_eq!(code(direct_file(&app, &ctx(&[("part", "3")], HOME), &admin, "1")), 404);
        assert_eq!(code(direct_file(&app, &ctx(&[], HOME), &admin, "x")), 404);
        // Stopped from the dashboard a moment ago: no new stream (a download still works).
        app.stop_playback(1, 1, "");
        assert_eq!(json_of(direct_file(&app, &ctx(&[], HOME), &admin, "1")).1["error"], "The owner stopped this playback");
        assert_eq!(code(direct_file(&app, &ctx(&[("download", "1")], HOME), &admin, "1")), 200);
        app.stop_seen(1, 1);
        // A file that is not in a library folder is not sent.
        app.db.lock().unwrap().items.get_mut(&1).unwrap().file.as_mut().unwrap().path = root.join("secret.mp4").to_string_lossy().to_string();
        assert_eq!(code(direct_file(&app, &ctx(&[], HOME), &admin, "1")), 403);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn people_far_away_keep_to_their_limits() {
        let (app, root) = app("stream-remote");
        let kid = user(&app, 2);
        app.db.lock().unwrap().settings.max_remote_plays = 1;
        app.playing.lock().unwrap().insert("2:7".into(), Playing { user_id: 2, item_id: 7, offset_ms: 0, state: "playing".into(), method: "player".into(), updated: Instant::now(),
            client: String::new(), height: 0, audio: None, viewer: Viewer { device: String::new(), ip: "8.8.8.8".into(), local: false }, session_at: 0, watched_ms: 0 });
        assert_eq!(direct_file(&app, &ctx(&[], AWAY), &kid, "1").status_code().0, 403);
        assert_eq!(direct_file(&app, &ctx(&[], HOME), &kid, "1").status_code().0, 200, "at home there is no limit");
        // The bitrate: held to the limit away from home, as asked at home.
        let req = transcode_request(4, true, &ctx(&[("quality", "original")], AWAY));
        assert_eq!((req.max_kbps, req.boost_dialogue), (4000, true));
        assert_eq!(transcode_request(4, false, &ctx(&[("maxVideoBitrate", "2000")], AWAY)).max_kbps, 2000);
        assert_eq!(transcode_request(4, false, &ctx(&[("maxVideoBitrate", "9000")], HOME)).max_kbps, 9000);
        let r = transcode_request(0, false, &ctx(&[("subtitle", "2"), ("audio", "1"), ("videoCodecs", "HEVC, av1,"), ("height", "720")], HOME));
        assert_eq!((r.force_transcode, r.burn_subtitle, r.audio_stream, r.extra_video.clone(), r.max_height), (true, Some(2), Some(1), vec!["hevc".to_string(), "av1".into()], 720));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_conversion_not_allowed_or_without_ffmpeg_is_refused() {
        let (app, root) = app("stream-refused");
        let (admin, mut kid) = (user(&app, 1), user(&app, 2));
        app.db.lock().unwrap().settings.ffmpeg = root.join("no-ffmpeg-here").to_string_lossy().to_string();
        let convert = ctx(&[("transcode", "1"), ("redirect", "0")], HOME);
        kid.allow_transcode = Some(false);
        assert_eq!(json_of(hls_start(&app, &convert, &kid, "1")).1["decisionCode"], 2000);
        assert_eq!(json_of(progressive(&app, &convert, &kid, "1")).1["decisionCode"], 2000);
        // Repackaging is allowed for them, but ffmpeg cannot start.
        let (code, v) = json_of(hls_start(&app, &ctx(&[("redirect", "0")], HOME), &kid, "1"));
        assert_eq!(code, 500);
        assert!(v["error"].as_str().unwrap().starts_with("ffmpeg could not be started"), "{v}");
        assert_eq!(json_of(progressive(&app, &convert, &admin, "1")).0, 500);
        assert!(app.hls.lock().unwrap().is_empty() && app.progressive.lock().unwrap().is_empty());
        // The limit of conversions at once, here none at all.
        {
            let mut db = app.db.lock().unwrap();
            db.settings.max_transcodes = 1;
        }
        app.progressive.lock().unwrap().insert("busy".into(), Playing { user_id: 1, item_id: 1, offset_ms: 0, state: "playing".into(), method: "transcode".into(),
            updated: Instant::now(), client: String::new(), height: 0, audio: None, viewer: viewer(), session_at: 0, watched_ms: 0 });
        assert_eq!(json_of(progressive(&app, &convert, &admin, "1")).1["decisionCode"], 4010);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_streams_playlist_and_parts_are_served_once_they_are_written() {
        let (app, root) = app("stream-hls-files");
        assert_eq!(hls_file(&app, "abc", "../etc/passwd").status_code().0, 404);
        assert_eq!(hls_file(&app, "nothex!", "index.m3u8").status_code().0, 404);
        assert_eq!(json_of(hls_file(&app, "abc", "index.m3u8")).1["error"], "This stream has ended");
        let dir = root.join("hls-abc");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.m3u8"), "#EXTM3U\n#EXTINF:4,\nseg0.ts\n").unwrap();
        std::fs::write(dir.join("seg0.ts"), b"part zero").unwrap();
        // A "converter" that is done at once (this test program listing its tests).
        let child = Command::new(std::env::current_exe().unwrap()).arg("--list").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        app.hls.lock().unwrap().insert("abc".into(), HlsSession { id: "abc".into(), item_id: 1, user_id: 1, dir: dir.clone(), child: helper::Runner::Local(child),
            last_access: Instant::now() - Duration::from_secs(60), started_at: now(), method: Method::Remux, height: 0, audio: None, viewer: viewer() });
        let (code, h, b) = body(hls_file(&app, "abc", "index.m3u8"));
        assert_eq!((code, head(&h, "Content-Type")), (200, Some("application/vnd.apple.mpegurl")));
        assert!(String::from_utf8_lossy(&b).contains("seg0.ts"));
        assert!(app.hls.lock().unwrap()["abc"].last_access.elapsed() < Duration::from_secs(5), "fetching keeps the stream alive");
        assert_eq!(body(hls_file(&app, "abc", "seg0.ts")).2, b"part zero");
        // The converter has ended and never wrote this part: not waited for.
        let _ = app.hls.lock().unwrap().get_mut("abc").unwrap().child.wait();
        assert_eq!(hls_file(&app, "abc", "seg9.ts").status_code().0, 404);
        app.hls.lock().unwrap().clear();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_subtitles_timing_is_set_by_hand_moved_further_and_reset() {
        let (app, root) = app("stream-subtitle-timing");
        let admin = user(&app, 1);
        let vtt = |params: &[(&str, &str)]| String::from_utf8(body(subtitles(&app, &ctx(params, HOME), &admin, "1", "x0.vtt")).2).unwrap();
        assert!(vtt(&[]).contains("00:00:10.000 --> 00:00:12.000"));
        let set = |b: Value| json_of(subtitle_set_timing(&app, &admin, "1", "x0", &b));
        assert_eq!(set(json!({"offset_ms": 2000})), (200, json!({"ok": true, "offsetMs": 2000, "scale": 1.0})));
        assert_eq!(set(json!({"delta_ms": 500})).1["offsetMs"], 2500);
        assert!(vtt(&[]).contains("00:00:12.500 --> 00:00:14.500"), "{}", vtt(&[]));
        // A converted stream that starts 5 s in: the lines move back by that much.
        assert!(vtt(&[("from", "5")]).contains("00:00:07.500 --> 00:00:09.500"));
        assert_eq!(set(json!({"offset_ms": 4_000_000})).0, 400);
        assert_eq!(set(json!({"offset_ms": 0, "scale": 3.0})).0, 400);
        assert_eq!(set(json!({})).1["error"], "Give offset_ms, delta_ms or reset");
        assert_eq!(set(json!({"reset": true})).1["offsetMs"], 0);
        assert!(app.db.lock().unwrap().items[&1].extra["subsync"].get("x0").is_none(), "reset leaves no timing behind");
        assert_eq!(json_of(subtitle_set_timing(&app, &admin, "1", "x5", &json!({"reset": true}))).0, 404);
        assert_eq!(json_of(subtitles(&app, &ctx(&[], HOME), &admin, "1", "x5")).0, 404);
        assert_eq!(json_of(subtitles(&app, &ctx(&[], HOME), &admin, "1", "zz")).0, 404);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn byte_ranges_as_players_ask_for_them() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range(" bytes=90-500", 100), Some((90, 99)), "an end past the file is its last byte");
        assert_eq!(parse_range("bytes=-30", 100), Some((70, 99)), "the last 30 bytes");
        assert_eq!(parse_range("bytes=-500", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=0-9, 20-29", 100), Some((0, 9)), "only the first of several");
        for bad in ["items=0-9", "bytes=x-9", "bytes=0-y", "bytes=5", "bytes=-z"] {
            assert_eq!(parse_range(bad, 100), None, "{bad}");
        }
        assert_eq!(parse_range("bytes=0-", 0), None, "an empty file has no bytes to ask for");
    }

    #[test]
    fn the_graphics_chip_and_the_processor_keep_to_their_own_limits() {
        let (app, root) = app("stream-limits");
        let admin = user(&app, 1);
        let busy = |n: usize| {
            let mut p = app.progressive.lock().unwrap();
            p.clear();
            for i in 0..n {
                p.insert(format!("b{i}"), Playing { user_id: 1, item_id: 1, offset_ms: 0, state: "playing".into(), method: "transcode".into(),
                    updated: Instant::now(), client: String::new(), height: 0, audio: None, viewer: viewer(), session_at: 0, watched_ms: 0 });
            }
        };
        let refused = |s: &dyn Fn(&mut crate::data::db::Settings)| {
            s(&mut app.db.lock().unwrap().settings);
            check_transcode_allowed(&app, &admin, &Method::Transcode).map(|r| json_of(r).1["decisionCode"].clone())
        };
        busy(2);
        // No limit at all, then the overall one.
        assert_eq!(refused(&|s| { s.max_transcodes = 0; s.hw_accel = "none".into(); }), None);
        assert_eq!(refused(&|s| s.max_transcodes = 2), Some(json!(4010)));
        // Converting on the processor: its own limit, the lower one counting.
        assert_eq!(refused(&|s| { s.max_transcodes = 5; s.max_cpu_transcodes = 2; s.max_gpu_transcodes = 9; }), Some(json!(4010)));
        assert_eq!(refused(&|s| { s.max_transcodes = 0; s.max_cpu_transcodes = 3; }), None);
        // On the graphics chip the processor's limit does not count.
        assert_eq!(refused(&|s| { s.hw_accel = "vaapi".into(); s.max_cpu_transcodes = 1; s.max_gpu_transcodes = 0; }), None);
        assert_eq!(refused(&|s| s.max_gpu_transcodes = 2), Some(json!(4010)));
        // Repackaging is never counted; converting switched off is refused for everyone.
        assert!(check_transcode_allowed(&app, &admin, &Method::Remux).is_none());
        assert_eq!(refused(&|s| { s.max_gpu_transcodes = 0; s.transcoding_enabled = false; }), Some(json!(2000)));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_sessions_show_converted_and_segmented_streams_too() {
        let (app, root) = app("stream-sessions");
        let (admin, kid) = (user(&app, 1), user(&app, 2));
        app.progressive.lock().unwrap().insert("p".into(), Playing { user_id: 2, item_id: 1, offset_ms: 60_000, state: "playing".into(), method: "transcode".into(),
            updated: Instant::now(), client: "browser".into(), height: 720, audio: None, viewer: viewer(), session_at: 0, watched_ms: 0 });
        let child = Command::new(std::env::current_exe().unwrap()).arg("--list").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        app.hls.lock().unwrap().insert("abc".into(), HlsSession { id: "abc".into(), item_id: 1, user_id: 1, dir: root.join("hls-abc"), child: helper::Runner::Local(child),
            last_access: Instant::now(), started_at: now(), method: Method::Remux, height: 0, audio: None, viewer: viewer() });
        let list = |u: &User| json_of(sessions(&app, u)).1["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default();
        let all = list(&admin);
        let mut got: Vec<(String, String, String)> = all.iter().map(|m| (m["stream"].as_str().unwrap().into(), m["method"].as_str().unwrap().into(), m["client"].as_str().unwrap().into())).collect();
        got.sort();
        assert_eq!(got, vec![("hls".into(), "remux".into(), "hls abc".into()), ("progressive".into(), "transcode".into(), "browser".into())]);
        assert!(all.iter().all(|m| m["title"] == "Heat"), "{all:?}");
        // The kid sees only their own.
        let mine = list(&kid);
        assert_eq!((mine.len(), &mine[0]["stream"], &mine[0]["offset"]), (1, &json!("progressive"), &json!(60_000)));
        if let Some(mut s) = app.hls.lock().unwrap().remove("abc") { let _ = s.child.wait(); }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_subtitle_is_synchronized_only_with_enough_lines_and_sound() {
        let (app, root) = app("stream-subsync");
        let admin = user(&app, 1);
        // The side file has one line.
        let (code, v) = json_of(subtitle_sync(&app, &admin, "1", "x0"));
        assert_eq!(code, 422, "{v}");
        assert!(v["error"].as_str().unwrap().contains("too few lines"));
        // Enough lines, but the video has no sound track.
        let vtt = (0..25).map(|i| format!("00:00:{i:02}.000 --> 00:00:{i:02}.500
Line {i}
")).collect::<Vec<_>>().join("
");
        std::fs::write(root.join("movies/heat.de.vtt"), format!("WEBVTT

{vtt}")).unwrap();
        let (code, v) = json_of(subtitle_sync(&app, &admin, "1", "x0"));
        assert_eq!(code, 422, "{v}");
        assert!(v["error"].as_str().unwrap().contains("no sound"));
        // A side file outside the library folders is not read.
        app.db.lock().unwrap().items.get_mut(&1).unwrap().file.as_mut().unwrap().external_subtitles = vec![root.join("secret.mp4").to_string_lossy().to_string()];
        assert_eq!(json_of(subtitle_sync(&app, &admin, "1", "x0")).0, 403);
        let _ = std::fs::remove_dir_all(&root);
    }
}
