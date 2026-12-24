//! What runs in the background while the server is up: watching folders, details, plugins, daily jobs.

use super::*;

/// Splits a season into the episodes that take the old server's intro marker (`known`) and those to listen to.
/// Returns (known, listen, how many of the first in `listen` are known episodes only there to compare with).
pub fn split_known<E: Clone>(eps: Vec<E>, known: impl Fn(&E) -> bool) -> (Vec<E>, Vec<E>, usize) {
    let (known, mut listen): (Vec<E>, Vec<E>) = eps.into_iter().partition(|e| known(e));
    // A single new episode has nothing to be compared with but the known ones (their markers stay).
    if listen.len() != 1 || known.is_empty() {
        return (known, listen, 0);
    }
    let skip = known.len();
    listen.splice(0..0, known.iter().cloned());
    (known, listen, skip)
}


/// Movies and shows without details go back in line at start: the line is lost on a restart, and a title
/// missed recently is skipped by match_online until a week has passed (or the matcher learned more, MATCH_VERSION).
pub fn details_retry_list(db: &Db) -> Vec<u64> {
    db.items.values()
        .filter(|i| (matches!(i.kind, ItemKind::Movie | ItemKind::Show) || music_lookup_on(db, i)) && !i.extra.contains_key("metadata_source"))
        .filter(|i| i.extra.get("unmatched_by_hand").and_then(|v| v.as_bool()) != Some(true))
        // (The same test as `recent` in match_online: those would only be turned away.)
        .filter(|i| !(i.extra.get("metadata_status").and_then(|v| v.as_str()) == Some("unmatched")
            && i.extra.get("match_version").and_then(|v| v.as_u64()) == Some(MATCH_VERSION)
            && i.extra.get("metadata_checked_at").and_then(|v| v.as_u64()).is_some_and(|t| now().saturating_sub(t) < 7 * 86400)))
        .map(|i| i.id).collect()
}


/// When downloading a title's details last failed (unix seconds, in `extra`).
pub const DETAILS_TRIED: &str = "details_tried_at";

/// Matched movies and shows whose online details are due again (Settings → Scheduled tasks): new ones
/// (out in the last year, or a show still running) after a week, all others after 90 days, at most 200 (all
/// three as set). The longest waiting come first; one that failed counts from its last try, so titles that
/// never work do not take the places of the others every night. Titles taken apart from their match by hand
/// are left alone.
pub fn details_refresh_list(db: &Db, t: u64) -> Vec<u64> {
    let s = &db.settings;
    let year_ago = t.saturating_sub(365 * 86400);
    let this_year = 1970 + (t / 31_557_600) as u32;
    let mut due: Vec<(u64, u64)> = db.items.values()
        .filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Show) && i.extra.contains_key("metadata_source"))
        .filter(|i| i.extra.get("unmatched_by_hand").and_then(|v| v.as_bool()) != Some(true) && i.version_of().is_none() && !i.is_extra())
        .filter_map(|i| {
            let at = i.extra.get("matched_at").and_then(|v| v.as_u64()).unwrap_or(0);
            let out = i.extra.get("originally_available").and_then(|v| v.as_str()).and_then(crate::library::query::date_to_unix).map(|s| s as u64);
            let new = out.map_or(i.year.is_some_and(|y| y + 1 >= this_year), |o| o >= year_ago)
                || (i.kind == ItemKind::Show && i.extra.get("show_status").and_then(|v| v.as_str()).is_some_and(|s| s != "Ended" && s != "Canceled"));
            let every = if new { s.refresh_details_new_days } else { s.refresh_details_old_days } as u64 * 86400;
            let tried = i.extra.get(DETAILS_TRIED).and_then(|v| v.as_u64()).unwrap_or(0);
            (t.saturating_sub(at) >= every).then_some((at.max(tried), i.id))
        }).collect();
    due.sort();
    due.into_iter().take(s.refresh_details_max as usize).map(|(_, id)| id).collect()
}

/// Matched movies and shows whose poster could not be downloaded: tried again after 1 hour, then 4, 16 and
/// 64 hours and from then on once a week. Titles matched before failures were counted are asked for once when
/// they have no poster; whether there is one online is known from then on.
pub fn poster_retry_list(db: &Db) -> Vec<u64> {
    if !db.settings.meta_artwork { return vec![]; }
    let num = |i: &Item, k: &str| i.extra.get(k).and_then(|v| v.as_u64());
    db.items.values()
        .filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Show) && i.extra.contains_key("metadata_source"))
        .filter(|i| !i.locked.iter().any(|l| l == "poster"))
        .filter(|i| match num(i, "poster_tries") {
            None => i.poster.is_none(),
            Some(0) => false,
            Some(n) => {
                let wait = (3600u64 << (2 * (n - 1)).min(20)).min(7 * 86400);
                now().saturating_sub(num(i, "matched_at").unwrap_or(0)) >= wait
            }
        })
        .map(|i| i.id).collect()
}


pub fn start_background(app: &Arc<App>) {
    // Dashboard samples: processor, memory, bytes sent, streams.
    let a = app.clone();
    std::thread::spawn(move || {
        let mut last_t = crate::admin::stats::times();
        let stats_file = a.data_dir.join("stats.json");
        a.stats.load(&stats_file);
        let mut last_bytes = a.stats.bytes_out.load(std::sync::atomic::Ordering::Relaxed);
        let mut last_remote = a.stats.bytes_remote.load(std::sync::atomic::Ordering::Relaxed);
        let mut taken: u64 = 0;
        let mut last_user: HashMap<u64, u64> = HashMap::new();
        let mut last_at = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(crate::admin::stats::SAMPLE_SECONDS));
            let secs = last_at.elapsed().as_secs_f64().max(0.001);
            last_at = Instant::now();
            let t = crate::admin::stats::times();
            let cpu = match (last_t, t) { (Some(x), Some(y)) => crate::admin::stats::cpu_between(x, y), _ => None };
            last_t = t;
            let mem = crate::admin::stats::memory();
            let bytes = a.stats.bytes_out.load(std::sync::atomic::Ordering::Relaxed);
            let out_bps = (bytes.saturating_sub(last_bytes) as f64 / secs) as u64;
            last_bytes = bytes;
            let remote = a.stats.bytes_remote.load(std::sync::atomic::Ordering::Relaxed);
            let out_remote_bps = ((remote.saturating_sub(last_remote) as f64 / secs) as u64).min(out_bps);
            last_remote = remote;
            let mut per_user = HashMap::new();
            for (uid, c) in a.stats.user_bytes.lock().unwrap().iter() {
                let b = c.load(std::sync::atomic::Ordering::Relaxed);
                let before = last_user.insert(*uid, b).unwrap_or(b);
                per_user.insert(*uid, (b.saturating_sub(before) as f64 / secs) as u64);
            }
            *a.stats.user_bps.lock().unwrap() = per_user;
            a.stats.push(crate::admin::stats::Sample {
                at: now(),
                cpu: cpu.map(|c| c.0),
                cpu_server: cpu.map(|c| c.1),
                mem_used: mem.as_ref().map(|m| m.used),
                mem_total: mem.as_ref().map(|m| m.total),
                mem_server: mem.as_ref().map(|m| m.process).filter(|p| *p > 0),
                out_bps,
                out_remote_bps,
                streams: a.stream_count(),
                transcodes: a.active_transcodes(),
            });
            // The minute and hour averages go to disk every five minutes.
            taken += 1;
            if taken % (300 / crate::admin::stats::SAMPLE_SECONDS) == 0 {
                a.stats.save(&stats_file);
            }
        }
    });
    // Stop idle HLS transcodes and clean their folders.
    let a = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        end_idle_streams(&a);
    });
    // Online details for new movies and shows.
    let a = app.clone();
    for _ in 0..3 { let a = a.clone(); std::thread::spawn(move || a.metadata_worker()); }
    // Converting downloads, one after the other.
    crate::playback::downloads::start(app);
    // Watched state with a Plex server, both ways (when switched on).
    crate::connect::plexsync::start(app);
    crate::connect::trakt::start(app);
    crate::admin::disk::start(app);
    let retry = details_retry_list(&app.db.lock().unwrap());
    if !retry.is_empty() {
        app.queue_online_details(&retry, false);
    }
    // Posters that could not be downloaded, looked for again every hour.
    let a = app.clone();
    std::thread::spawn(move || loop {
        let missing = poster_retry_list(&a.db.lock().unwrap());
        if !missing.is_empty() {
            a.queue_online_details(&missing, false);
        }
        std::thread::sleep(Duration::from_secs(3600));
    });
    // Watch the library folders: when the files in a library change (added,
    // removed, renamed), wait until they stop changing (copying finished) and
    // scan that library. Only changed files are read again.
    let a = app.clone();
    std::thread::spawn(move || {
        let mut last: HashMap<u64, u64> = HashMap::new();
        let mut changed: HashSet<u64> = HashSet::new();
        loop {
            // (In 1 s steps, so a changed interval takes effect at once.)
            let mut waited = 0;
            while waited < WATCH_SECONDS.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(1));
                waited += 1;
            }
            watch_folders(&a, &mut last, &mut changed);
        }
    });
    // Credits detection "as soon as possible" (within a minute of new files; "scheduled" runs
    // in maintenance::tick) and IMDb ratings (weekly file).
    let a = app.clone();
    std::thread::spawn(move || {
        let mut imdb_retry = Instant::now();
        let mut told_paused = false;
        loop {
            std::thread::sleep(Duration::from_secs(60));
            detection_round(&a, &mut told_paused, &mut imdb_retry);
        }
    });
    // The small copies of new posters, made while nothing else goes on, so a page of new titles has them at once.
    let a = app.clone();
    std::thread::spawn(move || {
        let mut done = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(60));
            let idle = a.meta_queue.lock().unwrap().is_empty() && a.meta_busy.lock().unwrap().is_empty() && a.job.lock().unwrap().is_none();
            if idle { crate::api::handlers::small_posters_ahead(&a, &mut done, Duration::from_secs(60)); }
        }
    });
    // Scheduled maintenance: backup, optimize, clean up (inside the maintenance window).
    let a = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        crate::admin::maintenance::tick(&a);
    });
    // "Coming soon": next episodes and the plugins' calendars, looked up in the background.
    crate::connect::upcoming::start(&app);
    // Once a day: schedule.daily for plugins. The last date goes in a file, so
    // a restart does not send it twice and a day missed while off is sent at start.
    let a = app.clone();
    std::thread::spawn(move || loop {
        a.daily_tick();
        std::thread::sleep(Duration::from_secs(60));
    });
    // Plays that stay paused too long are ended.
    let a = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        end_long_pauses(&a);
    });
    // Scheduled library scans.
    let a = app.clone();
    std::thread::spawn(move || {
        let mut last: HashMap<u64, Instant> = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(30));
            scheduled_scans(&a, &mut last);
        }
    });
}

