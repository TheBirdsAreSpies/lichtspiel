//! What the "…" menu on a poster does beyond the basics: play history,
//! problem reports, analysing files again, optimized versions,
//! "Watch together" rooms, emptying a library's trash and deleting files.

use std::sync::atomic::Ordering as AtomicOrdering;
use crate::data::db::{self, now, Db, Item, User};
use crate::server::*;
use crate::playback::transcode;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// The item and every episode under it (a show, a season), or just the item.
fn with_leaves(db: &Db, id: u64) -> Vec<u64> {
    let mut ids = vec![id];
    ids.extend(db.leaves(id).into_iter().filter(|l| *l != id));
    ids
}

/// A short description of an item for lists (history, reports).
pub fn brief(it: Option<&Item>, id: u64, db: &Db) -> Value {
    let Some(it) = it else { return json!({"id": id, "title": null}) };
    let parent = it.parent_id.and_then(|p| db.items.get(&p));
    let show = parent.and_then(|p| p.parent_id).and_then(|g| db.items.get(&g));
    json!({"id": it.id, "title": it.title, "type": it.kind.as_str(), "index": it.index,
        "parentIndex": parent.and_then(|p| p.index), "grandparentTitle": show.map(|s| s.title.clone())})
}

// ---------------------------------------------------------------- play history

/// Viewings of an item (and its episodes), newest first. The owner sees
/// everyone's, other users only their own.
pub fn history(app: &Arc<App>, user: &User, iid: u64) -> Resp {
    let db = app.db.lock().unwrap();
    let Some(it) = db.items.get(&iid) else { return fail(404, "Not found") };
    if !db.can_see_item(user, it) { return fail(403, "You don't have access to this library"); }
    let ids: std::collections::HashSet<u64> = with_leaves(&db, iid).into_iter().collect();
    let list: Vec<Value> = db.history.iter().rev()
        .filter(|e| ids.contains(&e.item_id) && (user.admin || e.user_id == user.id))
        .take(500)
        .map(|e| json!({"at": e.at, "manual": e.manual, "user": db.user(e.user_id).map(|u| u.display_name()),
            "item": brief(db.items.get(&e.item_id), e.item_id, &db)}))
        .collect();
    ok(json!({"size": list.len(), "history": list}))
}

// ---------------------------------------------------------------- problem reports

/// Open reports one person may have at a time; more are refused until an admin deals with them.
pub const REPORTS_OPEN_MAX: usize = 50;

pub const PROBLEM_KINDS: &[&str] = &["playback", "video", "audio", "subtitles", "metadata", "other"];

pub fn report_problem(app: &Arc<App>, ctx: &Ctx, user: &User, iid: u64) -> Resp {
    let kind = ctx.body_or_param("kind").unwrap_or_else(|| "other".into());
    if !PROBLEM_KINDS.contains(&kind.as_str()) { return fail(400, "Unknown kind of problem"); }
    let note: String = ctx.body_or_param("note").unwrap_or_default().trim().chars().take(2000).collect();
    let mut db = app.db.lock().unwrap();
    let Some(it) = db.items.get(&iid) else { return fail(404, "Not found") };
    if !db.can_see_item(user, it) { return fail(403, "You don't have access to this library"); }
    if db.reports.iter().filter(|r| r.user_id == user.id && !r.resolved).count() >= REPORTS_OPEN_MAX { return fail(429, "You have many open problem reports; wait until an admin has looked at them"); }
    let title = it.title.clone();
    let id = db.reports.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    db.reports.push(db::ProblemReport { id, user_id: user.id, item_id: iid, kind: kind.clone(), note: note.clone(), at: now(), resolved: false });
    drop(db);
    app.save();
    app.fire("item.problem", json!({"id": iid, "title": title, "user": user.username, "kind": kind, "note": note}));
    js(201, json!({"ok": true, "id": id}))
}

pub fn reports(app: &Arc<App>, ctx: &Ctx) -> Resp {
    let db = app.db.lock().unwrap();
    let open_only = ctx.param("open") == Some("1");
    let list: Vec<Value> = db.reports.iter().rev().filter(|r| !open_only || !r.resolved).map(|r| json!({
        "id": r.id, "kind": r.kind, "note": r.note, "at": r.at, "resolved": r.resolved,
        "user": db.user(r.user_id).map(|u| u.display_name()), "item": brief(db.items.get(&r.item_id), r.item_id, &db)})).collect();
    let open = db.reports.iter().filter(|r| !r.resolved).count();
    ok(json!({"size": list.len(), "open": open, "reports": list}))
}

pub fn update_report(app: &Arc<App>, ctx: &Ctx, rid: u64, delete: bool) -> Resp {
    let mut db = app.db.lock().unwrap();
    let Some(pos) = db.reports.iter().position(|r| r.id == rid) else { return fail(404, "No such report") };
    if delete {
        db.reports.remove(pos);
    } else if let Some(b) = ctx.body.get("resolved").and_then(|v| v.as_bool()) {
        db.reports[pos].resolved = b;
    }
    drop(db);
    app.save();
    ok(json!({"ok": true}))
}

// ---------------------------------------------------------------- analyze

/// Reads every file of the item (and its episodes) again with ffprobe, on a
/// background thread shown as a job. Returns how many videos it will read.
pub fn analyze(app: &Arc<App>, iid: u64) -> Result<usize, String> {
    if !app.db.lock().unwrap().items.contains_key(&iid) { return Err("Not found".into()); }
    analyze_where(app, iid, |db| with_leaves(db, iid))
}

/// "Analyze" for a whole library: every video in it.
pub fn analyze_section(app: &Arc<App>, sid: u64) -> Result<usize, String> {
    if !app.db.lock().unwrap().sections.iter().any(|s| s.id == sid) { return Err("No such library".into()); }
    analyze_where(app, sid, |db| db.items.values().filter(|i| i.section_id == sid && i.kind.playable()).map(|i| i.id).collect())
}

