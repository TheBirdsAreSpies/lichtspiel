//! Downloads: people pick movies, episodes, seasons or shows and a quality;
//! the original file is handed out as it is, a converted copy is made in the
//! background (one at a time) and kept in <data>/downloads until it is saved,
//! removed, or `download_keep_days` have passed. The Downloads page lists
//! them with progress and a save button each.

use crate::data::db::{self, now, Db, Download, Item, User};
use crate::api::handlers::{decision_fail, serve_file_as};
use crate::server::*;
use crate::playback::transcode;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// May this person download? Admins always; others unless switched off for them (or in kids mode).
pub fn may_download(user: &User) -> bool {
    user.admin || (user.allow_download.unwrap_or(true) && !user.kids)
}

/// Where a converted copy is kept: <data>/downloads/<download id>.mp4.
pub fn copy_path(app: &App, id: u64) -> PathBuf {
    app.downloads_dir().join(format!("{id}.mp4"))
}

/// The conversion running now: (download id, percent done) and its ffmpeg.
struct Running {
    id: u64,
    pct: u32,
    child: Option<Child>,
    cancelled: bool,
}
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// Wakes the worker when something was queued.
static WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

fn wake() {
    *WAKE.0.lock().unwrap() = true;
    WAKE.1.notify_one();
}

/// Stops the conversion of a download if it is the one running.
fn cancel(id: u64) {
    if let Some(r) = RUNNING.lock().unwrap().as_mut().filter(|r| r.id == id) {
        r.cancelled = true;
        if let Some(c) = r.child.as_mut() { let _ = c.kill(); }
    }
}

/// Live progress of a download that is being converted.
fn progress(id: u64) -> Option<u32> {
    RUNNING.lock().unwrap().as_ref().filter(|r| r.id == id).map(|r| r.pct)
}

// ---------------------------------------------------------------- names

/// "Movie (2019) - 720p.mp4", "Show - S01E02 - Title.mkv".
pub fn file_name(db: &Db, it: &Item, quality: &str, ext: &str) -> String {
    let season = it.parent_id.and_then(|p| db.items.get(&p));
    let show = season.and_then(|s| s.parent_id).and_then(|g| db.items.get(&g));
    let mut name = match (it.kind, show) {
        (db::ItemKind::Episode, Some(show)) => format!("{} - S{:02}E{:02} - {}", show.title,
            season.and_then(|s| s.index).unwrap_or(0), it.index.unwrap_or(0), it.title),
        _ => match it.year { Some(y) => format!("{} ({y})", it.title), None => it.title.clone() },
    };
    if quality != "original" {
        name.push_str(" - ");
        name.push_str(quality.split('-').next().unwrap_or(quality));
    }
    // Characters Windows and macOS don't allow in file names.
    let clean: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    format!("{}.{ext}", clean.trim().trim_end_matches('.'))
}

// ---------------------------------------------------------------- the list

fn json_of(db: &Db, d: &Download, keep_days: u64) -> Value {
    let it = db.items.get(&d.item_id);
    let mut v = crate::api::actions::brief(it, d.item_id, db);
    // Episodes show their show's poster.
    let pic = it.and_then(|i| if i.kind == db::ItemKind::Episode { i.parent_id.and_then(|p| db.items.get(&p)).and_then(|s| s.parent_id) } else { None }).unwrap_or(d.item_id);
    let pic_v = db.items.get(&pic).map(|i| i.updated_at).unwrap_or(0);
    let parts = it.map(|i| i.all_files().len()).unwrap_or(0);
    let expires = if !d.original && d.state == "ready" && keep_days > 0 { d.finished_at + keep_days * 86400 } else { 0 };
    json!({"id": d.id, "item": v.take(), "thumb": format!("/library/metadata/{pic}/thumb?v={pic_v}"),
        "duration": it.map(|i| i.duration_ms).unwrap_or(0), "quality": d.quality, "state": d.state,
        "progress": if d.state == "ready" { 100 } else { progress(d.id).unwrap_or(0) },
        "original": d.original, "size": d.size, "error": d.error, "created_at": d.created_at, "finished_at": d.finished_at,
        "expires_at": expires, "parts": if d.original { parts.max(1) } else { 1 },
        "user": db.user(d.user_id).map(|u| u.display_name()), "user_id": d.user_id,
        "url": format!("/api/downloads/{}/file", d.id)})
}

/// Your downloads, newest first (an admin with ?all=1: everyone's).
pub fn list(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let db = app.db.lock().unwrap();
    let all = user.admin && ctx.param("all") == Some("1");
    let keep = db.settings.download_keep_days;
    let list: Vec<Value> = db.downloads.iter().rev().filter(|d| all || d.user_id == user.id).map(|d| json_of(&db, d, keep)).collect();
    let count = |s: &str| list.iter().filter(|d| d["state"] == s).count();
    ok(json!({"size": list.len(), "allowed": may_download(user), "may_convert": user.admin || user.allow_transcode != Some(false),
        "keep_days": keep, "queued": count("queued"), "converting": count("converting"), "ready": count("ready"), "failed": count("failed"),
        "qualities": transcode::QUALITIES.iter().map(|q| json!({"name": q.0, "height": q.1, "kbps": q.2})).collect::<Vec<_>>(),
        "downloads": list}))
}

