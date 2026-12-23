//! Troubleshooting for the owner: optimize the library file, clean up leftovers,
//! download a copy of the library file and a report of how the server is set up.

use crate::api::handlers::serve_file_as;
use crate::server::*;
use serde_json::json;
use std::path::Path;

fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().map(|e| match e.metadata() {
        Ok(m) if m.is_dir() => dir_size(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    }).sum()
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// The library file with its journal files.
fn library_bytes(app: &App) -> u64 {
    let f = app.data_dir.join(crate::data::store::FILE_NAME);
    ["", "-wal", "-shm"].iter().map(|e| file_size(Path::new(&format!("{}{e}", f.display())))).sum()
}

/// Writes what is pending, then compacts the library file.
pub fn optimize(app: &App) -> Resp {
    app.save();
    let before = library_bytes(app);
    let r = app.store.lock().unwrap().optimize();
    match r {
        Ok(()) => ok(json!({"ok": true, "before": before, "after": library_bytes(app)})),
        Err(e) => fail(500, &format!("Could not optimize the library file: {e}")),
    }
}

/// Removes converted leftovers nobody is watching and cache files older than a week.
pub fn cleanup(app: &App) -> Resp {
    let before = dir_size(&app.transcode_dir()) + dir_size(&app.data_dir.join("cache"));
    let idle = app.hls.lock().unwrap().is_empty() && app.progressive.lock().unwrap().is_empty();
    if idle {
        if let Ok(rd) = std::fs::read_dir(app.transcode_dir()) {
            // Only the session folders this server makes (32 hex letters): the folder may be shared with other things.
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() && name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
                    let _ = std::fs::remove_dir_all(&p);
                }
            }
        }
    }
    let week = std::time::Duration::from_secs(7 * 86400);
    fn old_files(dir: &Path, week: std::time::Duration) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                // Preview pictures made ahead of time and intro prints stay while their title does (see below).
                if !p.ends_with("cache/frames") && !p.ends_with("cache/intro") { old_files(&p, week); }
                continue;
            }
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > week);
            if old { let _ = std::fs::remove_file(&p); }
        }
    }
    old_files(&app.data_dir.join("cache"), week);
    // Optimized copies, downloaded details and preview pictures of titles no longer in the library
    // (metadata/people is shared by everyone and never matches a number).
    let gone = |name: &str| name.parse::<u64>().is_ok_and(|n| !app.db.lock().unwrap().items.contains_key(&n));
    // An empty library (one that could not be read) never empties these folders.
    let dirs = if app.db.lock().unwrap().items.is_empty() { vec![] } else { vec!["optimized", "metadata", "cache/frames"] };
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(app.data_dir.join(dir)) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let number = match dir { "optimized" => name.strip_suffix(".mp4"), "cache/frames" => name.split_once('-').map(|p| p.0), _ => Some(name.as_str()) };
            if !number.is_some_and(gone) { continue; }
            let p = e.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
    if !app.db.lock().unwrap().items.is_empty() {
        if let Ok(rd) = std::fs::read_dir(app.data_dir.join(THEME_DIR)) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.strip_suffix(".m4a").is_some_and(|n| n.parse::<u64>().is_ok() && !gone(n)) { let _ = std::fs::remove_file(e.path()); }
            }
        }
    }
    let after = dir_size(&app.transcode_dir()) + dir_size(&app.data_dir.join("cache"));
    ok(json!({"ok": true, "freed": before.saturating_sub(after), "transcodes_kept": !idle}))
}

/// A consistent copy of the library file, sent as a download.
pub fn database(app: &App) -> Resp {
    app.save();
    let dir = app.data_dir.join("cache").join("export");
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() { return fail(500, "Could not make the export folder"); }
    let path = dir.join("library.db");
    if let Err(e) = app.store.lock().unwrap().copy_to(&path) { return fail(500, &format!("Could not copy the library file: {e}")); }
    serve_file_as(&path, "application/octet-stream", None, Some("lichtspiel-library.db"))
}

/// A text report: version, system, settings (keys left out), libraries, tools and plugin messages.
pub fn report(app: &App) -> Resp {
    let mut out = String::new();
    let mut line = |s: String| { out.push_str(&s); out.push('\n'); };
    line(format!("{} {}", APP_NAME, VERSION));
    line(format!("system: {} {}", std::env::consts::OS, std::env::consts::ARCH));
    line(format!("data folder: {}", app.data_dir.display()));
    line(format!("library file: {} bytes; cache: {} bytes; transcode: {} bytes", library_bytes(app), dir_size(&app.data_dir.join("cache")), dir_size(&app.transcode_dir())));
    line(format!("running since: {} (unix seconds)", app.started_at));
    {
        let db = app.db.lock().unwrap();
        line(format!("users: {}, libraries: {}, items: {}", db.users.len(), db.sections.len(), db.items.len()));
        for s in &db.sections { line(format!("  library {} \"{}\" ({:?}): {}", s.id, s.name, s.kind, s.paths.join("; "))); }
        let mut st = serde_json::to_value(&db.settings).unwrap_or_default();
        if let Some(o) = st.as_object_mut() {
            for (k, v) in o.iter_mut() { if ["key", "token", "password", "secret"].iter().any(|w| k.contains(w)) && v.as_str().is_some_and(|s| !s.is_empty()) { *v = json!("(set)"); } }
        }
        line(format!("settings: {}", serde_json::to_string_pretty(&st).unwrap_or_default()));
        line(format!("transcoder: {}", crate::playback::transcode::detect(&db.settings)));
    }
    {
        let pl = app.plugins.lock().unwrap();
        for e in &pl.errors { line(format!("plugin error: {e}")); }
        for e in pl.log.iter() { line(format!("plugin log: {e}")); }
    }
    let mut h = base_headers();
    h.push(header("Content-Type", "text/plain; charset=utf-8"));
    h.push(header("Content-Disposition", &crate::api::handlers::attachment("lichtspiel-report.txt")));
    let n = out.len();
    tiny_http::Response::new(tiny_http::StatusCode(200), h, Box::new(std::io::Cursor::new(out.into_bytes())) as Box<dyn std::io::Read + Send>, Some(n), None)
}

/// Is the local hour inside the window (it may wrap past midnight; equal hours = always)?
pub fn in_window(now_unix: u64, offset_min: i64, start: u32, end: u32) -> bool {
    let hour = (((now_unix as i64 + offset_min * 60) / 3600).rem_euclid(24)) as u32;
    if start == end { return true; }
    if start < end { hour >= start && hour < end } else { hour >= start || hour < end }
}

/// Saves a copy of the library file into the backup folder and keeps the newest few.
pub fn backup(app: &App) -> Result<String, String> {
    app.save();
    let (dir, keep) = {
        let db = app.db.lock().unwrap();
        let d = db.settings.backup_dir.trim();
        (if d.is_empty() { app.data_dir.join("backups") } else { std::path::PathBuf::from(d) }, db.settings.backups_keep.max(1) as usize)
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = format!("library-{}.db", crate::data::db::now());
    let path = dir.join(&name);
    app.store.lock().unwrap().copy_to(&path)?;
    let mut old: Vec<_> = std::fs::read_dir(&dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("library-") && n.ends_with(".db")).collect()).unwrap_or_default();
    old.sort();
    while old.len() > keep { let _ = std::fs::remove_file(dir.join(old.remove(0))); }
    Ok(path.display().to_string())
}

/// The backups in the backup folder, newest first: (file name, bytes, modified as unix seconds).
pub fn backups(app: &App) -> Vec<(String, u64, u64)> {
    let dir = backup_dir(app);
    let mut v: Vec<(String, u64, u64)> = std::fs::read_dir(&dir).map(|rd| rd.flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        if !(n.starts_with("library-") && n.ends_with(".db")) { return None; }
        let m = e.metadata().ok()?;
        let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        Some((n, m.len(), t))
    }).collect()).unwrap_or_default();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

fn backup_dir(app: &App) -> std::path::PathBuf {
    let db = app.db.lock().unwrap();
    let d = db.settings.backup_dir.trim();
    if d.is_empty() { app.data_dir.join("backups") } else { std::path::PathBuf::from(d) }
}