/// Stops converted streams nobody fetched for 90 s (their folders go too) and ends the plays of players
/// that stopped reporting for 2 minutes.
fn end_idle_streams(a: &Arc<App>) {
    let mut stale = vec![];
    {
        let mut map = a.hls.lock().unwrap();
        let ids: Vec<String> = map.iter().filter(|(_, s)| s.last_access.elapsed() > Duration::from_secs(90)).map(|(k, _)| k.clone()).collect();
        for id in ids {
            if let Some(s) = map.remove(&id) {
                stale.push(s);
            }
        }
    }
    for mut s in stale {
        let _ = s.child.kill();
        let _ = s.child.wait();
        let _ = std::fs::remove_dir_all(&s.dir);
    }
    // Players that stopped reporting: their play has ended.
    let gone: Vec<Playing> = {
        let mut map = a.playing.lock().unwrap();
        let keys: Vec<String> = map.iter().filter(|(_, p)| p.updated.elapsed() >= Duration::from_secs(120)).map(|(k, _)| k.clone()).collect();
        keys.iter().filter_map(|k| map.remove(k)).collect()
    };
    a.close_sessions(gone);
}

/// One look at the library folders (when watching them is on): a library whose files changed is scanned
/// once they have stopped changing (`last`: each library's signature, `changed`: those waiting for a scan).
fn watch_folders(a: &Arc<App>, last: &mut HashMap<u64, u64>, changed: &mut HashSet<u64>) {
    let (on, sections) = {
        let db = a.db.lock().unwrap();
        (db.settings.watch_folders, db.sections.clone())
    };
    if !on {
        last.clear();
        changed.clear();
        return;
    }
    last.retain(|id, _| sections.iter().any(|s| s.id == *id));
    for s in sections {
        let sig = scanner::folder_signature(&s.paths, s.kind == db::SectionKind::Music);
        match last.insert(s.id, sig) {
            // First look (also catches files added while the server was off).
            None => {
                changed.insert(s.id);
            }
            // Still changing: wait one more round.
            Some(old) if old != sig => {
                a.scan_cancel.lock().unwrap().remove(&s.id);
                changed.insert(s.id);
            }
            // Its scan was cancelled: not again until something changes (or it is started by hand).
            Some(_) if !a.scanning.lock().unwrap().contains(&s.id) && a.scan_cancel.lock().unwrap().contains(&s.id) => {
                changed.remove(&s.id);
            }
            Some(_) => {
                if changed.contains(&s.id) && a.scan_now(s.id).is_some() {
                    changed.remove(&s.id);
                }
            }
        }
    }
}

/// One round of the work that waits until nothing else goes on: credits and then intro detection when set
/// to "as soon as possible", review scores Wikidata could not give, and the IMDb ratings file.
/// `told_paused`: the log already says detection is paused; `imdb_retry`: when a failed ratings download is tried again.
fn detection_round(a: &Arc<App>, told_paused: &mut bool, imdb_retry: &mut Instant) {
    let due = a.settings().credits_markers_behaviour == "asap";
    // Credits and intros come last: only when no details are waiting or being fetched.
    let idle = a.meta_queue.lock().unwrap().is_empty() && a.meta_busy.lock().unwrap().is_empty() && a.job.lock().unwrap().is_none();
    let paused = a.auto_paused.load(AtomicOrdering::SeqCst);
    // Said once when it starts holding work back, so the log shows why nothing runs.
    if paused && !*told_paused && idle {
        let s = a.settings();
        let waiting = (s.credits_markers_behaviour == "asap" && !a.credits_pending().is_empty())
            || (s.intro_markers_behaviour == "asap" && !a.intros_pending().is_empty());
        if waiting {
            elog!("credits and intro detection are paused (an automatic run was cancelled): they start again after a restart or with Detect credits / Detect intros on the Libraries page");
            *told_paused = true;
        }
    }
    *told_paused &= paused;
    if due && idle && !paused {
        let pending = a.credits_pending();
        if !pending.is_empty() {
            let _ = a.detect_credits(pending, false, false);
            return;
        }
    }
    // Intro detection: the same choices ("Generate intro video markers").
    let intro_due = a.settings().intro_markers_behaviour == "asap";
    if intro_due && idle && !paused {
        let pending = a.intros_pending();
        if !pending.is_empty() {
            let _ = a.detect_intros(pending, false, false);
            return;
        }
    }
    // Loudness, preview pictures and subtitle timing of new videos, where set to "when media is added".
    if idle && !paused {
        crate::admin::maintenance::analyze_media(a, true);
    }
    // Review scores Wikidata could not give when the details were fetched.
    if idle {
        a.retry_review_scores();
    }
    if idle && Instant::now() >= *imdb_retry && a.settings().imdb_ratings_file {
        if let Err(e) = a.update_imdb_ratings(false) {
            elog!("IMDb ratings: {e}");
            *imdb_retry = Instant::now() + Duration::from_secs(6 * 3600);
        }
    }
}