/// Adds movies and episodes (a season or show: every episode) in a quality.
/// The original file, or one that already fits, is ready at once; the others
/// are converted one after the other.
pub fn add(app: &Arc<App>, user: &User, ids: &[u64], quality: &str) -> Resp {
    if !may_download(user) { return decision_fail(403, 2011); }
    if !transcode::QUALITIES.iter().any(|q| q.0 == quality) { return fail(400, "Unknown quality"); }
    let mut db = app.db.lock().unwrap();
    let mut leaves = vec![];
    for &id in ids {
        let Some(it) = db.items.get(&id) else { return fail(404, "Not found") };
        if !db.can_see_item(user, it) { return fail(404, "Not found"); }
        for l in db.leaves(id) {
            let ok = db.items.get(&l).is_some_and(|x| x.file.is_some() && !x.extra.contains_key(crate::library::scanner::MISSING));
            if ok && !leaves.contains(&l) { leaves.push(l); }
        }
    }
    if leaves.is_empty() { return fail(400, "There is no video file to download"); }
    let may_convert = user.admin || user.allow_transcode != Some(false);
    let (mut added, mut ready, mut queued, mut already, mut refused) = (0, 0, 0, 0, 0);
    for l in leaves {
        if let Some(d) = db.downloads.iter_mut().find(|d| d.user_id == user.id && d.item_id == l && d.quality == quality) {
            // Asked again after it failed: one more try.
            if d.state == "failed" { d.state = "queued".into(); d.error.clear(); queued += 1; } else { already += 1; }
            continue;
        }
        let Some(it) = db.items.get(&l) else { continue };
        let files = it.all_files();
        let plan = if files.len() > 1 && quality != "original" {
            // A movie in parts: joined while converting.
            let (h, kb) = transcode::quality(quality);
            Some((h, kb))
        } else {
            files.first().and_then(|f| transcode::download_plan(f, quality))
        };
        if plan.is_some() && !may_convert { refused += 1; continue; }
        let size: u64 = files.iter().map(|f| f.size).sum();
        let id = db.downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let t = now();
        let d = match plan {
            None => { ready += 1; Download { id, user_id: user.id, item_id: l, quality: quality.into(), state: "ready".into(), original: true, size, error: String::new(), created_at: t, finished_at: t } }
            Some(_) => { queued += 1; Download { id, user_id: user.id, item_id: l, quality: quality.into(), state: "queued".into(), original: false, size: 0, error: String::new(), created_at: t, finished_at: 0 } }
        };
        db.downloads.push(d);
        added += 1;
    }
    drop(db);
    app.save();
    if queued > 0 { wake(); }
    if added == 0 && queued == 0 && refused > 0 {
        return fail(403, "You may not have videos converted; pick Original quality");
    }
    js(201, json!({"ok": true, "added": added, "ready": ready, "queued": queued, "already": already, "refused": refused}))
}

fn find_own<'a>(db: &'a Db, user: &User, id: u64) -> Option<&'a Download> {
    db.downloads.iter().find(|d| d.id == id && (d.user_id == user.id || user.admin))
}

/// Takes a download off the list (stopping its conversion) and deletes its copy.
pub fn remove(app: &Arc<App>, user: &User, id: u64) -> Resp {
    let mut db = app.db.lock().unwrap();
    if find_own(&db, user, id).is_none() { return fail(404, "No such download"); }
    db.downloads.retain(|d| d.id != id);
    drop(db);
    cancel(id);
    let _ = std::fs::remove_file(copy_path(app, id));
    app.save();
    ok(json!({"ok": true}))
}

/// Several at once: ?state=ready|failed|all (your own; an admin's ?all=1 everyone's).
pub fn remove_many(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let state = ctx.param("state").unwrap_or("finished").to_string();
    let everyone = user.admin && ctx.param("all") == Some("1");
    let mut db = app.db.lock().unwrap();
    let gone: Vec<u64> = db.downloads.iter()
        .filter(|d| everyone || d.user_id == user.id)
        .filter(|d| match state.as_str() { "all" => true, "ready" => d.state == "ready", "failed" => d.state == "failed", _ => d.state == "ready" || d.state == "failed" })
        .map(|d| d.id).collect();
    db.downloads.retain(|d| !gone.contains(&d.id));
    drop(db);
    for id in &gone {
        cancel(*id);
        let _ = std::fs::remove_file(copy_path(app, *id));
    }
    app.save();
    ok(json!({"ok": true, "removed": gone.len()}))
}

/// A failed download is tried again.
pub fn retry(app: &Arc<App>, user: &User, id: u64) -> Resp {
    let mut db = app.db.lock().unwrap();
    if find_own(&db, user, id).is_none() { return fail(404, "No such download"); }
    let Some(d) = db.downloads.iter_mut().find(|d| d.id == id) else { return fail(404, "No such download") };
    if d.state != "failed" { return fail(409, "Only a failed download can be tried again"); }
    d.state = "queued".into();
    d.error.clear();
    drop(db);
    app.save();
    wake();
    ok(json!({"ok": true}))
}