/// Puts a backup in place of the current library: everything (libraries, users, settings, watch
/// history) goes back to how it was then. The current state is backed up first.
pub fn restore(app: &App, name: &str) -> Result<(), String> {
    if !(name.starts_with("library-") && name.ends_with(".db")) || name.contains(['/', '\\']) { return Err("That is not a backup file".into()); }
    let src = backup_dir(app).join(name);
    if !src.is_file() { return Err("That backup does not exist any more".into()); }
    let _no_sync = crate::connect::plexsync::hold_for_restore()?;
    // Read from a copy: opening a file can write next to it.
    let tmp = app.data_dir.join("restore-check.db");
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(&src, &tmp).map_err(|e| e.to_string())?;
    let loaded = (|| {
        let mut st = crate::data::store::Store::open(&tmp)?;
        st.load()?.ok_or_else(|| "That backup file holds no library".to_string())
    })();
    for ext in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(app.data_dir.join(format!("restore-check.db{ext}"))); }
    let mut loaded = loaded?;
    backup(app)?;
    loaded.items.mark_all();
    loaded.views.mark_all();
    {
        let mut st = app.store.lock().unwrap();
        let mut db = app.db.lock().unwrap();
        // The live key keeps tickets already handed out working; numbers handed out since the
        // backup still name files on disk (pictures, seek-bar stills), so they are never reused.
        loaded.ticket_key = std::mem::take(&mut db.ticket_key);
        loaded.next_id = loaded.next_id.max(db.next_id);
        // The same updates as at start: the old default name and the default playlists.
        loaded.after_load();
        loaded.upgrade();
        *db = loaded;
        st.forget_written();
        st.forget_unreadable();
    }
    // Plex sync keys what both sides agreed on by item number; the next sync merges like a first one.
    let _ = std::fs::remove_file(app.data_dir.join("plex-sync-state.json"));
    app.save();
    elog!("restored the library from {name}");
    Ok(())
}

/// The integrated loudness (LUFS) from the summary ffmpeg's ebur128 filter prints at the end.
pub fn parse_loudness(log: &str) -> Option<f64> {
    log.lines().rev().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix("I:")?;
        rest.trim().strip_suffix("LUFS")?.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > -120.0)
    })
}

/// Measures the loudness of the first audio track (the first 20 minutes are enough).
pub fn measure_loudness(ffmpeg: &str, path: &str) -> Result<f64, String> {
    use std::process::{Command, Stdio};
    let out = Command::new(ffmpeg)
        .args(["-nostdin", "-hide_banner", "-t", "1200", "-i"]).arg(path)
        .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-af", "ebur128", "-f", "null", "-"])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
        .output().map_err(|e| format!("ffmpeg could not be started: {e}"))?;
    parse_loudness(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| "no loudness in the output of ffmpeg".to_string())
}

/// Measures up to `max` videos added since `since` that have not been measured yet; returns how many were done.
pub fn analyze_loudness(app: &App, max: usize, since: u64) -> usize {
    let ffmpeg = app.settings().ffmpeg;
    let todo: Vec<(u64, String)> = {
        let db = app.db.lock().unwrap();
        db.items.values()
            .filter(|i| i.added_at >= since && i.kind.playable() && !i.extra.contains_key("loudness_lufs") && !i.extra.contains_key("loudness_failed"))
            .filter_map(|i| i.file.as_ref().filter(|f| i.parts.is_empty() && std::path::Path::new(&f.path).is_file()).map(|f| (i.id, f.path.clone())))
            .take(max).collect()
    };
    for (id, path) in &todo {
        let r = measure_loudness(&ffmpeg, path);
        let mut db = app.db.lock().unwrap();
        if let Some(it) = db.items.get_mut(id) {
            match r {
                Ok(v) => { it.extra.insert("loudness_lufs".into(), json!((v * 10.0).round() / 10.0)); }
                Err(_) => { it.extra.insert("loudness_failed".into(), json!(crate::data::db::now())); }
            }
        }
    }
    if !todo.is_empty() { app.save(); }
    todo.len()
}

/// Deep analysis of up to `max` videos that need it, the latest changed first
/// (a new or changed file, or one from an older analysis). Returns how many were done.
pub fn deep_analysis(app: &App, max: usize) -> usize {
    let mut todo: Vec<(u64, u64)> = {
        let db = app.db.lock().unwrap();
        db.items.values()
            .filter(|i| i.kind.playable() && i.kind != crate::data::db::ItemKind::Track && i.file_of().is_none() && !i.extra.contains_key(crate::library::scanner::MISSING))
            .filter(|i| i.all_files().iter().any(|f| !crate::playback::deep::is_current(f) && f.deep_errors <= crate::data::db::CREDITS_MAX_ERRORS && Path::new(&f.path).is_file()))
            .map(|i| (i.updated_at, i.id)).collect()
    };
    todo.sort_by_key(|t| std::cmp::Reverse(*t));
    todo.truncate(max);
    for (_, id) in &todo { crate::api::actions::deep_read(app, *id); }
    if !todo.is_empty() { app.save(); }
    todo.len()
}

/// Makes the seek-bar pictures (one every 10 s) and the chapter pictures of single-file videos ahead
/// of time, so they show at once; of videos added since `since`. Returns how many videos were done.
pub fn make_thumbnails(app: &App, max: usize, since: u64) -> usize {
    let (ffmpeg, ffprobe) = { let s = app.settings(); (s.ffmpeg, s.ffprobe) };
    let dir = app.data_dir.join("cache").join("frames");
    let _ = std::fs::create_dir_all(&dir);
    let todo: Vec<(u64, String)> = {
        let db = app.db.lock().unwrap();
        db.items.values()
            .filter(|i| i.added_at >= since && i.kind.playable() && i.kind != crate::data::db::ItemKind::Track && !i.extra.contains_key("thumbnails_done"))
            .filter_map(|i| i.file.as_ref().filter(|f| i.parts.is_empty() && Path::new(&f.path).is_file()).map(|f| (i.id, f.path.clone())))
            .take(max).collect()
    };
    for (id, path) in &todo {
        let tmp = format!("tmp{id}-");
        let args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i", path, "-an", "-sn", "-dn", "-vf", "fps=1/10,scale=240:-2", "-q:v", "6"]
            .iter().map(|x| x.to_string()).chain(std::iter::once(dir.join(format!("{tmp}%05d.jpg")).to_string_lossy().to_string())).collect();
        let ok = std::process::Command::new(&ffmpeg).args(&args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        // The n-th picture (counting from 1) is the one at (n-1)*10 seconds.
        for n in 1..100000u64 {
            let from = dir.join(format!("{tmp}{n:05}.jpg"));
            if !from.exists() { break; }
            let to = dir.join(format!("{id}-{}.jpg", (n - 1) * 10));
            if to.exists() { let _ = std::fs::remove_file(&from); } else { let _ = std::fs::rename(&from, &to); }
        }
        for (s, e, _) in crate::library::scanner::read_chapters(&ffprobe, path).unwrap_or_default() {
            let at = crate::api::handlers::chapter_picture_at(s, e);
            crate::api::handlers::make_frame(&ffmpeg, path, at as f64, &dir.join(format!("{id}-{at}.jpg")));
        }
        let mut db = app.db.lock().unwrap();
        if let Some(it) = db.items.get_mut(id) { it.extra.insert("thumbnails_done".into(), json!(if ok { crate::data::db::now() } else { 0 })); }
    }
    if !todo.is_empty() { app.save(); }
    todo.len()
}

/// Where theme music cut from show intros is kept: data/themes/{show}.m4a.
pub const THEME_DIR: &str = "themes";

/// The episode whose intro becomes a show's theme music: the first one (specials last) with an
/// intro of 10 s to 3 min. → (episode id, its file, intro start ms, intro end ms)
pub fn intro_theme_source(db: &crate::data::db::Db, show: u64) -> Option<(u64, String, u64, u64)> {
    theme_source_in(db, &crate::server::Index::build(db), show)
}

/// `intro_theme_source` with an index of the library built once (`db.leaves` searches the whole
/// library for every show and season: for all shows at once that held the library for seconds).
fn theme_source_in(db: &crate::data::db::Db, ix: &crate::server::Index, show: u64) -> Option<(u64, String, u64, u64)> {
    let mut eps: Vec<&crate::data::db::Item> = ix.leaves(db, show).iter().filter_map(|id| db.items.get(id)).collect();
    let season = |e: &crate::data::db::Item| e.parent_id.and_then(|p| db.items.get(&p)).and_then(|s| s.index).unwrap_or(0);
    eps.sort_by_key(|e| (season(e) == 0, season(e), e.index.unwrap_or(0)));
    eps.into_iter().find_map(|e| {
        let (s, end) = db.intro_marker(e)?;
        let f = e.file.as_ref().filter(|_| e.parts.is_empty())?;
        (10_000..=180_000).contains(&(end - s)).then(|| (e.id, f.path.clone(), s, end))
    })
}

/// ffmpeg: the sound from `start_ms` to `end_ms` as stereo AAC in MP4, faded in and out.
pub fn intro_theme_args(src: &str, start_ms: u64, end_ms: u64, out: &str) -> Vec<String> {
    let len = end_ms.saturating_sub(start_ms) as f64 / 1000.0;
    let fade = (len / 4.0).min(2.0);
    let fades = format!("afade=t=in:d=0.5,afade=t=out:st={:.3}:d={fade:.3}", len - fade);
    ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{:.3}", start_ms as f64 / 1000.0), "-i", src,
        "-t", &format!("{len:.3}"), "-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-af", &fades, "-c:a", "aac", "-b:a", "160k", "-f", "mp4", out]
        .iter().map(|x| x.to_string()).collect()
}

