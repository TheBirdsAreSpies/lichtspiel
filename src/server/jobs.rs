//! Background jobs on the library: finding intros and credits, IMDb ratings, and cancelling a running job.

use super::*;

impl App {
    /// "Detect credits": looks for end credits in the given items' files (on a
    /// background thread, shown as a job in the web app): chapters named like
    /// "Credits" first, else the picture of the last part of the video. It skips libraries with
    /// credits detection off and, unless `force`, files that are already up to
    /// date or failed more than 3 times. Returns how many videos it will check.
    /// `manual`: started by hand (lifts the pause a cancelled automatic run left, and does not give way to
    /// details); `force`: every video again, also those already looked at.
    pub fn detect_credits(self: &Arc<Self>, ids: Vec<u64>, manual: bool, force: bool) -> Result<usize, String> {
        if manual {
            self.auto_paused.store(false, AtomicOrdering::SeqCst);
        }
        let mut job = self.job.lock().unwrap();
        if job.is_some() {
            return Err("Another job (credits detection or ratings) is already running; try again in a moment".into());
        }
        let (files, ffmpeg, ffprobe, picture) = {
            let db = self.db.lock().unwrap();
            if db.settings.credits_markers_behaviour == "never" {
                return Err("Credits markers are switched off in Settings (Generate credits video markers: never)".into());
            }
            let mut leaves = vec![];
            for id in ids {
                match db.items.get(&id) {
                    Some(i) if i.kind.playable() => leaves.push(id),
                    Some(_) => leaves.extend(db.leaves(id)),
                    None => {}
                }
            }
            let mut seen = std::collections::HashSet::new();
            let files: Vec<(u64, String, u64)> = leaves
                .iter()
                .filter_map(|l| db.items.get(l))
                // A file with several episodes is looked at once.
                .map(|i| db.file_owner(i))
                .filter(|i| seen.insert(i.id))
                .filter(|i| db.credits_on(i))
                // A split movie's credits are in its last part.
                .filter_map(|i| i.last_file().map(|f| (i, f)))
                .filter(|(_, f)| force || (f.credits_checked < db::CREDITS_DETECTOR_VERSION && f.credits_errors <= db::CREDITS_MAX_ERRORS))
                .map(|(i, f)| (i.id, f.path.clone(), if i.parts.is_empty() { f.duration_ms.max(i.duration_ms) } else { f.duration_ms }))
                .collect();
            (files, db.settings.ffmpeg.clone(), db.settings.ffprobe.clone(), db.settings.credits_from_picture)
        };
        let total = files.len();
        if total == 0 {
            return Err(if force { "No videos to check (or credits detection is off for this library)".into() } else { "Everything is already up to date".into() });
        }
        *job = Some(("Detecting credits".into(), 0, total));
        self.job_cancel.store(false, AtomicOrdering::SeqCst);
        self.job_yield.store(false, AtomicOrdering::SeqCst);
        self.job_auto.store(!manual, AtomicOrdering::SeqCst);
        drop(job);
        self.set_job_items("Detecting credits", &files.iter().map(|f| f.0).collect::<Vec<_>>());
        let app = self.clone();
        std::thread::spawn(move || {
            let (found, failed) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
            // The old Plex server's markers first (same file path): no need to search the picture for those.
            let old_db = crate::data::migrate::detect();
            if old_db.is_none() {
                elog!("credits detection: no old Plex database found (set OLD_SERVER), so every video is searched");
            }
            let from_plex = old_db
                .and_then(|p| crate::data::migrate::credits_by_path(&p, &app.data_dir.join("cache").join("old-markers")).map_err(|e| elog!("old server's credits markers: {e}")).ok())
                .unwrap_or_default();
            let taken = std::sync::atomic::AtomicUsize::new(0);
            elog!("credits detection: {} files with credits markers in the old server's database; {} videos to check", from_plex.len(), total);
            // Several files at once: each one is a separate ffmpeg that mostly waits for the disk.
            let (next, done) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
            let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 4);
            std::thread::scope(|sc| {
                for _ in 0..workers {
                    sc.spawn(|| loop {
                        if app.job_cancelled() {
                            break;
                        }
                        let n = next.fetch_add(1, AtomicOrdering::SeqCst);
                        let Some((id, path, duration)) = files.get(n) else { break };
                        let id = *id;
                        let r = match from_plex.get(path) {
                            Some(c) if !force => {
                                let t = taken.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                                if t % 1000 == 0 {
                                    elog!("credits detection: {t} videos took their markers from the old server so far");
                                }
                                Ok((c.clone(), "imported"))
                            }
                            _ => crate::library::scanner::find_credits(&ffmpeg, &ffprobe, path, *duration, picture),
                        };
                        if let Some(f) = app.db.lock().unwrap().items.get_mut(&id).and_then(|i| i.last_file_mut()) {
                            match r {
                                Ok((c, how)) => {
                                    found.fetch_add(usize::from(!c.is_empty()), AtomicOrdering::SeqCst);
                                    f.credits_ms = c;
                                    f.credits_source = how.into();
                                    f.credits_checked = db::CREDITS_DETECTOR_VERSION;
                                    f.credits_errors = 0;
                                }
                                Err(e) => {
                                    failed.fetch_add(1, AtomicOrdering::SeqCst);
                                    f.credits_errors += 1;
                                    elog!("credits detection for item {id}: {e}");
                                    if f.credits_errors > db::CREDITS_MAX_ERRORS {
                                        elog!("credits detection for item {id} has failed too many times; it will not be retried automatically");
                                    }
                                }
                            }
                        }
                        let d = done.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                        *app.job.lock().unwrap() = Some(("Detecting credits".into(), d, total));
                        // Kept now and then, so a restart during a long first run loses little.
                        if d % 50 == 0 { app.save(); }
                    });
                }
            });
            let (found, failed) = (found.into_inner(), failed.into_inner());
            elog!("credits detection ended: {} of {total} videos took the old server's markers, the rest was searched in the picture", taken.into_inner());
            app.save();
            *app.job.lock().unwrap() = None;
            let cancelled = app.job_cancel.swap(false, AtomicOrdering::SeqCst);
            app.job_auto.store(false, AtomicOrdering::SeqCst);
            // Stopped for the details: no result to report, the scheduler takes it up again later.
            if app.job_yield.swap(false, AtomicOrdering::SeqCst) {
                return;
            }
            let mut p = app.meta_progress.lock().unwrap();
            p.done += 1;
            let failed_txt = if failed > 0 { format!(", {failed} could not be read") } else { String::new() };
            p.last = json!({"id": null, "title": "Credits detection", "ok": failed == 0,
                "message": format!("Credits detection {}: credits found in {found} of {total} videos{failed_txt}", if cancelled { "cancelled" } else { "finished" }), "at": now()});
        });
        Ok(total)
    }


    /// "Detect intros": compares the sound at the start of every episode of a
    /// season with the others (intro.rs),
    /// on a background thread shown as a job. `ids` may be
    /// shows, seasons or episodes. Unless `force`, seasons whose episodes are
    /// all up to date are skipped ("Already up to date"). Returns how many
    /// episodes it will listen to.
    /// Asks the running job (credits, intros, analysis, optimizing) and the running scans to stop after the
    /// file they are on.
    pub fn cancel_job(&self) -> bool {
        let running = self.job.lock().unwrap().is_some();
        if running {
            self.job_cancel.store(true, AtomicOrdering::SeqCst);
            if self.job_auto.load(AtomicOrdering::SeqCst) {
                self.auto_paused.store(true, AtomicOrdering::SeqCst);
            }
        }
        // Details waiting for their turn are dropped too; the one being fetched right now finishes.
        let waiting = {
            let mut q = self.meta_queue.lock().unwrap();
            let n = q.len();
            q.clear();
            n > 0
        };
        let scans = {
            let s = self.scanning.lock().unwrap();
            self.scan_cancel.lock().unwrap().extend(s.iter().copied());
            !s.is_empty()
        };
        running || waiting || scans
    }


    /// A readable name for an item in lists of work: "Show · S1E2 Title" for an episode, else its title.
    pub fn label_of(db: &Db, id: u64) -> String {
        let Some(it) = db.items.get(&id) else { return format!("#{id}") };
        match it.kind {
            ItemKind::Episode => {
                let season = it.parent_id.and_then(|p| db.items.get(&p));
                let show = season.and_then(|s| s.parent_id).and_then(|p| db.items.get(&p));
                format!("{} \u{b7} S{}E{} {}", show.map(|s| s.title.as_str()).unwrap_or(""), season.and_then(|s| s.index).unwrap_or(0), it.index.unwrap_or(0), it.title)
            }
            ItemKind::Season => {
                let show = it.parent_id.and_then(|p| db.items.get(&p));
                format!("{} \u{b7} {}", show.map(|s| s.title.as_str()).unwrap_or(""), it.title)
            }
            _ => it.title.clone(),
        }
    }


    /// Remembers what the job `label` is going to work through, for the activity panel.
    pub fn set_job_items(&self, label: &str, ids: &[u64]) {
        let names: Vec<String> = {
            let db = self.db.lock().unwrap();
            ids.iter().map(|i| Self::label_of(&db, *i)).collect()
        };
        *self.job_items.lock().unwrap() = (label.to_string(), names, ids.to_vec());
    }


    /// About how many seconds the running job still needs, from its pace over the last ten minutes (the
    /// activity at the top asks every few seconds while it runs; a job that got faster or slower, such as
    /// seasons whose sound was read before followed by new ones, is soon followed). None until it has gone a
    /// little way.
    pub fn job_eta(&self) -> Option<u64> {
        const WINDOW: std::time::Duration = std::time::Duration::from_secs(600);
        let (label, done, total) = self.job.lock().unwrap().clone()?;
        let mut pace = self.job_pace.lock().unwrap();
        let now = std::time::Instant::now();
        let same = matches!(pace.as_ref(), Some((l, t, s)) if *l == label && *t == total && s.back().is_none_or(|b| done >= b.1));
        if !same {
            *pace = Some((label, total, [(now, done)].into()));
            return None;
        }
        let (_, _, seen) = pace.as_mut()?;
        seen.push_back((now, done));
        // (The oldest one inside the window stays as the start, and one before it while the window is young.)
        while seen.len() > 2 && seen.get(1).is_some_and(|s| now.duration_since(s.0) >= WINDOW) {
            seen.pop_front();
        }
        let (since, d0) = *seen.front()?;
        eta(done - d0, now.duration_since(since).as_secs_f64(), total.saturating_sub(done))
    }

    pub fn job_cancelled(&self) -> bool {
        self.job_cancel.load(AtomicOrdering::SeqCst)
    }


    /// `manual` and `force` as for detect_credits: `force` listens to every season again (and looks at every
    /// episode for a recap), else only seasons with an episode still waiting.
    pub fn detect_intros(self: &Arc<Self>, ids: Vec<u64>, manual: bool, force: bool) -> Result<usize, String> {
        if manual {
            self.auto_paused.store(false, AtomicOrdering::SeqCst);
        }
        use crate::library::intro;
        let mut job = self.job.lock().unwrap();
        if job.is_some() {
            return Err("Another job (credits or intro detection, or ratings) is already running; try again in a moment".into());
        }
        type Episode = (u64, String, u64, u64);
        let (seasons, ffmpeg): (Vec<(u64, Vec<Episode>)>, String) = {
            let db = self.db.lock().unwrap();
            if db.settings.intro_markers_behaviour == "never" {
                return Err("Intro markers are switched off in Settings (Generate intro video markers: never)".into());
            }
            let mut season_ids: Vec<u64> = vec![];
            // (One pass through the library for all seasons: a job may start with thousands of them.)
            let children = db.children_of_all();
            let kids = |id: u64| children.get(&id).map(|v| v.as_slice()).unwrap_or(&[]);
            for id in ids {
                let Some(it) = db.items.get(&id) else { continue };
                match it.kind {
                    ItemKind::Show => season_ids.extend(kids(id).iter().filter(|c| c.kind == ItemKind::Season).map(|c| c.id)),
                    ItemKind::Season => season_ids.push(id),
                    ItemKind::Episode => season_ids.extend(it.parent_id),
                    _ => {}
                }
            }
            let mut seen = std::collections::HashSet::new();
            season_ids.retain(|s| seen.insert(*s));
            let mut seasons = vec![];
            for sid in season_ids {
                let eps: Vec<&Item> = kids(sid).iter().copied().filter(|e| e.kind == ItemKind::Episode && e.file.is_some() && e.file_of().is_none() && db.intro_on(e)).collect();
                // One episode has nothing to be compared with.
                if eps.len() < 2 {
                    continue;
                }
                let stale = eps.iter().any(|e| e.file.as_ref().is_some_and(|f| {
                    (intro::is_due(f.intro_checked, !f.intro_ms.is_empty()) && f.intro_errors <= db::CREDITS_MAX_ERRORS) || intro::recap_due(f.recap_checked, f.recap_errors)
                }));
                if !force && !stale {
                    continue;
                }
                seasons.push((sid, eps.iter().filter_map(|e| e.file.as_ref().map(|f| (e.id, f.path.clone(), f.size, f.modified))).collect()));
            }
            (seasons, db.settings.ffmpeg.clone())
        };
        let total: usize = seasons.iter().map(|s| s.1.len()).sum();
        if total == 0 {
            return Err(if force { "No season with at least two episodes to compare (or intro detection is off for this library)".into() } else { "Everything is already up to date".into() });
        }
        *job = Some(("Detecting intros".into(), 0, total));
        self.job_cancel.store(false, AtomicOrdering::SeqCst);
        self.job_yield.store(false, AtomicOrdering::SeqCst);
        self.job_auto.store(!manual, AtomicOrdering::SeqCst);
        drop(job);
        self.set_job_items("Detecting intros", &seasons.iter().flat_map(|s| s.1.iter().map(|e| e.0)).collect::<Vec<_>>());
        let app = self.clone();
        let cache = self.data_dir.join("cache").join("intro");
        std::thread::spawn(move || {
            let (mut done, mut found, mut failed) = (0, 0, 0);
            // The old Plex server's intro markers first (same file path): those episodes are not listened to.
            let from_plex = crate::data::migrate::detect()
                .and_then(|p| crate::data::migrate::intros_by_path(&p, &app.data_dir.join("cache").join("old-markers")).map_err(|e| elog!("old server's intro markers: {e}")).ok())
                .unwrap_or_default();
            elog!("intro detection: {} files with intro markers in the old server's database; {total} episodes to check", from_plex.len());
            let mut taken = 0;
            'seasons: for (season, eps) in seasons {
                let (mut known, mut eps, compare_only) = split_known(eps, |e| from_plex.get(&e.1).is_some_and(|m| m.len() == 2));
                {
                    let mut db = app.db.lock().unwrap();
                    for (id, path, ..) in &known {
                        let Some(f) = db.items.get_mut(id).and_then(|i| i.file.as_mut()) else { continue };
                        f.intro_ms = from_plex.get(path).cloned().unwrap_or_default();
                        f.intro_checked = intro::DETECTOR_VERSION;
                        f.intro_errors = 0;
                        taken += 1;
                        found += 1;
                    }
                    // A single episode left has nothing to be compared with.
                    if eps.len() < 2 {
                        for (id, ..) in &eps {
                            if let Some(f) = db.items.get_mut(id).and_then(|i| i.file.as_mut()) {
                                f.intro_ms.clear();
                                f.intro_checked = intro::DETECTOR_VERSION;
                                f.intro_errors = 0;
                            }
                        }
                    }
                }
                done += known.len() - compare_only;
                known.clear();
                *app.job.lock().unwrap() = Some(("Detecting intros".into(), done, total));
                if eps.len() < 2 {
                    done += eps.len();
                    eps.clear();
                    if !app.find_recaps(season, &ffmpeg, &cache, force) {
                        break 'seasons;
                    }
                    continue;
                }
                // Several episodes at once: each one is a separate ffmpeg that mostly waits for the disk or the network.
                let results: Vec<std::sync::Mutex<Option<Result<Vec<u32>, String>>>> = eps.iter().map(|_| std::sync::Mutex::new(None)).collect();
                let (next, finished) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
                let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 4);
                std::thread::scope(|sc| {
                    for _ in 0..workers {
                        sc.spawn(|| loop {
                            // A season is only judged when all its episodes were listened to.
                            if app.job_cancelled() {
                                break;
                            }
                            let n = next.fetch_add(1, AtomicOrdering::SeqCst);
                            let Some((_, path, size, modified)) = eps.get(n) else { break };
                            let file = cache.join(intro::cache_name(path, *size, *modified));
                            let print = match intro::read_cached(&file) {
                                Some(p) => Ok(p),
                                None => intro::fingerprint_file(&ffmpeg, path).inspect(|p| intro::write_cached(&file, p)),
                            };
                            *results[n].lock().unwrap() = Some(print);
                            let d = finished.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                            *app.job.lock().unwrap() = Some(("Detecting intros".into(), (done + d.saturating_sub(compare_only)).min(total), total));
                        });
                    }
                });
                if app.job_cancelled() {
                    break 'seasons;
                }
                done += eps.len() - compare_only;
                let (mut prints, mut errors) = (vec![], vec![]);
                for r in results {
                    match r.into_inner().unwrap().unwrap_or_else(|| Err("not read".into())) {
                        Ok(p) => {
                            prints.push(p);
                            errors.push(None);
                        }
                        Err(e) => {
                            prints.push(vec![]);
                            errors.push(Some(e));
                        }
                    }
                }
                let intros = intro::detect_season(&prints);
                let mut db = app.db.lock().unwrap();
                for (((id, ..), found_intro), error) in eps.iter().zip(intros).zip(errors).skip(compare_only) {
                    let Some(f) = db.items.get_mut(id).and_then(|i| i.file.as_mut()) else { continue };
                    match error {
                        None => {
                            found += usize::from(found_intro.is_some());
                            f.intro_ms = found_intro.map(|(s, e)| vec![s, e]).unwrap_or_default();
                            f.intro_checked = intro::DETECTOR_VERSION;
                            f.intro_errors = 0;
                        }
                        Some(e) => {
                            failed += 1;
                            f.intro_errors += 1;
                            f.intro_ms.clear();
                            elog!("intro detection for item {id}: {e}");
                        }
                    }
                }
                drop(db);
                app.save();
                // The intros are known now, so they don't count as a recap.
                if !app.find_recaps(season, &ffmpeg, &cache, force) {
                    break 'seasons;
                }
            }
            elog!("intro detection ended: {taken} of {total} episodes took the old server's intro markers");
            app.save();
            *app.job.lock().unwrap() = None;
            let cancelled = app.job_cancel.swap(false, AtomicOrdering::SeqCst);
            app.job_auto.store(false, AtomicOrdering::SeqCst);
            if app.job_yield.swap(false, AtomicOrdering::SeqCst) {
                return;
            }
            let mut p = app.meta_progress.lock().unwrap();
            p.done += 1;
            let failed_txt = if failed > 0 { format!(", {failed} could not be read") } else { String::new() };
            p.last = json!({"id": null, "title": "Intro detection", "ok": failed == 0,
                "message": format!("Intro detection {}: intros found in {found} of {total} episodes{failed_txt}", if cancelled { "cancelled" } else { "finished" }), "at": now()});
        });
        Ok(total)
    }


    /// Recaps ("Previously on") of a season's episodes, after its intros were
    /// found: each episode's start against the whole sound of the one or two
    /// episodes before it (for the first one: the last episode of the season
    /// before). Specials are left out. False when the job was cancelled.
    ///
    /// Reading an episode's whole sound is the slow part (the whole file, often gigabytes), so several are
    /// read at a time, and an automatic run first tries two episodes of a season of more than four: when
    /// neither has a recap (and none of the season had one before), the others count as looked at without
    /// one, as a show either has "previously on" or not. Detection started by hand (`force`) looks at all.
    fn find_recaps(self: &Arc<Self>, season: u64, ffmpeg: &str, cache: &std::path::Path, force: bool) -> bool {
        use crate::library::intro;
        use std::sync::atomic::{AtomicUsize, Ordering};
        // id, path, size, modified
        type File = (u64, String, u64, u64);
        type Parts = Vec<(f32, f32)>;
        // (episode, its intro, the episodes before it with their intro and credits)
        type Task = (File, Parts, Vec<(File, Parts)>);
        type Found = Result<Option<(u64, u64)>, String>;
        // Specials (and a season without a number) are not searched for recaps; they count as looked at, or
        // their season stayed "waiting" for ever and the automatic run took it again every minute.
        let mut not_searched: Vec<u64> = vec![];
        let (tasks, sample): (Vec<Task>, Option<Vec<usize>>) = {
            let db = self.db.lock().unwrap();
            let Some(this) = db.items.get(&season) else { return true };
            let episodes = |sid: u64| -> Vec<&Item> { db.children(sid).into_iter().filter(|e| e.kind == ItemKind::Episode && e.file.is_some() && e.file_of().is_none()).collect() };
            let file = |e: &Item| e.file.as_ref().map(|f| (e.id, f.path.clone(), f.size, f.modified));
            let secs = |(s, e): (u64, u64)| (s as f32 / 1000.0, e as f32 / 1000.0);
            let intro_of = |e: &Item| -> Parts { db.intro_marker(e).map(secs).into_iter().collect() };
            let not_counted = |e: &Item| -> Parts {
                let mut v = intro_of(e);
                v.extend(db.credits_markers(e).first().map(|c| (*c as f32 / 1000.0, f32::MAX)));
                v
            };
            let number = this.index.unwrap_or(0);
            // The last episode of the season before (specials don't count).
            let before = this.parent_id.and_then(|show| {
                db.children(show).into_iter().filter(|s| s.kind == ItemKind::Season && s.index.is_some_and(|i| i > 0 && i < number)).max_by_key(|s| s.index)
            });
            let last_before: Option<&Item> = before.and_then(|s| episodes(s.id).into_iter().next_back());
            let eps = episodes(season);
            let mut tasks = vec![];
            let mut had_recap = false;
            for (k, e) in eps.iter().enumerate() {
                let Some(f) = e.file.as_ref() else { continue };
                had_recap |= !f.recap_ms.is_empty();
                if !db.intro_on(e) || (!force && !intro::recap_due(f.recap_checked, f.recap_errors)) {
                    continue;
                }
                if number == 0 {
                    not_searched.push(e.id);
                    continue;
                }
                let earlier: Vec<&Item> = if k > 0 { eps[k.saturating_sub(2)..k].to_vec() } else { last_before.into_iter().collect() };
                let Some(me) = file(e) else { continue };
                tasks.push((me, intro_of(e), earlier.into_iter().filter_map(|p| Some((file(p)?, not_counted(p)))).collect::<Vec<_>>()));
            }
            let sample = (!force && !had_recap && tasks.len() > 4)
                .then(|| tasks.iter().enumerate().filter(|(_, t)| !t.2.is_empty()).map(|(i, _)| i).take(2).collect::<Vec<usize>>())
                .filter(|s| s.len() == 2);
            (tasks, sample)
        };
        let print = |(_, path, size, modified): &File, whole: bool| -> Result<Vec<u32>, String> {
            let name = if whole { intro::cache_name_whole(path, *size, *modified) } else { intro::cache_name(path, *size, *modified) };
            let file = cache.join(name);
            match intro::read_cached(&file) {
                Some(p) => Ok(p),
                None if whole => intro::fingerprint_whole_file(ffmpeg, path).inspect(|p| intro::write_cached(&file, p)),
                None => intro::fingerprint_file(ffmpeg, path).inspect(|p| intro::write_cached(&file, p)),
            }
        };
        // The episodes' recaps; None when the job was cancelled meanwhile.
        let run = |todo: &[&Task]| -> Option<Vec<(u64, Found)>> {
            // Every fingerprint they need, each once (an episode is "before" two others), several at a time:
            // each is a separate ffmpeg that mostly waits for the disk or the network.
            let mut need: Vec<(&File, bool)> = vec![];
            for (me, _, earlier) in todo {
                if earlier.is_empty() {
                    continue;
                }
                if !need.iter().any(|(f, w)| f.0 == me.0 && !*w) {
                    need.push((me, false));
                }
                for (f, _) in earlier {
                    if !need.iter().any(|(g, w)| g.0 == f.0 && *w) {
                        need.push((f, true));
                    }
                }
            }
            let slots: Vec<std::sync::Mutex<Option<Result<Vec<u32>, String>>>> = need.iter().map(|_| std::sync::Mutex::new(None)).collect();
            let next = AtomicUsize::new(0);
            let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 4);
            std::thread::scope(|sc| {
                for _ in 0..workers {
                    sc.spawn(|| loop {
                        if self.job_cancelled() {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(&(f, whole)) = need.get(i) else { break };
                        *slots[i].lock().unwrap() = Some(print(f, whole));
                    });
                }
            });
            if self.job_cancelled() {
                return None;
            }
            let got: Vec<Result<Vec<u32>, String>> = slots.into_iter().map(|m| m.into_inner().unwrap_or_default().unwrap_or_else(|| Err("not read".into()))).collect();
            let at = |id: u64, whole: bool| -> Result<&Vec<u32>, String> {
                let i = need.iter().position(|(f, w)| f.0 == id && *w == whole).ok_or("not read")?;
                got[i].as_ref().map_err(|e| e.clone())
            };
            Some(todo.iter().map(|(me, skip, earlier)| {
                let found = (|| -> Found {
                    if earlier.is_empty() {
                        return Ok(None);
                    }
                    let head = at(me.0, false)?;
                    let mut list = vec![];
                    for (f, not) in earlier {
                        let whole = at(f.0, true).map_err(|e| format!("episode {} before it: {e}", f.0))?;
                        list.push((whole.as_slice(), not.clone()));
                    }
                    Ok(intro::find_recap(head, skip, &list))
                })();
                (me.0, found)
            }).collect())
        };
        let keep = |results: Vec<(u64, Found)>| {
            let mut db = self.db.lock().unwrap();
            for (id, result) in results {
                let Some(f) = db.items.get_mut(&id).and_then(|i| i.file.as_mut()) else { continue };
                match result {
                    Ok(r) => {
                        f.recap_ms = r.map(|(s, e)| vec![s, e]).unwrap_or_default();
                        f.recap_checked = intro::RECAP_VERSION;
                        f.recap_errors = 0;
                    }
                    Err(e) => {
                        f.recap_errors += 1;
                        elog!("recap detection for item {id}: {e}");
                    }
                }
            }
        };
        keep(not_searched.into_iter().map(|id| (id, Ok(None))).collect());
        match sample {
            Some(sample) => {
                let first: Vec<&Task> = sample.iter().map(|&i| &tasks[i]).collect();
                let Some(r) = run(&first) else { return false };
                // A recap in one of them, or one that could not be read: the whole season after all.
                let all = r.iter().any(|(_, x)| !matches!(x, Ok(None)));
                keep(r);
                let rest: Vec<&Task> = tasks.iter().enumerate().filter(|(i, _)| !sample.contains(i)).map(|(_, t)| t).collect();
                if all {
                    let Some(r) = run(&rest) else { return false };
                    keep(r);
                } else {
                    keep(rest.iter().map(|t| (t.0 .0, Ok(None))).collect());
                }
            }
            None => {
                let Some(r) = run(&tasks.iter().collect::<Vec<_>>()) else { return false };
                keep(r);
            }
        }
        self.save();
        true
    }


    /// Seasons still waiting for automatic intro detection (with at least two
    /// episodes, so there is something to compare): first those with an intro
    /// from an older detector, then those with an episode never looked at,
    /// newest first.
    pub fn intros_pending(&self) -> Vec<u64> {
        let db = self.db.lock().unwrap();
        if db.settings.intro_markers_behaviour == "never" {
            return vec![];
        }
        let mut due: Vec<(bool, u64, u64)> = db
            .items
            .values()
            // (A further version of an episode is not listened to, see `children`: counted here, its season
            // would wait for ever, and the scheduler would never get to what comes after the intros.)
            .filter(|i| i.kind == ItemKind::Episode && i.file_of().is_none() && !db.is_version(i) && db.intro_on(i))
            .filter_map(|i| {
                let f = i.file.as_ref()?;
                let wanted = (crate::library::intro::is_due(f.intro_checked, !f.intro_ms.is_empty()) && f.intro_errors <= db::CREDITS_MAX_ERRORS)
                    || crate::library::intro::recap_due(f.recap_checked, f.recap_errors);
                wanted.then_some((f.intro_checked == 0, i.added_at, i.parent_id?))
            })
            .collect();
        due.sort_by_key(|&(new, added, _)| (new, std::cmp::Reverse(added)));
        let mut seen = std::collections::HashSet::new();
        let mut v: Vec<u64> = due.into_iter().map(|d| d.2).filter(|s| seen.insert(*s)).collect();
        // Only seasons with two episodes or more (one has nothing to be compared with). Counted in one pass:
        // `children` for each season went through the whole library each time, which with thousands of seasons
        // waiting held the library for many seconds on every look (the activity panel asks every 3 s).
        let children = db.children_of_all();
        v.retain(|s| children.get(s).is_some_and(|c| c.iter().filter(|e| e.kind == ItemKind::Episode && e.file.is_some() && e.file_of().is_none()).count() >= 2));
        v
    }


    /// Videos still waiting for automatic credits detection.
    pub fn credits_pending(&self) -> Vec<u64> {
        let db = self.db.lock().unwrap();
        if db.settings.credits_markers_behaviour == "never" {
            return vec![];
        }
        db.items
            .values()
            .filter(|i| i.file_of().is_none() && db.credits_on(i))
            .filter(|i| i.last_file().is_some_and(|f| f.credits_checked < db::CREDITS_DETECTOR_VERSION && f.credits_errors <= db::CREDITS_MAX_ERRORS))
            .map(|i| i.id)
            .collect()
    }


    /// What waits for credits detection (videos) and intro detection (seasons), for the activity panel. Both
    /// go through the whole library, and the open panel asks every few seconds: counted again only after
    /// 20 seconds, or at once when a job starts or ends (what is planned changes then).
    pub fn pending_for_panel(&self) -> (Vec<u64>, Vec<u64>) {
        let job = self.job.lock().unwrap().as_ref().map(|j| j.0.clone()).unwrap_or_default();
        if let Some((at, j, credits, intros)) = self.pending_seen.lock().unwrap().as_ref() {
            if *j == job && at.elapsed() < Duration::from_secs(20) {
                return (credits.clone(), intros.clone());
            }
        }
        let (credits, intros) = (self.credits_pending(), self.intros_pending());
        *self.pending_seen.lock().unwrap() = Some((std::time::Instant::now(), job, credits.clone(), intros.clone()));
        (credits, intros)
    }


    /// IMDb ratings from IMDb's own ratings file, for every movie and show with
    /// an IMDb id. The file is downloaded again when it is a week old.
    pub fn update_imdb_ratings(self: &Arc<Self>, force: bool) -> Result<String, String> {
        self.imdb_update(force, crate::library::metadata::download_imdb_ratings)
    }


    /// Titles whose review scores Wikidata could not give when their details were fetched, due again
    /// (`review_scores_wait`), at most `limit` of them, the longest waiting first.
    pub fn review_scores_due(&self, t: u64, limit: usize) -> Vec<u64> {
        let db = self.db.lock().unwrap();
        let num = |i: &crate::data::db::Item, k: &str| i.extra.get(k).and_then(|v| v.as_u64());
        let mut due: Vec<(u64, u64)> = db.items.values()
            .filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Show))
            .filter_map(|i| {
                let tries = num(i, "review_scores_tries")?;
                let at = num(i, "review_scores_at").unwrap_or(0);
                (t.saturating_sub(at) >= crate::library::metadata::review_scores_wait(tries)).then_some((at, i.id))
            })
            .collect();
        due.sort();
        due.into_iter().take(limit).map(|(_, id)| id).collect()
    }


    /// Asks Wikidata again for the review scores of the titles it could not give them for (a few each
    /// time, see the background loop); stops at the first failure, as Wikidata is busy then.
    pub fn retry_review_scores(self: &Arc<Self>) {
        let ids = self.review_scores_due(now(), 10);
        if ids.is_empty() {
            return;
        }
        let on = self.settings().meta_ratings;
        for id in ids {
            let (ids, show) = {
                let db = self.db.lock().unwrap();
                let Some(it) = db.items.get(&id) else { continue };
                (it.extra.get("ids").cloned().unwrap_or(Value::Null), it.kind == ItemKind::Show)
            };
            let got = if on { Some(crate::library::metadata::scores_by_ids(&ids, show)) } else { None };
            let mut db = self.db.lock().unwrap();
            let Some(it) = db.items.get_mut(&id) else { continue };
            // (The title was matched again meanwhile: that fetch brought its own scores.)
            if it.extra.get("ids").cloned().unwrap_or(Value::Null) != ids {
                continue;
            }
            match got {
                Some(Err(e)) => {
                    let tries = it.extra.get("review_scores_tries").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
                    it.extra.insert("review_scores_tries".into(), json!(tries));
                    it.extra.insert("review_scores_at".into(), json!(now()));
                    let title = it.title.clone();
                    drop(db);
                    elog!("review scores for item {id} ({title}): {e}; asked again later");
                    self.save();
                    return;
                }
                Some(Ok(fresh)) if !it.locked.iter().any(|l| l == "ratings") => {
                    let old = it.extra.get("ratings").cloned().unwrap_or(Value::Null);
                    it.extra.insert("ratings".into(), crate::library::metadata::take_review_scores(&old, &fresh));
                }
                _ => {}
            }
            it.extra.remove("review_scores_tries");
            it.extra.remove("review_scores_at");
        }
        self.save();
    }


    /// The IMDb rating of one title from the ratings file already downloaded (none when the file is
    /// missing or switched off), with the file's stamp for `imdb_ratings_checked`. Used when details are
    /// fetched, so a refreshed title shows its IMDb rating at once instead of after the next run above.
    pub fn imdb_rating_now(&self, imdb: &str, settings: &crate::data::db::Settings) -> Option<(Value, u64)> {
        if !settings.imdb_ratings_file || !imdb.starts_with("tt") {
            return None;
        }
        let file = self.data_dir.join("cache").join("imdb-ratings.tsv.gz");
        let stamp = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        let wanted = std::collections::HashSet::from([imdb.to_string()]);
        let found = crate::library::metadata::read_imdb_ratings(&file, &wanted).ok()?;
        let score = found.get(imdb).map(|(r, n)| crate::library::metadata::imdb_score(*r, *n, imdb)).unwrap_or(Value::Null);
        Some((score, stamp))
    }


    pub(super) fn imdb_update(self: &Arc<Self>, force: bool, download: fn(&Path) -> Result<(), String>) -> Result<String, String> {
        use crate::library::metadata;
        let file = self.data_dir.join("cache").join("imdb-ratings.tsv.gz");
        let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        let stale = age.is_none_or(|a| a > Duration::from_secs(7 * 86400));
        let file_stamp = |f: &Path| std::fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let wanted: HashMap<String, Vec<u64>> = {
            let db = self.db.lock().unwrap();
            if !db.settings.imdb_ratings_file && !force {
                return Ok("IMDb ratings file is switched off".into());
            }
            let stamp = file_stamp(&file);
            let mut w: HashMap<String, Vec<u64>> = HashMap::new();
            for it in db.items.values().filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Show)) {
                let Some(imdb) = it.extra.get("ids").and_then(|i| i["imdb"].as_str()).filter(|s| s.starts_with("tt")) else { continue };
                let done = it.extra.get("imdb_ratings_checked").and_then(|v| v.as_u64()) == Some(stamp);
                if force || stale || !done {
                    w.entry(imdb.to_string()).or_default().push(it.id);
                }
            }
            w
        };
        if wanted.is_empty() {
            return Ok("IMDb ratings are up to date".into());
        }
        {
            let mut job = self.job.lock().unwrap();
            if job.is_some() {
                return Err("Another job is running".into());
            }
            *job = Some(("Updating IMDb ratings".into(), 0, wanted.len()));
        }
        let mut failed = None;
        let result = (|| {
            if stale || force {
                if let Err(e) = download(&file) {
                    if !file.exists() {
                        return Err(e);
                    }
                    // The old file is used, but the update counts as failed, so it waits before trying again.
                    failed = Some(e);
                }
            }
            let ids: std::collections::HashSet<String> = wanted.keys().cloned().collect();
            let found = metadata::read_imdb_ratings(&file, &ids)?;
            let stamp = file_stamp(&file);
            let mut db = self.db.lock().unwrap();
            for (imdb, items) in &wanted {
                for id in items {
                    let Some(it) = db.items.get_mut(id) else { continue };
                    if let Some((r, n)) = found.get(imdb) {
                        let mut ratings = it.extra.get("ratings").cloned().filter(|v| v.is_object()).unwrap_or(json!({}));
                        ratings["imdb"] = metadata::imdb_score(*r, *n, imdb);
                        it.extra.insert("ratings".into(), ratings);
                    }
                    it.extra.insert("imdb_ratings_checked".into(), json!(stamp));
                }
            }
            Ok(format!("IMDb ratings updated for {} of {} titles", found.len(), wanted.len()))
        })();
        let result = match (result, failed) {
            (Ok(m), Some(e)) => Err(format!("{e} ({m} from the old file)")),
            (r, _) => r,
        };
        self.save();
        *self.job.lock().unwrap() = None;
        let mut p = self.meta_progress.lock().unwrap();
        p.done += 1;
        p.last = json!({"id": null, "title": "IMDb ratings", "ok": result.is_ok(), "message": match &result { Ok(m) | Err(m) => m.clone() }, "at": now()});
        result
    }
}