fn analyze_where(app: &Arc<App>, iid: u64, pick: impl FnOnce(&Db) -> Vec<u64>) -> Result<usize, String> {
    let mut job = app.job.lock().unwrap();
    if job.is_some() { return Err("Another job is already running; try again in a moment".into()); }
    let (ids, ffprobe) = {
        let db = app.db.lock().unwrap();
        // Unavailable files (in the trash) are left out.
        let ids: Vec<u64> = pick(&db).into_iter()
            .filter(|i| db.items.get(i).is_some_and(|x| x.file.is_some() && !x.extra.contains_key(crate::library::scanner::MISSING))).collect();
        (ids, db.settings.ffprobe.clone())
    };
    let total = ids.len();
    if total == 0 { return Err("There is no video file to analyze".into()); }
    *job = Some(("Analyzing".into(), 0, total));
    app.job_cancel.store(false, AtomicOrdering::SeqCst);
    drop(job);
    app.set_job_items("Analyzing", &ids);
    let app = app.clone();
    std::thread::spawn(move || {
        let mut failed = 0;
        for (n, id) in ids.into_iter().enumerate() {
            if app.job_cancelled() { break; }
            let files: Vec<db::MediaFile> = app.db.lock().unwrap().items.get(&id).map(|i| i.all_files().into_iter().cloned().collect()).unwrap_or_default();
            let mut read = vec![];
            for mut f in files {
                if let Ok(m) = std::fs::metadata(&f.path) { f.size = m.len(); }
                if !crate::library::scanner::probe(&ffprobe, &mut f) { failed += 1; }
                read.push(f);
            }
            if let Some(it) = app.db.lock().unwrap().items.get_mut(&id) {
                let mut read = read.into_iter();
                if let Some(f) = read.next() { it.file = Some(f); }
                it.parts = read.collect();
                let total_ms: u64 = it.all_files().iter().map(|f| f.duration_ms).sum();
                if total_ms > 0 { it.duration_ms = total_ms; }
                it.updated_at = now();
            }
            *app.job.lock().unwrap() = Some(("Analyzing".into(), n + 1, total));
        }
        app.save();
        *app.job.lock().unwrap() = None;
        let cancelled = app.job_cancel.swap(false, AtomicOrdering::SeqCst);
        let mut p = app.meta_progress.lock().unwrap();
        p.done += 1;
        p.last = json!({"id": iid, "title": "Analyze", "ok": failed == 0, "at": now(),
            "message": if cancelled { "Analysis cancelled".to_string() } else if failed == 0 { format!("Analyzed {total} video(s)") } else { format!("Analyzed {total} video(s); {failed} file(s) could not be read") }});
    });
    Ok(total)
}

/// "Deep analysis" of an item (and its episodes): every packet of its files is
/// read to work out the connection speed they really need (deep.rs).
pub fn deep_analyze(app: &Arc<App>, iid: u64) -> Result<usize, String> {
    if !app.db.lock().unwrap().items.contains_key(&iid) { return Err("Not found".into()); }
    deep_where(app, iid, |db| with_leaves(db, iid))
}

/// "Deep analysis" for a whole library.
pub fn deep_analyze_section(app: &Arc<App>, sid: u64) -> Result<usize, String> {
    if !app.db.lock().unwrap().sections.iter().any(|s| s.id == sid) { return Err("No such library".into()); }
    deep_where(app, sid, |db| db.items.values().filter(|i| i.section_id == sid && i.kind.playable() && i.kind != crate::data::db::ItemKind::Track).map(|i| i.id).collect())
}

fn deep_where(app: &Arc<App>, iid: u64, pick: impl FnOnce(&Db) -> Vec<u64>) -> Result<usize, String> {
    let mut job = app.job.lock().unwrap();
    if job.is_some() { return Err("Another job is already running; try again in a moment".into()); }
    let ids: Vec<u64> = {
        let db = app.db.lock().unwrap();
        pick(&db).into_iter().filter(|i| db.items.get(i).is_some_and(|x| x.file.is_some() && !x.extra.contains_key(crate::library::scanner::MISSING))).collect()
    };
    let total = ids.len();
    if total == 0 { return Err("There is no video file to analyze".into()); }
    *job = Some(("Deep analysis".into(), 0, total));
    app.job_cancel.store(false, AtomicOrdering::SeqCst);
    drop(job);
    app.set_job_items("Deep analysis", &ids);
    let app = app.clone();
    std::thread::spawn(move || {
        let mut failed = 0;
        for (n, id) in ids.into_iter().enumerate() {
            if app.job_cancelled() { break; }
            failed += deep_read(&app, id);
            *app.job.lock().unwrap() = Some(("Deep analysis".into(), n + 1, total));
        }
        app.save();
        *app.job.lock().unwrap() = None;
        let cancelled = app.job_cancel.swap(false, AtomicOrdering::SeqCst);
        let mut p = app.meta_progress.lock().unwrap();
        p.done += 1;
        p.last = json!({"id": iid, "title": "Deep analysis", "ok": failed == 0, "at": now(),
            "message": if cancelled { "Deep analysis cancelled".to_string() } else if failed == 0 { format!("Analyzed {total} video(s)") } else { format!("Analyzed {total} video(s); {failed} file(s) could not be read") }});
    });
    Ok(total)
}