type ThemeTodo = (u64, String, (u64, String, u64, u64));

/// The shows whose theme music is still to be cut, or was cut from an intro that has changed since
/// (extra.intro_theme = "episode:start:end"): (show, that key, its source).
fn intro_themes_todo(db: &crate::data::db::Db, max: usize) -> Vec<ThemeTodo> {
    let ix = crate::server::Index::build(db);
    db.items.values()
        .filter(|i| i.kind == crate::data::db::ItemKind::Show && !i.extra.contains_key(crate::library::scanner::MISSING))
        .filter_map(|i| {
            let src = theme_source_in(db, &ix, i.id)?;
            let key = format!("{}:{}:{}", src.0, src.2, src.3);
            (i.extra.get("intro_theme").and_then(|v| v.as_str()) != Some(key.as_str()) && Path::new(&src.1).is_file()).then_some((i.id, key, src))
        })
        .take(max).collect()
}

/// Cuts one show's theme music into data/themes/{show}.m4a and notes the intro it came from (also
/// when it failed, so it is not tried again and again). Does not save the library.
fn cut_intro_theme(app: &App, (show, key, (_, path, start, end)): &ThemeTodo) -> bool {
    let dir = app.data_dir.join(THEME_DIR);
    let _ = std::fs::create_dir_all(&dir);
    let (out, tmp) = (dir.join(format!("{show}.m4a")), dir.join(format!("{show}.part")));
    let ran = std::process::Command::new(app.settings().ffmpeg).args(intro_theme_args(path, *start, *end, &tmp.to_string_lossy()))
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    let ok = ran && file_size(&tmp) > 1000 && { let _ = std::fs::remove_file(&out); std::fs::rename(&tmp, &out).is_ok() };
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        elog!("theme music: could not cut the intro of {path}");
    }
    let mut db = app.db.lock().unwrap();
    if let Some(it) = db.items.get_mut(show) { it.extra.insert("intro_theme".into(), json!(key)); }
    ok
}

/// Cuts the theme music of up to `max` shows from an episode's intro. A show is done again only when
/// the intro it was cut from changes. Returns how many were tried.
pub fn make_intro_themes(app: &App, max: usize) -> usize {
    let todo = intro_themes_todo(&app.db.lock().unwrap(), max);
    if todo.is_empty() { return 0; }
    for t in &todo { cut_intro_theme(app, t); }
    app.save();
    todo.len()
}

static THEMES_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// "Cut theme music now": every show still waiting for its theme music, in the background, outside the
/// maintenance window. → how many shows are waiting (0 = nothing to do, nothing started).
pub fn start_intro_themes(app: &std::sync::Arc<App>) -> Result<usize, String> {
    use std::sync::atomic::Ordering::SeqCst;
    if !app.settings().theme_from_intros { return Err("Switch on “Theme music from show intros” under Settings → Scheduled tasks first".into()); }
    let waiting = intro_themes_todo(&app.db.lock().unwrap(), usize::MAX).len();
    if waiting == 0 { return Ok(0); }
    if THEMES_RUNNING.swap(true, SeqCst) { return Err("Theme music is being cut already".into()); }
    let a = app.clone();
    std::thread::spawn(move || {
        let (mut tried, mut made) = (0, 0);
        loop {
            let todo = intro_themes_todo(&a.db.lock().unwrap(), 5);
            if todo.is_empty() { break; }
            for t in &todo { tried += 1; if cut_intro_theme(&a, t) { made += 1; } }
            a.save();
        }
        THEMES_RUNNING.store(false, SeqCst);
        let mut p = a.meta_progress.lock().unwrap();
        p.done += 1;
        p.last = json!({"id": null, "title": "Theme music", "ok": made == tried, "message": format!("Theme music cut for {made} of {tried} shows"), "at": crate::data::db::now()});
    });
    Ok(waiting)
}

/// Cuts one show's theme music now, again also when it was cut before (e.g. one that sounds wrong).
pub fn cut_show_theme(app: &App, show: u64) -> Result<(), String> {
    if !app.settings().theme_from_intros { return Err("Switch on “Theme music from show intros” under Settings → Scheduled tasks first".into()); }
    let todo = {
        let db = app.db.lock().unwrap();
        if db.items.get(&show).map(|i| i.kind) != Some(crate::data::db::ItemKind::Show) { return Err("Only shows get theme music from an intro".into()); }
        let Some(src) = intro_theme_source(&db, show) else { return Err("No episode of this show has a found intro of 10 seconds to 3 minutes".into()) };
        if !Path::new(&src.1).is_file() { return Err(format!("The episode's file is not there: {}", src.1)); }
        (show, format!("{}:{}:{}", src.0, src.2, src.3), src)
    };
    let ok = cut_intro_theme(app, &todo);
    app.save();
    if ok { Ok(()) } else { Err("ffmpeg could not cut the intro (see the log)".into()) }
}

/// Side subtitle files already listened to are kept in extra.subsync_checked (path -> when).
const SUBS_CHECKED: &str = "subsync_checked";
/// One synchronization at a time: each reads a video's whole sound.
static SUBS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn subs_waiting(it: &crate::data::db::Item) -> bool {
    it.kind.playable() && it.kind != crate::data::db::ItemKind::Track && it.parts.is_empty() && !it.extra.contains_key(crate::library::scanner::MISSING)
        && it.file.as_ref().is_some_and(|f| f.streams.iter().any(|s| s.kind == "audio")
            && f.external_subtitles.iter().any(|p| it.extra.get(SUBS_CHECKED).and_then(|c| c.get(p)).is_none()))
}

/// Listens to the sound of a video once and synchronizes its subtitle files that were not checked
/// yet. A file only moves when the result is certain and more than a moment off, and never when its
/// timing was set before (by hand or by "Synchronize with the sound"). Returns how many were moved.
pub fn sync_item_subtitles(app: &std::sync::Arc<App>, id: u64) -> usize {
    let _one = SUBS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (f, todo) = {
        let db = app.db.lock().unwrap();
        let Some(it) = db.items.get(&id).filter(|i| subs_waiting(i)) else { return 0 };
        let f = it.file.clone().unwrap();
        let timed = |i: usize| it.extra.get("subsync").and_then(|s| s.get(format!("x{i}"))).is_some();
        let todo: Vec<(String, bool)> = f.external_subtitles.iter().enumerate()
            .filter(|(_, p)| it.extra.get(SUBS_CHECKED).and_then(|c| c.get(p.as_str())).is_none())
            .map(|(i, p)| (p.clone(), timed(i))).collect();
        (f, todo)
    };
    let speech = if todo.iter().all(|t| t.1) { Err(String::new()) } else {
        crate::library::subsync::loudness_curve(&app.settings().ffmpeg, &f.path).map(|c| crate::library::subsync::speech_signal(&c))
    };
    if let Err(e) = &speech { if !e.is_empty() { elog!("subtitles: could not listen to {}: {e}", f.path); } }
    let mut found: Vec<(String, Option<crate::library::subsync::Timing>)> = vec![];
    for (p, timed) in todo {
        let t = match (&speech, timed) {
            (Ok(sp), false) => {
                let n = f.external_subtitles.iter().position(|x| *x == p).map(|i| format!("x{i}")).unwrap_or_default();
                crate::api::handlers::subtitle_vtt(app, &f, &n).ok()
                    .map(|v| crate::library::subsync::cues(&String::from_utf8_lossy(&v)))
                    .filter(|c| c.len() >= 20)
                    .and_then(|c| crate::library::subsync::find_timing(&c, sp))
                    .map(|(t, _)| t).filter(|t| crate::library::subsync::worth_moving(*t))
            }
            _ => None,
        };
        found.push((p, t));
    }
    // The files may have been renumbered meanwhile: each timing goes to its file's number now.
    let mut moved = 0;
    {
        let mut db = app.db.lock().unwrap();
        let Some(it) = db.items.get_mut(&id) else { return 0 };
        let now_list = it.file.as_ref().map(|f| f.external_subtitles.clone()).unwrap_or_default();
        for (p, t) in found {
            if let (Some(t), Some(i)) = (t, now_list.iter().position(|x| *x == p)) {
                let sync = it.extra.entry("subsync").or_insert_with(|| json!({}));
                if let Some(o) = sync.as_object_mut().filter(|o| !o.contains_key(&format!("x{i}"))) {
                    o.insert(format!("x{i}"), t.to_json());
                    moved += 1;
                    elog!("subtitles: moved {p} by {:.1} s{} to fit the speech", t.offset_ms as f64 / 1000.0, if (t.scale - 1.0).abs() > 1e-9 { " and stretched it" } else { "" });
                }
            }
            let checked = it.extra.entry(SUBS_CHECKED).or_insert_with(|| json!({}));
            if let Some(o) = checked.as_object_mut() { o.insert(p, json!(crate::data::db::now())); }
        }
    }
    app.save();
    moved
}