/// The seconds `left` more steps take when `gone` steps took `secs`: only after at least 2 steps and half a
/// minute, so the first, often uneven steps don't give a wild guess.
pub fn eta(gone: usize, secs: f64, left: usize) -> Option<u64> {
    (gone >= 2 && secs >= 30.0 && left > 0).then(|| (secs / gone as f64 * left as f64).round() as u64)
}

#[cfg(test)]
mod eta_tests {
    #[test]
    fn the_time_left_follows_the_pace_so_far_once_there_is_one() {
        assert_eq!(super::eta(10, 60.0, 30), Some(180));
        assert_eq!(super::eta(1, 60.0, 30), None, "one step is no pace yet");
        assert_eq!(super::eta(10, 20.0, 30), None, "too soon");
        assert_eq!(super::eta(10, 60.0, 0), None, "nothing left");
    }
}

#[cfg(test)]
mod pending_tests {
    use super::*;
    use crate::data::db::{Item, MediaFile};
    use crate::server::tests::test_app;

    fn section(id: u64, kind: &str, on: bool) -> crate::data::db::Section {
        serde_json::from_value(json!({"id": id, "name": format!("s{id}"), "kind": kind, "paths": [], "created_at": 0, "intro_detection": on, "credits_detection": on})).unwrap()
    }
    fn item(id: u64, section: u64, kind: &str, title: &str, parent: Option<u64>, index: Option<u32>, file: Option<MediaFile>) -> Item {
        let mut it: Item = serde_json::from_value(json!({"id": id, "section_id": section, "kind": kind, "title": title, "sort_title": title, "added_at": id, "updated_at": 0})).unwrap();
        (it.parent_id, it.index, it.file) = (parent, index, file);
        it
    }
    /// A file whose intro was looked at by detector `intro` (with an intro found or not) and recap detector `recap`.
    fn ep_file(intro: u32, has_intro: bool, recap: u32) -> Option<MediaFile> {
        Some(MediaFile { path: "/x.mkv".into(), intro_checked: intro, intro_ms: if has_intro { vec![1000, 2000] } else { vec![] }, recap_checked: recap, credits_checked: 1, ..Default::default() })
    }