/// Runs deep analysis on the files of one item, without holding the library
/// while a file is read. Returns how many files could not be read.
pub fn deep_read(app: &App, id: u64) -> usize {
    let ffprobe = app.settings().ffprobe;
    let paths: Vec<String> = app.db.lock().unwrap().items.get(&id).map(|i| i.all_files().into_iter().map(|f| f.path.clone()).collect()).unwrap_or_default();
    let mut failed = 0;
    for path in paths {
        let result = crate::playback::deep::analyze_file(&ffprobe, &path);
        let mut db = app.db.lock().unwrap();
        let Some(it) = db.items.get_mut(&id) else { continue };
        let Some(f) = it.file.iter_mut().chain(it.parts.iter_mut()).find(|f| f.path == path) else { continue };
        match result {
            Ok(r) => crate::playback::deep::apply(f, r),
            Err(e) => {
                failed += 1;
                f.deep_errors += 1;
                elog!("deep analysis of item {id}: {e}");
            }
        }
        let total_ms: u64 = it.all_files().iter().map(|f| f.duration_ms).sum();
        if total_ms > 0 { it.duration_ms = total_ms; }
        // The other episodes in the same file.
        let (file, duration) = (it.file.clone(), it.duration_ms);
        for m in db.file_mates(id) {
            if let Some(x) = db.items.get_mut(&m) { x.file = file.clone(); x.duration_ms = duration; }
        }
    }
    failed
}

// ---------------------------------------------------------------- optimize

/// Where optimized versions are kept: <data>/optimized/<item id>.mp4.
pub fn optimized_path(app: &App, iid: u64) -> PathBuf {
    app.data_dir.join("optimized").join(format!("{iid}.mp4"))
}

/// The optimized version of an item, when there is one and its file is still there.
pub fn optimized_file(app: &App, it: &Item) -> Option<PathBuf> {
    it.extra.get("optimized")?;
    let p = optimized_path(app, it.id);
    p.is_file().then_some(p)
}

/// Makes an optimized version (MP4, H.264 + AAC) of a movie or of every
/// episode under a show or season, one after the other on a background thread.
pub fn optimize(app: &Arc<App>, iid: u64, preset: &str) -> Result<usize, String> {
    if !transcode::OPTIMIZE.iter().any(|p| p.0 == preset) { return Err("Unknown quality".into()); }
    let mut job = app.job.lock().unwrap();
    if job.is_some() { return Err("Another job is already running; try again in a moment".into()); }
    let (todo, settings) = {
        let db = app.db.lock().unwrap();
        if !db.items.contains_key(&iid) { return Err("Not found".into()); }
        // Movies split over several files are left out (they would need joining).
        let todo: Vec<(u64, db::MediaFile)> = with_leaves(&db, iid).into_iter()
            .filter_map(|i| db.items.get(&i)).filter(|i| i.parts.is_empty())
            .filter_map(|i| i.file.clone().map(|f| (i.id, f))).collect();
        (todo, db.settings.clone())
    };
    let total = todo.len();
    if total == 0 { return Err("There is no video file to optimize".into()); }
    let dir = app.data_dir.join("optimized");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    *job = Some(("Optimizing".into(), 0, total * 100));
    app.job_cancel.store(false, AtomicOrdering::SeqCst);
    drop(job);
    app.set_job_items("Optimizing", &todo.iter().map(|t| t.0).collect::<Vec<_>>());
    let app = app.clone();
    let preset = preset.to_string();
    std::thread::spawn(move || {
        let mut failed = 0;
        for (n, (id, file)) in todo.into_iter().enumerate() {
            if app.job_cancelled() { break; }
            let out = optimized_path(&app, id);
            let tmp = out.with_extension("part.mp4");
            let Some(args) = transcode::optimize_args(&settings, &file, &preset, &tmp.to_string_lossy()) else { continue };
            let child = Command::new(&settings.ffmpeg).args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
            let ok = match child {
                Ok(mut c) => {
                    // stderr is read on the side so a chatty ffmpeg never blocks.
                    let se = c.stderr.take();
                    let err = std::thread::spawn(move || { let mut s = String::new(); if let Some(mut se) = se { let _ = std::io::Read::read_to_string(&mut se, &mut s); } s });
                    // -progress prints out_time_us=… lines: shown as a percentage of this file.
                    if let Some(so) = c.stdout.take() {
                        for line in BufReader::new(so).lines().map_while(Result::ok) {
                            if app.job_cancelled() { let _ = c.kill(); }
                            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<u64>().ok()) {
                                let pct = if file.duration_ms > 0 { (us / 1000 * 100 / file.duration_ms).min(99) as usize } else { 0 };
                                *app.job.lock().unwrap() = Some(("Optimizing".into(), n * 100 + pct, total * 100));
                            }
                        }
                    }
                    let st = c.wait().map(|s| s.success()).unwrap_or(false);
                    let err = err.join().unwrap_or_default();
                    if !st { elog!("optimizing item {id} failed: {}", err.trim()); }
                    st
                }
                Err(e) => { elog!("optimizing item {id}: ffmpeg could not be started: {e}"); false }
            };
            if ok && std::fs::rename(&tmp, &out).is_ok() {
                let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
                if let Some(it) = app.db.lock().unwrap().items.get_mut(&id) {
                    it.extra.insert("optimized".into(), json!({"quality": preset, "size": size, "at": now()}));
                }
            } else {
                failed += 1;
                let _ = std::fs::remove_file(&tmp);
            }
            *app.job.lock().unwrap() = Some(("Optimizing".into(), (n + 1) * 100, total * 100));
        }
        app.save();
        *app.job.lock().unwrap() = None;
        let cancelled = app.job_cancel.swap(false, AtomicOrdering::SeqCst);
        let mut p = app.meta_progress.lock().unwrap();
        p.done += 1;
        p.last = json!({"id": iid, "title": "Optimize", "ok": failed == 0, "at": now(),
            "message": if cancelled { "Optimizing cancelled".to_string() } else if failed == 0 { format!("Optimized {total} video(s)") } else { format!("Optimized {} of {total} video(s); the others failed (see the server log)", total - failed) }});
    });
    Ok(total)
}