/// Ends the plays that stayed paused longer than the setting allows (0 = never).
fn end_long_pauses(a: &Arc<App>) {
    let minutes = a.settings().paused_stop_minutes;
    if minutes == 0 { return; }
    let stale: Vec<(u64, u64)> = a.playing.lock().unwrap().values()
        .filter(|p| p.state == "paused" && p.updated.elapsed() >= Duration::from_secs(minutes as u64 * 60)).map(|p| (p.user_id, p.item_id)).collect();
    for (u, i) in stale { a.stop_playback(u, i, "Playback was ended because it stayed paused for too long"); }
}

/// Scans each library whose interval (its own, else the general one; 0 = never) has passed since its last
/// scheduled scan (`last`), when scheduled scans are on.
fn scheduled_scans(a: &Arc<App>, last: &mut HashMap<u64, Instant>) {
    let (enabled, global, ids) = {
        let db = a.db.lock().unwrap();
        (db.settings.scheduled_scans_enabled, db.settings.scan_interval_minutes, db.sections.iter().map(|s| (s.id, s.scan_interval_minutes)).collect::<Vec<_>>())
    };
    if !enabled {
        return;
    }
    for (id, own) in ids {
        let interval = own.unwrap_or(global);
        if interval == 0 { continue; }
        let due = last.get(&id).is_none_or(|t| t.elapsed() >= Duration::from_secs(interval * 60));
        if due {
            last.insert(id, Instant::now());
            a.scan_now(id);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::tests::test_app;

    fn item(id: u64, kind: &str, extra: Value) -> Item {
        serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0, "extra": extra})).unwrap()
    }

    #[test]
    fn the_details_of_new_titles_are_refreshed_weekly_and_of_old_ones_every_90_days() {
        let (app, root) = test_app("details-refresh");
        let t = 1_800_000_000; // 2027-01-15
        let day = 86400;
        for (id, kind, extra) in [
            (1u64, "movie", json!({"metadata_source": "tmdb", "matched_at": t - 8 * day, "originally_available": "2026-12-01"})), // new, a week old: due
            (2, "movie", json!({"metadata_source": "tmdb", "matched_at": t - 3 * day, "originally_available": "2026-12-01"})), // new, fresh
            (3, "movie", json!({"metadata_source": "tmdb", "matched_at": t - 30 * day, "originally_available": "1999-03-31"})), // old, a month: not yet
            (4, "movie", json!({"metadata_source": "tmdb", "matched_at": t - 100 * day, "originally_available": "1999-03-31"})), // old, 100 days: due
            (5, "show", json!({"metadata_source": "tmdb", "matched_at": t - 10 * day, "originally_available": "2010-01-01", "show_status": "Returning Series"})), // running: due
            (6, "show", json!({"metadata_source": "tmdb", "matched_at": t - 10 * day, "originally_available": "2010-01-01", "show_status": "Ended"})), // ended: not yet
            (7, "movie", json!({"metadata_source": "tmdb", "unmatched_by_hand": true})), // taken apart by hand
            (8, "movie", json!({})), // not matched
            (9, "episode", json!({"metadata_source": "tmdb"})),
        ] {
            app.db.lock().unwrap().items.insert(id, item(id, kind, extra));
        }
        let list = || details_refresh_list(&app.db.lock().unwrap(), t);
        // The longest waiting first.
        let first = list();
        // The one in front failed last night: the others come before it, also with few places.
        app.db.lock().unwrap().items.get_mut(&4).unwrap().extra.insert(DETAILS_TRIED.into(), json!(t - day));
        let after_failure = list();
        app.db.lock().unwrap().settings.refresh_details_max = 2;
        let two = list();
        // Other times: new ones after 14 days, old ones after 30.
        {
            let s = &mut app.db.lock().unwrap().settings;
            (s.refresh_details_new_days, s.refresh_details_old_days, s.refresh_details_max) = (14, 30, 200);
        }
        let other = list();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(first, vec![4, 5, 1]);
        assert_eq!(after_failure, vec![5, 1, 4]);
        assert_eq!(two, vec![5, 1]);
        assert_eq!(other, vec![3, 4]);
    }

    #[cfg(unix)]
    #[test]
    fn many_new_titles_do_not_start_a_plugin_for_each_at_once() {
        let (app, root) = test_app("plugin-storm");
        let dir = root.join("plugins").join("counter");
        std::fs::create_dir_all(dir.join("run")).unwrap();
        // Records how many copies of itself are running.
        std::fs::write(dir.join("plugin.json"), r#"{"id": "counter", "name": "counter", "hooks": ["library.item.added"], "command": ["sh", "-c", "touch run/$$; ls run | wc -l >> log; sleep 0.01; rm run/$$"]}"#).unwrap();
        app.plugins.lock().unwrap().reload();
        app.db.lock().unwrap().plugins.insert("counter".into(), serde_json::from_value(json!({"enabled": true})).unwrap());
        for id in 0..500 { app.fire("library.item.added", json!({"id": id})); }
        let log = dir.join("log");
        let lines = || std::fs::read_to_string(&log).unwrap_or_default().lines().count();
        for _ in 0..600 { if lines() >= 500 { break; } std::thread::sleep(Duration::from_millis(50)); }
        let most = std::fs::read_to_string(&log).unwrap_or_default().lines().filter_map(|l| l.trim().parse::<usize>().ok()).max().unwrap_or(0);
        let n = lines();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(n, 500, "not every event reached the plugin");
        assert!(most <= crate::admin::plugins::MAX_RUNNING, "{most} plugin programs ran at once");
    }

    /// A library "Filme" (1) in `<root>/movies` with one movie file.
    fn with_library(name: &str) -> (Arc<App>, PathBuf) {
        let (app, root) = test_app(name);
        let movies = root.join("movies");
        std::fs::create_dir_all(movies.join("Heat (1995)")).unwrap();
        std::fs::write(movies.join("Heat (1995)").join("Heat (1995).mkv"), b"x").unwrap();
        app.db.lock().unwrap().sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "created_at": 0, "paths": [movies.to_string_lossy()]})).unwrap());
        (app, root)
    }

    fn movies(app: &App) -> usize { app.db.lock().unwrap().items.values().filter(|i| i.kind == ItemKind::Movie).count() }

    #[test]
    fn a_watched_library_is_scanned_once_its_files_stop_changing() {
        let (app, root) = with_library("watch-folders");
        let (mut last, mut changed) = (HashMap::new(), HashSet::new());
        // Switched off: nothing is looked at.
        app.db.lock().unwrap().settings.watch_folders = false;
        watch_folders(&app, &mut last, &mut changed);
        assert!(last.is_empty() && changed.is_empty());
        app.db.lock().unwrap().settings.watch_folders = true;
        // The first look counts as a change; the next one, with nothing new, scans.
        watch_folders(&app, &mut last, &mut changed);
        assert_eq!((changed.len(), movies(&app)), (1, 0));
        watch_folders(&app, &mut last, &mut changed);
        assert_eq!((changed.len(), movies(&app)), (0, 1));
        // A file still being copied: waited for one more round.
        std::fs::create_dir_all(root.join("movies/Alien (1979)")).unwrap();
        std::fs::write(root.join("movies/Alien (1979)/Alien (1979).mkv"), b"xy").unwrap();
        watch_folders(&app, &mut last, &mut changed);
        assert_eq!((changed.len(), movies(&app)), (1, 1));
        watch_folders(&app, &mut last, &mut changed);
        assert_eq!((changed.len(), movies(&app)), (0, 2));
        // A library that was removed is forgotten; switched off, everything is.
        app.db.lock().unwrap().sections.clear();
        watch_folders(&app, &mut last, &mut changed);
        assert!(last.is_empty());
        app.db.lock().unwrap().settings.watch_folders = false;
        changed.insert(5);
        watch_folders(&app, &mut last, &mut changed);
        assert!(changed.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cancelled_scan_is_not_started_again_by_the_folder_watching_until_files_change() {
        let (app, root) = with_library("watch-cancelled");
        app.db.lock().unwrap().settings.watch_folders = true;
        let (mut last, mut changed) = (HashMap::new(), HashSet::new());
        watch_folders(&app, &mut last, &mut changed);
        // Someone's scan runs and is cancelled while the folder watching still wants one.
        app.scanning.lock().unwrap().insert(1);
        assert!(app.cancel_job());
        app.scanning.lock().unwrap().remove(&1);
        watch_folders(&app, &mut last, &mut changed);
        assert_eq!((changed.len(), movies(&app)), (0, 0));
        // A new file: scanned again.
        std::fs::create_dir_all(root.join("movies/Alien (1979)")).unwrap();
        std::fs::write(root.join("movies/Alien (1979)/Alien (1979).mkv"), b"xy").unwrap();
        watch_folders(&app, &mut last, &mut changed);
        watch_folders(&app, &mut last, &mut changed);
        assert_eq!((changed.len(), movies(&app)), (0, 2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_library_is_scanned_on_its_own_schedule_or_the_general_one() {
        let (app, root) = with_library("scheduled-scans");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.scheduled_scans_enabled = false;
            db.settings.scan_interval_minutes = 60;
            db.sections.push(serde_json::from_value(json!({"id": 2, "name": "Nie", "kind": "movie", "created_at": 0, "paths": [], "scan_interval_minutes": 0})).unwrap());
        }
        let mut last = HashMap::new();
        scheduled_scans(&app, &mut last);
        assert!(last.is_empty(), "switched off");
        app.db.lock().unwrap().settings.scheduled_scans_enabled = true;
        scheduled_scans(&app, &mut last);
        assert_eq!((last.keys().copied().collect::<Vec<_>>(), movies(&app)), (vec![1], 1), "0 minutes: never");
        // Not due again within the hour.
        let first = last[&1];
        scheduled_scans(&app, &mut last);
        assert_eq!(last[&1], first);
        last.insert(1, Instant::now() - Duration::from_secs(61 * 60));
        scheduled_scans(&app, &mut last);
        assert!(last[&1] > first);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn credits_detection_as_soon_as_possible_waits_while_busy_or_paused_and_says_so_once() {
        let (app, root) = with_library("detection-round");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.credits_markers_behaviour = "asap".into();
            db.settings.intro_markers_behaviour = "never".into();
            db.settings.imdb_ratings_file = false;
            let mut m = item(5, "movie", json!({}));
            m.file = Some(serde_json::from_value(json!({"path": root.join("movies/Heat (1995)/Heat (1995).mkv").to_string_lossy(), "size": 1, "modified": 0, "container": "mkv", "duration_ms": 6_000_000})).unwrap());
            db.items.insert(5, m);
        }
        assert_eq!(app.credits_pending(), vec![5]);
        let (mut told, mut retry) = (false, Instant::now());
        // Details being fetched: nothing starts.
        app.meta_queue.lock().unwrap().push_back((5, false));
        detection_round(&app, &mut told, &mut retry);
        assert!(app.job.lock().unwrap().is_none() && !told);
        app.meta_queue.lock().unwrap().clear();
        // An automatic run was cancelled: paused, said once.
        app.auto_paused.store(true, AtomicOrdering::SeqCst);
        detection_round(&app, &mut told, &mut retry);
        assert!(told && app.job.lock().unwrap().is_none());
        detection_round(&app, &mut told, &mut retry);
        assert!(told);
        // No longer paused: the detection starts (and fails on a file that is no video).
        app.auto_paused.store(false, AtomicOrdering::SeqCst);
        detection_round(&app, &mut told, &mut retry);
        assert!(!told);
        let t = Instant::now();
        while app.job.lock().unwrap().is_some() && t.elapsed() < Duration::from_secs(30) { std::thread::sleep(Duration::from_millis(20)); }
        let f = app.db.lock().unwrap().items[&5].file.clone().unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(f.credits_checked > 0 || f.credits_errors > 0, "the file was not looked at");
    }

    fn play(user: u64, item: u64, state: &str, ago: u64) -> Playing {
        Playing { user_id: user, item_id: item, offset_ms: 1000, state: state.into(), method: "direct".into(), updated: Instant::now() - Duration::from_secs(ago),
            client: "web".into(), height: 0, audio: None, viewer: Viewer::default(), session_at: 0, watched_ms: 0 }
    }

    #[test]
    fn plays_that_stay_paused_too_long_or_stop_reporting_end_and_idle_streams_stop() {
        let (app, root) = test_app("idle-streams");
        {
            let mut p = app.playing.lock().unwrap();
            p.insert("paused-long".into(), play(1, 10, "paused", 11 * 60));
            p.insert("paused-short".into(), play(1, 11, "paused", 60));
            p.insert("playing".into(), play(2, 12, "playing", 11 * 60));
        }
        let keys = |app: &App| { let mut k: Vec<String> = app.playing.lock().unwrap().keys().cloned().collect(); k.sort(); k };
        app.db.lock().unwrap().settings.paused_stop_minutes = 0;
        end_long_pauses(&app);
        assert_eq!(keys(&app).len(), 3, "0 = never");
        app.db.lock().unwrap().settings.paused_stop_minutes = 10;
        end_long_pauses(&app);
        assert_eq!(keys(&app), ["paused-short", "playing"]);
        // Not heard of for 2 minutes: ended; a stream nobody fetched for 90 s: stopped, its folder gone.
        let dir = root.join("hls-old");
        std::fs::create_dir_all(&dir).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--list")
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        app.hls.lock().unwrap().insert("old".into(), HlsSession { id: "old".into(), item_id: 10, user_id: 1, dir: dir.clone(), child: crate::playback::helper::Runner::Local(child),
            last_access: Instant::now() - Duration::from_secs(91), started_at: 0, method: Method::Remux, height: 0, audio: None, viewer: Viewer::default() });
        end_idle_streams(&app);
        assert_eq!(keys(&app), ["paused-short"]);
        assert!(app.hls.lock().unwrap().is_empty() && !dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_title_tells_plugins_its_files_and_streams() {
        let (app, root) = test_app("item-detail");
        let mut m = item(7, "movie", json!({"ids": {"imdb": "tt0133093"}}));
        m.year = Some(1999);
        m.file = Some(serde_json::from_value(json!({"path": "/media/Matrix (1999).mkv", "size": 5, "modified": 0, "container": "mkv",
            "streams": [{"kind": "audio", "index": 1, "codec": "ac3", "language": "ger", "channels": 6}], "external_subtitles": ["/media/Matrix (1999).en.srt"]})).unwrap());
        app.db.lock().unwrap().items.insert(7, m);
        let d = app.item_detail(7);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(d["type"], "movie");
        assert_eq!(d["ids"]["imdb"], "tt0133093");
        assert_eq!(d["files"][0]["path"], "/media/Matrix (1999).mkv");
        assert_eq!(d["files"][0]["streams"][0]["language"], "ger");
        assert_eq!(d["files"][0]["external_subtitles"][0], "/media/Matrix (1999).en.srt");
        assert!(app.item_detail(99).is_null());
    }

    #[test]
    fn subtitles_a_plugin_saved_in_the_data_folder_are_found_and_may_be_sent() {
        let (app, root) = test_app("substore");
        let media = root.join("media").join("Heat (1995)");
        std::fs::create_dir_all(&media).unwrap();
        let video = media.join("Heat (1995).mkv");
        std::fs::write(&video, b"x").unwrap();
        let mut m = item(9, "movie", json!({}));
        m.file = Some(serde_json::from_value(json!({"path": video.to_string_lossy(), "size": 1, "modified": 0, "container": "mkv"})).unwrap());
        app.db.lock().unwrap().items.insert(9, m);
        let dir = crate::library::scanner::store_dir(&app.data_dir.join("subtitles"), &media);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Heat (1995).de.srt"), b"1").unwrap();
        app.refresh_subtitles(9);
        let subs = app.db.lock().unwrap().items.get(&9).unwrap().file.as_ref().unwrap().external_subtitles.clone();
        let sendable = subs.first().is_some_and(|p| app.may_send(Path::new(p), false));
        let elsewhere = app.may_send(&app.data_dir.join("library.db"), false);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(subs, vec![dir.join("Heat (1995).de.srt").to_string_lossy().to_string()]);
        assert!(sendable && !elsewhere);
    }

    #[test]
    fn a_plugin_that_reads_the_library_gets_every_title_with_its_key_and_no_other_does() {
        let (app, root) = test_app("plugin-library");
        let mut m = item(7, "movie", json!({}));
        m.file = Some(serde_json::from_value(json!({"path": "/media/Heat (1995).mkv", "size": 5, "modified": 0, "container": "mkv"})).unwrap());
        let gone = item(8, "movie", json!({crate::library::scanner::MISSING: 1}));
        let show = item(9, "show", json!({}));
        for i in [m, gone, show] { app.db.lock().unwrap().items.insert(i.id, i); }
        {
            let mut db = app.db.lock().unwrap();
            let v = db.view_mut(2, 7);
            v.view_count = 1;
            v.last_viewed_at = 500;
            db.view_mut(1, 7).view_offset_ms = 60_000;
            db.view_mut(1, 7).last_viewed_at = 900;
            db.view_mut(2, 7).rating = Some(8.0);
            db.view_mut(99, 7).view_count = 3;
        }
        let manifest = |id: &str, reads: bool, admins: bool| -> plugins::Manifest { serde_json::from_value(json!({"id": id, "name": id, "version": "1", "command": ["x"],
            "user_panel": true, "panel_admins_only": admins, "reads_library": reads})).unwrap() };
        {
            let mut p = app.plugins.lock().unwrap();
            p.list.push(plugins::Plugin { manifest: manifest("doctor", true, true), dir: root.clone() });
            p.list.push(plugins::Plugin { manifest: manifest("other", false, false), dir: root.clone() });
            let mut db = app.db.lock().unwrap();
            for id in ["doctor", "other"] { db.plugins.entry(id.into()).or_default().enabled = true; }
        }
        let (doctor, other) = { let p = app.plugins.lock().unwrap(); (p.get("doctor").cloned().unwrap(), p.get("other").cloned().unwrap()) };
        let address = app.server_info_for(&doctor)["library"].as_str().unwrap_or("").to_string();
        let key = address.split("key=").nth(1).unwrap_or("").to_string();
        let ask = |pid: &str, key: &str| {
            let ctx = Ctx { method: "GET".into(), path: format!("/api/plugins/{pid}/library"), params: vec![("key".into(), key.into())], body: Value::Null,
                user: None, host: String::new(), range: None, token: None, remote: Some([127, 0, 0, 1].into()), remote_trusted: true, lan_extra: false, device: "t".into() };
            crate::api::handlers::plugin_library(&app, &ctx, pid)
        };
        let listed = ask("doctor", &key);
        // `?brief=1`: only what each title is, for a plugin that matches titles (smart collections).
        let brief = app.library_listing_with(true);
        assert_eq!((&brief["items"][0]["id"], &brief["items"][0]["type"], &brief["items"][0]["section_id"]), (&json!(7), &json!("movie"), &json!(1)));
        assert!(brief["items"][0].get("files").is_none() && brief["items"][0].get("watched_by").is_none() && brief.get("users").is_none(), "{brief}");
        // The play history of one person, for Wrapped: what they watched, with what it is.
        app.db.lock().unwrap().record_play_at(2, 7, false, 1000);
        app.db.lock().unwrap().record_play_at(1, 7, false, 2000);
        let hist = |pid: &str, key: &str, user: &str, since: &str| {
            let ctx = Ctx { method: "GET".into(), path: format!("/api/plugins/{pid}/history"), params: vec![("key".into(), key.into()), ("user".into(), user.into()), ("since".into(), since.into())], body: Value::Null,
                user: None, host: String::new(), range: None, token: None, remote: Some([127, 0, 0, 1].into()), remote_trusted: true, lan_extra: false, device: "t".into() };
            let r = crate::api::handlers::plugin_history(&app, &ctx, pid);
            let code = r.status_code().0;
            let mut b = Vec::new(); r.into_reader().read_to_end(&mut b).unwrap();
            (code, serde_json::from_slice::<Value>(&b).unwrap_or(Value::Null))
        };
        let (code, kid_plays) = hist("doctor", &key, "kid", "0");
        assert_eq!(code, 200);
        assert_eq!(kid_plays["plays"].as_array().map(|a| a.len()), Some(1), "only the kid's own: {kid_plays}");
        assert_eq!((&kid_plays["plays"][0]["at"], &kid_plays["plays"][0]["item"]["type"]), (&json!(1000), &json!("movie")));
        assert_eq!(hist("doctor", &key, "kid", "1001").1["plays"].as_array().map(|a| a.len()), Some(0), "since");
        assert_eq!([hist("doctor", "wrong", "kid", "0").0, hist("other", &key, "kid", "0").0, hist("doctor", &key, "nobody", "0").0], [403, 403, 404]);
        let codes = [ask("doctor", "wrong").status_code().0, ask("other", &key).status_code().0, ask("doctor", "").status_code().0];
        let (admin, kid) = { let db = app.db.lock().unwrap(); (db.users[0].clone(), db.users[1].clone()) };
        let panels = |u: &User| { let r = crate::api::handlers::plugin_panels(&app, u); let mut b = Vec::new(); r.into_reader().read_to_end(&mut b).unwrap(); serde_json::from_slice::<Value>(&b).unwrap()["panels"].as_array().map(|a| a.len()).unwrap_or(0) };
        let (for_admin, for_kid) = (panels(&admin), panels(&kid));
        let mut body = Vec::new();
        listed.into_reader().read_to_end(&mut body).unwrap();
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let _ = std::fs::remove_dir_all(&root);
        assert!(address.contains("/api/plugins/doctor/library?key=") && !key.is_empty());
        assert!(app.server_info_for(&other).get("library").is_none());
        assert_eq!(v["items"].as_array().map(|a| a.len()), Some(1));
        assert_eq!(v["items"][0]["files"][0]["path"], "/media/Heat (1995).mkv");
        // Who watched it (a person no longer there is left out), for clean-up suggestions.
        assert_eq!(v["users"], json!(["admin", "kid"]));
        assert_eq!((&v["items"][0]["watched_by"], &v["items"][0]["in_progress_by"], &v["items"][0]["last_played"]), (&json!(["kid"]), &json!(["admin"]), &json!(900)));
        assert_eq!(v["items"][0]["rated_by"], json!({"kid": 8.0}), "each person's rating, for the Letterboxd sync");
        assert_eq!(codes, [403, 403, 403]);
        assert_eq!((for_admin, for_kid), (2, 1));
    }

    #[test]
    fn a_plugin_deletes_files_only_with_the_callers_own_right_to_delete() {
        let (app, root) = test_app("plugin-delete");
        let media = root.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let video = media.join("Heat (1995).mkv");
        std::fs::write(&video, b"x").unwrap();
        let mut m = item(7, "movie", json!({}));
        m.file = Some(serde_json::from_value(json!({"path": video.to_string_lossy(), "size": 1, "modified": 0, "container": "mkv"})).unwrap());
        let (admin, kid) = {
            let mut db = app.db.lock().unwrap();
            db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
            db.items.insert(7, m);
            (db.users[0].clone(), db.users[1].clone())
        };
        let by_kid = crate::api::handlers::delete_media_from_plugin(&app, &kid, &[json!(7)]);
        let kept = video.exists();
        app.db.lock().unwrap().settings.allow_media_deletion = false;
        let switched_off = crate::api::handlers::delete_media_from_plugin(&app, &admin, &[json!(7)]);
        app.db.lock().unwrap().settings.allow_media_deletion = true;
        let by_admin = crate::api::handlers::delete_media_from_plugin(&app, &admin, &[json!(7), json!(12345)]);
        let (gone, listed) = (!video.exists(), app.db.lock().unwrap().items.contains_key(&7));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(by_kid.0, 0);
        assert!(kept && by_kid.1.len() == 1);
        assert_eq!(switched_off.0, 0);
        assert_eq!(by_admin, (1, vec!["Not found".to_string()]));
        assert!(gone && !listed);
    }

    #[test]
    fn episodes_in_one_file_are_watched_and_deleted_together() {
        let (app, root) = test_app("shared-file");
        let media = root.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let video = media.join("Show S01E04E05.avi");
        std::fs::write(&video, b"x").unwrap();
        let admin = {
            let mut db = app.db.lock().unwrap();
            db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Serien", "kind": "show", "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
            for (id, n, extra) in [(14u64, 4, json!({"file_episodes": [4, 5]})), (15, 5, json!({"file_episodes": [4, 5], "file_of": 14})), (16, 6, json!({}))] {
                let mut e = item(id, "episode", extra);
                e.index = Some(n);
                e.parent_id = Some(13);
                e.duration_ms = 1_000_000;
                let path = if n == 6 { media.join("Show S01E06.avi") } else { video.clone() };
                e.file = Some(serde_json::from_value(json!({"path": path.to_string_lossy(), "size": 1, "modified": 0, "container": "avi", "duration_ms": 1_000_000})).unwrap());
                db.items.insert(id, e);
            }
            db.users[0].clone()
        };
        let viewer = || Ctx { method: "GET".into(), path: String::new(), params: vec![], body: Value::Null, user: None, host: String::new(), range: None, token: None,
            remote: Some([127, 0, 0, 1].into()), remote_trusted: true, lan_extra: false, device: "t".into() }.viewer();
        let seen = |id: u64| app.db.lock().unwrap().view(admin.id, id).view_count;
        crate::api::handlers::timeline(&app, &admin, 15, 400_000, "playing", String::new(), viewer(), false);
        let half = [14, 15, 16].map(seen);
        crate::api::handlers::timeline(&app, &admin, 15, 990_000, "stopped", String::new(), viewer(), false);
        let end = [14, 15, 16].map(seen);
        app.db.lock().unwrap().settings.allow_media_deletion = true;
        crate::api::actions::delete_media(&app, &admin, 15);
        let left = [14, 15, 16].map(|id| app.db.lock().unwrap().items.contains_key(&id));
        let gone = !video.exists();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((half, end), ([0, 0, 0], [1, 1, 0]));
        assert!(gone);
        assert_eq!(left, [false, false, true]);
    }

    #[test]
    fn a_plugin_keeps_its_collections_and_leaves_ones_given_by_hand() {
        let (app, root) = test_app("plugin-collections");
        for (id, cols) in [(1u64, json!(["Mine"])), (2, json!(["IMDb Top 250"])), (3, json!([]))] {
            app.db.lock().unwrap().items.insert(id, item(id, "movie", json!({"collections": cols})));
        }
        let cols = |id: u64| app.db.lock().unwrap().items.get(&id).unwrap().extra.get("collections").cloned().unwrap_or(json!([]));
        let first = crate::api::handlers::set_plugin_collections(&app, &json!({"collections": {"IMDb Top 250": [1, 2], "Oscars": [3]}}));
        let after_first = (cols(1), cols(2), cols(3));
        // Title 1 leaves the list; title 2 had it by hand before, so it stays.
        let second = crate::api::handlers::set_plugin_collections(&app, &json!({"collections": {"IMDb Top 250": [], "Oscars": [3]}}));
        let after_second = (cols(1), cols(2), cols(3));
        // Details downloaded again (TMDB's own collection): the plugin's stays.
        {
            let mut db = app.db.lock().unwrap();
            let it = db.items.get_mut(&3).unwrap();
            super::matching::apply_metadata(it, &json!({"extra": {"collections": ["Dune Collection"]}}), false);
        }
        let refreshed = cols(3);
        let none = crate::api::handlers::set_plugin_collections(&app, &json!({"ok": true}));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(first, Some((2, 0)));
        assert_eq!(after_first, (json!(["Mine", "IMDb Top 250"]), json!(["IMDb Top 250"]), json!(["Oscars"])));
        assert_eq!(second, Some((0, 1)));
        assert_eq!(after_second, (json!(["Mine"]), json!(["IMDb Top 250"]), json!(["Oscars"])));
        assert_eq!(refreshed, json!(["Dune Collection", "Oscars"]));
        assert_eq!(none, None);
    }

    #[test]
    fn a_plugin_brings_in_ratings_watchlist_and_a_playlist_for_whoever_called() {
        let (app, root) = test_app("plugin-import");
        let user = {
            let mut db = app.db.lock().unwrap();
            db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": [], "created_at": 0})).unwrap());
            for id in [1u64, 2, 3] { db.items.insert(id, item(id, "movie", json!({}))); }
            let u = db.users[0].clone();
            db.view_mut(u.id, 2).rating = Some(4.0);
            u
        };
        let mut v = json!({"message": "ok", "set_ratings": [{"id": 1, "rating": 8.0}, {"id": 2, "rating": 10.0}, {"id": 3, "rating": 11.0}, {"id": 999, "rating": 5.0}],
            "add_to_watchlist": [1, 3, 999], "save_playlist": {"title": "Letterboxd: Favoriten", "ids": [3, 1, 3, 999]}});
        let first = crate::api::handlers::apply_plugin_user_changes(&app, &user, &mut v);
        let again = crate::api::handlers::apply_plugin_user_changes(&app, &user, &mut json!({"save_playlist": {"title": "Letterboxd: Favoriten", "ids": [2]}}));
        let db = app.db.lock().unwrap();
        let (r1, r2, r3) = (db.view(user.id, 1).rating, db.view(user.id, 2).rating, db.view(user.id, 3).rating);
        let watchlist = crate::api::dashboard::watchlist_ids(&db, &user, "", None);
        let lists: Vec<(String, Vec<u64>)> = db.playlists.iter().filter(|p| p.owner_id == user.id).map(|p| (p.title.clone(), p.items.clone())).collect();
        drop(db);
        let none = crate::api::handlers::apply_plugin_user_changes(&app, &user, &mut json!({"ok": true}));
        let _ = std::fs::remove_dir_all(&root);
        assert!(first.is_some() && again.is_some() && none.is_none());
        // An own rating stays; one outside 0-10 is ignored.
        assert_eq!((r1, r2, r3), (Some(8.0), Some(4.0), None));
        assert_eq!((v["rated"].clone(), v["watchlisted"].clone(), v["playlist_items"].clone()), (json!(1), json!(2), json!(2)));
        assert!(v.get("set_ratings").is_none() && v["message"] == "ok");
        assert_eq!(watchlist.len(), 2);
        // The second import fills the same playlist anew.
        assert_eq!(lists, vec![("Letterboxd: Favoriten".to_string(), vec![2])]);
    }

    #[test]
    fn schedule_daily_is_sent_once_a_day_and_after_a_restart_only_if_missed() {
        let (app, root) = test_app("daily");
        let first = app.daily_tick();
        let again = app.daily_tick();
        let stored = std::fs::read_to_string(root.join("plugins").join(".daily-last")).unwrap_or_default();
        std::fs::write(root.join("plugins").join(".daily-last"), "2000-01-01").unwrap();
        let missed = app.daily_tick();
        let _ = std::fs::remove_dir_all(&root);
        assert!(first && !again && missed);
        assert_eq!(stored, crate::data::db::today());
    }

    #[test]
    fn titles_without_details_are_queued_again_at_start() {
        let mut db = Db::default();
        let old = MATCH_VERSION - 1;
        for i in [item(1, "movie", json!({})), item(2, "show", json!({})), item(3, "movie", json!({"metadata_status": "unmatched", "match_version": old})),
            item(4, "movie", json!({"metadata_source": "tmdb", "metadata_id": "1"})), item(5, "movie", json!({"unmatched_by_hand": true})), item(6, "episode", json!({})),
            // Missed by this matcher: not again within a week.
            item(7, "movie", json!({"metadata_status": "unmatched", "match_version": MATCH_VERSION, "metadata_checked_at": now() - 86400})),
            item(8, "movie", json!({"metadata_status": "unmatched", "match_version": MATCH_VERSION, "metadata_checked_at": now() - 8 * 86400}))] {
            db.items.insert(i.id, i);
        }
        let mut got = details_retry_list(&db);
        got.sort();
        assert_eq!(got, vec![1, 2, 3, 8]);
    }

    #[test]
    fn posters_that_could_not_be_downloaded_are_tried_again_later_and_later() {
        let matched = |tries: Option<u64>, ago: u64| {
            let mut e = json!({"metadata_source": "tmdb", "metadata_id": "1", "matched_at": now() - ago});
            if let Some(n) = tries { e["poster_tries"] = json!(n); }
            e
        };
        let mut db = Db::default();
        const H: u64 = 3600;
        for i in [item(1, "show", matched(Some(1), 2 * H)), item(2, "show", matched(Some(1), H / 2)),
            item(3, "movie", matched(Some(3), 15 * H)), item(4, "movie", matched(Some(3), 17 * H)),
            item(5, "movie", matched(Some(90), 6 * 24 * H)), item(6, "movie", matched(Some(90), 8 * 24 * H)),
            // Nothing missing that is online; not matched at all; matched before failures were counted.
            item(7, "movie", matched(Some(0), 99 * 24 * H)), item(8, "movie", json!({})), item(9, "show", matched(None, 0)), item(10, "show", matched(None, 0)),
            // A poster chosen by hand.
            item(11, "show", matched(Some(1), 2 * H))] {
            db.items.insert(i.id, i);
        }
        db.items.get_mut(&10).unwrap().poster = Some("poster.jpg".into());
        db.items.get_mut(&11).unwrap().locked.push("poster".into());
        db.settings.meta_artwork = true;
        let mut got = poster_retry_list(&db);
        got.sort();
        assert_eq!(got, vec![1, 4, 6, 9]);
        db.settings.meta_artwork = false;
        assert!(poster_retry_list(&db).is_empty());
    }

    #[test]
    fn review_scores_wikidata_could_not_give_are_asked_again_later() {
        let (app, root) = test_app("review-retry");
        const H: u64 = 3600;
        let t = 1_000 * H;
        let failed = |tries: u64, ago: u64| json!({"ids": {"imdb": "tt0857265"}, "review_scores_tries": tries, "review_scores_at": t - ago});
        {
            let mut db = app.db.lock().unwrap();
            for i in [item(1, "movie", failed(1, 2 * H)), item(2, "movie", failed(1, H / 2)), item(3, "show", failed(2, 5 * H)),
                item(4, "movie", failed(3, 10 * H)), item(5, "movie", json!({"ids": {"imdb": "tt1"}})), item(6, "episode", failed(1, 9 * H))] {
                db.items.insert(i.id, i);
            }
        }
        // Due: 1 (an hour after the first failure), 3 (4 hours after the second); the longest waiting first.
        assert_eq!(app.review_scores_due(t, 10), vec![3, 1]);
        assert_eq!(app.review_scores_due(t, 1), vec![3]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_title_a_worker_is_busy_with_waits_for_it() {
        let (app, root) = test_app("meta-busy");
        app.db.lock().unwrap().items.insert(7, item(7, "movie", json!({})));
        app.meta_busy.lock().unwrap().push(7);
        app.meta_queue.lock().unwrap().push_back((7, true));
        let step = app.metadata_step();
        let (queued, done) = (app.meta_queue.lock().unwrap().iter().any(|q| q.0 == 7), app.meta_progress.lock().unwrap().done);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(step, crate::server::matching::Step::Worked);
        assert_eq!(done, 0, "a second worker looked the title up while another one was on it");
        assert!(queued, "the title was dropped instead of waiting");
    }

    #[test]
    fn a_new_episode_is_compared_with_the_episodes_plex_marked() {
        // 9 episodes with the old server's marker and 1 new one: the new one is listened to with them.
        let (known, listen, skip) = split_known((1..=10).collect::<Vec<u32>>(), |e| *e <= 9);
        assert_eq!((known.len(), listen.len(), skip), (9, 10, 9));
        // Two new ones are enough by themselves.
        let (known, listen, skip) = split_known((1..=5).collect::<Vec<u32>>(), |e| *e <= 3);
        assert_eq!((known.len(), listen, skip), (3, vec![4, 5], 0));
        // A single episode with nothing to compare with stays alone.
        let (_, listen, skip) = split_known(vec![1u32], |_| false);
        assert_eq!((listen, skip), (vec![1], 0));
    }

    #[test]
    fn a_failed_imdb_download_with_an_old_file_is_reported_so_it_waits() {
        let (app, root) = test_app("imdb-stale");
        let file = app.data_dir.join("cache").join("imdb-ratings.tsv.gz");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        {
            use std::io::Write;
            let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&file).unwrap(), flate2::Compression::default());
            gz.write_all(b"tconst\taverageRating\tnumVotes\ntt0000001\t7.5\t100\n").unwrap();
        }
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(30 * 86400)).unwrap();
        app.db.lock().unwrap().items.insert(1, item(1, "movie", json!({"ids": {"imdb": "tt0000001"}})));
        let r = app.imdb_update(true, |_| Err("offline".into()));
        let rating = app.db.lock().unwrap().items[&1].extra.get("ratings").cloned();
        let _ = std::fs::remove_dir_all(&root);
        assert!(r.is_err(), "the scheduler would try again in a minute: {r:?}");
        assert!(rating.is_some(), "the old file's ratings were not used");
    }

    #[test]
    fn refreshed_details_take_the_imdb_rating_from_the_file_on_disk() {
        let (app, root) = test_app("imdb-now");
        let mut settings = app.settings();
        assert!(app.imdb_rating_now("tt0000001", &settings).is_none(), "no file yet: the weekly job brings it");
        let file = app.data_dir.join("cache").join("imdb-ratings.tsv.gz");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        {
            use std::io::Write;
            let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&file).unwrap(), flate2::Compression::default());
            gz.write_all(b"tconst\taverageRating\tnumVotes\ntt0000001\t7.5\t100\n").unwrap();
        }
        let found = app.imdb_rating_now("tt0000001", &settings);
        let missing = app.imdb_rating_now("tt0000002", &settings);
        settings.imdb_ratings_file = false;
        let off = app.imdb_rating_now("tt0000001", &settings);
        let _ = std::fs::remove_dir_all(&root);
        let (score, stamp) = found.expect("the rating was not read");
        assert_eq!((score["score"].as_str(), score["count"].as_u64()), (Some("7.5/10"), Some(100)));
        assert!(stamp > 0);
        assert!(missing.is_some_and(|(s, _)| s.is_null()), "a title the file lacks is still marked as checked");
        assert!(off.is_none(), "switched off in the settings");
    }
}

#[cfg(test)]
mod imdb_update_tests {
    use super::*;
    use crate::server::tests::test_app;
    use std::io::Write;

    fn item(id: u64, kind: &str, extra: Value) -> Item {
        serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0, "extra": extra})).unwrap()
    }
    fn write_ratings(file: &Path, rows: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(file).unwrap(), flate2::Compression::default());
        gz.write_all(format!("tconst\taverageRating\tnumVotes\n{rows}").as_bytes()).unwrap();
    }
    fn ratings_file(app: &App) -> PathBuf {
        app.data_dir.join("cache").join("imdb-ratings.tsv.gz")
    }
    fn library(app: &App) {
        let mut db = app.db.lock().unwrap();
        db.settings.imdb_ratings_file = true;
        for i in [
            item(1, "movie", json!({"ids": {"imdb": "tt0000001"}, "ratings": {"tmdb": {"score": "6.1/10"}}})),
            // The same title twice (two versions in two libraries): both get it.
            item(2, "movie", json!({"ids": {"imdb": "tt0000001"}})),
            item(3, "show", json!({"ids": {"imdb": "tt0000003"}})),
            // Not in the file; no IMDb id; not an IMDb id; an episode.
            item(4, "movie", json!({"ids": {"imdb": "tt0000004"}})),
            item(5, "movie", json!({"ids": {"tmdb": "5"}})),
            item(6, "movie", json!({"ids": {"imdb": "nm0000006"}})),
            item(7, "episode", json!({"ids": {"imdb": "tt0000007"}})),
        ] {
            db.items.insert(i.id, i);
        }
    }

    #[test]
    fn a_fresh_ratings_file_is_read_without_downloading_and_then_the_titles_are_up_to_date() {
        let (app, root) = test_app("imdb-fresh");
        library(&app);
        write_ratings(&ratings_file(&app), "tt0000001\t7.5\t100\ntt0000003\t8.3\t2000\ntt0000007\t9.0\t5\n");
        let first = app.imdb_update(false, |_| panic!("a file younger than a week was downloaded again"));
        let second = app.imdb_update(false, |_| panic!("downloaded again"));
        let (items, job, last) = {
            let db = app.db.lock().unwrap();
            (db.items.clone(), app.job.lock().unwrap().clone(), app.meta_progress.lock().unwrap().last.clone())
        };
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(first.as_deref(), Ok("IMDb ratings updated for 2 of 3 titles"));
        assert_eq!(second.as_deref(), Ok("IMDb ratings are up to date"));
        assert!(job.is_none(), "the job was not cleared");
        assert_eq!(last["title"], "IMDb ratings");
        let r = |id: u64| items[&id].extra.get("ratings").cloned().unwrap_or(Value::Null);
        assert_eq!(r(1)["imdb"]["score"], "7.5/10");
        assert_eq!(r(1)["tmdb"]["score"], "6.1/10", "the other ratings went");
        assert_eq!(r(2)["imdb"]["count"], 100);
        assert_eq!(r(3)["imdb"]["score"], "8.3/10");
        assert!(r(4).is_null() && items[&4].extra.contains_key("imdb_ratings_checked"), "a title the file lacks is marked as looked at");
        for id in [5, 6, 7] {
            assert!(r(id).is_null() && !items[&id].extra.contains_key("imdb_ratings_checked"), "{id}");
        }
    }

    #[test]
    fn an_old_or_missing_file_is_downloaded_and_a_new_title_is_read_from_the_file_there_is() {
        let (app, root) = test_app("imdb-stale-download");
        library(&app);
        let file = ratings_file(&app);
        // None yet: downloaded.
        let got = app.imdb_update(false, |p| { write_ratings(p, "tt0000001\t6.0\t10\n"); Ok(()) });
        // A week and more old: downloaded again, everyone looked at again.
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(8 * 86400)).unwrap();
        let again = app.imdb_update(false, |p| { write_ratings(p, "tt0000001\t6.5\t20\n"); Ok(()) });
        // A title added since, with a fresh file: only read.
        app.db.lock().unwrap().items.insert(8, item(8, "movie", json!({"ids": {"imdb": "tt0000001"}})));
        let new = app.imdb_update(false, |_| panic!("downloaded for one new title"));
        let rating = |id: u64| app.db.lock().unwrap().items[&id].extra["ratings"]["imdb"]["score"].clone();
        let (one, eight) = (rating(1), rating(8));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got.as_deref(), Ok("IMDb ratings updated for 1 of 3 titles"));
        assert_eq!(again.as_deref(), Ok("IMDb ratings updated for 1 of 3 titles"));
        assert_eq!(new.as_deref(), Ok("IMDb ratings updated for 1 of 1 titles"));
        assert_eq!((one, eight), (json!("6.5/10"), json!("6.5/10")));
    }

    #[test]
    fn no_file_and_no_download_is_an_error_and_another_job_or_the_switch_keeps_it_from_running() {
        let (app, root) = test_app("imdb-no-file");
        library(&app);
        let failed = app.imdb_update(false, |_| Err("offline".into()));
        let job_after = app.job.lock().unwrap().clone();
        *app.job.lock().unwrap() = Some(("Detecting credits".into(), 1, 5));
        let busy = app.imdb_update(true, |_| panic!("ran beside another job"));
        let job_busy = app.job.lock().unwrap().clone();
        *app.job.lock().unwrap() = None;
        app.db.lock().unwrap().settings.imdb_ratings_file = false;
        let off = app.imdb_update(false, |_| panic!("ran though switched off"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(failed, Err("offline".into()));
        assert!(job_after.is_none(), "a failed update left its job behind");
        assert_eq!(busy, Err("Another job is running".into()));
        assert_eq!(job_busy, Some(("Detecting credits".into(), 1, 5)), "the other job was replaced");
        assert_eq!(off.as_deref(), Ok("IMDb ratings file is switched off"));
    }

    #[test]
    fn review_scores_switched_off_end_the_retries_without_asking_wikidata() {
        let (app, root) = test_app("review-retry-off");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.meta_ratings = false;
            db.items.insert(1, item(1, "movie", json!({"ids": {"imdb": "tt0857265"}, "review_scores_tries": 1, "review_scores_at": 0, "ratings": {"metacritic": {"score": "49/100"}}})));
        }
        app.retry_review_scores();
        let extra = app.db.lock().unwrap().items[&1].extra.clone();
        let _ = std::fs::remove_dir_all(&root);
        assert!(!extra.contains_key("review_scores_tries") && !extra.contains_key("review_scores_at"), "{extra:?}");
        assert_eq!(extra["ratings"], json!({"metacritic": {"score": "49/100"}}), "the known scores stay");
    }

    #[test]
    fn review_scores_asked_again_stop_at_wikidata_failing_and_take_what_it_says() {
        use crate::library::metadata::fake_internet;
        let (app, root) = test_app("review-retry");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.meta_ratings = true;
            let due = |n: &str| json!({"ids": {"imdb": n}, "review_scores_tries": 1, "review_scores_at": 0, "ratings": {"metacritic": {"score": "49/100"}, "imdb": {"score": 7.1}}});
            db.items.insert(1, item(1, "movie", due("tt0000001")));
            db.items.insert(2, item(2, "show", due("tt0000002")));
            let mut locked = item(3, "movie", due("tt0000003"));
            locked.locked.push("ratings".into());
            db.items.insert(3, locked);
            // Not due yet (asked a minute ago after one failure).
            db.items.insert(4, item(4, "movie", json!({"ids": {"imdb": "tt0000004"}, "review_scores_tries": 1, "review_scores_at": now() - 60})));
        }
        assert_eq!(app.review_scores_due(now(), 10), [1, 2, 3]);
        assert_eq!(app.review_scores_due(now(), 2), [1, 2]);
        // Wikidata is down: the first title counts one more failure, the others are not asked.
        let down = fake_internet::serve(|_| Some((500, "text/plain", b"down".to_vec())));
        app.retry_review_scores();
        let asked = down.asked.lock().unwrap().len();
        drop(down);
        let first = app.db.lock().unwrap().items[&1].extra.clone();
        assert_eq!(asked, 1, "Wikidata asked again after it failed");
        assert_eq!(first["review_scores_tries"], 2);
        assert!(first["review_scores_at"].as_u64().unwrap() > 0);
        assert_eq!(first["ratings"]["metacritic"]["score"], "49/100", "the known scores stay while Wikidata fails");
        // Wikidata answers (no scores any more): taken, except where the ratings are locked.
        app.db.lock().unwrap().items.get_mut(&1).unwrap().extra.insert("review_scores_at".into(), json!(0));
        let _up = fake_internet::serve(|p| p.starts_with("query.wikidata.org/sparql").then(|| (200, "application/json", br#"{"results": {"bindings": []}}"#.to_vec())));
        app.retry_review_scores();
        let db = app.db.lock().unwrap();
        for id in [1, 2, 3] {
            assert!(!db.items[&id].extra.contains_key("review_scores_tries") && !db.items[&id].extra.contains_key("review_scores_at"), "item {id}");
        }
        assert_eq!(db.items[&1].extra["ratings"], json!({"imdb": {"score": 7.1}}), "Wikidata's answer replaces its scores, IMDb's stays");
        assert_eq!(db.items[&2].extra["ratings"], json!({"imdb": {"score": 7.1}}));
        assert_eq!(db.items[&3].extra["ratings"]["metacritic"]["score"], "49/100", "locked ratings were changed");
        assert_eq!(db.items[&4].extra["review_scores_tries"], 1, "a title not due was asked");
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }
}