    #[test]
    fn seasons_wait_for_intro_detection_old_detector_first_then_the_newest_and_only_with_two_episodes() {
        let (app, root) = test_app("intros-pending");
        let (d, r) = (crate::library::intro::DETECTOR_VERSION, crate::library::intro::RECAP_VERSION);
        {
            let mut db = app.db.lock().unwrap();
            db.settings.intro_markers_behaviour = "asap".into();
            db.sections = vec![section(1, "show", true), section(2, "show", false)];
            let mut add = |i: Item| { db.items.insert(i.id, i); };
            add(item(100, 1, "show", "Lost", None, None, None));
            // Two episodes never looked at.
            add(item(101, 1, "season", "Season 1", Some(100), Some(1), None));
            add(item(102, 1, "episode", "a", Some(101), Some(1), ep_file(0, false, r)));
            add(item(103, 1, "episode", "b", Some(101), Some(2), ep_file(0, false, r)));
            // An intro from an older detector (added earlier, still first).
            add(item(51, 1, "season", "Season 2", Some(100), Some(2), None));
            add(item(52, 1, "episode", "a", Some(51), Some(1), ep_file(d - 1, true, r)));
            add(item(53, 1, "episode", "b", Some(51), Some(2), ep_file(d, true, r)));
            // An older detector that found nothing is not looked at again.
            add(item(54, 1, "season", "Season 3", Some(100), Some(3), None));
            add(item(55, 1, "episode", "a", Some(54), Some(1), ep_file(d - 1, false, r)));
            add(item(56, 1, "episode", "b", Some(54), Some(2), ep_file(d, false, r)));
            // One episode alone has nothing to be compared with; a second part of a file is no episode.
            add(item(107, 1, "season", "Season 4", Some(100), Some(4), None));
            add(item(108, 1, "episode", "a", Some(107), Some(1), ep_file(0, false, r)));
            let mut part = item(109, 1, "episode", "b", Some(107), Some(2), ep_file(0, false, r));
            part.extra.insert("file_of".into(), json!(108));
            add(part);
            // Given up on after too many errors, the recaps done.
            add(item(110, 1, "season", "Season 5", Some(100), Some(5), None));
            for id in [111, 112] {
                let mut f = ep_file(0, false, r).unwrap();
                f.intro_errors = 4;
                add(item(id, 1, "episode", "e", Some(110), Some(1), Some(f)));
            }
            // Only the recap detector is new: due as well.
            add(item(113, 1, "season", "Season 6", Some(100), Some(6), None));
            add(item(114, 1, "episode", "a", Some(113), Some(1), ep_file(d, false, r.saturating_sub(1))));
            add(item(115, 1, "episode", "b", Some(113), Some(2), ep_file(d, false, r)));
            // Both episodes done, only a further version of one never looked at: detection leaves versions out.
            add(item(116, 1, "season", "Season 7", Some(100), Some(7), None));
            add(item(117, 1, "episode", "a", Some(116), Some(1), ep_file(d, true, r)));
            add(item(118, 1, "episode", "b", Some(116), Some(2), ep_file(d, true, r)));
            let mut version = item(119, 1, "episode", "a", Some(116), Some(1), ep_file(0, false, 0));
            version.extra.insert("version_of".into(), json!(117));
            add(version);
            // A library with intro detection off.
            add(item(200, 2, "show", "Other", None, None, None));
            add(item(201, 2, "season", "Season 1", Some(200), Some(1), None));
            add(item(202, 2, "episode", "a", Some(201), Some(1), ep_file(0, false, r)));
            add(item(203, 2, "episode", "b", Some(201), Some(2), ep_file(0, false, r)));
        }
        let due = app.intros_pending();
        app.db.lock().unwrap().settings.intro_markers_behaviour = "never".into();
        let never = app.intros_pending();
        let _ = std::fs::remove_dir_all(&root);
        // (The recap only season's episode was never "new" either: it is with the older ones, the newest first.)
        assert_eq!(due, vec![113, 51, 101]);
        assert!(never.is_empty());
    }