/// Deletes the optimized versions of an item and its episodes.
pub fn remove_optimized(app: &Arc<App>, iid: u64) -> usize {
    let mut db = app.db.lock().unwrap();
    let mut n = 0;
    for id in with_leaves(&db, iid) {
        if let Some(it) = db.items.get_mut(&id) {
            if it.extra.remove("optimized").is_some() { n += 1; }
        }
        let _ = std::fs::remove_file(optimized_path(app, id));
    }
    drop(db);
    app.save();
    n
}

/// Every optimized version: [{id, title, quality, size}], biggest first.
pub fn optimized_list(app: &Arc<App>) -> Value {
    let db = app.db.lock().unwrap();
    let mut rows: Vec<(u64, Value)> = db.items.values().filter_map(|it| {
        let o = it.extra.get("optimized")?;
        let size = o.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let show = it.parent_id.and_then(|p| db.items.get(&p)).and_then(|p| p.parent_id.and_then(|g| db.items.get(&g))).map(|g| g.title.clone());
        let title = match show { Some(s) => format!("{s} – {}", it.title), None => it.title.clone() };
        Some((size, json!({"id": it.id, "title": title, "quality": o.get("quality").cloned().unwrap_or(Value::Null), "size": size})))
    }).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    json!({"items": rows.into_iter().map(|r| r.1).collect::<Vec<_>>()})
}

/// Delete every optimized version at once → how many.
pub fn remove_all_optimized(app: &Arc<App>) -> usize {
    let ids: Vec<u64> = { let db = app.db.lock().unwrap(); db.items.values().filter(|i| i.extra.contains_key("optimized")).map(|i| i.id).collect() };
    ids.into_iter().map(|id| remove_optimized(app, id)).sum()
}

// ---------------------------------------------------------------- trash

/// "Empty trash" of a library: unavailable items leave it for good.
pub fn empty_trash(app: &Arc<App>, sid: u64) -> Result<usize, String> {
    if app.scanning.lock().unwrap().contains(&sid) { return Err("That library is being scanned; try again when it is done".into()); }
    let mut db = app.db.lock().unwrap();
    if !db.sections.iter().any(|s| s.id == sid) { return Err("No such library".into()); }
    let gone = crate::library::scanner::empty_trash(&mut db, sid);
    drop(db);
    app.save();
    for id in &gone { app.fire("library.item.removed", json!({"id": id, "section_id": sid})); }
    Ok(gone.len())
}

// ---------------------------------------------------------------- deleting files

/// May this person delete files from disk? Only when the server allows media
/// deletion, and then the owner and admins, and people given the right.
pub fn may_delete(db: &Db, user: &User) -> bool {
    db.settings.allow_media_deletion && (user.admin || (user.allow_delete && !user.kids_now(&db.settings)))
}

/// Deletes the files of a movie or episode (every part), or of every episode of
/// a season or show, and takes them out of the library. Optimized copies go too.
pub fn delete_media(app: &Arc<App>, user: &User, iid: u64) -> Resp {
    let (code, v) = delete_media_json(app, user, iid);
    js(code, v)
}

/// [`delete_media`] as its status and answer (for the duplicates page, which deletes several).
pub fn delete_media_json(app: &Arc<App>, user: &User, iid: u64) -> (u16, Value) {
    let fail = |code: u16, msg: &str| (code, json!({"error": msg, "status": code}));
    let mut db = app.db.lock().unwrap();
    if !db.settings.allow_media_deletion { return fail(403, "Deleting media is switched off in the settings"); }
    if !may_delete(&db, user) { return fail(403, "You may not delete files"); }
    let Some(it) = db.items.get(&iid) else { return fail(404, "Not found") };
    if !db.can_see_item(user, it) { return fail(404, "Not found"); }
    let sid = it.section_id;
    if app.scanning.lock().unwrap().contains(&sid) { return fail(409, "That library is being scanned; try again when it is done"); }
    let roots: Vec<PathBuf> = db.sections.iter().find(|s| s.id == sid).map(|s| s.paths.iter().map(PathBuf::from).collect()).unwrap_or_default();
    let mut removed = vec![];
    let mut files = 0;
    let mut failed: Vec<String> = vec![];
    for id in with_leaves(&db, iid) {
        let Some(leaf) = db.items.get(&id) else { continue };
        if !leaf.kind.playable() { continue; }
        let mut all = true;
        for f in leaf.all_files() {
            let path = std::path::Path::new(&f.path);
            // Only files inside the library's own folders are touched.
            if !roots.iter().any(|r| path.starts_with(r)) { failed.push(format!("{}: not inside the library's folders", f.path)); all = false; continue; }
            match std::fs::remove_file(path) {
                Ok(()) => files += 1,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => { failed.push(format!("{}: {e}", f.path)); all = false; }
            }
        }
        if all {
            let _ = std::fs::remove_file(optimized_path(app, id));
            removed.push(id);
            // The other episodes in the same file went with it.
            for m in db.file_mates(id) {
                let _ = std::fs::remove_file(optimized_path(app, m));
                removed.push(m);
            }
        }
    }
    removed.sort_unstable();
    removed.dedup();
    for id in &removed { db.items.remove(id); }
    let pruned = crate::library::scanner::prune_empty(&mut db, sid);
    drop(db);
    app.save();
    for id in removed.iter().chain(pruned.iter()) { app.fire("library.item.removed", json!({"id": id, "section_id": sid, "deleted_by": user.username})); }
    if !failed.is_empty() {
        elog!("deleting item {iid}: {}", failed.join("; "));
        return (500, json!({"error": format!("{} file(s) could not be deleted: {}", failed.len(), failed.join("; ")), "deleted": files, "failed": failed}));
    }
    (200, json!({"ok": true, "deleted": files, "removed": removed.len() + pruned.len()}))
}

// ---------------------------------------------------------------- watch together