/// The file of a ready download (?part=n for the parts of a movie in parts).
pub fn file(app: &Arc<App>, ctx: &Ctx, user: &User, id: u64) -> Resp {
    if !may_download(user) { return decision_fail(403, 2011); }
    let db = app.db.lock().unwrap();
    let Some(d) = find_own(&db, user, id) else { return fail(404, "No such download") };
    if d.state != "ready" { return fail(409, "This download is not ready yet"); }
    let Some(it) = db.items.get(&d.item_id) else { return fail(404, "The movie or episode is no longer in the library") };
    if !db.can_see_item(user, it) { return fail(403, "You don't have access to this library"); }
    if d.original {
        let n = ctx.num("part").unwrap_or(0) as usize;
        let Some(f) = it.part(n) else { return fail(404, "No such part") };
        let ext = Path::new(&f.path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| f.container.clone());
        let mut name = file_name(&db, it, "original", &ext);
        if it.all_files().len() > 1 { name = name.replacen(&format!(".{ext}"), &format!(" - part{}.{ext}", n + 1), 1); }
        let (path, ctype) = (PathBuf::from(&f.path), transcode::content_type(&f.container));
        drop(db);
        if !app.may_send(&path, false) { return fail(403, "This file is outside the library folders"); }
        return serve_file_as(&path, ctype, ctx.range.as_deref(), Some(&name));
    }
    let name = file_name(&db, it, &d.quality, "mp4");
    drop(db);
    serve_file_as(&copy_path(app, id), "video/mp4", ctx.range.as_deref(), Some(&name))
}

// ---------------------------------------------------------------- the worker

/// Starts the converter. Conversions cut short by a stop start over.
pub fn start(app: &Arc<App>) {
    let dir = app.downloads_dir();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".part.mp4") || n.ends_with(".txt") { let _ = std::fs::remove_file(e.path()); }
        }
    }
    {
        let mut db = app.db.lock().unwrap();
        for d in db.downloads.iter_mut().filter(|d| d.state == "converting") { d.state = "queued".into(); }
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        tidy(&app);
        let next = {
            let db = app.db.lock().unwrap();
            db.downloads.iter().find(|d| d.state == "queued").map(|d| d.id)
        };
        match next {
            Some(id) => convert(&app, id),
            None => {
                let mut woken = WAKE.0.lock().unwrap();
                if !*woken { woken = WAKE.1.wait_timeout(woken, Duration::from_secs(600)).unwrap().0; }
                *woken = false;
            }
        }
    });
}

/// Drops downloads whose movie, episode or person is gone, and converted
/// copies older than `download_keep_days`.
fn tidy(app: &Arc<App>) {
    let mut db = app.db.lock().unwrap();
    let keep = db.settings.download_keep_days;
    let t = now();
    let gone: Vec<u64> = db.downloads.iter().filter(|d| {
        !db.items.contains_key(&d.item_id) || db.user(d.user_id).is_none()
            || (keep > 0 && !d.original && d.state == "ready" && d.finished_at + keep * 86400 < t)
    }).map(|d| d.id).collect();
    if gone.is_empty() { return; }
    db.downloads.retain(|d| !gone.contains(&d.id));
    drop(db);
    for id in gone {
        cancel(id);
        let _ = std::fs::remove_file(copy_path(app, id));
    }
    app.save();
}