    #[test]
    fn videos_wait_for_credits_detection_by_their_last_part_and_their_library_or_own_choice() {
        let (app, root) = test_app("credits-pending");
        let file = |checked: u32, errors: u32| Some(MediaFile { path: "/x.mkv".into(), credits_checked: checked, credits_errors: errors, ..Default::default() });
        {
            let mut db = app.db.lock().unwrap();
            db.settings.credits_markers_behaviour = "asap".into();
            db.sections = vec![section(1, "movie", true), section(2, "movie", false)];
            let mut add = |i: Item| { db.items.insert(i.id, i); };
            add(item(1, 1, "movie", "never looked at", None, None, file(0, 0)));
            add(item(2, 1, "movie", "done", None, None, file(1, 0)));
            add(item(3, 1, "movie", "given up", None, None, file(0, 4)));
            add(item(4, 1, "movie", "three errors, once more", None, None, file(0, 3)));
            add(item(5, 2, "movie", "library off", None, None, file(0, 0)));
            let mut on = item(6, 2, "movie", "on for itself", None, None, file(0, 0));
            on.extra.insert("credits_detection".into(), json!("on"));
            add(on);
            let mut off = item(7, 1, "movie", "off for itself", None, None, file(0, 0));
            off.extra.insert("credits_detection".into(), json!("off"));
            add(off);
            // The credits are in the last part.
            let mut split = item(8, 1, "movie", "two parts", None, None, file(1, 0));
            split.parts = vec![file(0, 0).unwrap()];
            add(split);
            let mut part = item(9, 1, "movie", "a part", None, None, file(0, 0));
            part.extra.insert("file_of".into(), json!(1));
            add(part);
            add(item(10, 1, "movie", "no file", None, None, None));
        }
        let mut due = app.credits_pending();
        due.sort();
        app.db.lock().unwrap().settings.credits_markers_behaviour = "never".into();
        let never = app.credits_pending();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(due, vec![1, 4, 6, 8]);
        assert!(never.is_empty());
    }