/// One "Watch together" room: everyone in it plays the same video at the
/// same place. Whoever plays, pauses or seeks moves everyone (kept in memory).
pub(super) struct Room {
    pub(super) item_id: u64,
    host: u64,
    /// user id → (name, last seen)
    pub(super) members: BTreeMap<u64, (String, Instant)>,
    position_ms: u64,
    pub(super) paused: bool,
    since: Instant,
    /// Goes up with every change, so players know when to follow.
    pub(super) seq: u64,
    pub(super) by: String,
    /// People asked to join from inside the app: user id → (who asked, when).
    /// Joining or saying no takes them off.
    invited: BTreeMap<u64, (String, Instant)>,
    /// Guests without an account (api::guest_room).
    pub(super) guest: Option<super::guest_room::Access>,
}

/// An invitation not answered after this long is no longer shown.
const INVITE_SECONDS: u64 = 30 * 60;

pub(super) fn rooms() -> &'static Mutex<HashMap<String, Room>> {
    static R: OnceLock<Mutex<HashMap<String, Room>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

impl Room {
    pub(super) fn position(&self) -> u64 {
        if self.paused { self.position_ms } else { self.position_ms + self.since.elapsed().as_millis() as u64 }
    }
    fn json(&self, code: &str, db: &Db) -> Value {
        json!({"code": code, "item": self.item_id, "title": db.items.get(&self.item_id).map(|i| i.title.clone()),
            "position": self.position(), "paused": self.paused, "seq": self.seq, "by": self.by, "members": self.people()})
    }
    /// Who is here right now, the guests last.
    pub(super) fn people(&self) -> Vec<Value> {
        self.members.iter().filter(|(_, (_, seen))| seen.elapsed().as_secs() < 20).map(|(id, (name, _))| json!({"id": id, "name": name, "host": *id == self.host}))
            .chain(self.guest.iter().flat_map(|g| g.people())).collect()
    }
    /// Someone with an account was in it within the hour.
    pub(super) fn alive(&self) -> bool { self.members.values().any(|(_, seen)| seen.elapsed().as_secs() < 3600) }
    /// Played, paused or moved by `by`: the others follow.
    pub(super) fn moved(&mut self, position: Option<f64>, paused: Option<bool>, by: String) {
        self.position_ms = position.map_or_else(|| self.position(), |p| p.max(0.0) as u64);
        if let Some(p) = paused { self.paused = p; }
        self.since = Instant::now();
        self.seq += 1;
        self.by = by;
    }
}

fn forget_old_rooms(map: &mut HashMap<String, Room>) {
    map.retain(|_, r| r.alive());
}

pub fn together_create(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let Some(iid) = ctx.body_or_param("item").and_then(|v| v.parse::<u64>().ok()) else { return fail(400, "item is needed") };
    let db = app.db.lock().unwrap();
    match db.items.get(&iid) {
        Some(it) if !db.can_see_item(user, it) => return fail(403, "You don't have access to this library"),
        Some(it) if it.file.is_none() => return fail(400, "This entry has no video file"),
        None => return fail(404, "Not found"),
        _ => {}
    }
    let position_ms = ctx.body_or_param("position").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).max(0.0) as u64;
    let mut map = rooms().lock().unwrap();
    forget_old_rooms(&mut map);
    let code = loop {
        let c = db::random_hex(8);
        if !map.contains_key(&c) { break c; }
    };
    let mut members = BTreeMap::new();
    members.insert(user.id, (user.display_name(), Instant::now()));
    let room = Room { item_id: iid, host: user.id, members, position_ms, paused: true, since: Instant::now(), seq: 1, by: user.display_name(), invited: BTreeMap::new(), guest: None };
    let v = room.json(&code, &db);
    map.insert(code, room);
    js(201, v)
}

/// The room's state; asking also keeps you in it (players ask every few seconds).
pub fn together_get(app: &Arc<App>, user: &User, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let Some(room) = map.get_mut(code) else { return fail(404, "This watch-together link has ended") };
    if db.items.get(&room.item_id).is_none_or(|it| !db.can_see_item(user, it)) {
        return fail(403, "You don't have access to this library");
    }
    room.members.insert(user.id, (user.display_name(), Instant::now()));
    room.invited.remove(&user.id);
    ok(room.json(code, &db))
}

/// Everyone else who may see the room's video, to ask them in: {people: [{id, name, online, invited, in_room}]},
/// the ones online right now first.
pub fn together_people(app: &Arc<App>, user: &User, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let map = rooms().lock().unwrap();
    let Some(room) = map.get(code) else { return fail(404, "This watch-together link has ended") };
    if !room.members.contains_key(&user.id) { return fail(403, "Open the link to join first"); }
    let Some(it) = db.items.get(&room.item_id) else { return fail(404, "Not found") };
    let seen = app.stats.seen.lock().unwrap();
    let t = now();
    let mut people: Vec<Value> = db.users.iter().filter(|u| u.id != user.id && db.can_see_item(u, it)).map(|u| {
        let online = seen.get(&u.id).is_some_and(|s| t.saturating_sub(s.at) <= crate::api::dashboard::ACTIVE_SECONDS);
        json!({"id": u.id, "name": u.display_name(), "online": online, "invited": room.invited.contains_key(&u.id), "in_room": room.members.contains_key(&u.id)})
    }).collect();
    people.sort_by_key(|p| (!p["online"].as_bool().unwrap_or(false), p["name"].as_str().unwrap_or("").to_lowercase()));
    ok(json!({"people": people}))
}