/// Loudness, preview pictures and subtitle timing, a few videos at a time. In the maintenance window (`new_only`
/// off) all that wait, unless set to "never"; outside it, where set to "when media is added", the videos added in
/// the last two days. Returns how many videos were done.
pub fn analyze_media(app: &std::sync::Arc<App>, new_only: bool) -> usize {
    // One round at a time, so the window and a new video do not read the same file twice.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let s = app.settings();
    let since = if new_only { crate::data::db::now().saturating_sub(2 * 86400) } else { 0 };
    let on = |when: &str| if new_only { when == "asap" } else { when != "never" };
    let mut n = 0;
    if on(&s.loudness_behaviour) { n += analyze_loudness(app, 5, since); }
    if on(&s.thumbnails_behaviour) { n += make_thumbnails(app, 2, since); }
    if on(&s.subtitle_sync_behaviour) { n += sync_new_subtitles(app, 1, since); }
    n
}

/// Synchronizes the subtitle files of up to `max` videos added since `since` that have unchecked ones. Returns how many videos were done.
pub fn sync_new_subtitles(app: &std::sync::Arc<App>, max: usize, since: u64) -> usize {
    let todo: Vec<u64> = app.db.lock().unwrap().items.values().filter(|i| i.added_at >= since && subs_waiting(i)).map(|i| i.id).take(max).collect();
    for id in &todo { sync_item_subtitles(app, *id); }
    todo.len()
}

/// Runs once a minute: starts the tasks that are due, but only inside the maintenance window.
pub fn tick(app: &std::sync::Arc<App>) {
    let (s, now) = (app.settings(), crate::data::db::now());
    if !in_window(now, s.utc_offset_minutes, s.maintenance_start_hour, s.maintenance_end_hour) { return; }
    let due = |key: &str, days: u64| now.saturating_sub(s.maintenance_last.get(key).copied().unwrap_or(0)) >= days * 86400 - 3600;
    let mut ran: Vec<&str> = vec![];
    if s.backup_enabled && due("backup", 3) {
        match backup(app) { Ok(_) => {} Err(e) => elog!("backup: {e}") }
        ran.push("backup");
    }
    if s.optimize_weekly && due("optimize", 7) { let _ = optimize(app); ran.push("optimize"); }
    if s.cleanup_weekly && due("cleanup", 7) { let _ = cleanup(app); ran.push("cleanup"); }
    if s.refresh_metadata && due("refresh", s.refresh_metadata_days.max(1) as u64) {
        let ids: Vec<u64> = app.db.lock().unwrap().sections.iter().map(|x| x.id).collect();
        for id in ids { app.scan_in_background(id); }
        ran.push("refresh");
    }
    // Credits and intro markers "as a scheduled task": once a day, after the details. One that could not
    // start (another job is running) is tried again the next minute.
    // (Not while details are being fetched, nor after the owner stopped an automatic run.)
    let details_idle = app.meta_queue.lock().unwrap().is_empty() && app.meta_busy.lock().unwrap().is_empty() && !app.auto_paused.load(std::sync::atomic::Ordering::SeqCst);
    // The online details again, a few at a time (details_refresh_list): once a night.
    if details_idle && s.refresh_details && s.metadata_enabled && due("details", 1) {
        let ids = crate::server::details_refresh_list(&app.db.lock().unwrap(), now);
        let mut q = app.meta_queue.lock().unwrap();
        for id in ids { q.push_back((id, true)); }
        ran.push("details");
    }
    if details_idle && s.credits_markers_behaviour == "scheduled" && due("credits", 1) {
        let todo = app.credits_pending();
        if todo.is_empty() || app.detect_credits(todo, false, false).is_ok() { ran.push("credits"); }
    }
    if details_idle && s.intro_markers_behaviour == "scheduled" && due("intros", 1) {
        let todo = app.intros_pending();
        if todo.is_empty() || app.detect_intros(todo, false, false).is_ok() { ran.push("intros"); }
    }
    analyze_media(app, false);
    if s.deep_analysis { deep_analysis(app, 1); }
    if s.theme_from_intros { make_intro_themes(app, 3); }
    if !ran.is_empty() {
        { let mut db = app.db.lock().unwrap(); for k in ran { db.settings.maintenance_last.insert(k.to_string(), now); } }
        app.save();
    }
}