    #[test]
    fn the_activity_panel_counts_again_only_after_a_while_or_when_a_job_starts() {
        let (app, root) = test_app("pending-panel");
        let file = Some(MediaFile { path: "/x.mkv".into(), ..Default::default() });
        {
            let mut db = app.db.lock().unwrap();
            db.settings.credits_markers_behaviour = "asap".into();
            db.sections = vec![section(1, "movie", true)];
            db.items.insert(1, item(1, 1, "movie", "a", None, None, file.clone()));
        }
        let first = app.pending_for_panel();
        app.db.lock().unwrap().items.insert(2, item(2, 1, "movie", "b", None, None, file));
        let cached = app.pending_for_panel();
        *app.job.lock().unwrap() = Some(("Detecting credits".into(), 0, 2));
        let started = app.pending_for_panel();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(first.0, vec![1]);
        assert_eq!(cached.0, vec![1], "counted again on every look");
        let mut now = started.0;
        now.sort();
        assert_eq!(now, vec![1, 2], "a job started and the plan was not counted again");
    }

    #[test]
    fn work_is_named_with_its_show_and_season() {
        let (app, root) = test_app("label-of");
        {
            let mut db = app.db.lock().unwrap();
            db.items.insert(1, item(1, 1, "show", "Lost", None, None, None));
            db.items.insert(2, item(2, 1, "season", "Season 1", Some(1), Some(1), None));
            db.items.insert(3, item(3, 1, "episode", "Pilot", Some(2), Some(4), None));
            db.items.insert(4, item(4, 1, "movie", "Heat", None, None, None));
            // An episode whose season is gone.
            db.items.insert(5, item(5, 1, "episode", "Lone", Some(99), None, None));
        }
        app.set_job_items("Detecting intros", &[3, 2, 4, 5, 77]);
        let (label, names, ids) = app.job_items.lock().unwrap().clone();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(label, "Detecting intros");
        assert_eq!(names, ["Lost \u{b7} S1E4 Pilot", "Lost \u{b7} Season 1", "Heat", " \u{b7} S0E0 Lone", "#77"]);
        assert_eq!(ids, [3, 2, 4, 5, 77]);
    }