/// Asks people into the room {users: [ids]}; they see the invitation in the app. Only people who may see the video.
pub fn together_invite(app: &Arc<App>, ctx: &Ctx, user: &User, code: &str) -> Resp {
    let ids: Vec<u64> = ctx.body.get("users").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_u64()).collect()).unwrap_or_default();
    if ids.is_empty() { return fail(400, "users is needed"); }
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let Some(room) = map.get_mut(code) else { return fail(404, "This watch-together link has ended") };
    if !room.members.contains_key(&user.id) { return fail(403, "Open the link to join first"); }
    let Some(it) = db.items.get(&room.item_id) else { return fail(404, "Not found") };
    let mut asked = 0;
    for id in ids {
        let Some(u) = db.user(id) else { continue };
        if u.id == user.id || room.members.contains_key(&u.id) || !db.can_see_item(u, it) { continue; }
        room.invited.insert(u.id, (user.display_name(), Instant::now()));
        asked += 1;
    }
    ok(json!({"ok": true, "invited": asked}))
}

/// The rooms this person was asked into and has not answered: {invites: [{code, by, item, title, members}]}.
pub fn together_invites(app: &Arc<App>, user: &User) -> Resp {
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    forget_old_rooms(&mut map);
    let mut list: Vec<(Instant, Value)> = vec![];
    for (code, room) in map.iter_mut() {
        room.invited.retain(|_, (_, at)| at.elapsed().as_secs() < INVITE_SECONDS);
        let Some((by, at)) = room.invited.get(&user.id) else { continue };
        let Some(it) = db.items.get(&room.item_id).filter(|it| db.can_see_item(user, it)) else { continue };
        let members: Vec<&String> = room.members.values().filter(|(_, seen)| seen.elapsed().as_secs() < 20).map(|(n, _)| n).collect();
        if members.is_empty() { continue; }
        list.push((*at, json!({"code": code, "by": by, "item": room.item_id, "title": it.title, "members": members})));
    }
    list.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    ok(json!({"invites": list.into_iter().map(|(_, v)| v).collect::<Vec<_>>()}))
}

/// Says no to an invitation.
pub fn together_decline(user: &User, code: &str) -> Resp {
    if let Some(room) = rooms().lock().unwrap().get_mut(code) { room.invited.remove(&user.id); }
    ok(json!({"ok": true}))
}

/// Play, pause, seek or another video: {position (ms), paused, item}.
pub fn together_update(app: &Arc<App>, ctx: &Ctx, user: &User, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let Some(room) = map.get_mut(code) else { return fail(404, "This watch-together link has ended") };
    if !room.members.contains_key(&user.id) { return fail(403, "Open the link to join first"); }
    if let Some(iid) = ctx.body.get("item").and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))) {
        if db.items.get(&iid).is_none_or(|it| !db.can_see_item(user, it) || it.file.is_none()) { return fail(404, "Not found"); }
        room.item_id = iid;
    }
    room.moved(ctx.body.get("position").and_then(|v| v.as_f64()), ctx.body.get("paused").and_then(|v| v.as_bool()), user.display_name());
    room.members.insert(user.id, (user.display_name(), Instant::now()));
    ok(room.json(code, &db))
}