/// One conversion, with progress from ffmpeg's -progress lines.
fn convert(app: &Arc<App>, id: u64) {
    // False when the download was removed in the meantime.
    let set_state = |state: &str, size: u64, error: &str| -> bool {
        let found = match app.db.lock().unwrap().downloads.iter_mut().find(|d| d.id == id) {
            Some(d) => {
                d.state = state.into();
                d.size = size;
                d.error = error.into();
                if state == "ready" || state == "failed" { d.finished_at = now(); }
                true
            }
            None => false,
        };
        app.save();
        found
    };
    let (files, settings, quality) = {
        let mut db = app.db.lock().unwrap();
        let Some(d) = db.downloads.iter().find(|d| d.id == id).cloned() else { return };
        let files: Vec<db::MediaFile> = db.items.get(&d.item_id).map(|i| i.all_files().into_iter().cloned().collect()).unwrap_or_default();
        if let Some(d) = db.downloads.iter_mut().find(|d| d.id == id) { d.state = "converting".into(); }
        (files, db.settings.clone(), d.quality)
    };
    let Some(first) = files.first() else { set_state("failed", 0, "The movie or episode has no video file"); return };
    let dir = app.downloads_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) { set_state("failed", 0, &format!("{}: {e}", dir.display())); return; }
    let out = copy_path(app, id);
    let tmp = out.with_extension("part.mp4");
    let (h, kb) = transcode::download_plan(first, &quality).unwrap_or_else(|| transcode::quality(&quality));
    let duration_ms: u64 = files.iter().map(|f| f.duration_ms).sum();
    // Several parts: ffmpeg's concat list joins them into one file.
    let list = dir.join(format!("{id}.txt"));
    let input: Vec<String> = if files.len() > 1 {
        let body: String = files.iter().map(|f| format!("file '{}'\n", f.path.replace('\'', "'\\''"))).collect();
        if let Err(e) = std::fs::write(&list, body) { set_state("failed", 0, &e.to_string()); return; }
        ["-f", "concat", "-safe", "0", "-i"].iter().map(|s| s.to_string()).chain([list.to_string_lossy().to_string()]).collect()
    } else {
        vec!["-i".into(), first.path.clone()]
    };
    let args = transcode::file_args(&settings, first, &input, h, kb, &tmp.to_string_lossy());
    *RUNNING.lock().unwrap() = Some(Running { id, pct: 0, child: None, cancelled: false });
    app.save();
    let child = Command::new(&settings.ffmpeg).args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let result = match child {
        Err(e) => Err(format!("ffmpeg could not be started: {e}")),
        Ok(mut c) => {
            let so = c.stdout.take();
            let se = c.stderr.take();
            // stderr is read on the side so a chatty ffmpeg never blocks.
            let err = std::thread::spawn(move || { let mut s = String::new(); if let Some(mut se) = se { let _ = std::io::Read::read_to_string(&mut se, &mut s); } s });
            let mut cancelled = false;
            if let Some(r) = RUNNING.lock().unwrap().as_mut() { cancelled = r.cancelled; r.child = Some(c); }
            if cancelled { if let Some(c) = RUNNING.lock().unwrap().as_mut().and_then(|r| r.child.as_mut()) { let _ = c.kill(); } }
            if let Some(so) = so {
                for line in BufReader::new(so).lines().map_while(Result::ok) {
                    if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<u64>().ok()) {
                        let pct = if duration_ms > 0 { (us / 1000 * 100 / duration_ms).min(99) as u32 } else { 0 };
                        if let Some(r) = RUNNING.lock().unwrap().as_mut() { r.pct = pct; }
                    }
                }
            }
            let (child, cancelled) = RUNNING.lock().unwrap().as_mut().map(|r| (r.child.take(), r.cancelled)).unwrap_or((None, true));
            let status = child.map(|mut c| c.wait().map(|s| s.success()).unwrap_or(false)).unwrap_or(false);
            let err = err.join().unwrap_or_default();
            if cancelled { Err(String::new()) } else if status { Ok(()) } else {
                elog!("download {id}: converting failed: {}", err.trim());
                Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("The conversion failed").trim().chars().take(300).collect())
            }
        }
    };
    *RUNNING.lock().unwrap() = None;
    let _ = std::fs::remove_file(&list);
    match result {
        Ok(()) if std::fs::rename(&tmp, &out).is_ok() => {
            let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            if !set_state("ready", size, "") { let _ = std::fs::remove_file(&out); return; }
            let mut db = app.db.lock().unwrap();
            let who = db.downloads.iter().find(|d| d.id == id).and_then(|d| db.user(d.user_id)).map(|u| u.username.clone());
            // The bell: "Your download is ready".
            if let Some((user_id, item_id)) = db.downloads.iter().find(|d| d.id == id).map(|d| (d.user_id, d.item_id)) {
                crate::api::notices::add(&mut db, db::Notice { user_id, kind: "download".into(), item_id, ..Default::default() });
            }
            drop(db);
            app.save();
            app.fire("download.ready", json!({"id": id, "user": who, "quality": quality, "size": size}));
        }
        Ok(()) => { let _ = std::fs::remove_file(&tmp); set_state("failed", 0, "The converted file could not be saved"); }
        // Removed while converting: nothing to keep.
        Err(e) if e.is_empty() => { let _ = std::fs::remove_file(&tmp); }
        Err(e) => { let _ = std::fs::remove_file(&tmp); set_state("failed", 0, &e); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 9, "settings": db::Settings::default(),
            "sections": [], "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        let item = |v: Value| -> Item { serde_json::from_value(v).unwrap() };
        db.items.insert(1, item(json!({"id": 1, "section_id": 1, "kind": "show", "title": "Dark", "added_at": 0, "updated_at": 0})));
        db.items.insert(2, item(json!({"id": 2, "section_id": 1, "kind": "season", "title": "Season 1", "index": 1, "parent_id": 1, "added_at": 0, "updated_at": 0})));
        let ep = item(json!({"id": 3, "section_id": 1, "kind": "episode", "title": "Secrets?", "index": 4, "parent_id": 2, "added_at": 0, "updated_at": 0}));
        assert_eq!(file_name(&db, &ep, "720p-4", "mp4"), "Dark - S01E04 - Secrets_ - 720p.mp4");
        let mv = item(json!({"id": 4, "section_id": 1, "kind": "movie", "title": "Amélie", "year": 2001, "added_at": 0, "updated_at": 0}));
        assert_eq!(file_name(&db, &mv, "original", "mkv"), "Amélie (2001).mkv");
        assert_eq!(crate::api::handlers::attachment("Amélie (2001).mkv"), "attachment; filename=\"Am_lie (2001).mkv\"; filename*=UTF-8''Am%C3%A9lie%20%282001%29.mkv");
    }

    #[test]
    fn downloads_of_titles_or_people_gone_and_old_converted_copies_are_tidied_away() {
        let (app, root) = crate::server::tests::test_app("dl-tidy");
        let t = now();
        let day = 86400;
        {
            let mut db = app.db.lock().unwrap();
            db.settings.download_keep_days = 7;
            db.items.insert(10, serde_json::from_value(json!({"id": 10, "section_id": 1, "kind": "movie", "title": "Heat", "added_at": 0, "updated_at": 0})).unwrap());
            for (id, user, item, state, original, finished) in [
                (1u64, 2u64, 10u64, "ready", false, t - 8 * day), // converted, older than a week: goes
                (2, 2, 10, "ready", false, t - 6 * day),          // converted, newer: stays
                (3, 2, 10, "ready", true, t - 30 * day),          // the original: no copy, stays
                (4, 2, 10, "failed", false, t - 30 * day),        // not ready: stays
                (5, 2, 99, "queued", false, 0),                   // its title is gone
                (6, 77, 10, "ready", false, t),                   // its person is gone
            ] {
                db.downloads.push(Download { id, user_id: user, item_id: item, quality: "720p-2".into(), state: state.into(), original, size: 0, error: String::new(), created_at: 0, finished_at: finished });
            }
        }
        std::fs::create_dir_all(app.downloads_dir()).unwrap();
        for id in [1, 2, 5, 6] {
            std::fs::write(copy_path(&app, id), "x").unwrap();
        }
        tidy(&app);
        let left: Vec<u64> = app.db.lock().unwrap().downloads.iter().map(|d| d.id).collect();
        let copies: Vec<bool> = [1, 2, 5, 6].iter().map(|id| copy_path(&app, *id).exists()).collect();
        // Kept for ever when the setting is 0.
        {
            let mut db = app.db.lock().unwrap();
            db.settings.download_keep_days = 0;
            db.downloads.iter_mut().for_each(|d| d.finished_at = 1);
        }
        tidy(&app);
        let forever = app.db.lock().unwrap().downloads.len();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(left, [2, 3, 4]);
        assert_eq!(copies, [false, true, false, false]);
        assert_eq!(forever, 3);
    }

    // ------------------------------------------------------------ adding, the list, removing, the file

    use std::io::Read;

    /// Admin 1, kid 2; a movie library with Heat (1995, 1080p), Ronin in two parts, a movie without a file, one
    /// whose file is missing, and Dark with a season of two episodes; a file outside the library.
    fn app(name: &str) -> (Arc<App>, PathBuf) {
        let (app, root) = crate::server::tests::test_app(name);
        let movies = root.join("movies");
        std::fs::create_dir_all(&movies).unwrap();
        for f in ["heat.mp4", "ronin1.mkv", "ronin2.mkv", "e1.mkv", "e2.mkv"] { std::fs::write(movies.join(f), b"0123456789").unwrap(); }
        std::fs::write(root.join("secret.mp4"), b"x").unwrap();
        let file = |n: &str| db::MediaFile { path: movies.join(n).to_string_lossy().to_string(), container: n.rsplit('.').next().unwrap().into(), size: 10, duration_ms: 1000,
            streams: vec![serde_json::from_value(json!({"kind": "video", "index": 0, "codec": "h264", "width": 1920, "height": 1080})).unwrap(),
                serde_json::from_value(json!({"kind": "audio", "index": 1, "codec": "aac", "channels": 2})).unwrap()], ..Default::default() };
        let mut db = app.db.lock().unwrap();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": [movies.to_string_lossy()], "created_at": 0})).unwrap());
        for (id, kind, title, parent, index, f) in [(1u64, "movie", "Heat", None, None, Some("heat.mp4")), (2, "movie", "Ronin", None, None, Some("ronin1.mkv")),
            (3, "movie", "Nothing", None, None, None), (4, "movie", "Gone", None, None, Some("heat.mp4")), (10, "show", "Dark", None, None, None),
            (11, "season", "Season 1", Some(10u64), Some(1u32), None), (12, "episode", "Secrets", Some(11), Some(1), Some("e1.mkv")), (13, "episode", "Lies", Some(11), Some(2), Some("e2.mkv"))] {
            let mut it: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": title, "sort_title": title, "parent_id": parent, "index": index,
                "year": if id == 1 { Some(1995) } else { None }, "duration_ms": 1000, "added_at": 0, "updated_at": 5})).unwrap();
            it.file = f.map(file);
            db.items.insert(id, it);
        }
        db.items.get_mut(&2).unwrap().parts = vec![file("ronin2.mkv")];
        db.items.get_mut(&4).unwrap().extra.insert(crate::library::scanner::MISSING.into(), json!(1));
        db.settings.download_keep_days = 7;
        drop(db);
        (app, root)
    }

    fn user(app: &App, id: u64) -> User { app.db.lock().unwrap().user(id).cloned().unwrap() }
    fn set_user(app: &App, id: u64, f: impl FnOnce(&mut User)) { f(app.db.lock().unwrap().users.iter_mut().find(|u| u.id == id).unwrap()) }

    fn ctx(params: &[(&str, &str)]) -> Ctx {
        Ctx { method: "GET".into(), path: "/".into(), params: params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), body: Value::Null,
            user: None, host: String::new(), range: None, token: None, remote: Some([192, 168, 1, 5].into()), remote_trusted: true, lan_extra: false, device: "test".into() }
    }
    fn body(r: Resp) -> (u16, Option<String>, Vec<u8>) {
        let code = r.status_code().0;
        let name = r.headers().iter().find(|h| h.field.equiv("Content-Disposition")).map(|h| h.value.to_string());
        let mut b = vec![];
        let _ = r.into_reader().read_to_end(&mut b);
        (code, name, b)
    }
    fn json_of(r: Resp) -> (u16, Value) { let (c, _, b) = body(r); (c, serde_json::from_slice(&b).unwrap_or(Value::Null)) }

    /// The original is ready at once (every episode of a show), a smaller one is queued, asked again it is
    /// counted once; a failed one is tried again. Unknown titles and qualities, titles without a file and
    /// people who may not download or not have videos converted are refused.
    #[test]
    fn downloads_are_added_ready_or_queued_and_refused_where_they_must_be() {
        let (app, root) = app("dl-add");
        let admin = user(&app, 1);
        let a = |u: &User, ids: &[u64], q: &str| json_of(add(&app, u, ids, q));
        let first = a(&admin, &[1], "original");
        let again = a(&admin, &[1], "original");
        let smaller = a(&admin, &[1], "720p-4");
        let show = a(&admin, &[10], "original");
        let parts = a(&admin, &[2], "480p-1.5");
        app.db.lock().unwrap().downloads.iter_mut().find(|d| d.quality == "720p-4").map(|d| { d.state = "failed".into(); d.error = "broken".into(); });
        let retried = a(&admin, &[1], "720p-4");
        let refusals = [a(&admin, &[99], "original"), a(&admin, &[3, 4], "original"), a(&admin, &[1], "999p")];
        set_user(&app, 2, |u| u.allow_transcode = Some(false));
        let kid_convert = a(&user(&app, 2), &[1, 2], "720p-4");
        let kid_original = a(&user(&app, 2), &[1], "original");
        set_user(&app, 2, |u| u.allow_download = Some(false));
        let kid_none = add(&app, &user(&app, 2), &[1], "original").status_code().0;
        let downloads: Vec<(u64, u64, String, String, bool, u64)> = app.db.lock().unwrap().downloads.iter()
            .map(|d| (d.user_id, d.item_id, d.quality.clone(), d.state.clone(), d.original, d.size)).collect();
        let _ = std::fs::remove_dir_all(&root);
        let counts = |r: &(u16, Value)| (r.0, r.1["added"].clone(), r.1["ready"].clone(), r.1["queued"].clone(), r.1["already"].clone());
        assert_eq!(counts(&first), (201, json!(1), json!(1), json!(0), json!(0)));
        assert_eq!(counts(&again), (201, json!(0), json!(0), json!(0), json!(1)));
        assert_eq!(counts(&smaller), (201, json!(1), json!(0), json!(1), json!(0)));
        assert_eq!(counts(&show), (201, json!(2), json!(2), json!(0), json!(0)), "every episode");
        assert_eq!(counts(&parts), (201, json!(1), json!(0), json!(1), json!(0)), "a movie in parts is joined while converting");
        assert_eq!(counts(&retried), (201, json!(0), json!(0), json!(1), json!(0)));
        assert_eq!(refusals.map(|r| (r.0, r.1["error"].as_str().unwrap_or("").to_string())),
            [(404, "Not found".into()), (400, "There is no video file to download".into()), (400, "Unknown quality".into())]);
        assert_eq!((kid_convert.0, &kid_convert.1["error"]), (403, &json!("You may not have videos converted; pick Original quality")));
        assert_eq!(counts(&kid_original), (201, json!(1), json!(1), json!(0), json!(0)));
        assert_eq!(kid_none, 403);
        assert_eq!(downloads, [(1, 1, "original".into(), "ready".into(), true, 10), (1, 1, "720p-4".into(), "queued".into(), false, 0),
            (1, 12, "original".into(), "ready".into(), true, 10), (1, 13, "original".into(), "ready".into(), true, 10),
            (1, 2, "480p-1.5".into(), "queued".into(), false, 0), (2, 1, "original".into(), "ready".into(), true, 10)]);
    }

    /// The list: one's own newest first (an admin's ?all=1 everyone's), counted by state, with the show's
    /// poster for an episode, the parts of an original, the progress and when a converted copy goes.
    /// Removing one, several and trying again, each only one's own (an admin any).
    #[test]
    fn the_list_and_removing_and_trying_again() {
        let (app, root) = app("dl-list");
        let (admin, kid) = (user(&app, 1), user(&app, 2));
        add(&app, &admin, &[1], "720p-4");
        add(&app, &admin, &[2, 12], "original");
        add(&app, &kid, &[13], "original");
        {
            let mut db = app.db.lock().unwrap();
            let d = &mut db.downloads[0];
            (d.state, d.finished_at, d.size) = ("ready".into(), 1000, 5);
        }
        std::fs::create_dir_all(app.downloads_dir()).unwrap();
        std::fs::write(copy_path(&app, 1), b"copy").unwrap();
        let (_, mine) = json_of(list(&app, &ctx(&[]), &admin));
        let (_, all) = json_of(list(&app, &ctx(&[("all", "1")]), &admin));
        let (_, kids) = json_of(list(&app, &ctx(&[("all", "1")]), &kid));
        let ids = |v: &Value| v["downloads"].as_array().unwrap().iter().map(|d| d["id"].as_u64().unwrap()).collect::<Vec<_>>();
        let by_id = |id: u64| mine["downloads"].as_array().unwrap().iter().find(|d| d["id"] == id).unwrap().clone();
        let codes = (
            retry(&app, &admin, 2).status_code().0,
            remove(&app, &kid, 1).status_code().0,
            retry(&app, &kid, 1).status_code().0,
        );
        app.db.lock().unwrap().downloads.iter_mut().find(|d| d.id == 2).unwrap().state = "failed".into();
        let retried = retry(&app, &admin, 2).status_code().0;
        let state2 = app.db.lock().unwrap().downloads.iter().find(|d| d.id == 2).unwrap().state.clone();
        let removed_kids = remove(&app, &admin, 4).status_code().0;
        let (_, ready_gone) = json_of(remove_many(&app, &ctx(&[("state", "ready")]), &admin));
        let copy_left = copy_path(&app, 1).exists();
        let (_, rest_gone) = json_of(remove_many(&app, &ctx(&[("state", "all")]), &admin));
        let left = app.db.lock().unwrap().downloads.len();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(ids(&mine), [3, 2, 1], "newest first");
        assert_eq!((&mine["ready"], &mine["queued"], &mine["allowed"], &mine["may_convert"], &mine["keep_days"]), (&json!(3), &json!(0), &json!(true), &json!(true), &json!(7)));
        assert_eq!(ids(&all), [4, 3, 2, 1]);
        assert_eq!(ids(&kids), [4], "only an admin sees everyone's");
        let (copy, ronin, episode) = (by_id(1), by_id(2), by_id(3));
        assert_eq!((&copy["progress"], &copy["expires_at"], &copy["parts"], &copy["url"]), (&json!(100), &json!(1000 + 7 * 86400), &json!(1), &json!("/api/downloads/1/file")));
        assert_eq!((&ronin["parts"], &ronin["expires_at"]), (&json!(2), &json!(0)));
        assert_eq!(episode["thumb"], json!("/library/metadata/10/thumb?v=5"), "an episode shows its show's poster");
        assert_eq!(codes, (409, 404, 404));
        assert_eq!((retried, state2.as_str()), (200, "queued"));
        assert_eq!(removed_kids, 200, "an admin may remove anyone's");
        assert_eq!(ready_gone["removed"], json!(2));
        assert!(!copy_left, "the converted copy was left behind");
        assert_eq!((rest_gone["removed"].clone(), left), (json!(1), 0));
    }

    /// The file: an original under the title's name (each part of a movie in parts), a converted copy with its
    /// quality; not before it is ready, not of a title gone, not outside the library, not for someone who may
    /// not download.
    #[test]
    fn the_file_of_a_download_is_sent_under_the_titles_name() {
        let (app, root) = app("dl-file");
        let admin = user(&app, 1);
        add(&app, &admin, &[1, 2], "original");
        add(&app, &admin, &[1], "720p-4");
        std::fs::create_dir_all(app.downloads_dir()).unwrap();
        std::fs::write(copy_path(&app, 3), b"converted").unwrap();
        let get = |id: u64, p: &[(&str, &str)]| body(file(&app, &ctx(p), &admin, id));
        let heat = get(1, &[]);
        let ronin2 = get(2, &[("part", "1")]);
        let no_part = get(2, &[("part", "5")]).0;
        let waiting = get(3, &[]).0;
        app.db.lock().unwrap().downloads[2].state = "ready".into();
        let copy = get(3, &[]);
        let unknown = get(99, &[]).0;
        app.db.lock().unwrap().items.get_mut(&1).unwrap().file.as_mut().unwrap().path = root.join("secret.mp4").to_string_lossy().to_string();
        let outside = get(1, &[]).0;
        app.db.lock().unwrap().items.remove(&2);
        let gone = get(2, &[]).0;
        set_user(&app, 1, |u| { u.admin = false; u.allow_download = Some(false); });
        let barred = body(file(&app, &ctx(&[]), &user(&app, 1), 1)).0;
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((heat.0, heat.2.as_slice()), (200, &b"0123456789"[..]));
        assert!(heat.1.as_deref().unwrap_or("").contains("filename=\"Heat (1995).mp4\""), "{:?}", heat.1);
        assert!(ronin2.1.as_deref().unwrap_or("").contains("filename=\"Ronin - part2.mkv\""), "{:?}", ronin2.1);
        assert_eq!((copy.0, copy.2.as_slice()), (200, &b"converted"[..]));
        assert!(copy.1.as_deref().unwrap_or("").contains("filename=\"Heat (1995) - 720p.mp4\""), "{:?}", copy.1);
        assert_eq!((no_part, waiting, unknown, outside, gone, barred), (404, 409, 404, 403, 404, 403));
    }

    /// Converting: a title without a file and an ffmpeg that cannot start fail with the reason; a removed
    /// download is not converted. With ffmpeg on this computer: a copy made (also of a movie in two parts
    /// joined), and a file ffmpeg cannot read failing with ffmpeg's last words.
    #[test]
    fn converting_makes_the_copy_or_says_why_not() {
        let (app, root) = app("dl-convert");
        let admin = user(&app, 1);
        // The conversion running is one for the whole program: numbers of their own, so that the other tests
        // removing their downloads 1, 2, 3 … at the same time do not stop these.
        app.db.lock().unwrap().downloads.push(Download { id: 900, user_id: 1, item_id: 3, quality: "original".into(), state: "ready".into(), original: true,
            size: 0, error: String::new(), created_at: 0, finished_at: 0 });
        add(&app, &admin, &[1], "720p-4");
        let state = |id: u64| app.db.lock().unwrap().downloads.iter().find(|d| d.id == id).map(|d| (d.state.clone(), d.error.clone()));
        app.db.lock().unwrap().settings.ffmpeg = root.join("no-ffmpeg").to_string_lossy().to_string();
        convert(&app, 901);
        let no_ffmpeg = state(901).unwrap();
        app.db.lock().unwrap().items.get_mut(&1).unwrap().file = None;
        convert(&app, 901);
        let no_file = state(901).unwrap();
        convert(&app, 9999);
        let have_ffmpeg = Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        let mut made = None;
        if have_ffmpeg {
            let src = root.join("movies/real.mp4");
            let ok = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=640x480:rate=10", "-f", "lavfi", "-i", "sine", "-t", "1",
                "-c:v", "libx264", "-c:a", "aac", "-shortest"]).arg(&src).status().is_ok_and(|s| s.success());
            assert!(ok, "the test video could not be made");
            let real = |path: &Path| db::MediaFile { path: path.to_string_lossy().to_string(), container: "mp4".into(), duration_ms: 1000, bitrate: 500_000,
                streams: vec![serde_json::from_value(json!({"kind": "video", "index": 0, "codec": "h264", "width": 640, "height": 480})).unwrap()], ..Default::default() };
            {
                let mut db = app.db.lock().unwrap();
                db.settings.ffmpeg = "ffmpeg".into();
                db.items.get_mut(&1).unwrap().file = Some(real(&src));
                let ronin = db.items.get_mut(&2).unwrap();
                (ronin.file, ronin.parts) = (Some(real(&src)), vec![real(&src)]);
                db.items.get_mut(&12).unwrap().file = Some(real(&root.join("movies/e1.mkv")));
            }
            add(&app, &admin, &[1, 2, 12], "320p-0.7");
            let ids: Vec<u64> = app.db.lock().unwrap().downloads.iter().filter(|d| d.quality == "320p-0.7").map(|d| d.id).collect();
            for id in &ids { convert(&app, *id); }
            let sizes: Vec<u64> = ids.iter().map(|id| app.db.lock().unwrap().downloads.iter().find(|d| d.id == *id).unwrap().size).collect();
            made = Some((ids.iter().map(|id| state(*id).unwrap()).collect::<Vec<_>>(), sizes, ids.iter().map(|id| copy_path(&app, *id).exists()).collect::<Vec<_>>(),
                std::fs::read_dir(app.downloads_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".txt") || e.file_name().to_string_lossy().contains(".part")).count()));
        }
        let running = RUNNING.lock().unwrap().is_some();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(no_ffmpeg.0, "failed");
        assert!(no_ffmpeg.1.starts_with("ffmpeg could not be started"), "{}", no_ffmpeg.1);
        assert_eq!(no_file, ("failed".into(), "The movie or episode has no video file".into()));
        assert!(!running);
        if let Some((states, sizes, copies, leftovers)) = made {
            assert_eq!(states[0], ("ready".into(), String::new()));
            assert_eq!(states[1], ("ready".into(), String::new()), "the two parts were not joined");
            assert_eq!(states[2].0, "failed");
            assert!(!states[2].1.is_empty() && states[2].1 != "The conversion failed", "ffmpeg's own words: {}", states[2].1);
            assert!(sizes[0] > 0 && sizes[1] > 0 && sizes[2] == 0, "{sizes:?}");
            assert_eq!(copies, [true, true, false]);
            assert_eq!(leftovers, 0, "a part file or a concat list was left");
        }
    }
}