    #[test]
    fn cancelling_stops_the_job_drops_waiting_details_and_pauses_automatic_runs() {
        let (app, root) = test_app("cancel-job");
        let nothing = app.cancel_job();
        let cancelled_nothing = app.job_cancelled();
        app.meta_queue.lock().unwrap().extend([(1, false), (2, true)]);
        let waiting = app.cancel_job();
        let queue_left = app.meta_queue.lock().unwrap().len();
        let paused_by_details = app.auto_paused.load(AtomicOrdering::SeqCst);
        // A job started by hand: stopped, nothing paused.
        *app.job.lock().unwrap() = Some(("Analyzing".into(), 1, 3));
        let by_hand = (app.cancel_job(), app.job_cancelled(), app.auto_paused.load(AtomicOrdering::SeqCst));
        // An automatic one: what runs by itself waits until a restart or a start by hand.
        app.job_cancel.store(false, AtomicOrdering::SeqCst);
        app.job_auto.store(true, AtomicOrdering::SeqCst);
        let auto = (app.cancel_job(), app.job_cancelled(), app.auto_paused.load(AtomicOrdering::SeqCst));
        let _ = std::fs::remove_dir_all(&root);
        assert!(!nothing && !cancelled_nothing);
        assert!(waiting && queue_left == 0 && !paused_by_details);
        assert_eq!(by_hand, (true, true, false));
        assert_eq!(auto, (true, true, true));
    }
}