pub fn together_leave(user: &User, code: &str) -> Resp {
    let mut map = rooms().lock().unwrap();
    if let Some(room) = map.get_mut(code) {
        room.members.remove(&user.id);
        if room.members.is_empty() { map.remove(code); }
    }
    ok(json!({"ok": true}))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// An app with one movie and a stand-in "ffmpeg" (a shell script) in its settings.
    fn app_with_fake_ffmpeg(name: &str, script: &str) -> (Arc<App>, PathBuf) {
        let root = std::env::temp_dir().join(format!("lichtspiel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ff = root.join("ffmpeg.sh");
        // Hardware checks (a lavfi test picture) just fail; everything else runs the script.
        std::fs::write(&ff, format!("#!/bin/sh\ncase \"$*\" in *lavfi*) exit 1;; esac\n{script}\n")).unwrap();
        std::fs::set_permissions(&ff, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let app = App::open(&root.join("data"));
        {
            let mut db = app.db.lock().unwrap();
            db.settings.ffmpeg = ff.to_string_lossy().to_string();
            let mut i: Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
            i.file = Some(db::MediaFile { path: root.join("x.mkv").to_string_lossy().to_string(), duration_ms: 1000, ..Default::default() });
            db.items.insert(1, i);
        }
        (app, root)
    }

    fn job_ends_within(app: &App, secs: u64) -> bool {
        let start = Instant::now();
        while start.elapsed().as_secs() < secs {
            if app.job.lock().unwrap().is_none() { return true; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    }

    #[test]
    fn one_person_cannot_file_endless_problem_reports() {
        let (app, root) = app_with_fake_ffmpeg("report-flood", "exit 0");
        let user: User = serde_json::from_value(json!({"id": 5, "username": "kid", "admin": false, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
        let ctx = crate::server::Ctx { method: "POST".into(), path: String::new(), params: vec![], body: json!({"kind": "video", "note": "x".repeat(2000)}),
            user: None, host: String::new(), range: None, token: None, remote: None, remote_trusted: true, lan_extra: false, device: String::new() };
        let codes: Vec<u16> = (0..60).map(|_| report_problem(&app, &ctx, &user, 1).status_code().0).collect();
        let stored = app.db.lock().unwrap().reports.len();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(stored, REPORTS_OPEN_MAX, "answers {codes:?}");
        assert_eq!(codes.last(), Some(&429));
    }

    #[test]
    fn watch_together_codes_are_too_long_to_guess() {
        let (app, root) = app_with_fake_ffmpeg("together-code", "exit 0");
        let user: User = serde_json::from_value(json!({"id": 5, "username": "kid", "admin": false, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
        let ctx = crate::server::Ctx { method: "POST".into(), path: String::new(), params: vec![], body: json!({"item": "1"}),
            user: None, host: String::new(), range: None, token: None, remote: None, remote_trusted: true, lan_extra: false, device: String::new() };
        let r = together_create(&app, &ctx, &user);
        let v: Value = serde_json::from_slice(&{ let mut b = vec![]; std::io::Read::read_to_end(&mut r.into_reader(), &mut b).unwrap(); b }).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let code = v["code"].as_str().unwrap_or_default();
        assert!(code.len() >= 16, "the watch-together code {code:?} has less than 64 bits");
    }

    #[test]
    fn optimize_does_not_hang_when_ffmpeg_prints_many_errors() {
        // More than a pipe holds (about 64 KB) on stderr before anything on stdout.
        let (app, root) = app_with_fake_ffmpeg("optimize-chatty", "yes 'broken frame' | head -c 300000 >&2\necho out_time_us=1000");
        optimize(&app, 1, transcode::OPTIMIZE[0].0).unwrap();
        assert!(job_ends_within(&app, 10), "the optimize job hung");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_stops_a_running_optimize() {
        let (app, root) = app_with_fake_ffmpeg("optimize-cancel", "while true; do echo out_time_us=1000; sleep 0.1; done");
        optimize(&app, 1, transcode::OPTIMIZE[0].0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(app.cancel_job());
        assert!(job_ends_within(&app, 10), "Cancel did not stop ffmpeg");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod work_tests {
    use super::*;
    use crate::server::tests::test_app;

    fn item(id: u64, kind: &str, parent: Option<u64>, title: &str) -> Item {
        serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "parent_id": parent, "title": title, "sort_title": title, "index": 1, "added_at": 0, "updated_at": 0})).unwrap()
    }

    /// A library with a movie (1) and a show (2) with a season (3) and two episodes (4, 5), each with a file.
    fn library(app: &App, root: &std::path::Path) {
        let media = root.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let mut db = app.db.lock().unwrap();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Alles", "kind": "movie", "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
        for (id, kind, parent, title) in [(1, "movie", None, "Film"), (2, "show", None, "Serie"), (3, "season", Some(2), "Staffel 1"), (4, "episode", Some(3), "Pilot"), (5, "episode", Some(3), "Zwei")] {
            let mut i = item(id, kind, parent, title);
            if i.kind.playable() {
                let path = media.join(format!("{id}.mkv"));
                std::fs::write(&path, "x".repeat(id as usize * 10)).unwrap();
                i.file = Some(db::MediaFile { path: path.to_string_lossy().to_string(), duration_ms: 1000, ..Default::default() });
            }
            db.items.insert(id, i);
        }
    }

    fn wait_for_job(app: &App) {
        let start = Instant::now();
        while app.job.lock().unwrap().is_some() {
            assert!(start.elapsed().as_secs() < 20, "the job did not end");
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }

    #[test]
    fn optimized_versions_are_listed_biggest_first_and_deleted_with_their_files() {
        let (app, root) = test_app("optimized-list");
        library(&app, &root);
        std::fs::create_dir_all(root.join("optimized")).unwrap();
        for (id, size) in [(1u64, 100u64), (4, 300), (5, 200)] {
            std::fs::write(optimized_path(&app, id), "mp4").unwrap();
            app.db.lock().unwrap().items.get_mut(&id).unwrap().extra.insert("optimized".into(), json!({"quality": "1080p", "size": size, "at": 0}));
        }
        let list = optimized_list(&app);
        let rows: Vec<(u64, &str)> = list["items"].as_array().unwrap().iter().map(|r| (r["id"].as_u64().unwrap(), r["title"].as_str().unwrap())).collect();
        assert_eq!(rows, [(4, "Serie – Pilot"), (5, "Serie – Zwei"), (1, "Film")]);
        assert_eq!(list["items"][0]["quality"], "1080p");
        // The file is offered only while it is there.
        {
            let db = app.db.lock().unwrap();
            assert_eq!(optimized_file(&app, &db.items[&1]), Some(optimized_path(&app, 1)));
            assert_eq!(optimized_file(&app, &db.items[&2]), None, "a show has no optimized version of its own");
        }
        std::fs::remove_file(optimized_path(&app, 1)).unwrap();
        assert_eq!(optimized_file(&app, &app.db.lock().unwrap().items[&1]), None, "a version whose file is gone was offered");
        // Deleting at the show takes both episodes' versions and files.
        assert_eq!(remove_optimized(&app, 2), 2);
        assert!(!optimized_path(&app, 4).exists() && !optimized_path(&app, 5).exists());
        assert_eq!(optimized_list(&app)["items"].as_array().unwrap().len(), 1);
        assert_eq!(remove_all_optimized(&app), 1);
        assert_eq!(optimized_list(&app)["items"], json!([]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn optimizing_refuses_an_unknown_quality_or_title_another_job_and_nothing_to_convert() {
        let (app, root) = test_app("optimize-refused");
        library(&app, &root);
        assert_eq!(optimize(&app, 1, "nope"), Err("Unknown quality".into()));
        let q = transcode::OPTIMIZE[0].0;
        assert_eq!(optimize(&app, 99, q), Err("Not found".into()));
        // A movie split over several files is left out.
        app.db.lock().unwrap().items.get_mut(&1).unwrap().parts.push(db::MediaFile::default());
        assert_eq!(optimize(&app, 1, q), Err("There is no video file to optimize".into()));
        *app.job.lock().unwrap() = Some(("Scanning".into(), 0, 1));
        assert!(optimize(&app, 2, q).unwrap_err().starts_with("Another job"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Writes a short real video (with sound) to `path`; false when there is no ffmpeg here.
    fn real_video(path: &std::path::Path) -> bool {
        Command::new("ffmpeg").args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=10:duration=1",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-f", "matroska"])
            .arg(path).status().is_ok_and(|s| s.success())
    }

    #[test]
    fn optimizing_a_show_keeps_the_versions_ffmpeg_made_and_says_which_failed() {
        let (app, root) = test_app("optimize-run");
        library(&app, &root);
        let path = |id: u64| std::path::PathBuf::from(app.db.lock().unwrap().items[&id].file.as_ref().unwrap().path.clone());
        if !real_video(&path(4)) || !real_video(&path(1)) { return; } // no ffmpeg here
        app.db.lock().unwrap().settings.ffmpeg = "ffmpeg".into();
        // Episode 5 stays a file of text: ffmpeg fails on it.
        assert_eq!(optimize(&app, 2, "mobile"), Ok(2));
        wait_for_job(&app);
        let last = app.meta_progress.lock().unwrap().last.clone();
        assert_eq!((last["title"].as_str(), last["ok"].as_bool()), (Some("Optimize"), Some(false)));
        assert_eq!(last["message"], "Optimized 1 of 2 video(s); the others failed (see the server log)");
        assert!(optimized_path(&app, 4).is_file());
        assert!(!optimized_path(&app, 5).exists() && !optimized_path(&app, 5).with_extension("part.mp4").exists(), "a failed version or its part was left");
        {
            let db = app.db.lock().unwrap();
            let o = &db.items[&4].extra["optimized"];
            assert_eq!(o["quality"], "mobile");
            assert_eq!(o["size"].as_u64(), std::fs::metadata(optimized_path(&app, 4)).ok().map(|m| m.len()));
            assert!(!db.items[&5].extra.contains_key("optimized"));
            assert_eq!(optimized_file(&app, &db.items[&4]), Some(optimized_path(&app, 4)));
        }
        // A movie, all well.
        assert_eq!(optimize(&app, 1, "original"), Ok(1));
        wait_for_job(&app);
        let last = app.meta_progress.lock().unwrap().last.clone();
        assert_eq!((last["ok"].as_bool(), last["message"].as_str()), (Some(true), Some("Optimized 1 video(s)")));
        // An ffmpeg that is not there: nothing is made.
        std::fs::remove_file(optimized_path(&app, 1)).unwrap();
        app.db.lock().unwrap().items.get_mut(&1).unwrap().extra.remove("optimized");
        app.db.lock().unwrap().settings.ffmpeg = root.join("no-ffmpeg").to_string_lossy().to_string();
        assert_eq!(optimize(&app, 1, "tv"), Ok(1));
        wait_for_job(&app);
        assert_eq!(app.meta_progress.lock().unwrap().last["message"], "Optimized 0 of 1 video(s); the others failed (see the server log)");
        assert!(!app.db.lock().unwrap().items[&1].extra.contains_key("optimized"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn analyzing_refuses_an_unknown_title_or_library_another_job_and_files_that_are_gone() {
        let (app, root) = test_app("analyze-refused");
        library(&app, &root);
        assert_eq!(analyze(&app, 99), Err("Not found".into()));
        assert_eq!(analyze_section(&app, 9), Err("No such library".into()));
        assert_eq!(deep_analyze(&app, 99), Err("Not found".into()));
        assert_eq!(deep_analyze_section(&app, 9), Err("No such library".into()));
        {
            let mut db = app.db.lock().unwrap();
            // The movie in the trash, the first episode without a file.
            db.items.get_mut(&1).unwrap().extra.insert(crate::library::scanner::MISSING.into(), json!(0));
            db.items.get_mut(&4).unwrap().file = None;
            db.items.get_mut(&5).unwrap().file = None;
        }
        for r in [analyze(&app, 1), analyze(&app, 2), deep_analyze(&app, 3)] {
            assert_eq!(r, Err("There is no video file to analyze".into()));
        }
        *app.job.lock().unwrap() = Some(("Scanning".into(), 0, 1));
        assert!(analyze_section(&app, 1).unwrap_err().starts_with("Another job"));
        assert!(deep_analyze_section(&app, 1).unwrap_err().starts_with("Another job"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn analyzing_reads_every_video_of_a_show_again_and_says_which_could_not_be_read() {
        let (app, root) = test_app("analyze-run");
        library(&app, &root);
        // No ffprobe at all: each file counts as not read, but its size is taken from the disk.
        app.db.lock().unwrap().settings.ffprobe = root.join("no-ffprobe").to_string_lossy().to_string();
        assert_eq!(analyze(&app, 2), Ok(2), "the show's two episodes");
        wait_for_job(&app);
        let last = app.meta_progress.lock().unwrap().last.clone();
        assert_eq!(last["ok"], false);
        assert_eq!(last["message"], "Analyzed 2 video(s); 2 file(s) could not be read");
        let db = app.db.lock().unwrap();
        assert_eq!(db.items[&4].file.as_ref().unwrap().size, 40);
        assert_eq!(db.items[&5].file.as_ref().unwrap().size, 50);
        assert_eq!(db.items[&4].duration_ms, 1000, "a file not read keeps its length");
        drop(db);
        // A whole library: every video in it.
        assert_eq!(analyze_section(&app, 1), Ok(3));
        wait_for_job(&app);
        assert_eq!(app.meta_progress.lock().unwrap().last["message"], "Analyzed 3 video(s); 3 file(s) could not be read");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn deep_analysis_counts_a_file_it_could_not_read_against_that_file() {
        let (app, root) = test_app("deep-run");
        library(&app, &root);
        app.db.lock().unwrap().settings.ffprobe = root.join("no-ffprobe").to_string_lossy().to_string();
        assert_eq!(deep_analyze(&app, 1), Ok(1));
        wait_for_job(&app);
        let last = app.meta_progress.lock().unwrap().last.clone();
        assert_eq!((last["title"].as_str(), last["ok"].as_bool()), (Some("Deep analysis"), Some(false)));
        assert_eq!(last["message"], "Analyzed 1 video(s); 1 file(s) could not be read");
        assert_eq!(app.db.lock().unwrap().items[&1].file.as_ref().unwrap().deep_errors, 1);
        assert_eq!(deep_read(&app, 1), 1);
        assert_eq!(app.db.lock().unwrap().items[&1].file.as_ref().unwrap().deep_errors, 2);
        assert_eq!(deep_read(&app, 99), 0, "an unknown title has nothing to read");
        let _ = std::fs::remove_dir_all(&root);
    }
}