#[cfg(test)]
mod tests {
    use super::{in_window, parse_loudness};
    #[test]
    fn the_support_report_hides_secrets() {
        let root = std::env::temp_dir().join(format!("lichtspiel-report-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = crate::server::App::open(&root.join("data"));
        { let mut db = app.db.lock().unwrap(); db.settings.relay_secret = "relay-s3cret".into(); db.settings.tmdb_api_key = "tmdb-s3cret".into(); db.settings.omdb_api_key = "omdb-s3cret".into(); }
        let mut text = String::new();
        std::io::Read::read_to_string(&mut super::report(&app).into_reader(), &mut text).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(text.contains("\"relay_secret\": \"(set)\""), "{text}");
        assert!(!text.contains("s3cret"), "a secret is in the support report");
    }
    #[test]
    fn an_old_backup_keeps_its_sign_ins_as_hashes() {
        let root = std::env::temp_dir().join(format!("lichtspiel-restore-token-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = crate::server::App::open(&root.join("data"));
        // A backup made by an older version, which kept the token as it was given out.
        app.db.lock().unwrap().tokens.push(crate::data::db::Token { token: "a".repeat(40), user_id: 1, created_at: 0, device: String::new(), last_used: 0, last_device: String::new(), last_ip: String::new() });
        // ...and had no key for picture and video tickets.
        let key = std::mem::take(&mut app.db.lock().unwrap().ticket_key);
        let name = std::path::Path::new(&super::backup(&app).unwrap()).file_name().unwrap().to_string_lossy().to_string();
        app.db.lock().unwrap().ticket_key = key.clone();
        let (t, _) = crate::accounts::auth::ticket(&key, 1, "p", None, crate::data::db::now());
        super::restore(&app, &name).unwrap();
        let (token, live_key) = { let db = app.db.lock().unwrap(); (db.tokens[0].token.clone(), db.ticket_key.clone()) };
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(token, crate::accounts::auth::token_hash(&"a".repeat(40)));
        assert!(crate::accounts::auth::read_ticket(&live_key, &t, crate::data::db::now()).is_some(), "a ticket handed out before the restore stopped working");
    }
    #[test]
    fn restore_never_hands_out_an_item_number_again_and_forgets_the_plex_sync_state() {
        let root = std::env::temp_dir().join(format!("lichtspiel-restore-ids-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = crate::server::App::open(&root.join("data"));
        let name = std::path::Path::new(&super::backup(&app).unwrap()).file_name().unwrap().to_string_lossy().to_string();
        let after = { let mut db = app.db.lock().unwrap(); for _ in 0..5 { db.new_id(); } db.next_id };
        std::fs::write(app.data_dir.join("plex-sync-state.json"), "{}").unwrap();
        super::restore(&app, &name).unwrap();
        let next = app.db.lock().unwrap().next_id;
        let state_left = app.data_dir.join("plex-sync-state.json").exists();
        let _ = std::fs::remove_dir_all(&root);
        assert!(next >= after, "item numbers {next}..{after} would be handed out twice");
        assert!(!state_left, "the plex sync state of the newer library was kept");
    }
    #[test]
    fn a_restored_old_backup_gets_the_new_server_name_and_the_default_playlists() {
        let root = std::env::temp_dir().join(format!("lichtspiel-restore-after-load-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = crate::server::App::open(&root.join("data"));
        // A backup from an older version: the old default name and no default playlists yet.
        let defaults = {
            let mut db = app.db.lock().unwrap();
            db.settings.server_name = "Media Server".into();
            let n = db.playlists.len();
            db.playlists.clear();
            n
        };
        let name = std::path::Path::new(&super::backup(&app).unwrap()).file_name().unwrap().to_string_lossy().to_string();
        super::restore(&app, &name).unwrap();
        let (server_name, playlists) = { let db = app.db.lock().unwrap(); (db.settings.server_name.clone(), db.playlists.len()) };
        let _ = std::fs::remove_dir_all(&root);
        assert!(defaults > 0, "a new library has no default playlists to compare with");
        assert_eq!(server_name, crate::server::APP_NAME);
        assert_eq!(playlists, defaults, "the default playlists were not made after the restore");
    }
    #[test]
    fn restore_drops_rows_the_live_file_could_not_read() {
        let root = std::env::temp_dir().join(format!("lichtspiel-restore-unreadable-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let app = crate::server::App::open(&data);
        let name = std::path::Path::new(&super::backup(&app).unwrap()).file_name().unwrap().to_string_lossy().to_string();
        let it: crate::data::db::Item = serde_json::from_value(serde_json::json!({"id": 77, "section_id": 1, "kind": "movie", "title": "Later", "sort_title": "later", "added_at": 0, "updated_at": 0})).unwrap();
        app.db.lock().unwrap().items.insert(77, it);
        app.save();
        drop(app);
        // As a newer version might have written it: this one can't read item 77.
        let file = data.join(crate::data::store::FILE_NAME);
        rusqlite::Connection::open(&file).unwrap().execute_batch("update items set data = '{\"kind\": \"from-the-future\"}' where id = 77").unwrap();
        let app = crate::server::App::open(&data);
        super::restore(&app, &name).unwrap();
        let n: i64 = rusqlite::Connection::open(&file).unwrap().query_row("select count(*) from items where id = 77", [], |r| r.get(0)).unwrap();
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(n, 0, "a row of the replaced library survived the restore");
    }
    #[test]
    fn cleanup_only_removes_our_own_conversion_folders() {
        let root = std::env::temp_dir().join(format!("lichtspiel-cleanup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let shared = root.join("shared-temp");
        let ours = shared.join(crate::data::db::random_hex(16));
        std::fs::create_dir_all(&ours).unwrap();
        std::fs::write(ours.join("seg0.ts"), b"x").unwrap();
        std::fs::create_dir_all(shared.join("photos")).unwrap();
        std::fs::write(shared.join("notes.txt"), b"keep me").unwrap();
        let app = crate::server::App::open(&root.join("data"));
        app.db.lock().unwrap().settings.transcode_dir = shared.to_string_lossy().to_string();
        let _ = super::cleanup(&app);
        assert!(!ours.exists());
        assert!(shared.join("notes.txt").exists() && shared.join("photos").exists(), "clean-up deleted files it did not make");
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn loudness_of_a_real_file() {
        let dir = std::env::temp_dir().join("lichtspiel-loudness-test");
        let _ = std::fs::create_dir_all(&dir);
        let mk = |name: &str, db: &str| {
            let f = dir.join(name);
            let ok = std::process::Command::new("ffmpeg").args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=6", "-af", &format!("volume={db}dB")]).arg(&f).status().map(|s| s.success()).unwrap_or(false);
            ok.then(|| super::measure_loudness("ffmpeg", &f.to_string_lossy()))
        };
        let (Some(quiet), Some(loud)) = (mk("quiet.wav", "-20"), mk("loud.wav", "-6")) else { return }; // no ffmpeg here
        let (q, l) = (quiet.unwrap(), loud.unwrap());
        assert!((l - q - 14.0).abs() < 1.0, "quiet {q}, loud {l}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn loudness_is_read_from_the_summary() {
        let log = "[Parsed_ebur128_0 @ 0x1] Summary:

  Integrated loudness:
    I:         -23.4 LUFS
    Threshold: -33.4 LUFS

  Loudness range:
    LRA:         5.2 LU
";
        assert_eq!(parse_loudness(log), Some(-23.4));
        assert_eq!(parse_loudness("nothing"), None);
    }
    #[test]
    fn window_follows_local_hours() {
        // 03:00 UTC with +60 min offset = 04:00 local
        assert!(in_window(3 * 3600, 60, 2, 5));
        assert!(!in_window(6 * 3600, 0, 2, 5));
        // wraps past midnight: 22:00-04:00
        assert!(in_window(23 * 3600, 0, 22, 4) && in_window(3 * 3600, 0, 22, 4) && !in_window(12 * 3600, 0, 22, 4));
        assert!(in_window(12 * 3600, 0, 0, 0));
    }
}

#[cfg(test)]
mod thumb_tests {
    #[test]
    fn chapter_picture_is_taken_after_the_start() {
        assert_eq!(crate::api::handlers::chapter_picture_at(0, 4000), 2);
        assert_eq!(crate::api::handlers::chapter_picture_at(60000, 600000), 63);
    }
}

#[cfg(test)]
mod cleanup_tests {
    use std::path::Path;
    fn age(p: &Path) { std::fs::File::options().write(true).open(p).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 86400)).unwrap(); }
    #[test]
    fn cleanup_removes_what_titles_no_longer_in_the_library_left_behind() {
        let (app, root) = crate::server::tests::test_app("cleanup-gone");
        let it: crate::data::db::Item = serde_json::from_value(serde_json::json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
        app.db.lock().unwrap().items.insert(1, it);
        let d = &app.data_dir;
        for f in ["optimized/1.mp4", "optimized/99.mp4", "metadata/1/poster.jpg", "metadata/99/poster.jpg", "metadata/people/ab/photo.jpg"] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let _ = super::cleanup(&app);
        let left = |f: &str| d.join(f).exists();
        let r = (left("optimized/1.mp4"), left("metadata/1/poster.jpg"), left("metadata/people/ab/photo.jpg"), left("optimized/99.mp4"), left("metadata/99"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(r, (true, true, true, false, false), "(kept 1.mp4, metadata/1, people; left 99.mp4, metadata/99)");
    }
    #[test]
    fn cleanup_keeps_old_preview_pictures_and_intro_prints_of_titles_still_there() {
        let (app, root) = crate::server::tests::test_app("cleanup-frames");
        let it: crate::data::db::Item = serde_json::from_value(serde_json::json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
        app.db.lock().unwrap().items.insert(1, it);
        let c = app.data_dir.join("cache");
        for f in ["frames/1-10.jpg", "frames/99-10.jpg", "intro/abc.print", "thumbs/1.jpg"] {
            std::fs::create_dir_all(c.join(f).parent().unwrap()).unwrap();
            std::fs::write(c.join(f), b"x").unwrap();
            age(&c.join(f));
        }
        let _ = super::cleanup(&app);
        let left = |f: &str| c.join(f).exists();
        let r = (left("frames/1-10.jpg"), left("intro/abc.print"), left("frames/99-10.jpg"), left("thumbs/1.jpg"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(r, (true, true, false, false), "(kept frames of 1, intro print; removed frames of 99, old thumb)");
    }
}

#[cfg(test)]
mod schedule_tests {
    /// An app whose maintenance window is always open, with one movie waiting for credits detection.
    fn app(name: &str, last_run: Option<u64>) -> (std::sync::Arc<crate::server::App>, std::path::PathBuf) {
        let (app, root) = crate::server::tests::test_app(name);
        let mut db = app.db.lock().unwrap();
        let mut it: crate::data::db::Item = serde_json::from_value(serde_json::json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
        it.file = Some(crate::data::db::MediaFile { path: root.join("none.mkv").to_string_lossy().to_string(), ..Default::default() });
        db.items.insert(1, it);
        let s = &mut db.settings;
        (s.credits_markers_behaviour, s.maintenance_start_hour, s.maintenance_end_hour) = ("scheduled".into(), 0, 0);
        (s.backup_enabled, s.optimize_weekly, s.cleanup_weekly, s.refresh_metadata) = (false, false, false, false);
        if let Some(t) = last_run { s.maintenance_last.insert("credits".into(), t); }
        drop(db);
        (app, root)
    }
    #[test]
    fn scheduled_credits_detection_runs_in_the_window_once_a_day_across_restarts() {
        let (a, root) = app("sched-credits", None);
        super::tick(&a);
        let ran = a.settings().maintenance_last.get("credits").copied();
        let _ = std::fs::remove_dir_all(&root);
        assert!(ran.is_some_and(|t| t + 60 >= crate::data::db::now()), "the scheduled credits detection did not run in the window");
        // It ran 2 hours ago, before a restart: not again today.
        let earlier = crate::data::db::now() - 7200;
        let (b, root) = app("sched-credits-restart", Some(earlier));
        super::tick(&b);
        let (last, job) = (b.settings().maintenance_last.get("credits").copied(), b.job.lock().unwrap().clone());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(last, Some(earlier));
        assert!(job.is_none(), "it ran again after a restart: {job:?}");
    }
}

#[cfg(test)]
mod intro_theme_tests {
    use serde_json::json;

    /// A show with specials and a first season; `clip` is the file every episode plays.
    fn app(name: &str, clip: &str) -> (std::sync::Arc<crate::server::App>, std::path::PathBuf) {
        let (app, root) = crate::server::tests::test_app(name);
        let mut db = app.db.lock().unwrap();
        let item = |id: u64, kind: &str, parent: Option<u64>, index: u32, intro: Option<[u64; 2]>| {
            let mut it: crate::data::db::Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": "x", "sort_title": "x",
                "added_at": 0, "updated_at": 0, "parent_id": parent, "index": index})).unwrap();
            if kind == "episode" { it.file = Some(crate::data::db::MediaFile { path: clip.to_string(), ..Default::default() }); }
            if let Some(m) = intro { it.extra.insert("intro_ms".into(), json!(m)); }
            it
        };
        for it in [item(10, "show", None, 0, None), item(11, "season", Some(10), 1, None), item(12, "season", Some(10), 0, None),
            item(13, "episode", Some(12), 1, Some([0, 30_000])), item(14, "episode", Some(11), 1, Some([1000, 5000])),
            item(15, "episode", Some(11), 2, Some([1000, 13_000]))] {
            db.items.insert(it.id, it);
        }
        drop(db);
        (app, root)
    }

    #[test]
    fn the_first_regular_episode_with_an_intro_long_enough_is_cut() {
        let (a, root) = app("intro-theme-pick", "none.mkv");
        let src = super::intro_theme_source(&a.db.lock().unwrap(), 10);
        let _ = std::fs::remove_dir_all(&root);
        // 14's intro is only 4 s; 13 is a special.
        assert_eq!(src, Some((15, "none.mkv".to_string(), 1000, 13_000)));
        let args = super::intro_theme_args("in.mkv", 1000, 13_000, "out.part").join(" ");
        assert!(args.contains("-ss 1.000 -i in.mkv -t 12.000") && args.contains("afade=t=out:st=10.000:d=2.000"), "{args}");
    }

    /// Needs ffmpeg on the PATH; skipped without it.
    #[test]
    fn a_show_gets_its_theme_once_and_again_only_when_the_intro_changes() {
        let dir = std::env::temp_dir().join(format!("lichtspiel-intro-theme-clip-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let clip = dir.join("ep.mkv");
        let made = std::process::Command::new("ffmpeg").args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=15", "-c:a", "aac"])
            .arg(&clip).status().is_ok_and(|s| s.success());
        if !made { let _ = std::fs::remove_dir_all(&dir); eprintln!("ffmpeg not found, skipped"); return; }
        let (a, root) = app("intro-theme-cut", &clip.to_string_lossy());
        let first = super::make_intro_themes(&a, 3);
        let out = a.data_dir.join(super::THEME_DIR).join("10.m4a");
        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        let again = super::make_intro_themes(&a, 3);
        a.db.lock().unwrap().items.get_mut(&15).unwrap().extra.insert("intro_ms".into(), json!([2000, 14_000]));
        let changed = super::make_intro_themes(&a, 3);
        let _ = std::fs::remove_file(&out);
        let forced = super::cut_show_theme(&a, 10);
        let remade = out.is_file();
        let key =a.db.lock().unwrap().items[&10].extra["intro_theme"].clone();
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((first, again, changed), (1, 0, 1));
        assert_eq!(forced, Ok(()));
        assert!(remade, "cutting one show on demand did not make its file again");
        assert!(size > 1000, "no theme file was made ({size} bytes)");
        assert_eq!(key, json!("15:2000:14000"));
    }

    /// Asked once a minute in the maintenance window, under the library lock: with many shows it must
    /// go through the library once, not once per show and season (that held every request up for seconds).
    #[test]
    fn looking_for_shows_without_theme_music_is_quick_in_a_big_library() {
        let (a, root) = app("intro-theme-big", "none.mkv");
        let mut db = a.db.lock().unwrap();
        let mut id = 1000;
        for _ in 0..400 {
            let show = id;
            db.items.insert(show, serde_json::from_value(json!({"id": show, "section_id": 1, "kind": "show", "title": "s", "sort_title": "s", "added_at": 0, "updated_at": 0})).unwrap());
            id += 1;
            for s in 1..=4u32 {
                let season = id;
                db.items.insert(season, serde_json::from_value(json!({"id": season, "section_id": 1, "kind": "season", "title": "s", "sort_title": "s", "added_at": 0, "updated_at": 0, "parent_id": show, "index": s})).unwrap());
                id += 1;
                for e in 1..=10u32 {
                    let mut ep: crate::data::db::Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "episode", "title": "e", "sort_title": "e", "added_at": 0, "updated_at": 0, "parent_id": season, "index": e})).unwrap();
                    ep.file = Some(crate::data::db::MediaFile { path: "none.mkv".into(), ..Default::default() });
                    ep.extra.insert("intro_ms".into(), json!([1000, 31_000]));
                    db.items.insert(id, ep);
                    id += 1;
                }
            }
        }
        let start = std::time::Instant::now();
        let todo = super::intro_themes_todo(&db, usize::MAX);
        let took = start.elapsed();
        // The source of the first big show is still found the same way.
        let src = super::intro_theme_source(&db, 1000);
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
        assert!(todo.is_empty(), "no episode file is there, so nothing can be cut");
        assert_eq!(src, Some((1002, "none.mkv".to_string(), 1000, 31_000)));
        assert!(took < std::time::Duration::from_millis(500), "looking took {took:?}");
    }

    #[test]
    fn one_show_is_cut_on_demand_also_when_it_was_cut_before() {
        let (a, root) = app("intro-theme-one", "none.mkv");
        let not_show = super::cut_show_theme(&a, 15);
        let no_file = super::cut_show_theme(&a, 10);
        a.db.lock().unwrap().items.values_mut().filter(|i| i.id > 12).for_each(|i| { i.extra.remove("intro_ms"); });
        let no_intro = super::cut_show_theme(&a, 10);
        a.db.lock().unwrap().settings.theme_from_intros = false;
        let off = super::cut_show_theme(&a, 10);
        let _ = std::fs::remove_dir_all(&root);
        assert!(not_show.unwrap_err().contains("Only shows"));
        assert!(no_file.unwrap_err().contains("not there"));
        assert!(no_intro.unwrap_err().contains("found intro"));
        assert!(off.unwrap_err().contains("Switch on"));
    }

    /// "Cut theme music now" on an episode that is no video: tried once in the background, the failure
    /// noted (not tried again), nothing kept.
    #[test]
    fn theme_music_cut_in_the_background_says_how_many_failed() {
        let dir = std::env::temp_dir().join(format!("lichtspiel-intro-theme-bad-clip-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let clip = dir.join("ep.mkv");
        std::fs::write(&clip, "not a video").unwrap();
        let (a, root) = app("intro-theme-bad", &clip.to_string_lossy());
        a.db.lock().unwrap().settings.theme_from_intros = true;
        let waiting = super::start_intro_themes(&a);
        let start = std::time::Instant::now();
        let last = loop {
            let p = a.meta_progress.lock().unwrap().last.clone();
            if p["title"] == "Theme music" || start.elapsed().as_secs() > 20 { break p; }
            std::thread::sleep(std::time::Duration::from_millis(30));
        };
        let key = a.db.lock().unwrap().items[&10].extra.get("intro_theme").cloned();
        let left = std::fs::read_dir(a.data_dir.join(super::THEME_DIR)).map(|d| d.count()).unwrap_or(0);
        let again = super::start_intro_themes(&a);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(waiting, Ok(1));
        assert_eq!((last["ok"].as_bool(), last["message"].as_str()), (Some(false), Some("Theme music cut for 0 of 1 shows")));
        assert_eq!(key, Some(json!("15:1000:13000")), "a failed cut was not noted");
        assert_eq!(left, 0, "a part of a failed cut was left");
        assert_eq!(again, Ok(0), "a failed show waits for its intro to change");
    }
}

#[cfg(test)]
mod tick_tests {
    use crate::data::db::now;
    use serde_json::json;
    use std::sync::atomic::Ordering;
    const DAY: u64 = 86400;

    /// An app with every scheduled task switched off and the window open (or, with `closed`, shut for
    /// the next hours), and one matched movie whose details are long due again.
    fn app(name: &str, closed: bool) -> (std::sync::Arc<crate::server::App>, std::path::PathBuf) {
        let (app, root) = crate::server::tests::test_app(name);
        let mut db = app.db.lock().unwrap();
        let it: crate::data::db::Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "year": 1999,
            "added_at": 0, "updated_at": 0, "extra": {"metadata_source": "tmdb", "matched_at": 0, "originally_available": "1999-03-31"}})).unwrap();
        db.items.insert(1, it);
        let s = &mut db.settings;
        s.utc_offset_minutes = 0;
        let hour = ((now() / 3600) % 24) as u32;
        (s.maintenance_start_hour, s.maintenance_end_hour) = if closed { ((hour + 2) % 24, (hour + 3) % 24) } else { (0, 0) };
        (s.backup_enabled, s.optimize_weekly, s.cleanup_weekly, s.refresh_metadata, s.refresh_details) = (false, false, false, false, false);
        (s.deep_analysis, s.theme_from_intros) = (false, false);
        for b in [&mut s.loudness_behaviour, &mut s.thumbnails_behaviour, &mut s.subtitle_sync_behaviour] { *b = "never".into(); }
        (s.credits_markers_behaviour, s.intro_markers_behaviour) = ("never".into(), "never".into());
        s.maintenance_last.clear();
        drop(db);
        (app, root)
    }
    fn last(app: &crate::server::App, k: &str) -> Option<u64> {
        app.settings().maintenance_last.get(k).copied()
    }
    fn backups(root: &std::path::Path) -> usize {
        std::fs::read_dir(root.join("backups")).map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("library-")).count()).unwrap_or(0)
    }

    #[test]
    fn the_libraries_are_read_again_as_often_as_set() {
        let (a, root) = app("tick-refresh", false);
        let ago = now() - 5 * DAY;
        let ran = |days: u32| {
            {
                let mut db = a.db.lock().unwrap();
                (db.settings.refresh_metadata, db.settings.refresh_metadata_days) = (true, days);
                db.settings.maintenance_last.insert("refresh".into(), ago);
            }
            super::tick(&a);
            last(&a, "refresh") != Some(ago)
        };
        let got = (ran(3), ran(7), ran(1));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got, (true, false, true));
    }

    #[test]
    fn nothing_runs_outside_the_maintenance_window() {
        let (a, root) = app("tick-closed", true);
        {
            let mut db = a.db.lock().unwrap();
            let s = &mut db.settings;
            (s.backup_enabled, s.cleanup_weekly, s.refresh_details, s.metadata_enabled) = (true, true, true, true);
        }
        super::tick(&a);
        let got = (last(&a, "backup"), last(&a, "cleanup"), last(&a, "details"), a.meta_queue.lock().unwrap().len(), backups(&root));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got, (None, None, None, 0, 0));
    }

    #[test]
    fn a_backup_every_three_days_and_a_weekly_cleanup_each_with_an_hour_to_spare_and_kept_across_a_restart() {
        let (a, root) = app("tick-due", false);
        let t = now();
        {
            let mut db = a.db.lock().unwrap();
            let s = &mut db.settings;
            (s.backup_enabled, s.optimize_weekly, s.cleanup_weekly) = (true, true, true);
            // A backup made a little less than three days ago (at a slightly later hour): due tonight.
            s.maintenance_last.insert("backup".into(), t - 3 * DAY + 1800);
            // Optimized six days ago: not yet. The cleanup never ran: due.
            s.maintenance_last.insert("optimize".into(), t - 6 * DAY);
        }
        super::tick(&a);
        let made = backups(&root);
        let (backup, optimize, cleanup) = (last(&a, "backup"), last(&a, "optimize"), last(&a, "cleanup"));
        // A minute later nothing is due again.
        super::tick(&a);
        let again = backups(&root);
        drop(a);
        // What ran is on disk, so a restart does not run it again.
        let saved = crate::server::App::open(&root).settings().maintenance_last.get("backup").copied();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(made, 1, "the backup was due");
        assert!(backup.is_some_and(|b| b >= t));
        assert_eq!(optimize, Some(t - 6 * DAY), "optimize is weekly");
        assert!(cleanup.is_some_and(|c| c >= t));
        assert_eq!(again, 1, "a second backup in the same night");
        assert_eq!(saved, backup);
    }

    #[test]
    fn a_backup_two_days_old_waits_and_one_switched_off_never_runs() {
        let (a, root) = app("tick-not-due", false);
        let t = now();
        {
            let mut db = a.db.lock().unwrap();
            db.settings.backup_enabled = true;
            db.settings.maintenance_last.insert("backup".into(), t - 2 * DAY);
        }
        super::tick(&a);
        let waited = last(&a, "backup");
        {
            let mut db = a.db.lock().unwrap();
            db.settings.backup_enabled = false;
            db.settings.maintenance_last.clear();
        }
        super::tick(&a);
        let off = last(&a, "backup");
        let made = backups(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((waited, off, made), (Some(t - 2 * DAY), None, 0));
    }

    #[test]
    fn the_nightly_details_refresh_queues_what_is_due_once_a_night_and_only_when_nothing_waits() {
        let (a, root) = app("tick-details", false);
        {
            let mut db = a.db.lock().unwrap();
            (db.settings.refresh_details, db.settings.metadata_enabled) = (true, true);
        }
        // Details still being fetched: the refresh waits for them.
        a.meta_queue.lock().unwrap().push_back((7, false));
        super::tick(&a);
        let busy: (Option<u64>, Vec<(u64, bool)>) = (last(&a, "details"), a.meta_queue.lock().unwrap().iter().copied().collect());
        a.meta_queue.lock().unwrap().clear();
        // Idle: the due title goes in line, fetched anew (force).
        super::tick(&a);
        let queued: Vec<(u64, bool)> = a.meta_queue.lock().unwrap().iter().copied().collect();
        let ran = last(&a, "details");
        a.meta_queue.lock().unwrap().clear();
        super::tick(&a);
        let twice = a.meta_queue.lock().unwrap().len();
        // Online details switched off: no refresh either.
        {
            let mut db = a.db.lock().unwrap();
            db.settings.metadata_enabled = false;
            db.settings.maintenance_last.clear();
        }
        super::tick(&a);
        let off = (last(&a, "details"), a.meta_queue.lock().unwrap().len());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(busy, (None, vec![(7, false)]));
        assert_eq!(queued, vec![(1, true)]);
        assert!(ran.is_some());
        assert_eq!(twice, 0, "queued again in the same night");
        assert_eq!(off, (None, 0));
    }

    #[test]
    fn scheduled_credits_and_intros_wait_after_the_owner_stopped_an_automatic_run() {
        let (a, root) = app("tick-paused", false);
        {
            let mut db = a.db.lock().unwrap();
            (db.settings.credits_markers_behaviour, db.settings.intro_markers_behaviour) = ("scheduled".into(), "scheduled".into());
        }
        a.auto_paused.store(true, Ordering::SeqCst);
        super::tick(&a);
        let paused = (last(&a, "credits"), last(&a, "intros"));
        a.auto_paused.store(false, Ordering::SeqCst);
        // Nothing waiting for either: counted as done for the day.
        super::tick(&a);
        let ran = (last(&a, "credits").is_some(), last(&a, "intros").is_some());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(paused, (None, None));
        assert_eq!(ran, (true, true));
    }
}

/// Optimizing, the copy of the library file, the backups, and the night's tasks with and without ffmpeg.
#[cfg(test)]
mod troubleshooting_tests {
    use super::*;
    use std::io::Read;

    fn body(r: Resp) -> (u16, Option<String>, Vec<u8>) {
        let code = r.status_code().0;
        let name = r.headers().iter().find(|h| h.field.equiv("Content-Disposition")).map(|h| h.value.to_string());
        let mut b = vec![];
        let _ = r.into_reader().read_to_end(&mut b);
        (code, name, b)
    }

    /// One movie whose file is there, in a library folder.
    fn app_with_movie(name: &str, file: &[u8]) -> (std::sync::Arc<App>, std::path::PathBuf, std::path::PathBuf) {
        let (app, root) = crate::server::tests::test_app(name);
        let movies = root.join("movies");
        std::fs::create_dir_all(&movies).unwrap();
        let path = movies.join("heat.mp4");
        std::fs::write(&path, file).unwrap();
        let mut it: crate::data::db::Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat", "added_at": 0, "updated_at": 0})).unwrap();
        it.file = Some(crate::data::db::MediaFile { path: path.to_string_lossy().to_string(), ..Default::default() });
        app.db.lock().unwrap().items.insert(1, it);
        app.save();
        (app, root, path)
    }

    #[test]
    fn the_library_file_is_optimized_and_copied_for_download() {
        let (app, root, _) = app_with_movie("maint-optimize", b"x");
        let (code, _, b) = body(optimize(&app));
        let r: serde_json::Value = serde_json::from_slice(&b).unwrap();
        let (dl, name, file) = body(database(&app));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((code, &r["ok"]), (200, &json!(true)));
        assert!(r["before"].as_u64().unwrap() > 0 && r["after"].as_u64().unwrap() > 0, "{r}");
        assert_eq!(dl, 200);
        assert!(name.unwrap_or_default().contains("lichtspiel-library.db"));
        assert!(file.starts_with(b"SQLite format 3"), "not a copy of the library file");
    }

    /// Backups go into the folder set (or data/backups), the newest kept as many as asked, listed newest first.
    /// A restore refuses a name that is not a backup, one that is gone and a file that holds no library.
    #[test]
    fn backups_are_kept_listed_and_only_real_ones_restored() {
        let (app, root, _) = app_with_movie("maint-backups", b"x");
        let dir = root.join("elsewhere");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.backup_dir = dir.to_string_lossy().to_string();
            db.settings.backups_keep = 2;
        }
        // Three backups a second apart each (their names are the time).
        let mut names = vec![];
        for n in 0..3 {
            if n > 0 { std::thread::sleep(std::time::Duration::from_millis(1100)); }
            names.push(backup(&app).unwrap());
        }
        let listed = backups(&app);
        std::fs::write(dir.join("library-1.db"), b"not a library").unwrap();
        let refused = ["../library-1.db", "notes.txt", "library-9.db", "library-1.db"].map(|n| restore(&app, n).unwrap_err());
        let _ = std::fs::remove_dir_all(&root);
        assert!(names.iter().all(|n| n.starts_with(&dir.to_string_lossy().to_string())), "{names:?}");
        assert_eq!(listed.len(), 2, "only the newest two are kept: {listed:?}");
        assert!(listed[0].0 > listed[1].0 && listed.iter().all(|b| b.1 > 0 && b.2 > 0));
        assert_eq!(refused[..3], ["That is not a backup file".to_string(), "That is not a backup file".into(), "That backup does not exist any more".into()]);
        assert!(!refused[3].is_empty());
    }

    /// Without a working ffmpeg: a video whose loudness or pictures could not be made is noted, so it is not
    /// tried every night; one without its file is left out. Subtitles whose timing was set before are not
    /// listened to, only noted as checked.
    #[test]
    fn the_nights_tasks_note_what_could_not_be_done() {
        let (app, root, path) = app_with_movie("maint-no-ffmpeg", b"x");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.ffmpeg = root.join("no-ffmpeg").to_string_lossy().to_string();
            db.settings.ffprobe = root.join("no-ffprobe").to_string_lossy().to_string();
            let mut gone: crate::data::db::Item = serde_json::from_value(json!({"id": 2, "section_id": 1, "kind": "movie", "title": "Gone", "sort_title": "Gone", "added_at": 0, "updated_at": 0})).unwrap();
            gone.file = Some(crate::data::db::MediaFile { path: root.join("gone.mp4").to_string_lossy().to_string(), ..Default::default() });
            db.items.insert(2, gone);
            let f = db.items.get_mut(&1).unwrap().file.as_mut().unwrap();
            f.streams = vec![serde_json::from_value(json!({"kind": "audio", "index": 0, "codec": "aac"})).unwrap()];
            f.external_subtitles = vec![path.with_extension("de.srt").to_string_lossy().to_string()];
            db.items.get_mut(&1).unwrap().extra.insert("subsync".into(), json!({"x0": {"offset_ms": 500}}));
        }
        let loud = (analyze_loudness(&app, 5, 0), analyze_loudness(&app, 5, 0));
        let thumbs = (make_thumbnails(&app, 5, 0), make_thumbnails(&app, 5, 0));
        let subs = (sync_new_subtitles(&app, 5, 0), sync_new_subtitles(&app, 5, 0));
        let deep = deep_analysis(&app, 5);
        let it = app.db.lock().unwrap().items[&1].clone();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(loud, (1, 0));
        assert!(it.extra["loudness_failed"].as_u64().unwrap() > 0);
        assert_eq!(thumbs, (1, 0));
        assert_eq!(it.extra["thumbnails_done"], json!(0));
        assert_eq!(subs, (1, 0));
        assert!(it.extra["subsync_checked"].get(path.with_extension("de.srt").to_string_lossy().as_ref()).is_some());
        assert_eq!(it.extra["subsync"], json!({"x0": {"offset_ms": 500}}), "a timing set before stays");
        assert!(deep <= 1);
    }

    /// "Never", "as a scheduled task" and "when media is added": new videos right away, the others in the window.
    #[test]
    fn new_videos_are_analyzed_right_away_only_when_chosen_and_old_ones_in_the_window() {
        let (app, root, _) = app_with_movie("maint-when", b"x");
        let set = |when: &str, added: u64| {
            let mut db = app.db.lock().unwrap();
            db.settings.ffmpeg = root.join("no-ffmpeg").to_string_lossy().to_string();
            db.settings.loudness_behaviour = when.into();
            (db.settings.thumbnails_behaviour, db.settings.subtitle_sync_behaviour) = ("never".into(), "never".into());
            let it = db.items.get_mut(&1).unwrap();
            it.added_at = added;
            it.extra.remove("loudness_failed");
        };
        let t = crate::data::db::now();
        let mut got = vec![];
        for (when, added) in [("never", t), ("scheduled", t), ("asap", t), ("asap", t - 30 * 86400)] {
            set(when, added);
            let new = analyze_media(&app, true);
            set(when, added);
            got.push((new, analyze_media(&app, false)));
        }
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got, [(0, 0), (0, 1), (1, 1), (0, 1)]);
    }

    /// Theme music on demand: refused while it is switched off, nothing to do without a show waiting.
    #[test]
    fn theme_music_on_demand_needs_the_switch_and_a_show_waiting() {
        let (app, root, _) = app_with_movie("maint-themes", b"x");
        app.db.lock().unwrap().settings.theme_from_intros = false;
        let off = start_intro_themes(&app);
        app.db.lock().unwrap().settings.theme_from_intros = true;
        let none = start_intro_themes(&app);
        let _ = std::fs::remove_dir_all(&root);
        assert!(off.unwrap_err().starts_with("Switch on"));
        assert_eq!(none, Ok(0));
    }

    /// With ffmpeg on this computer: a picture every ten seconds for the seek bar, named by its time, and the
    /// loudness of the sound. Skipped without it.
    #[test]
    fn seek_bar_pictures_and_loudness_with_ffmpeg() {
        let dir = std::env::temp_dir().join(format!("lichtspiel-maint-frames-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let clip = dir.join("clip.mp4");
        let made = std::process::Command::new("ffmpeg").args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=5", "-f", "lavfi", "-i", "sine",
            "-t", "21", "-c:v", "libx264", "-c:a", "aac", "-shortest"]).arg(&clip).status().is_ok_and(|s| s.success());
        if !made { let _ = std::fs::remove_dir_all(&dir); eprintln!("ffmpeg not found, skipped"); return; }
        let (app, root, _) = app_with_movie("maint-frames", &std::fs::read(&clip).unwrap());
        {
            let mut db = app.db.lock().unwrap();
            (db.settings.ffmpeg, db.settings.ffprobe) = ("ffmpeg".into(), "ffprobe".into());
        }
        let done = make_thumbnails(&app, 2, 0);
        let frames: Vec<String> = {
            let mut v: Vec<String> = std::fs::read_dir(app.data_dir.join("cache/frames")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            v.sort();
            v
        };
        let measured = analyze_loudness(&app, 2, 0);
        let it = app.db.lock().unwrap().items[&1].clone();
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(done, 1);
        // (How many ffmpeg's fps filter makes near the end varies with its version.)
        assert_eq!(frames[..2], ["1-0.jpg".to_string(), "1-10.jpg".into()], "{frames:?}");
        assert!(frames.iter().all(|f| f.starts_with("1-") && !f.contains("tmp")), "{frames:?}");
        assert!(it.extra["thumbnails_done"].as_u64().unwrap() > 0);
        assert_eq!(measured, 1);
        assert!(it.extra["loudness_lufs"].as_f64().is_some_and(|l| l < 0.0), "{:?}", it.extra.get("loudness_lufs"));
    }
}