/// Intro, recap and credits detection run as jobs. Without an ffmpeg: the intros come from sound
/// fingerprints put into the cache beforehand (as an earlier run leaves them), and what has none fails.
#[cfg(test)]
mod detection_tests {
    use super::*;
    use crate::library::intro::{self, tests::tune};
    use crate::server::tests::test_app;

    /// A show (1) with season 1 (10: episodes 11–13) and season 2 (20: episodes 21, 22), files of their own.
    fn show(name: &str) -> (Arc<App>, PathBuf) {
        let (app, root) = test_app(name);
        let media = root.join("serien");
        std::fs::create_dir_all(&media).unwrap();
        let mut db = app.db.lock().unwrap();
        db.settings.ffmpeg = root.join("no-ffmpeg").to_string_lossy().to_string();
        db.settings.ffprobe = root.join("no-ffprobe").to_string_lossy().to_string();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Serien", "kind": "show", "intro_detection": true, "credits_detection": true, "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
        let item = |id: u64, kind: &str, parent: Option<u64>, index: u32| -> Item {
            serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "parent_id": parent, "title": format!("{kind} {id}"), "sort_title": "x", "index": index, "added_at": 0, "updated_at": 0})).unwrap()
        };
        db.items.insert(1, item(1, "show", None, 0));
        for (sid, n, eps) in [(10u64, 1u32, vec![11u64, 12, 13]), (20, 2, vec![21, 22])] {
            db.items.insert(sid, item(sid, "season", Some(1), n));
            for (k, id) in eps.into_iter().enumerate() {
                let mut e = item(id, "episode", Some(sid), k as u32 + 1);
                e.file = Some(db::MediaFile { path: media.join(format!("{id}.mkv")).to_string_lossy().to_string(), size: 1000 + id, modified: 5, duration_ms: 1_500_000, ..Default::default() });
                db.items.insert(id, e);
            }
        }
        drop(db);
        (app, root)
    }

    /// Puts an episode's sound into the cache: a different opening of `cold` seconds, the season's intro, its own story.
    fn cache_sound(app: &App, id: u64, cold: f32, theme: &[f32]) {
        let mut s = tune(cold, id);
        s.extend_from_slice(theme);
        s.extend(tune(50.0, id + 100));
        let print = intro::fingerprint(&s);
        let f = app.db.lock().unwrap().items[&id].file.clone().unwrap();
        let dir = app.data_dir.join("cache").join("intro");
        std::fs::create_dir_all(&dir).unwrap();
        // (Short "episodes": the start and the whole sound are the same.)
        intro::write_cached(&dir.join(intro::cache_name(&f.path, f.size, f.modified)), &print);
        intro::write_cached(&dir.join(intro::cache_name_whole(&f.path, f.size, f.modified)), &print);
    }

    fn wait(app: &App) -> Value {
        let start = std::time::Instant::now();
        while app.job.lock().unwrap().is_some() {
            assert!(start.elapsed().as_secs() < 120, "the job did not end");
            std::thread::sleep(Duration::from_millis(30));
        }
        app.meta_progress.lock().unwrap().last.clone()
    }

    fn file(app: &App, id: u64) -> db::MediaFile { app.db.lock().unwrap().items[&id].file.clone().unwrap() }

    #[test]
    fn intros_are_found_per_season_from_the_sound_and_a_season_not_read_is_tried_again() {
        let (app, root) = show("intros");
        let theme = tune(35.0, 7);
        for (id, cold) in [(11, 12.0), (12, 30.0), (13, 20.0)] {
            cache_sound(&app, id, cold, &theme);
        }
        assert_eq!(app.detect_intros(vec![1], true, false), Ok(5));
        let last = wait(&app);
        assert_eq!(last["message"], "Intro detection finished: intros found in 3 of 5 episodes, 2 could not be read");
        assert_eq!(last["ok"], false);
        for (id, cold) in [(11u64, 12.0f32), (12, 30.0), (13, 20.0)] {
            let f = file(&app, id);
            assert_eq!(f.intro_ms.len(), 2, "no intro in episode {id}");
            assert!((f.intro_ms[0] as f32 / 1000.0 - cold).abs() < 2.5, "episode {id}: intro at {:?}", f.intro_ms);
            assert_eq!((f.intro_checked, f.intro_errors), (intro::DETECTOR_VERSION, 0));
            // Looked at for a recap too: none (each story is its own).
            assert_eq!((f.recap_checked, f.recap_ms.len()), (intro::RECAP_VERSION, 0), "episode {id}");
        }
        for id in [21, 22] {
            let f = file(&app, id);
            assert_eq!((f.intro_errors, f.intro_ms.len()), (1, 0), "episode {id}");
        }
        // Up to date: only the season that could not be read is taken again.
        assert_eq!(app.detect_intros(vec![1], true, false), Ok(2));
        wait(&app);
        assert_eq!(file(&app, 21).intro_errors, 2);
        // An episode or a season alone means its season.
        assert_eq!(app.detect_intros(vec![12], true, true), Ok(3));
        wait(&app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn intro_detection_is_refused_when_switched_off_busy_or_with_nothing_to_compare() {
        let (app, root) = show("intros-refused");
        app.db.lock().unwrap().settings.intro_markers_behaviour = "never".into();
        assert!(app.detect_intros(vec![1], true, false).unwrap_err().starts_with("Intro markers are switched off"));
        app.db.lock().unwrap().settings.intro_markers_behaviour = "always".into();
        *app.job.lock().unwrap() = Some(("Scanning".into(), 0, 1));
        assert!(app.detect_intros(vec![1], true, false).unwrap_err().starts_with("Another job"));
        *app.job.lock().unwrap() = None;
        // Only one episode left in each season: nothing to compare with.
        {
            let mut db = app.db.lock().unwrap();
            for id in [12, 13, 22] { db.items.remove(&id); }
        }
        assert_eq!(app.detect_intros(vec![1], true, false), Err("Everything is already up to date".into()));
        assert!(app.detect_intros(vec![1], true, true).unwrap_err().starts_with("No season with at least two episodes"));
        // The library with intro detection off.
        let (app, root2) = show("intros-off");
        app.db.lock().unwrap().sections[0].intro_detection = false;
        assert!(app.detect_intros(vec![10], true, true).unwrap_err().starts_with("No season"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn credits_detection_counts_files_it_cannot_read_and_gives_up_on_them_after_a_few_tries() {
        let (app, root) = show("credits");
        assert_eq!(app.detect_credits(vec![10], true, false), Ok(3));
        let last = wait(&app);
        assert_eq!(last["message"], "Credits detection finished: credits found in 0 of 3 videos, 3 could not be read");
        assert_eq!(file(&app, 11).credits_errors, 1);
        // Tried again until it failed too often; by hand with "force" still.
        for id in [11, 12, 13] {
            app.db.lock().unwrap().items.get_mut(&id).unwrap().file.as_mut().unwrap().credits_errors = db::CREDITS_MAX_ERRORS + 1;
        }
        assert_eq!(app.detect_credits(vec![10], true, false), Err("Everything is already up to date".into()));
        assert_eq!(app.detect_credits(vec![1], true, true), Ok(5), "the whole show, both seasons");
        wait(&app);
        // A title with it off, the setting "never", another job.
        app.db.lock().unwrap().items.get_mut(&21).unwrap().extra.insert("credits_detection".into(), json!("off"));
        assert_eq!(app.detect_credits(vec![21, 99], true, true), Err("No videos to check (or credits detection is off for this library)".into()));
        *app.job.lock().unwrap() = Some(("Scanning".into(), 0, 1));
        assert!(app.detect_credits(vec![22], true, true).unwrap_err().starts_with("Another job"));
        *app.job.lock().unwrap() = None;
        app.db.lock().unwrap().settings.credits_markers_behaviour = "never".into();
        assert!(app.detect_credits(vec![22], true, true).unwrap_err().starts_with("Credits markers are switched off"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_automatic_run_steps_aside_for_details_and_says_nothing() {
        let (app, root) = show("credits-yield");
        // Started by itself (not by hand): details waiting make it stop after the file it is on.
        assert_eq!(app.detect_credits(vec![1], false, true), Ok(5));
        // (The library held meanwhile, so no file is finished before.)
        let held = app.db.lock().unwrap();
        app.yield_to_details();
        assert!(app.job_cancelled());
        let before = app.meta_progress.lock().unwrap().done;
        drop(held);
        wait(&app);
        assert_eq!(app.meta_progress.lock().unwrap().done, before, "a run that gave way reported a result");
        assert!(!app.job_auto.load(AtomicOrdering::SeqCst));
        // One started by hand does not give way.
        assert_eq!(app.detect_credits(vec![1], true, true), Ok(5));
        let held = app.db.lock().unwrap();
        app.yield_to_details();
        assert!(!app.job_cancelled());
        drop(held);
        assert_eq!(wait(&app)["message"], "Credits detection finished: credits found in 0 of 5 videos, 5 could not be read");
        let _ = std::fs::remove_dir_all(&root);
    }
}
