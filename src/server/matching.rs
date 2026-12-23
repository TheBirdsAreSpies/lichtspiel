//! Matching titles with an online details source: looking them up, applying the details, undoing a match,
//! and the pictures that come with them.

use super::*;

/// What one turn of the details worker did.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    /// The queue was empty.
    Idle,
    /// A title left out (details switched off).
    Skipped,
    /// A title looked up, or put back as another worker is on it.
    Worked,
}

impl App {
    /// Where a person's shared photo is kept.
    pub fn person_photo(&self, key: &str) -> PathBuf {
        self.data_dir.join("metadata").join("people").join(format!("{key}.jpg"))
    }


    /// Deletes saved posters, backgrounds, stills and actor photos that aren't
    /// real photos. Returns the movies and shows they belonged to.
    pub fn remove_broken_pictures(&self) -> Vec<u64> {
        // Only our own saved pictures: files in the user's media folders are never touched.
        let bad = |p: &str| Path::new(p).starts_with(&self.data_dir) && Path::new(p).is_file() && crate::library::metadata::file_image_type(Path::new(p)).is_none();
        let mut tops = HashSet::new();
        let mut db = self.db.lock().unwrap();
        let ids: Vec<u64> = db.items.values().filter(|it| it.poster.as_deref().is_some_and(bad) || it.extra.get("art").and_then(|v| v.as_str()).is_some_and(bad)).map(|it| it.id).collect();
        for id in ids {
            let top = Self::top_level(&db, id).unwrap_or(id);
            let Some(it) = db.items.get_mut(&id) else { continue };
            if let Some(p) = it.poster.clone().filter(|p| bad(p)) {
                let _ = std::fs::remove_file(&p);
                it.poster = None;
                tops.insert(top);
            }
            if let Some(p) = it.extra.get("art").and_then(|v| v.as_str()).map(String::from).filter(|p| bad(p)) {
                let _ = std::fs::remove_file(&p);
                it.extra.remove("art");
                tops.insert(top);
            }
        }
        drop(db);
        if let Ok(rd) = std::fs::read_dir(self.data_dir.join("metadata")) {
            for e in rd.flatten() {
                let Ok(files) = std::fs::read_dir(e.path().join("cast")) else { continue };
                for f in files.flatten() {
                    if bad(&f.path().to_string_lossy()) {
                        let _ = std::fs::remove_file(f.path());
                        if let Some(id) = e.file_name().to_str().and_then(|s| s.parse::<u64>().ok()) {
                            tops.insert(id);
                        }
                    }
                }
            }
        }
        let mut v: Vec<u64> = tops.into_iter().collect();
        v.sort();
        if !v.is_empty() {
            self.save();
            for id in &v {
                let _ = std::fs::remove_file(self.data_dir.join("cache").join("thumbs").join(format!("{id}.jpg")));
            }
        }
        v
    }


    /// Asks metadata plugins about new items and merges their answers.
    pub fn lookup_metadata(self: &Arc<Self>, ids: &[u64]) {
        let listeners = self.listeners("metadata.lookup");
        if listeners.is_empty() {
            return;
        }
        for id in ids {
            let data = {
                let db = self.db.lock().unwrap();
                let Some(it) = db.items.get(id) else { continue };
                // Plugins switched off for the library (its details sources).
                if !db.source_on(it.section_id, "plugins") { continue; }
                let mut v = serde_json::to_value(it).unwrap_or(Value::Null);
                // The library's name, so a plugin can be meant for some libraries only (e.g. "Anime").
                if let Some(s) = db.sections.iter().find(|s| s.id == it.section_id) {
                    v["section_name"] = json!(s.name);
                }
                if let Some(parent) = it.parent_id.and_then(|p| db.items.get(&p)) {
                    v["parent_title"] = json!(parent.title);
                    if let Some(gp) = parent.parent_id.and_then(|g| db.items.get(&g)) {
                        v["show_title"] = json!(gp.title);
                    }
                }
                v
            };
            for (pl, settings) in &listeners {
                match plugins::invoke(pl, settings, "metadata.lookup", &data, &self.server_info_for(pl)) {
                    Ok(answer) => {
                        if let Some(meta) = answer.get("metadata") {
                            let mut db = self.db.lock().unwrap();
                            if let Some(it) = db.items.get_mut(id) {
                                apply_metadata(it, meta, false);
                            }
                        }
                        self.plugins.lock().unwrap().note(&pl.manifest.id, "metadata.lookup", true, format!("item {id}"));
                    }
                    Err(e) => self.plugins.lock().unwrap().note(&pl.manifest.id, "metadata.lookup", false, e),
                }
            }
        }
    }


    /// An id tag ("{imdb-tt0068646}", "{tmdb-238}", "{tvdb-81189}") in the names
    /// below the library folder: for a movie its file name and folders, for a show
    /// its own folder (an episode's file name may carry the episode's id instead).
    pub fn id_tag_of(db: &Db, it: &Item) -> Option<(&'static str, String)> {
        let path = match it.kind {
            ItemKind::Movie => it.file.as_ref()?.path.clone(),
            ItemKind::Show => db.leaves(it.id).iter().filter_map(|l| db.items.get(l)?.file.as_ref().map(|f| f.path.clone())).next()?,
            _ => return None,
        };
        let path = Path::new(&path);
        let section = db.sections.iter().find(|s| s.id == it.section_id)?;
        let rel = section.paths.iter().find_map(|r| path.strip_prefix(r).ok()).unwrap_or(path);
        let names: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
        let names: Vec<&String> = match it.kind {
            ItemKind::Show if names.len() >= 2 => vec![&names[0]],
            ItemKind::Show => vec![],
            _ => names.iter().rev().collect(),
        };
        // Without a tag in the names, an id in an NFO file next to the video, then the match Plex made
        // (kept by the import) decides.
        // (A TMDB id first with a TMDB key; without one IMDb's, which Wikidata and TVmaze know best.)
        let order = if db.settings.tmdb_api_key.trim().is_empty() { ["imdb", "tvdb", "tmdb"] } else { ["tmdb", "imdb", "tvdb"] };
        let nfo = it.extra.get("nfo_ids").and_then(|ids| order.into_iter().find_map(|k| {
            let v = match &ids[k] { Value::String(s) => s.trim().to_string(), Value::Number(n) => n.to_string(), _ => return None };
            Some((k, v)).filter(|(_, v)| !v.is_empty())
        }));
        names.into_iter().find_map(|n| scanner::id_tag(n)).or(nfo).or_else(|| {
            let p = it.extra.get("plex_id")?;
            let src = match p["source"].as_str()? { "imdb" => "imdb", "tmdb" => "tmdb", "tvdb" => "tvdb", _ => return None };
            Some((src, p["id"].as_str()?.to_string()))
        })
    }


    /// Title and year from the folder a movie's file is in, when that folder holds
    /// only this movie (not the library folder itself, not a folder of many movies).
    pub fn folder_title(db: &Db, it: &Item) -> Option<(String, Option<u32>)> {
        if it.kind != ItemKind::Movie {
            return None;
        }
        let path = Path::new(&it.file.as_ref()?.path);
        let section = db.sections.iter().find(|s| s.id == it.section_id)?;
        let is_root = |d: &Path| section.paths.iter().any(|r| scanner_same_dir(Path::new(r), d));
        let mut dir = path.parent()?;
        if is_root(dir) {
            return None;
        }
        // Parts of the same movie ("… - pt1", "… - pt2") do not count as other movies.
        let base = |p: &Path| p.file_stem().map(|s| scanner::split_part(&s.to_string_lossy()).0.to_lowercase()).unwrap_or_default();
        let mine = base(path);
        let others = db.items.values().filter(|o| o.id != it.id && o.kind == ItemKind::Movie)
            .filter_map(|o| o.file.as_ref().map(|f| Path::new(&f.path)))
            .filter(|p| p.parent() == Some(dir) && base(p) != mine).count();
        if others > 0 {
            return None;
        }
        // A folder that says nothing about the movie ("CD1", "Disc 2", or named like the
        // file itself: "Der Pate (1972)/funxd/funxd.mkv"): its parent's name is the title.
        let file_title = scanner::parse_title_year(&mine).0.to_lowercase();
        for _ in 0..2 {
            let name = dir.file_name()?.to_string_lossy().to_string();
            let (t, _) = scanner::parse_title_year(&name);
            let generic = t.trim().is_empty() || t.to_lowercase() == file_title || is_disc_folder(&name);
            match dir.parent() {
                Some(up) if generic && !is_root(up) && up.file_name().is_some() => dir = up,
                _ => break,
            }
        }
        let (title, year) = scanner::parse_title_year(&dir.file_name()?.to_string_lossy());
        Some((title, year)).filter(|(t, _)| !t.trim().is_empty() && t.to_lowercase() != file_title)
    }


    /// The movie, show or other video an item belongs to (itself for movies and shows).
    pub fn top_level(db: &Db, id: u64) -> Option<u64> {
        let mut cur = db.items.get(&id)?;
        while let Some(p) = cur.parent_id.and_then(|p| db.items.get(&p)) {
            cur = p;
        }
        Some(cur.id)
    }


    /// Puts movies and shows (found from any of their items) in line for online details.
    pub fn queue_online_details(&self, ids: &[u64], force: bool) {
        let tops: Vec<u64> = {
            let db = self.db.lock().unwrap();
            if !db.settings.metadata_enabled && !force {
                return;
            }
            let mut t: Vec<u64> = ids.iter().filter_map(|i| Self::top_level(&db, *i)).collect();
            t.sort();
            t.dedup();
            t.retain(|i| db.items.get(i).is_some_and(|it| matches!(it.kind, ItemKind::Movie | ItemKind::Show) || music_lookup_on(&db, it)));
            t
        };
        let mut q = self.meta_queue.lock().unwrap();
        let before = q.len();
        for id in tops {
            if !q.iter().any(|(i, _)| *i == id) {
                q.push_back((id, force));
            }
        }
        let added = q.len() > before;
        drop(q);
        if added {
            self.yield_to_details();
        }
    }


    /// Details come before credits and intros: an automatic detection that is running steps aside after
    /// the file it is on and starts again once no details are waiting (the scheduler does that).
    pub fn yield_to_details(&self) {
        if !self.job_auto.load(AtomicOrdering::SeqCst) {
            return;
        }
        let detecting = self.job.lock().unwrap().as_ref().is_some_and(|j| j.0 == "Detecting credits" || j.0 == "Detecting intros");
        if detecting {
            self.job_yield.store(true, AtomicOrdering::SeqCst);
            self.job_cancel.store(true, AtomicOrdering::SeqCst);
        }
    }


    /// Queues every matched movie and show in the libraries `which` picks for a
    /// fresh download (after a language change). Returns how many were queued.
    pub fn refetch_details(&self, which: impl Fn(&Section) -> bool) -> usize {
        let ids: Vec<u64> = {
            let db = self.db.lock().unwrap();
            let secs: Vec<u64> = db.sections.iter().filter(|s| which(s)).map(|s| s.id).collect();
            db.items
                .values()
                .filter(|i| secs.contains(&i.section_id) && matches!(i.kind, ItemKind::Movie | ItemKind::Show | ItemKind::Artist))
                .filter(|i| i.extra.get("metadata_status").and_then(|v| v.as_str()) == Some("matched"))
                .map(|i| i.id)
                .collect()
        };
        self.queue_online_details(&ids, true);
        ids.len()
    }


    pub fn metadata_dir(&self, id: u64) -> PathBuf {
        self.data_dir.join("metadata").join(id.to_string())
    }


    /// Finds and applies online details for a movie or show, its seasons and
    /// episodes. `choice` = (source, id) from "Fix match"; otherwise the stored
    /// match is refreshed, or the best confident search result is taken.
    pub fn match_online(self: &Arc<Self>, id: u64, choice: Option<(String, String)>, force: bool) -> Result<String, String> {
        use crate::library::metadata;
        // Music has a lookup of its own (music_details.rs).
        if self.db.lock().unwrap().items.get(&id).is_some_and(|it| it.kind == ItemKind::Artist) {
            return self.match_music(id, choice, force);
        }
        let mut settings: crate::data::db::Settings;
        let (kind, title, year, stored, seasons, status_recent, folder, tag, unmatched_by_hand) = {
            let db = self.db.lock().unwrap();
            let it = db.items.get(&id).ok_or("No such item")?;
            // The library's own language and sources, else the server's.
            settings = db.settings_for_section(it.section_id);
            // A language chosen for this title wins.
            if let Some(l) = it.extra.get("language_override").and_then(|v| v.as_str()).filter(|l| db::LANGUAGES.iter().any(|x| x.0 == *l)) {
                settings.metadata_language = l.to_string();
            }
            if !matches!(it.kind, ItemKind::Movie | ItemKind::Show) {
                return Err("Details are looked up for movies and shows".into());
            }
            let s = |k: &str| it.extra.get(k).and_then(|v| v.as_str()).map(String::from);
            let stored = s("metadata_source").zip(s("metadata_id"));
            let seasons: Vec<u32> = db.children(id).iter().filter_map(|c| c.index).collect();
            // A miss from before the folder name was tried counts as not checked yet.
            let recent = s("metadata_status").as_deref() == Some("unmatched")
                && it.extra.get("match_version").and_then(|v| v.as_u64()) == Some(MATCH_VERSION)
                && it.extra.get("metadata_checked_at").and_then(|v| v.as_u64()).is_some_and(|t| now().saturating_sub(t) < 7 * 86400);
            // Use the name from the file, not a name a previous wrong match gave it.
            let title = s("file_title").unwrap_or_else(|| it.title.clone());
            let folder = Self::folder_title(&db, it).filter(|(t, _)| !t.eq_ignore_ascii_case(&title));
            let tag = Self::id_tag_of(&db, it);
            let by_hand = it.extra.get("unmatched_by_hand").and_then(|v| v.as_bool()) == Some(true);
            (it.kind, title, it.year, stored, seasons, recent, folder, tag, by_hand)
        };
        // An id in the file or folder name ("{imdb-tt0068646}") decides the match,
        // unless one is picked by hand in "Fix match".
        let tagged = match (&choice, &tag) {
            (None, Some((src, tid))) => match metadata::resolve_id(&settings, kind, src, tid) {
                Ok(x) => Some(x),
                Err(e) => {
                    elog!("details for item {id}: {{{src}-{tid}}}: {e}");
                    None
                }
            },
            _ => None,
        };
        if choice.is_none() && unmatched_by_hand {
            // Only "Refresh details" asked for by hand looks for a match again.
            if !force { return Err("The match was removed by hand; use Match… to pick one".into()); }
            if let Some(it) = self.db.lock().unwrap().items.get_mut(&id) { it.extra.remove("unmatched_by_hand"); }
        }
        if choice.is_none() && tagged.is_none() && stored.is_none() && status_recent && !force {
            return Err("No match was found recently; use Fix match".into());
        }
        let sources = metadata::online_sources(&settings, kind);
        if choice.is_none() && sources.is_empty() {
            return Err("No online source is switched on for this library".into());
        }
        // A match from a source switched off for the library since is looked for again.
        let stored = stored.filter(|(src, _)| choice.is_some() || sources.contains(&src.as_str()));
        // A match made before a TMDB key was entered (Wikidata, TVmaze), or from a source that now comes later
        // in the library's order, is moved to the first source when it finds the title for sure: those matches
        // often have no poster, and a refresh would keep them for ever.
        let stored = match stored {
            Some((ref src, _)) if choice.is_none() && tagged.is_none() && sources.first().is_some_and(|f| f != src) => {
                let better = metadata::search(&settings, kind, &title, year).ok()
                    .and_then(|c| c.into_iter().next()).filter(|c| Some(&c.source.as_str()) == sources.first() && metadata::acceptable(c));
                better.map(|c| (c.source, c.id)).or(stored)
            }
            other => other,
        };
        let (had_choice, had_tag, had_stored) = (choice.is_some(), tagged.is_some(), stored.is_some());
        let (source, mid) = match choice.or(tagged).or(stored) {
            Some(x) => x,
            None => {
                // Files are sometimes named after the release ("funxd.mkv"): then the
                // name of the movie's own folder ("Der Pate (1972)") is tried too, and
                // first when only the folder has a year.
                let pick = |r: &Result<Vec<metadata::Candidate>, String>| r.as_ref().ok().and_then(|c| c.first().cloned()).filter(metadata::acceptable);
                let folder_first = year.is_none() && folder.as_ref().is_some_and(|f| f.1.is_some());
                let by_folder = || folder.as_ref().map(|(ft, fy)| metadata::search(&settings, kind, ft, fy.or(year)));
                let mut found = None;
                let mut best = None;
                // A search that got no answer (no internet) is not a miss.
                let mut folder_failed = false;
                let mut by_folder_pick = || { let r = by_folder(); folder_failed |= matches!(r, Some(Err(_))); r.as_ref().and_then(pick) };
                if folder_first {
                    best = by_folder_pick();
                }
                if best.is_none() {
                    let r = metadata::search(&settings, kind, &title, year);
                    best = pick(&r);
                    found = Some(r);
                }
                if best.is_none() && !folder_first {
                    best = by_folder_pick();
                }
                let found = found.unwrap_or_else(|| Ok(vec![]));
                let tried = match &folder {
                    Some((ft, fy)) => format!("\"{title}\" or \"{ft}{}\"", fy.map(|y| format!(" ({y})")).unwrap_or_default()),
                    None => format!("\"{title}\""),
                };
                match best {
                    Some(b) => (b.source, b.id),
                    None => {
                        let mut db = self.db.lock().unwrap();
                        if let Some(it) = db.items.get_mut(&id).filter(|_| found.is_ok() && !folder_failed) {
                            it.extra.insert("metadata_status".into(), json!("unmatched"));
                            it.extra.insert("metadata_checked_at".into(), json!(now()));
                            it.extra.insert("match_version".into(), json!(MATCH_VERSION));
                        }
                        return Err(match found {
                            Err(e) => e,
                            Ok(c) if c.is_empty() => format!("Nothing found online for {tried}"),
                            Ok(c) => format!("No sure match for {tried} (closest: {} {})", c[0].title, c[0].year.map(|y| format!("({y})")).unwrap_or_default()),
                        });
                    }
                }
            }
        };
        let mut d = match metadata::fetch(&settings, kind, &source, &mid, &seasons) {
            Ok(d) => d,
            // The online entry is not there (any more, or it is of the other kind).
            Err(e) if e.ends_with("HTTP 404") => {
                if !had_choice && !had_tag && had_stored {
                    // The match kept from before is stale: forget it and look the title up again.
                    elog!("details for item {id}: {source}-{mid} is gone online; looking the title up again");
                    if let Some(it) = self.db.lock().unwrap().items.get_mut(&id) {
                        it.extra.remove("metadata_source");
                        it.extra.remove("metadata_id");
                    }
                    return self.match_online(id, None, force);
                }
                return Err(format!("{source}-{mid} was not found online (HTTP 404)"));
            }
            Err(e) => return Err(e),
        };
        // What the settings leave out (Settings → Metadata).
        if !settings.meta_cast {
            for k in ["cast", "directors", "writers", "producers", "creators"] { d.meta["extra"][k] = json!([]); }
        }
        if !settings.meta_artwork {
            d.poster_url = None;
            d.art_url = None;
            d.logo_url = None;
            for s in d.seasons.iter_mut() { s.poster_url = None; }
            for e in d.episodes.iter_mut() { e.still_url = None; }
        }
        if !settings.meta_episodes {
            d.seasons.clear();
            d.episodes.clear();
        }
        if !settings.meta_ratings {
            if let Some(o) = d.meta.as_object_mut() { o.remove("rating"); o.remove("audienceRating"); }
            if let Some(o) = d.meta["extra"].as_object_mut() { o.remove("ratings"); o.remove("review_scores_failed"); }
        }
        // Pictures (downloaded without holding the library lock).
        let dir = self.metadata_dir(id);
        let got = |url: &Option<String>, name: &str, dir: &Path| -> Option<String> {
            let dest = dir.join(name);
            url.as_ref().filter(|u| metadata::download(u, &dest)).map(|_| dest.to_string_lossy().to_string())
        };
        // Posters (of the title and its seasons) that are online but could not be downloaded: logged, and
        // tried again later (poster_retry_list).
        let mut posters_failed = 0;
        let mut got_poster = |url: &Option<String>, dir: &Path, what: &str| -> Option<String> {
            let dest = dir.join("poster.jpg");
            match metadata::download_why(url.as_ref()?, &dest) {
                Ok(()) => Some(dest.to_string_lossy().to_string()),
                Err(e) => {
                    elog!("poster for {what}: {e}; it is tried again later");
                    posters_failed += 1;
                    None
                }
            }
        };
        let poster = got_poster(&d.poster_url, &dir, &format!("item {id} ({title})"));
        let art = got(&d.art_url, "art.jpg", &dir);
        let logo = got(&d.logo_url, "logo.png", &dir);
        // Actor photos are kept on this server too (cast/0.jpg …), served at
        // /library/metadata/{id}/cast/{n}, so pages don't depend on other sites.
        // Actors are shared by the whole library: one photo per person
        // (metadata/people/<key>.jpg), downloaded once, whatever they play in.
        let mut cast = d.meta["extra"]["cast"].as_array().cloned().unwrap_or_default();
        let _ = std::fs::remove_dir_all(dir.join("cast"));
        for c in cast.iter_mut().take(settings.cast_photos_limit) {
            let key = person_key(c);
            c["key"] = json!(key);
            let dest = self.person_photo(&key);
            let have = metadata::file_image_type(&dest).is_some();
            let url = c["photo"].as_str().map(String::from);
            if have || url.is_some_and(|u| metadata::download(&u, &dest)) {
                c["thumb"] = json!(format!("/library/people/{key}/thumb"));
            }
        }
        for c in cast.iter_mut().skip(settings.cast_photos_limit) {
            c["key"] = json!(person_key(c));
        }
        let (season_items, episode_items) = {
            let db = self.db.lock().unwrap();
            let seasons: Vec<(u64, u32)> = db.children(id).iter().filter_map(|c| c.index.map(|n| (c.id, n))).collect();
            let mut eps = vec![];
            for (sid, n) in &seasons {
                for e in db.children(*sid) {
                    if let Some(i) = e.index {
                        eps.push((e.id, *n, i));
                    }
                }
            }
            (seasons, eps)
        };
        if kind == ItemKind::Show {
            let local: Vec<(u32, u32)> = episode_items.iter().map(|(_, s, e)| (*s, *e)).collect();
            match metadata::count_through(&mut d, &local) {
                Ok(true) => elog!("details for item {id} ({title}): one season online, the episodes are counted through"),
                Ok(false) => {}
                Err(e) => elog!("details for item {id} ({title}): {e}"),
            }
        }
        let mut season_pics = HashMap::new();
        for (sid, n) in &season_items {
            if let Some(s) = d.seasons.iter().find(|s| s.index == *n) {
                if let Some(p) = got_poster(&s.poster_url, &self.metadata_dir(*sid), &format!("item {id} ({title}), season {n}")) {
                    season_pics.insert(*sid, p);
                }
            }
        }
        let mut episode_pics = HashMap::new();
        for (eid, sn, en) in &episode_items {
            if let Some(e) = d.episodes.iter().find(|e| e.season == *sn && e.episode == *en) {
                let dest = self.metadata_dir(*eid).join("still.jpg");
                if dest.exists() {
                    episode_pics.insert(*eid, dest.to_string_lossy().to_string());
                } else if let Some(p) = got(&e.still_url, "still.jpg", &self.metadata_dir(*eid)) {
                    episode_pics.insert(*eid, p);
                }
            }
        }
        // The IMDb rating from the ratings file on disk, read now (outside the lock) so the refreshed
        // title has it at once; without the file the weekly job brings it.
        let imdb_now = d.meta["extra"]["ids"]["imdb"].as_str().and_then(|i| self.imdb_rating_now(i, &settings));
        let mut db = self.db.lock().unwrap();
        // Pictures next to the files win over the online ones (Settings → Movie and show details).
        let media = scanner::local_roots(&db);
        let keeps = |p: Option<String>| settings.local_pictures && settings.local_pictures_first
            && p.is_some_and(|p| media.iter().any(|f| Path::new(&p).starts_with(f)) && Path::new(&p).exists());
        let Some(it) = db.items.get_mut(&id) else { return Err("The item went away".into()) };
        // People brought over from the old server stay when the online source has none.
        let kept: Vec<(&str, Value)> = if it.extra.contains_key("imported_from_old_server") {
            ["cast", "directors", "writers", "producers", "countries", "collections"].into_iter().filter(|k| d.meta["extra"][*k].as_array().is_none_or(|a| a.is_empty())).filter_map(|k| it.extra.get(k).cloned().map(|v| (k, v))).collect()
        } else {
            vec![]
        };
        // Wikidata could not be asked for the review scores: the ones from before stay (when it is still
        // the same title) and Wikidata is asked again later (retry_review_scores).
        if let Some(e) = d.meta["extra"].as_object_mut().and_then(|o| o.remove("review_scores_failed")) {
            let same = it.extra.get("ids").and_then(|i| i["imdb"].as_str()).is_some_and(|i| Some(i) == d.meta["extra"]["ids"]["imdb"].as_str());
            let old = it.extra.get("ratings").cloned().filter(|_| same).unwrap_or(Value::Null);
            d.meta["extra"]["ratings"] = metadata::keep_review_scores(&d.meta["extra"]["ratings"], &old);
            let tries = it.extra.get("review_scores_tries").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
            d.meta["extra"]["review_scores_tries"] = json!(tries);
            d.meta["extra"]["review_scores_at"] = json!(now());
            elog!("review scores for item {id} ({}): {}; {}asked again later", it.title, e.as_str().unwrap_or(""), if same { "the ones from before stay, " } else { "" });
        }
        // Forget what an earlier match said before applying this one.
        for k in ["cast", "directors", "writers", "producers", "countries", "creators", "ids", "art", "original_title", "runtime_minutes", "originally_available", "metadata_status", "metadata_checked_at", "ratings", "imdb_ratings_checked", "unmatched_by_hand", "trailers", "review_scores_tries", "review_scores_at"] {
            if it.locked.iter().any(|l| l == k) { continue; }
            if k == "art" && keeps(scanner::picture_of(it, k)) { continue; }
            it.extra.remove(k);
        }
        if !it.extra.contains_key("file_title") {
            it.extra.insert("file_title".into(), json!(it.title));
            // The year the show was scanned under (see scanner::show_fits), before the match changes it.
            if it.kind == ItemKind::Show && !it.extra.contains_key("file_year") {
                it.extra.insert("file_year".into(), json!(it.year));
            }
        }
        let mut meta = d.meta.clone();
        if !cast.is_empty() {
            meta["extra"]["cast"] = json!(cast);
        }
        for (k, v) in kept {
            meta["extra"][k] = v;
        }
        if let Some(p) = poster.as_ref().filter(|_| !keeps(it.poster.clone())) {
            meta["poster"] = json!(p);
        }
        if let Some((score, stamp)) = imdb_now {
            if !score.is_null() {
                if !meta["extra"]["ratings"].is_object() {
                    meta["extra"]["ratings"] = json!({});
                }
                meta["extra"]["ratings"]["imdb"] = score;
            }
            meta["extra"]["imdb_ratings_checked"] = json!(stamp);
        }
        meta["extra"]["metadata_status"] = json!("matched");
        meta["extra"]["pictures_version"] = json!(PICTURES_VERSION);
        meta["extra"]["matched_at"] = json!(now());
        // 0 = nothing missing that is online; else how often in a row a poster could not be downloaded.
        let tries = it.extra.get("poster_tries").and_then(|v| v.as_u64()).unwrap_or(0);
        meta["extra"]["poster_tries"] = json!(if posters_failed > 0 { tries + 1 } else { 0 });
        // (A logo chosen by hand is locked and stays: apply_metadata leaves locked extras alone.)
        if let Some(l) = logo.as_ref().filter(|_| !keeps(scanner::picture_of(it, "logo"))) {
            meta["extra"]["logo"] = json!(l);
        }
        let art = art.filter(|_| !keeps(scanner::picture_of(it, "art")));
        if let Some(a) = &art {
            meta["extra"]["art"] = json!(a);
        }
        apply_metadata(it, &meta, false);
        use_original_title(it);
        let new_title = it.title.clone();
        let _ = std::fs::remove_file(self.data_dir.join("cache").join("thumbs").join(format!("{id}.jpg")));
        if art.is_some() {
            let _ = std::fs::remove_file(self.data_dir.join("cache").join("art").join(format!("{id}.jpg")));
        }
        let mut n_eps = 0;
        for (sid, n) in &season_items {
            if let (Some(s), Some(item)) = (d.seasons.iter().find(|s| s.index == *n), db.items.get_mut(sid)) {
                let mut m = json!({"summary": s.summary});
                if let Some(p) = season_pics.get(sid).filter(|_| !keeps(item.poster.clone())) {
                    m["poster"] = json!(p);
                }
                apply_metadata(item, &m, false);
            }
        }
        for (eid, sn, en) in &episode_items {
            let Some(e) = d.episodes.iter().find(|e| e.season == *sn && e.episode == *en) else { continue };
            let Some(item) = db.items.get_mut(eid) else { continue };
            if !item.extra.contains_key("file_title") {
                item.extra.insert("file_title".into(), json!(item.title));
            }
            let mut m = json!({"summary": e.summary, "extra": {"originally_available": e.aired}});
            if !e.title.is_empty() {
                m["title"] = json!(e.title);
            }
            if let Some(r) = e.rating {
                m["rating"] = json!(r);
            }
            if let Some(p) = episode_pics.get(eid).filter(|_| !keeps(item.poster.clone())) {
                m["poster"] = json!(p);
            }
            apply_metadata(item, &m, false);
            n_eps += 1;
        }
        drop(db);
        // What NFO files next to the videos say comes before the online details.
        self.reapply_nfo(id);
        self.nfo_after_change(id, true);
        Ok(if kind == ItemKind::Show {
            format!("{new_title}: details from {source}, {n_eps} episodes")
        } else {
            format!("{new_title}: details from {source}")
        })
    }


    /// "Unmatch": forgets the online details of a movie or show (and of its
    /// seasons and episodes) and goes back to what the files say. Fields edited
    /// by hand stay. Automatic matching leaves it alone until "Match…" is used.
    pub fn unmatch(&self, id: u64) -> Result<String, String> {
        let mut db = self.db.lock().unwrap();
        let it = db.items.get(&id).ok_or("No such item")?;
        if !matches!(it.kind, ItemKind::Movie | ItemKind::Show) {
            return Err("Details are looked up for movies and shows".into());
        }
        let kind = it.kind;
        // Title and year as a scan of the files gives them.
        let leaf = if kind == ItemKind::Movie { Some(id) } else { db.leaves(id).first().copied() };
        let file = leaf.and_then(|l| db.items.get(&l)).and_then(|l| l.file.as_ref()).map(|f| PathBuf::from(&f.path));
        let section = db.sections.iter().find(|s| s.id == it.section_id).cloned();
        let root = match (&file, &section) {
            (Some(f), Some(sec)) => sec.paths.iter().map(PathBuf::from).filter(|r| f.starts_with(r)).max_by_key(|r| r.as_os_str().len()),
            _ => None,
        };
        let parsed = match (&file, &section, &root) {
            (Some(f), Some(sec), Some(r)) => Some(scanner::classify(sec, r, f)),
            _ => None,
        };
        let (scan_title, year) = match parsed {
            Some(p) if kind == ItemKind::Show => p.show.unwrap_or((String::new(), None)),
            Some(p) => (p.title, p.year),
            None => (String::new(), it.year),
        };
        let title = it.extra.get("file_title").and_then(|v| v.as_str()).map(String::from).filter(|t| !t.trim().is_empty())
            .or(Some(scan_title).filter(|t| !t.trim().is_empty()))
            .unwrap_or_else(|| it.title.clone());
        let mut ids = vec![id];
        for s in db.children(id).iter().map(|c| c.id).collect::<Vec<_>>() {
            ids.push(s);
            ids.extend(db.children(s).iter().map(|e| e.id));
        }
        // The pictures next to the files, which come back in place of the online ones.
        let local = if db.settings.local_pictures { scanner::local_pictures(&db, &ids) } else { HashMap::new() };
        let media = scanner::local_roots(&db);
        let from_folder = |p: &str| media.iter().any(|f| Path::new(p).starts_with(f));
        for i in &ids {
            let dir = self.metadata_dir(*i);
            let Some(it) = db.items.get_mut(i) else { continue };
            let locked = it.locked.clone();
            let can = |f: &str| !locked.iter().any(|l| l == f);
            if *i == id {
                if can("title") {
                    it.title = title.clone();
                    if can("sort_title") {
                        it.sort_title = db::sort_title(&title);
                    }
                }
                if can("year") {
                    it.year = year;
                }
                if can("tagline") { it.tagline.clear(); }
                if can("content_rating") { it.content_rating.clear(); }
                if can("studio") { it.studio.clear(); }
                if can("genres") { it.genres.clear(); }
                for k in ["collections", "cast", "directors", "writers", "producers", "countries", "creators", "ids", "art", "original_title", "runtime_minutes",
                    "originally_available", "ratings", "imdb_ratings_checked", "trailers", "metadata_source", "metadata_id", "metadata_language", "matched_at",
                    "pictures_version", "poster_tries", "metadata_checked_at", "match_version"] {
                    if it.locked.iter().any(|l| l == k) { continue; }
                    if k == "art" && it.extra.get(k).and_then(|v| v.as_str()).is_some_and(&from_folder) { continue; }
                    it.extra.remove(k);
                }
                it.extra.insert("metadata_status".into(), json!("unmatched"));
                it.extra.insert("unmatched_by_hand".into(), json!(true));
                keep_auto_collections(it, false);
            } else if it.kind == ItemKind::Episode {
                if can("title") {
                    if let Some(t) = it.extra.get("file_title").and_then(|v| v.as_str()).map(String::from) {
                        it.sort_title = db::sort_title(&t);
                        it.title = t;
                    }
                }
                it.extra.remove("originally_available");
            }
            if can("summary") { it.summary.clear(); }
            if can("rating") { it.rating = None; }
            it.updated_at = now();
            // Pictures that came with the match go; ones next to the files come back.
            for (slot, p) in local.get(i).map(Vec::as_slice).unwrap_or_default() {
                if !can(slot) { continue; }
                let now = scanner::picture_of(it, slot);
                if now.as_deref().is_none_or(|n| Path::new(n).starts_with(&dir) || from_folder(n)) {
                    match (*slot, p) {
                        ("poster", p) => it.poster = p.clone(),
                        (_, Some(p)) => { it.extra.insert(slot.to_string(), json!(p)); }
                        (_, None) => { it.extra.remove(*slot); }
                    }
                }
            }
            if it.poster.as_deref().is_some_and(|p| Path::new(p).starts_with(&dir)) { it.poster = None; }
            if it.extra.get("logo").and_then(|v| v.as_str()).is_some_and(|p| Path::new(p).starts_with(&dir)) && can("logo") { it.extra.remove("logo"); }
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_file(self.data_dir.join("cache").join("thumbs").join(format!("{i}.jpg")));
            let _ = std::fs::remove_file(self.data_dir.join("cache").join("art").join(format!("{i}.jpg")));
        }
        drop(db);
        self.reapply_nfo(id);
        self.nfo_after_change(id, true);
        Ok(format!("{title}: match removed"))
    }


    /// Works through the queue, one item at a time, gently.
    pub fn metadata_worker(self: &Arc<Self>) {
        loop {
            match self.metadata_step() {
                Step::Idle => std::thread::sleep(Duration::from_secs(2)),
                Step::Skipped => {}
                Step::Worked => std::thread::sleep(Duration::from_millis(400)),
            }
        }
    }

    /// One turn of the worker: the next title in the queue looked up (or skipped, or put back when
    /// another worker is on it).
    pub(crate) fn metadata_step(self: &Arc<Self>) -> Step {
        let next = self.meta_queue.lock().unwrap().pop_front();
        let Some((id, force)) = next else { return Step::Idle };
        if !self.settings().metadata_enabled && !force {
            return Step::Skipped;
        }
        // Another worker is on this title right now (both would write the same poster): it waits its turn.
        {
            let mut busy = self.meta_busy.lock().unwrap();
            if busy.contains(&id) {
                drop(busy);
                self.meta_queue.lock().unwrap().push_back((id, force));
                return Step::Worked;
            }
            busy.push(id);
        }
        let r = self.match_online(id, None, force);
        self.meta_busy.lock().unwrap().retain(|&b| b != id);
        {
            // What the web app shows while details are being updated.
            let title = self.db.lock().unwrap().items.get(&id).map(|i| i.title.clone()).unwrap_or_default();
            let mut p = self.meta_progress.lock().unwrap();
            p.done += 1;
            if r.is_err() {
                p.failed += 1;
            }
            p.last = json!({"id": id, "title": title, "ok": r.is_ok(), "message": match &r { Ok(m) | Err(m) => m.clone() }, "at": now()});
        }
        if let Err(e) = &r {
            elog!("details for item {id}: {e}");
        }
        // (The nightly refresh takes a title that failed after the others next time.)
        if let Some(it) = self.db.lock().unwrap().items.get_mut(&id) {
            if r.is_err() { it.extra.insert(DETAILS_TRIED.into(), json!(now())); } else if it.extra.contains_key(DETAILS_TRIED) { it.extra.remove(DETAILS_TRIED); }
        }
        // Local information from plugins (e.g. .nfo files) wins over online details.
        let leaves = {
            let db = self.db.lock().unwrap();
            let mut v = vec![id];
            v.extend(db.children(id).iter().map(|c| c.id));
            v.extend(db.leaves(id));
            v
        };
        if r.is_ok() {
            self.lookup_metadata(&leaves);
            self.fire("library.item.updated", json!({"id": id}));
        } else {
            // Found nowhere online: a plugin may still know the title (e.g. an anime on AniList).
            self.lookup_metadata(&[id]);
        }
        self.save();
        Step::Worked
    }

}

/// An artist whose details are looked up online: music details switched on, MusicBrainz for its library.
pub fn music_lookup_on(db: &Db, it: &Item) -> bool {
    it.kind == ItemKind::Artist && db.settings.music_details && db.source_on(it.section_id, "musicbrainz")
}

/// Copies fields from a plugin answer or an API edit into an item.
/// Fields edited by hand are locked; plugins don't overwrite them.
/// A short, safe name for a person: the details source's own person id when
/// there is one (tmdb-31, tvmaze-12, wd-Q2680), else one made from the name.
pub fn person_key(c: &Value) -> String {
    let id = c["person_id"].as_str().unwrap_or("");
    let ok = !id.is_empty() && !id.ends_with('-') && !id.ends_with("null") && id.len() <= 40 && id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-');
    if ok {
        return id.to_lowercase();
    }
    name_key(c["name"].as_str().unwrap_or(""))
}


/// A person key from a name alone (same name → same key).
pub fn name_key(name: &str) -> String {
    use sha2::{Digest, Sha256};
    let norm: String = name.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    format!("n-{}", Sha256::digest(norm.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
}


/// "Use the original title" chosen for this title: the original title becomes the title.
pub fn use_original_title(it: &mut Item) {
    if it.extra.get("use_original_title").and_then(|v| v.as_str()) != Some("yes") {
        return;
    }
    if let Some(o) = it.extra.get("original_title").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        it.sort_title = db::sort_title(&o);
        it.title = o;
    }
}


pub fn apply_metadata(it: &mut Item, meta: &Value, by_hand: bool) {
    let locked = it.locked.clone();
    let can = |f: &str| by_hand || !locked.iter().any(|l| l == f);
    let lock = |f: &str, it: &mut Item| {
        if by_hand && !it.locked.iter().any(|l| l == f) {
            it.locked.push(f.into());
        }
    };
    if let Some(v) = meta.get("title").and_then(|v| v.as_str()) {
        if can("title") && !v.trim().is_empty() {
            it.title = v.trim().into();
            // (A sort title set by hand stays when a lookup changes the title.)
            if can("sort_title") {
                it.sort_title = db::sort_title(v);
            }
            lock("title", it);
        }
    }
    if let Some(v) = meta.get("sort_title").and_then(|v| v.as_str()) {
        if can("sort_title") {
            it.sort_title = v.to_lowercase();
            lock("sort_title", it);
        }
    }
    macro_rules! text {
        ($k:literal, $f:ident) => {
            if let Some(v) = meta.get($k).and_then(|v| v.as_str()) {
                if can($k) {
                    it.$f = v.into();
                    lock($k, it);
                }
            }
        };
    }
    text!("summary", summary);
    text!("tagline", tagline);
    text!("content_rating", content_rating);
    text!("studio", studio);
    if let Some(v) = meta.get("year") {
        if can("year") {
            it.year = v.as_u64().map(|y| y as u32).or_else(|| v.as_str().and_then(|s| s.parse().ok()));
            lock("year", it);
        }
    }
    if let Some(v) = meta.get("rating") {
        if can("rating") {
            it.rating = v.as_f64().map(|r| r as f32).or_else(|| v.as_str().and_then(|s| s.parse().ok()));
            lock("rating", it);
        }
    }
    if let Some(v) = meta.get("genres").and_then(|v| v.as_array()) {
        if can("genres") {
            it.genres = v.iter().filter_map(|g| g.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect();
            lock("genres", it);
        }
    }
    if let Some(v) = meta.get("poster").and_then(|v| v.as_str()) {
        if can("poster") && Path::new(v).exists() {
            it.poster = Some(v.into());
        }
    }
    if let Some(Value::Object(extra)) = meta.get("extra") {
        for (k, v) in extra {
            if !by_hand && locked.iter().any(|l| l == k) {
                continue;
            }
            it.extra.insert(k.clone(), v.clone());
        }
    }
    keep_auto_collections(it, by_hand);
    it.normalize();
    it.updated_at = now();
}

/// Collections a plugin put the title in (`auto_collections`, see `handlers::set_plugin_collections`)
/// stay when the details are downloaded again; one taken off by hand is no longer the plugin's.
pub fn keep_auto_collections(it: &mut Item, by_hand: bool) {
    let names = |v: Option<&Value>| -> Vec<String> { v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default() };
    let auto = names(it.extra.get("auto_collections"));
    if auto.is_empty() { return; }
    let mut have = names(it.extra.get("collections"));
    if by_hand {
        let left: Vec<String> = auto.into_iter().filter(|a| have.contains(a)).collect();
        if left.is_empty() { it.extra.remove("auto_collections"); } else { it.extra.insert("auto_collections".into(), json!(left)); }
        return;
    }
    for a in auto { if !have.contains(&a) { have.push(a); } }
    it.extra.insert("collections".into(), json!(have));
}


/// "CD1", "Disc 2", "Part 3", "DVD1" … — a folder for one part of a movie.
fn is_disc_folder(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    ["cd", "disc", "disk", "dvd", "part", "pt"].iter().any(|p| {
        n.strip_prefix(p).is_some_and(|rest| { let r = rest.trim_start_matches([' ', '.', '_', '-']); !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()) })
    })
}


/// The same folder, however the path is written (separators, a trailing slash, letter case on Windows).
fn scanner_same_dir(a: &Path, b: &Path) -> bool {
    crate::data::migrate::path_key(&a.to_string_lossy()) == crate::data::migrate::path_key(&b.to_string_lossy())
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::db::MediaFile;

    #[test]
    fn folder_title_only_for_a_movie_folder_of_its_own() {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 9, "settings": crate::data::db::Settings::default(),
            "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": ["/m"], "created_at": 0}],
            "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        let movie = |id: u64, path: &str| -> Item {
            let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": "funxd", "sort_title": "funxd",
                "added_at": 0, "updated_at": 0})).unwrap();
            i.file = Some(MediaFile { path: path.into(), ..Default::default() });
            i
        };
        for i in [movie(1, "/m/Der Pate (1972)/funxd.mkv"), movie(2, "/m/loose.mkv"), movie(3, "/m/Sammlung/a.mkv"), movie(4, "/m/Sammlung/b.mkv")] {
            db.items.insert(i.id, i);
        }
        assert_eq!(App::folder_title(&db, &db.items[&1]), Some(("Der Pate".into(), Some(1972))));
        // Right in the library folder: no folder name to use.
        assert_eq!(App::folder_title(&db, &db.items[&2]), None);
        // A folder holding several movies is not a title.
        assert_eq!(App::folder_title(&db, &db.items[&3]), None);
    }


    #[test]
    fn folder_title_looks_past_disc_and_release_folders() {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 9, "settings": crate::data::db::Settings::default(),
            "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": ["/m/"], "created_at": 0}],
            "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        let movie = |id: u64, path: &str| -> Item {
            let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": "funxd", "sort_title": "funxd",
                "added_at": 0, "updated_at": 0})).unwrap();
            i.file = Some(MediaFile { path: path.into(), ..Default::default() });
            i
        };
        for i in [movie(1, "/m/Der Pate (1972)/funxd/funxd.mkv"), movie(2, "/m/Heat (1995)/CD1/funxd.mkv"),
            movie(3, "/m/Der.Pate.1972.German.DL.1080p.BluRay.x264-FuNXD/funxd.mkv"), movie(4, "/m/funxd/funxd.mkv")] {
            db.items.insert(i.id, i);
        }
        assert_eq!(App::folder_title(&db, &db.items[&1]), Some(("Der Pate".into(), Some(1972))));
        assert_eq!(App::folder_title(&db, &db.items[&2]), Some(("Heat".into(), Some(1995))));
        assert_eq!(App::folder_title(&db, &db.items[&3]), Some(("Der Pate".into(), Some(1972))));
        // Only the library folder above: nothing better than the file name.
        assert_eq!(App::folder_title(&db, &db.items[&4]), None);
        assert!(is_disc_folder("CD1") && is_disc_folder("Disc 2") && !is_disc_folder("Cdrama"));
    }


    #[test]
    fn broken_pictures_cleanup_leaves_media_folders_and_unchanged_items_alone() {
        let root = std::env::temp_dir().join(format!("lichtspiel-broken-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let media = root.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let app = App::open(&root.join("data"));
        std::fs::create_dir_all(app.data_dir.join("metadata/1")).unwrap();
        let ours = app.data_dir.join("metadata/1/poster.jpg");
        let theirs = media.join("poster.jpg");
        std::fs::write(&ours, b"<svg/>").unwrap();
        std::fs::write(&theirs, b"").unwrap();
        {
            let mut db = app.db.lock().unwrap();
            for (id, p) in [(1u64, Some(&ours)), (2, Some(&theirs)), (3, None)] {
                let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
                i.poster = p.map(|p| p.to_string_lossy().to_string());
                db.items.insert(id, i);
            }
            let _ = db.items.take_changes();
        }
        let broken = app.remove_broken_pictures();
        assert_eq!(broken, vec![1]);
        assert!(!ours.exists());
        assert!(theirs.exists(), "a file in the user's media folder was deleted");
        assert_eq!(app.db.lock().unwrap().items[&2].poster.as_deref(), Some(&*theirs.to_string_lossy()));
        // Nothing broken is left: a second run changes no item (no row is rewritten).
        assert!(app.remove_broken_pictures().is_empty());
        let mut db = app.db.lock().unwrap();
        assert!(matches!(db.items.take_changes(), crate::data::store::Changed::Keys(k) if k.is_empty()));
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_backgrounds_and_cast_photos_are_removed_with_their_titles_picture() {
        let root = std::env::temp_dir().join(format!("lichtspiel-broken-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = App::open(&root.join("data"));
        let meta = app.data_dir.join("metadata");
        std::fs::create_dir_all(meta.join("7/cast")).unwrap();
        std::fs::create_dir_all(meta.join("people")).unwrap();
        let art = meta.join("7/art.jpg");
        std::fs::write(&art, b"<html>not a picture</html>").unwrap();
        // A cast photo that is no picture, one that is, and a folder of cast photos that is no item.
        std::fs::write(meta.join("7/cast/a.jpg"), b"nope").unwrap();
        let good = meta.join("7/cast/b.jpg");
        std::fs::write(&good, [0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0]).unwrap();
        std::fs::create_dir_all(meta.join("people/cast")).unwrap();
        std::fs::write(meta.join("people/cast/x.jpg"), b"nope").unwrap();
        // The pictures of a title shown in lists, made again when it changes.
        let thumbs = app.data_dir.join("cache/thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        std::fs::write(thumbs.join("7.jpg"), b"old").unwrap();
        {
            let mut db = app.db.lock().unwrap();
            for (id, kind, parent) in [(7u64, "show", None), (8, "season", Some(7u64))] {
                let i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": "x", "sort_title": "x", "added_at": 0, "updated_at": 0,
                    "parent_id": parent, "extra": if id == 8 { json!({"art": art.to_string_lossy()}) } else { json!({}) }})).unwrap();
                db.items.insert(id, i);
            }
        }
        // The season's background belongs to its show.
        assert_eq!(app.remove_broken_pictures(), vec![7]);
        assert!(!art.exists() && !meta.join("7/cast/a.jpg").exists() && !meta.join("people/cast/x.jpg").exists());
        assert!(good.exists(), "a real photo was deleted");
        assert!(app.db.lock().unwrap().items[&8].extra.get("art").is_none());
        assert!(!thumbs.join("7.jpg").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn plugins_asked_about_a_title_fill_in_its_details_and_are_noted() {
        let root = std::env::temp_dir().join(format!("lichtspiel-lookup-plugins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = App::open(&root.join("data"));
        // Without a plugin for it nothing is asked.
        app.lookup_metadata(&[1]);
        {
            let mut db = app.db.lock().unwrap();
            db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Anime", "kind": "show", "paths": ["/a"], "created_at": 0})).unwrap());
            for (id, kind, title, parent) in [(1u64, "show", "Dark", None), (2, "season", "Staffel 1", Some(1u64)), (3, "episode", "Geheimnisse", Some(2))] {
                db.items.insert(id, serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": title, "sort_title": title,
                    "added_at": 0, "updated_at": 0, "parent_id": parent})).unwrap());
            }
            for p in ["teller", "broken", "off"] {
                db.plugins.entry(p.into()).or_default().enabled = p != "off";
            }
        }
        {
            let mut p = app.plugins.lock().unwrap();
            for (id, command) in [("teller", crate::admin::plugins::tests::stand_in_command()), ("broken", vec!["no-such-program-here".into()]),
                ("off", crate::admin::plugins::tests::stand_in_command())] {
                let dir = p.dir.join(id);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("plugin.json"), json!({"id": id, "name": id, "hooks": ["metadata.lookup"], "command": command,
                    "settings": {"tagline_prefix": "Gefunden"}}).to_string()).unwrap();
            }
            p.reload();
        }
        // An item that has gone is passed over.
        app.lookup_metadata(&[3, 99]);
        let db = app.db.lock().unwrap();
        assert_eq!(db.items[&3].tagline, "Gefunden: Geheimnisse");
        assert_eq!(db.items[&3].extra["example_plugin"], true);
        drop(db);
        let log: Vec<(String, bool, String)> = app.plugins.lock().unwrap().log.iter()
            .map(|l| (l["plugin"].as_str().unwrap_or("").to_string(), l["ok"] == true, l["detail"].as_str().unwrap_or("").to_string())).collect();
        assert!(log.contains(&("teller".into(), true, "item 3".into())), "{log:?}");
        assert!(log.iter().any(|(p, ok, d)| p == "broken" && !ok && d.starts_with("could not start")), "{log:?}");
        assert!(!log.iter().any(|(p, ..)| p == "off"), "a plugin switched off was asked");
        // Plugins switched off as a details source of the library: nobody is asked.
        app.db.lock().unwrap().sections[0].sources = Some(vec!["tvmaze".into()]);
        app.db.lock().unwrap().items.get_mut(&3).unwrap().tagline.clear();
        app.lookup_metadata(&[3]);
        assert_eq!(app.db.lock().unwrap().items[&3].tagline, "", "a plugin was asked although plugins are off for the library");
        let _ = std::fs::remove_dir_all(&root);
    }

}

#[cfg(test)]
mod apply_tests {
    use super::*;

    fn movie(extra: Value) -> Item {
        serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Der Pate", "sort_title": "pate", "added_at": 0, "updated_at": 0, "extra": extra})).unwrap()
    }

    #[test]
    fn details_from_a_lookup_fill_the_fields_but_leave_the_ones_edited_by_hand() {
        let mut it = movie(json!({"ids": {"imdb": "tt0068646"}}));
        it.summary = "Mine.".into();
        it.locked = vec!["summary".into(), "ids".into()];
        apply_metadata(&mut it, &json!({"title": " The Godfather ", "summary": "Theirs.", "tagline": "An offer", "year": "1972", "rating": 9.2,
            "genres": ["Drama", " ", " Crime "], "content_rating": "R", "studio": "Paramount", "poster": "/does/not/exist.jpg",
            "extra": {"ids": {"imdb": "tt9"}, "original_title": "The Godfather"}}), false);
        assert_eq!((it.title.as_str(), it.summary.as_str(), it.tagline.as_str()), ("The Godfather", "Mine.", "An offer"));
        assert_eq!(it.sort_title, db::sort_title("The Godfather"));
        assert_eq!((it.year, it.rating, it.content_rating.as_str(), it.studio.as_str()), (Some(1972), Some(9.2), "R", "Paramount"));
        assert_eq!(it.genres, ["Drama", "Crime"]);
        assert_eq!(it.poster, None, "a poster that is not on disk");
        assert_eq!(it.extra["ids"], json!({"imdb": "tt0068646"}), "a locked extra was overwritten");
        assert_eq!(it.extra["original_title"], "The Godfather");
        assert_eq!(it.locked, ["summary", "ids"], "a lookup locked fields");
        // An empty title is no title.
        apply_metadata(&mut it, &json!({"title": "  "}), false);
        assert_eq!(it.title, "The Godfather");
    }

    #[test]
    fn an_edit_by_hand_overrides_and_locks_what_it_changes() {
        let mut it = movie(json!({}));
        it.locked = vec!["summary".into()];
        apply_metadata(&mut it, &json!({"summary": "New.", "year": 1971, "rating": "8.5", "sort_title": "Pate 1"}), true);
        assert_eq!((it.summary.as_str(), it.year, it.rating, it.sort_title.as_str()), ("New.", Some(1971), Some(8.5), "pate 1"));
        let mut locked = it.locked.clone();
        locked.sort();
        assert_eq!(locked, ["rating", "sort_title", "summary", "year"]);
        // A year or rating that is no number empties the field.
        apply_metadata(&mut it, &json!({"year": "soon", "rating": null}), true);
        assert_eq!((it.year, it.rating), (None, None));
    }

    #[test]
    fn a_lookup_leaves_a_locked_year_rating_and_genres() {
        let mut it = movie(json!({}));
        (it.year, it.rating, it.genres) = (Some(1972), Some(9.0), vec!["Drama".into()]);
        it.locked = vec!["year".into(), "rating".into(), "genres".into()];
        apply_metadata(&mut it, &json!({"year": 1999, "rating": 1.0, "genres": ["Comedy"]}), false);
        assert_eq!((it.year, it.rating, it.genres.clone()), (Some(1972), Some(9.0), vec!["Drama".to_string()]));
    }

    #[test]
    fn a_sort_title_set_by_hand_stays_when_the_title_changes() {
        let mut it = movie(json!({}));
        apply_metadata(&mut it, &json!({"sort_title": "Pate 1"}), true);
        // The details are fetched again: the title changes, the sort title chosen by hand does not.
        apply_metadata(&mut it, &json!({"title": "The Godfather"}), false);
        assert_eq!((it.title.as_str(), it.sort_title.as_str()), ("The Godfather", "pate 1"));
        // A title changed by hand without a sort title derives it ("Leave empty to derive it from the title").
        apply_metadata(&mut it, &json!({"title": "Der Pate"}), true);
        assert_eq!(it.sort_title, db::sort_title("Der Pate"));
    }

    #[test]
    fn the_original_title_is_used_only_when_chosen_and_known() {
        let mut it = movie(json!({"original_title": " Il Padrino "}));
        use_original_title(&mut it);
        assert_eq!(it.title, "Der Pate");
        it.extra.insert("use_original_title".into(), json!("yes"));
        use_original_title(&mut it);
        assert_eq!((it.title.as_str(), it.sort_title.as_str()), ("Il Padrino", db::sort_title("Il Padrino").as_str()));
        let mut none = movie(json!({"use_original_title": "yes", "original_title": "  "}));
        use_original_title(&mut none);
        assert_eq!(none.title, "Der Pate");
    }

    #[test]
    fn a_plugins_collections_come_back_after_a_lookup_but_not_once_taken_off_by_hand() {
        let mut it = movie(json!({"collections": ["Mine"], "auto_collections": ["Mafia", "Classics"]}));
        // A lookup brings its own collections: the plugin's stay with them.
        apply_metadata(&mut it, &json!({"extra": {"collections": ["The Godfather Collection"]}}), false);
        assert_eq!(it.extra["collections"], json!(["The Godfather Collection", "Mafia", "Classics"]));
        // Taken off by hand: no longer the plugin's.
        apply_metadata(&mut it, &json!({"extra": {"collections": ["Classics"]}}), true);
        assert_eq!((it.extra["collections"].clone(), it.extra["auto_collections"].clone()), (json!(["Classics"]), json!(["Classics"])));
        apply_metadata(&mut it, &json!({"extra": {"collections": []}}), true);
        assert!(!it.extra.contains_key("auto_collections"));
        let mut plain = movie(json!({"collections": ["Mine"]}));
        keep_auto_collections(&mut plain, false);
        assert_eq!(plain.extra["collections"], json!(["Mine"]));
    }

    #[test]
    fn people_are_known_by_the_sources_id_else_by_their_name() {
        assert_eq!(person_key(&json!({"person_id": "TMDB-31", "name": "Tom Hanks"})), "tmdb-31");
        assert_eq!(person_key(&json!({"person_id": "wd-Q2680"})), "wd-q2680");
        // Ids that are none (empty, cut off, "null", odd letters, too long) fall back to the name.
        for bad in ["", "tmdb-", "tmdb-null", "../etc", "tmdb 31", "x".repeat(41).as_str()] {
            assert_eq!(person_key(&json!({"person_id": bad, "name": "Tom Hanks"})), name_key("Tom Hanks"), "{bad:?}");
        }
        assert_eq!(name_key("  tom   HANKS "), name_key("Tom Hanks"));
        assert_ne!(name_key("Tom Hanks"), name_key("Tom Hank"));
        let k = name_key("Tom Hanks");
        assert!(k.starts_with("n-") && k.len() == 18 && k[2..].chars().all(|c| c.is_ascii_hexdigit()), "{k}");
    }

    #[test]
    fn disc_folders_are_known() {
        for n in ["CD1", "cd 2", "Disc.3", "DVD_1", "Part-2", "pt1", " Disk 10 "] {
            assert!(is_disc_folder(n), "{n}");
        }
        for n in ["CD", "Discovery", "Partisan 2", "pt", "Heat (1995)", "Disc One"] {
            assert!(!is_disc_folder(n), "{n}");
        }
    }
}

#[cfg(test)]
mod unmatch_tests {
    use super::*;
    use crate::server::route_tests::library;

    #[test]
    fn unmatching_goes_back_to_the_file_names_keeps_what_is_locked_and_is_left_alone_afterwards() {
        let lib = library("unmatch");
        let app = &lib.app;
        let lib_dir = lib.root.join("films");
        let file = lib_dir.join("Heat (1995)").join("Heat.1995.1080p.mkv");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"x").unwrap();
        {
            let mut db = app.db.lock().unwrap();
            db.sections[0].paths = vec![lib_dir.to_string_lossy().to_string()];
            let it = db.items.get_mut(&10).unwrap();
            it.file = Some(db::MediaFile { path: file.to_string_lossy().to_string(), ..Default::default() });
            (it.title, it.summary, it.tagline, it.studio) = ("Heat – Showdown".into(), "Cops and robbers.".into(), "A Los Angeles crime saga".into(), "Warner".into());
            it.genres = vec!["Crime".into()];
            it.rating = Some(8.3);
            for (k, v) in [("metadata_source", json!("tmdb")), ("metadata_id", json!("949")), ("ids", json!({"imdb": "tt0113277"})), ("cast", json!([{"name": "Al Pacino"}])),
                ("ratings", json!({"imdb": {"score": "8.3/10"}})), ("matched_at", json!(1)), ("collections", json!(["Mann", "Mine"])), ("auto_collections", json!(["Mine"]))] {
                it.extra.insert(k.into(), v);
            }
            it.locked = vec!["studio".into(), "ids".into(), "sort_title".into()];
            it.sort_title = "heat 1995".into();
        }
        let got = app.unmatch(10);
        let it = app.db.lock().unwrap().items[&10].clone();
        let queued = crate::server::details_retry_list(&app.db.lock().unwrap());
        let season = app.unmatch(31);
        let missing = app.unmatch(999);
        let _ = std::fs::remove_dir_all(&lib.root);
        assert_eq!(got.as_deref(), Ok("Heat: match removed"));
        assert_eq!((it.title.as_str(), it.year), ("Heat", Some(1995)));
        assert_eq!(it.sort_title, "heat 1995", "a sort title set by hand was replaced");
        assert_eq!((it.summary.as_str(), it.tagline.as_str(), it.genres.len(), it.rating), ("", "", 0, None));
        assert_eq!(it.studio, "Warner", "a locked field was emptied");
        assert_eq!(it.extra["ids"], json!({"imdb": "tt0113277"}), "a locked extra was emptied");
        for k in ["metadata_source", "metadata_id", "cast", "ratings", "matched_at"] {
            assert!(!it.extra.contains_key(k), "{k} stayed");
        }
        // The plugin's collection stays, the match's goes.
        assert_eq!(it.extra["collections"], json!(["Mine"]));
        assert_eq!((it.extra["metadata_status"].as_str(), it.extra["unmatched_by_hand"].as_bool()), (Some("unmatched"), Some(true)));
        assert!(!queued.contains(&10), "taken apart by hand, yet queued for details again at start");
        assert_eq!(season, Err("Details are looked up for movies and shows".into()));
        assert_eq!(missing, Err("No such item".into()));
    }
}

/// Looking titles up against a stand-in for the internet (metadata::fake_internet): TVmaze for a show
/// without a TMDB key, what is kept when nothing is found or nobody answers, a match gone online, an id in
/// the folder's name, and what the settings leave out.
#[cfg(test)]
mod online_tests {
    use super::*;
    use crate::library::metadata::fake_internet::{self, jpeg, Answer, Internet};
    use crate::server::tests::test_app;

    /// A show library: "Breaking Bad" (1) as `folder`, its season 1 (2) with two episodes (3, 4).
    fn show_library(name: &str, folder: &str) -> (Arc<App>, PathBuf) {
        let (app, root) = test_app(name);
        let media = root.join("serien");
        let dir = media.join(folder).join("Season 1");
        std::fs::create_dir_all(&dir).unwrap();
        let mut db = app.db.lock().unwrap();
        db.settings.metadata_language = "en".into();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Serien", "kind": "show", "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
        let item = |id: u64, kind: &str, parent: Option<u64>, title: &str, index: Option<u32>| -> Item {
            serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "parent_id": parent, "title": title, "sort_title": title, "index": index, "added_at": 0, "updated_at": 0})).unwrap()
        };
        db.items.insert(1, item(1, "show", None, "Breaking Bad", None));
        db.items.insert(2, item(2, "season", Some(1), "Season 1", Some(1)));
        for (id, n) in [(3u64, 1u32), (4, 2)] {
            let mut e = item(id, "episode", Some(2), &format!("Episode {n}"), Some(n));
            let f = dir.join(format!("S01E0{n}.mkv"));
            std::fs::write(&f, "x").unwrap();
            e.file = Some(db::MediaFile { path: f.to_string_lossy().to_string(), ..Default::default() });
            db.items.insert(id, e);
        }
        drop(db);
        (app, root)
    }

    /// TVmaze knowing "Breaking Bad" as show 169, Wikidata without scores, pictures on TVmaze's picture server.
    fn tvmaze(path: &str) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "api.tvmaze.com/search/shows" if q.contains("Breaking") => fake_internet::json(json!([
                {"show": {"id": 169, "name": "Breaking Bad", "premiered": "2008-01-20", "summary": "<p>A teacher.</p>", "image": {"medium": "https://static.tvmaze.com/m.jpg"}}},
                {"show": {"id": 1, "name": "Breaking Point", "premiered": "1990-01-01"}},
            ])),
            "api.tvmaze.com/search/shows" => fake_internet::json(json!([])),
            "api.tvmaze.com/lookup/shows" if q == "thetvdb=81189" => fake_internet::json(json!({"id": 169})),
            "api.tvmaze.com/shows/169" => fake_internet::json(json!({
                "id": 169, "name": "Breaking Bad", "premiered": "2008-01-20", "summary": "<p>A <b>chemistry</b> teacher.</p>", "genres": ["Drama", "Crime"],
                "network": {"name": "AMC"}, "rating": {"average": 9.2}, "externals": {"imdb": "tt0903747", "thetvdb": 81189},
                "image": {"original": "https://static.tvmaze.com/poster.jpg"},
                "_embedded": {
                    "cast": [{"person": {"id": 14245, "name": "Bryan Cranston", "image": {"medium": "https://static.tvmaze.com/bryan.jpg"}}, "character": {"name": "Walter White"}}],
                    "crew": [{"type": "Creator", "person": {"name": "Vince Gilligan"}}, {"type": "Producer", "person": {"name": "Someone"}}],
                    "seasons": [{"number": 1, "summary": "<p>The start.</p>", "image": {"original": "https://static.tvmaze.com/s1.jpg"}}],
                    "episodes": [
                        {"season": 1, "number": 1, "name": "Pilot", "summary": "<p>It begins.</p>", "airdate": "2008-01-20", "rating": {"average": 8.9}, "image": {"original": "https://static.tvmaze.com/e1.jpg"}},
                        {"season": 1, "number": 2, "name": "Cat's in the Bag...", "summary": "", "airdate": "2008-01-27", "image": null},
                    ],
                },
            })),
            "api.tvmaze.com/shows/169/images" => fake_internet::json(json!([{"type": "poster"}, {"type": "background", "resolutions": {"original": {"url": "https://static.tvmaze.com/bg.jpg"}}}])),
            "query.wikidata.org/sparql" => fake_internet::json(json!({"results": {"bindings": []}})),
            _ if p.starts_with("static.tvmaze.com/") => jpeg(),
            _ => None,
        }
    }

    fn asked(net: &Internet, start: &str) -> usize { net.asked.lock().unwrap().iter().filter(|a| a.starts_with(start)).count() }

    #[test]
    fn a_show_is_matched_on_tvmaze_with_its_pictures_cast_seasons_and_episodes() {
        let (app, root) = show_library("online-tvmaze", "Breaking Bad");
        let _net = fake_internet::serve(tvmaze);
        assert_eq!(app.match_online(1, None, false), Ok("Breaking Bad: details from tvmaze, 2 episodes".into()));
        let db = app.db.lock().unwrap();
        let show = &db.items[&1];
        assert_eq!((show.summary.as_str(), show.year, show.studio.as_str(), show.rating), ("A chemistry teacher.", Some(2008), "AMC", Some(9.2)));
        assert_eq!(show.genres, ["Drama", "Crime"]);
        let x = &show.extra;
        assert_eq!((x["metadata_source"].as_str(), x["metadata_id"].as_str(), x["metadata_status"].as_str()), (Some("tvmaze"), Some("169"), Some("matched")));
        assert_eq!(x["ids"]["imdb"], "tt0903747");
        assert_eq!(x["ids"]["tvdb"], 81189);
        assert_eq!(x["creators"], json!(["Vince Gilligan"]));
        assert_eq!(x["file_title"], "Breaking Bad");
        assert_eq!(x["poster_tries"], 0);
        // The pictures are kept on this server, the actor's photo once for the whole library.
        assert_eq!(show.poster.as_deref(), Some(app.metadata_dir(1).join("poster.jpg").to_string_lossy().as_ref()));
        assert!(x["art"].as_str().is_some_and(|a| Path::new(a).is_file()));
        assert_eq!(x["cast"][0]["role"], "Walter White");
        assert_eq!(x["cast"][0]["thumb"], "/library/people/tvmaze-14245/thumb");
        assert!(app.person_photo("tvmaze-14245").is_file());
        // The season and the episodes, a still only where TVmaze has one.
        assert_eq!(db.items[&2].summary, "The start.");
        assert!(db.items[&2].poster.as_deref().is_some_and(|p| Path::new(p).is_file()));
        let (e1, e2) = (&db.items[&3], &db.items[&4]);
        assert_eq!((e1.title.as_str(), e1.summary.as_str(), e1.rating), ("Pilot", "It begins.", Some(8.9)));
        assert_eq!(e1.extra["originally_available"], "2008-01-20");
        assert_eq!(e1.extra["file_title"], "Episode 1");
        assert!(e1.poster.as_deref().is_some_and(|p| p.ends_with("still.jpg")));
        assert_eq!((e2.title.as_str(), e2.poster.as_deref()), ("Cat's in the Bag...", None));
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_found_is_kept_for_a_week_unless_asked_by_hand_and_no_answer_is_no_miss() {
        let (app, root) = show_library("online-nothing", "Breaking Bad");
        app.db.lock().unwrap().items.get_mut(&1).unwrap().title = "Unbekannte Serie".into();
        let net = fake_internet::serve(tvmaze);
        assert_eq!(app.match_online(1, None, false), Err("Nothing found online for \"Unbekannte Serie\"".into()));
        {
            let db = app.db.lock().unwrap();
            assert_eq!(db.items[&1].extra["metadata_status"], "unmatched");
            assert_eq!(db.items[&1].extra["match_version"], json!(MATCH_VERSION));
        }
        // Shorter titles were tried too ("Unbekannte").
        assert!(net.asked.lock().unwrap().iter().any(|a| a == "api.tvmaze.com/search/shows?q=Unbekannte"), "{:?}", net.asked.lock().unwrap());
        let before = asked(&net, "api.tvmaze.com/search");
        assert_eq!(app.match_online(1, None, false), Err("No match was found recently; use Fix match".into()));
        assert_eq!(asked(&net, "api.tvmaze.com/search"), before, "asked again within the week");
        assert!(app.match_online(1, None, true).unwrap_err().starts_with("Nothing found online"));
        drop(net);
        // TVmaze down: said, and not counted as a miss.
        let (app, root2) = show_library("online-down", "Breaking Bad");
        let _net = fake_internet::serve(|_| Some((500, "text/plain", b"down".to_vec())));
        assert_eq!(app.match_online(1, None, false), Err("api.tvmaze.com answered HTTP 500".into()));
        assert!(!app.db.lock().unwrap().items[&1].extra.contains_key("metadata_status"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn a_close_title_that_is_not_sure_enough_is_named_but_not_taken() {
        let (app, root) = show_library("online-unsure", "Breaking Bad");
        app.db.lock().unwrap().items.get_mut(&1).unwrap().title = "Breaking".into();
        let _net = fake_internet::serve(tvmaze);
        let e = app.match_online(1, None, false).unwrap_err();
        assert!(e.starts_with("No sure match for \"Breaking\" (closest: Breaking"), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_match_gone_online_is_forgotten_and_the_title_looked_up_again() {
        let (app, root) = show_library("online-gone", "Breaking Bad");
        {
            let mut db = app.db.lock().unwrap();
            let x = &mut db.items.get_mut(&1).unwrap().extra;
            x.insert("metadata_source".into(), json!("tvmaze"));
            x.insert("metadata_id".into(), json!("999"));
        }
        let net = fake_internet::serve(tvmaze);
        assert_eq!(app.match_online(1, None, false), Ok("Breaking Bad: details from tvmaze, 2 episodes".into()));
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_id"], "169");
        assert_eq!(asked(&net, "api.tvmaze.com/shows/999"), 1);
        // Chosen by hand, it is only said.
        assert_eq!(app.match_online(1, Some(("tvmaze".into(), "999".into())), false), Err("tvmaze-999 was not found online (HTTP 404)".into()));
        assert_eq!(app.match_online(1, Some(("nowhere".into(), "1".into())), false), Err("unknown source nowhere".into()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_id_in_the_folder_name_decides_without_a_search() {
        let (app, root) = show_library("online-tag", "Breaking Bad (2008) {tvdb-81189}");
        let net = fake_internet::serve(tvmaze);
        assert!(app.match_online(1, None, false).is_ok());
        assert_eq!(asked(&net, "api.tvmaze.com/lookup/shows?thetvdb=81189"), 1);
        assert_eq!(asked(&net, "api.tvmaze.com/search"), 0, "searched although the folder names the show");
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_id"], "169");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_settings_leave_out_people_pictures_episodes_and_ratings() {
        let (app, root) = show_library("online-settings", "Breaking Bad");
        {
            let mut db = app.db.lock().unwrap();
            (db.settings.meta_cast, db.settings.meta_artwork, db.settings.meta_episodes, db.settings.meta_ratings) = (false, false, false, false);
        }
        let net = fake_internet::serve(tvmaze);
        assert_eq!(app.match_online(1, None, false), Ok("Breaking Bad: details from tvmaze, 0 episodes".into()));
        assert_eq!(asked(&net, "static.tvmaze.com/"), 0, "pictures were downloaded");
        let db = app.db.lock().unwrap();
        let show = &db.items[&1];
        assert_eq!((show.poster.as_deref(), show.rating), (None, None));
        assert_eq!(show.extra["cast"], json!([]));
        assert!(!show.extra.contains_key("ratings") && !show.extra.contains_key("art"));
        assert_eq!(db.items[&3].title, "Episode 1");
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pictures_next_to_the_files_win_over_online_ones_unless_set_otherwise() {
        for first in [true, false] {
            let (app, root) = show_library(&format!("online-local-pics-{first}"), "Breaking Bad");
            let folder = root.join("serien").join("Breaking Bad");
            let (poster, art, thumb) = (folder.join("poster.jpg"), folder.join("fanart.jpg"), folder.join("Season 1").join("S01E01-thumb.jpg"));
            for p in [&poster, &art, &thumb] { std::fs::write(p, jpeg().unwrap().2).unwrap(); }
            {
                let mut db = app.db.lock().unwrap();
                db.settings.local_pictures_first = first;
                let s = |p: &PathBuf| p.to_string_lossy().to_string();
                let show = db.items.get_mut(&1).unwrap();
                show.poster = Some(s(&poster));
                show.extra.insert("art".into(), json!(s(&art)));
                db.items.get_mut(&3).unwrap().poster = Some(s(&thumb));
            }
            let _net = fake_internet::serve(tvmaze);
            assert!(app.match_online(1, None, false).is_ok());
            let db = app.db.lock().unwrap();
            let (show, e1) = (&db.items[&1], &db.items[&3]);
            let in_folder = |p: Option<&str>| p.is_some_and(|p| Path::new(p).starts_with(&folder));
            assert_eq!(in_folder(show.poster.as_deref()), first, "poster, folder first {first}");
            assert_eq!(in_folder(show.extra["art"].as_str()), first, "background, folder first {first}");
            assert_eq!(in_folder(e1.poster.as_deref()), first, "episode picture, folder first {first}");
            drop(db);
            // Unmatched: the folder's pictures come back in place of the online ones.
            assert!(app.unmatch(1).is_ok());
            let db = app.db.lock().unwrap();
            assert!(in_folder(db.items[&1].poster.as_deref()) && in_folder(db.items[&1].extra["art"].as_str()) && in_folder(db.items[&3].poster.as_deref()));
            drop(db);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn an_nfo_file_decides_the_match_comes_before_the_online_details_and_is_written_on_request() {
        let (app, root) = show_library("online-nfo", "Breaking Bad");
        let folder = root.join("serien").join("Breaking Bad");
        let (show_nfo, e1_nfo, e2_nfo) = (folder.join("tvshow.nfo"), folder.join("Season 1").join("S01E01.nfo"), folder.join("Season 1").join("S01E02.nfo"));
        std::fs::write(&show_nfo, "<tvshow><title>Breaking Bad</title><plot>From the NFO.</plot><uniqueid type=\"tvdb\">81189</uniqueid></tvshow>").unwrap();
        std::fs::write(&e1_nfo, "<episodedetails><title>Pilot (NFO)</title><episode>1</episode></episodedetails>").unwrap();
        {
            // As a scan leaves them.
            let mut db = app.db.lock().unwrap();
            let m = crate::library::nfo::read_file(&show_nfo, ItemKind::Show, None, &db.machine_id.clone()).unwrap();
            let show = db.items.get_mut(&1).unwrap();
            crate::library::nfo::apply(show, &m);
            show.extra.insert("nfo".into(), json!({"path": show_nfo.to_string_lossy(), "mtime": 1}));
            db.items.get_mut(&3).unwrap().extra.insert("nfo".into(), json!({"path": e1_nfo.to_string_lossy(), "mtime": 1}));
        }
        let net = fake_internet::serve(tvmaze);
        assert!(app.match_online(1, None, false).is_ok());
        assert_eq!(asked(&net, "api.tvmaze.com/lookup/shows?thetvdb=81189"), 1, "the NFO's id decides the match");
        assert_eq!(asked(&net, "api.tvmaze.com/search/shows"), 0);
        {
            let db = app.db.lock().unwrap();
            let show = &db.items[&1];
            assert_eq!((show.summary.as_str(), show.extra["metadata_id"].as_str(), show.studio.as_str()), ("From the NFO.", Some("169"), "AMC"), "the NFO first, the rest online");
            assert_eq!((db.items[&3].title.as_str(), db.items[&4].title.as_str()), ("Pilot (NFO)", "Cat's in the Bag..."));
        }
        assert!(!e2_nfo.exists(), "written while writing is off");
        // Written on request: the files other programs wrote stay as they are.
        assert_eq!(app.write_nfo(&[1], true), (1, 2, 0));
        let text = std::fs::read_to_string(&e2_nfo).unwrap();
        assert!(text.contains("<title>Cat's in the Bag...</title>") && text.contains("<season>1</season>") && text.contains("<episode>2</episode>"), "{text}");
        assert!(std::fs::read_to_string(&show_nfo).unwrap().contains("From the NFO.") && !std::fs::read_to_string(&show_nfo).unwrap().contains("Lichtspiel"));
        // Its own file is written over, and not read back by this server.
        app.db.lock().unwrap().items.get_mut(&4).unwrap().summary = "New plot.".into();
        assert_eq!(app.write_all_nfo(), Ok("1 .nfo files written, 2 from other programs left as they are".into()));
        assert!(std::fs::read_to_string(&e2_nfo).unwrap().contains("<plot>New plot.</plot>"));
        let machine = app.db.lock().unwrap().machine_id.clone();
        assert!(crate::library::nfo::read_file(&e2_nfo, ItemKind::Episode, Some(2), &machine).is_none());
        assert!(crate::library::nfo::read_file(&e2_nfo, ItemKind::Episode, Some(2), "another").is_some());
        // With writing on, a change by hand is written at once.
        app.db.lock().unwrap().settings.nfo_write = true;
        app.db.lock().unwrap().items.get_mut(&4).unwrap().summary = "By hand.".into();
        app.nfo_after_change(4, false);
        assert!(std::fs::read_to_string(&e2_nfo).unwrap().contains("<plot>By hand.</plot>"));
        // In a folder of its own: written there, the folders made as needed; nothing next to the videos.
        let own = root.join("nfo-files");
        app.db.lock().unwrap().settings.nfo_dir = own.to_string_lossy().into();
        assert_eq!(app.write_nfo(&[1], true), (3, 0, 0), "files of other programs next to the videos do not count there");
        assert!(scanner::in_sidecar(&own, &show_nfo).is_file() && scanner::in_sidecar(&own, &e2_nfo).is_file());
        app.db.lock().unwrap().settings.nfo_dir.clear();
        // Next to the video is not possible (here: a folder has that name): the data folder.
        std::fs::remove_file(&e2_nfo).unwrap();
        std::fs::create_dir(&e2_nfo).unwrap();
        assert_eq!(app.write_nfo(&[4], false), (1, 0, 0));
        assert!(scanner::in_sidecar(&app.data_dir.join("nfo"), &e2_nfo).is_file());
        assert_eq!(app.write_all_nfo(), Ok("1 .nfo files written (1 of them into the data folder: the media folder is read-only), 2 from other programs left as they are".into()));
        // The video's folder is not there (its disk is off): not written anywhere.
        std::fs::rename(e2_nfo.parent().unwrap(), root.join("away")).unwrap();
        assert_eq!(app.write_nfo(&[4], false), (0, 0, 1));
        std::fs::rename(root.join("away"), e2_nfo.parent().unwrap()).unwrap();
        // Reading switched off: a lookup keeps the online details.
        app.db.lock().unwrap().settings.nfo_read = false;
        assert!(app.match_online(1, None, true).is_ok());
        assert_eq!(app.db.lock().unwrap().items[&1].summary, "A chemistry teacher.");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_librarys_sources_decide_which_sites_are_asked_and_in_what_order() {
        let (app, root) = show_library("online-sources", "Breaking Bad");
        {
            let mut db = app.db.lock().unwrap();
            db.settings.tmdb_api_key = "key".into();
            db.settings.omdb_api_key = "key".into();
            // TVmaze first, TMDB after it; OMDb and plugins off.
            db.sections[0].sources = Some(vec!["tvmaze".into(), "tmdb".into()]);
        }
        let net = fake_internet::serve(tvmaze);
        assert!(app.match_online(1, None, false).is_ok());
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_source"], "tvmaze");
        assert_eq!(asked(&net, "api.themoviedb.org/"), 0, "TMDB was asked although TVmaze found it");
        assert_eq!(asked(&net, "www.omdbapi.com/"), 0, "OMDb is off for the library");
        // Only TMDB: the TVmaze match is looked for again there (TMDB knows nothing here).
        app.db.lock().unwrap().sections[0].sources = Some(vec!["tmdb".into()]);
        assert!(app.match_online(1, None, false).is_err());
        assert!(asked(&net, "api.themoviedb.org/") > 0);
        assert_eq!(asked(&net, "api.tvmaze.com/shows/169?"), 1, "TVmaze was asked although it is off");
        // No online source at all: nothing is looked up.
        app.db.lock().unwrap().sections[0].sources = Some(vec!["plugins".into()]);
        assert_eq!(app.match_online(1, None, true), Err("No online source is switched on for this library".into()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_match_removed_by_hand_is_looked_for_again_only_when_asked() {
        let (app, root) = show_library("online-by-hand", "Breaking Bad");
        app.db.lock().unwrap().items.get_mut(&1).unwrap().extra.insert("unmatched_by_hand".into(), json!(true));
        let _net = fake_internet::serve(tvmaze);
        assert_eq!(app.match_online(1, None, false), Err("The match was removed by hand; use Match… to pick one".into()));
        assert!(app.match_online(1, None, true).is_ok());
        assert!(!app.db.lock().unwrap().items[&1].extra.contains_key("unmatched_by_hand"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_worker_looks_up_one_title_a_turn_and_says_how_it_went() {
        let (app, root) = show_library("online-worker", "Breaking Bad");
        let _net = fake_internet::serve(tvmaze);
        assert_eq!(app.metadata_step(), Step::Idle);
        // Details switched off: only a title asked for by hand is looked up.
        app.db.lock().unwrap().settings.metadata_enabled = false;
        app.meta_queue.lock().unwrap().push_back((1, false));
        assert_eq!(app.metadata_step(), Step::Skipped);
        assert!(app.meta_queue.lock().unwrap().is_empty() && app.meta_progress.lock().unwrap().done == 0);
        app.meta_queue.lock().unwrap().push_back((1, true));
        assert_eq!(app.metadata_step(), Step::Worked);
        {
            let p = app.meta_progress.lock().unwrap();
            assert_eq!((p.done, p.failed), (1, 0));
            assert_eq!((p.last["id"].as_u64(), p.last["title"].as_str(), p.last["ok"].as_bool()), (Some(1), Some("Breaking Bad"), Some(true)));
            assert_eq!(p.last["message"], "Breaking Bad: details from tvmaze, 2 episodes");
        }
        assert!(app.meta_busy.lock().unwrap().is_empty(), "the title stayed marked as being worked on");
        // An episode is no title of its own: counted as failed.
        app.meta_queue.lock().unwrap().push_back((3, true));
        assert_eq!(app.metadata_step(), Step::Worked);
        let p = app.meta_progress.lock().unwrap();
        assert_eq!((p.done, p.failed, p.last["ok"].as_bool()), (2, 1, Some(false)));
        assert_eq!(p.last["message"], "Details are looked up for movies and shows");
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_show_taken_apart_gets_back_its_own_poster_and_its_episodes_names() {
        let (app, root) = show_library("online-unmatch-show", "Breaking Bad");
        let _net = fake_internet::serve(tvmaze);
        assert!(app.match_online(1, None, false).is_ok());
        let folder = root.join("serien").join("Breaking Bad");
        std::fs::write(folder.join("poster.jpg"), jpeg().unwrap().2).unwrap();
        assert_eq!(app.unmatch(1), Ok("Breaking Bad: match removed".into()));
        let db = app.db.lock().unwrap();
        let show = &db.items[&1];
        assert_eq!(show.poster.as_deref(), Some(folder.join("poster.jpg").to_string_lossy().as_ref()), "the show's own poster");
        assert_eq!((show.summary.as_str(), show.rating, show.extra["metadata_status"].as_str()), ("", None, Some("unmatched")));
        let (season, e1) = (&db.items[&2], &db.items[&3]);
        assert_eq!((season.summary.as_str(), season.poster.as_deref()), ("", None), "the season kept what the match brought");
        assert_eq!((e1.title.as_str(), e1.sort_title.as_str(), e1.summary.as_str(), e1.rating, e1.poster.as_deref()), ("Episode 1", "episode 1", "", None, None));
        assert!(!e1.extra.contains_key("originally_available"));
        assert!(!app.metadata_dir(3).exists() && !app.metadata_dir(1).exists(), "the match's pictures stayed");
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn review_scores_wikidata_cannot_give_keep_the_ones_from_before_and_people_from_the_old_server_stay() {
        let (app, root) = show_library("online-scores-busy", "Breaking Bad");
        {
            let mut db = app.db.lock().unwrap();
            let x = &mut db.items.get_mut(&1).unwrap().extra;
            x.insert("ids".into(), json!({"imdb": "tt0903747"}));
            x.insert("ratings".into(), json!({"metacritic": {"score": "85/100"}}));
            x.insert("imported_from_old_server".into(), json!(true));
            x.insert("directors".into(), json!(["From Plex"]));
            x.insert("cast".into(), json!([{"name": "Old Actor"}]));
        }
        let _net = fake_internet::serve(|p| if p.starts_with("query.wikidata.org/sparql") && p.contains("P444") { Some((500, "text/plain", b"busy".to_vec())) } else { tvmaze(p) });
        assert!(app.match_online(1, None, false).is_ok());
        let x = app.db.lock().unwrap().items[&1].extra.clone();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(x["ratings"]["metacritic"]["score"], "85/100", "the scores from before went: {x:?}");
        assert_eq!(x["review_scores_tries"], 1);
        assert!(x["review_scores_at"].as_u64().is_some_and(|t| t > 0));
        assert_eq!(x["directors"], json!(["From Plex"]), "TVmaze names no director: the old server's stays");
        assert_eq!(x["cast"][0]["name"], "Bryan Cranston", "TVmaze's cast replaces the old one");
    }

    #[test]
    fn an_id_in_the_folder_name_not_found_online_falls_back_to_a_search() {
        let (app, root) = show_library("online-tag-gone", "Breaking Bad {tvdb-1}");
        let net = fake_internet::serve(tvmaze);
        assert!(app.match_online(1, None, false).is_ok());
        assert_eq!(asked(&net, "api.tvmaze.com/lookup/shows?thetvdb=1"), 1);
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_id"], "169", "found by its name");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cast_photos_past_the_limit_are_not_fetched_and_a_still_already_there_is_kept() {
        let (app, root) = show_library("online-photos", "Breaking Bad");
        app.db.lock().unwrap().settings.cast_photos_limit = 0;
        let net = fake_internet::serve(tvmaze);
        assert!(app.match_online(1, None, false).is_ok());
        let cast = app.db.lock().unwrap().items[&1].extra["cast"][0].clone();
        assert_eq!(cast["key"], "tvmaze-14245");
        assert!(cast.get("thumb").is_none(), "{cast}");
        assert_eq!(asked(&net, "static.tvmaze.com/bryan.jpg"), 0);
        // Looked up again: the episode's still is on disk already.
        assert!(app.match_online(1, None, true).is_ok());
        assert_eq!(asked(&net, "static.tvmaze.com/e1.jpg"), 1, "the still was downloaded again");
        assert!(app.db.lock().unwrap().items[&3].poster.as_deref().is_some_and(|p| p.ends_with("still.jpg")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_id_plex_matched_is_used_when_no_name_carries_one() {
        let (app, root) = show_library("online-plex-id", "Breaking Bad");
        let mut db = app.db.lock().unwrap();
        let show = db.items.get_mut(&1).unwrap();
        show.extra.insert("plex_id".into(), json!({"source": "tvdb", "id": "81189"}));
        let show = show.clone();
        assert_eq!(App::id_tag_of(&db, &show), Some(("tvdb", "81189".to_string())));
        let mut other = show.clone();
        other.extra.insert("plex_id".into(), json!({"source": "agent", "id": "1"}));
        assert_eq!(App::id_tag_of(&db, &other), None, "a source Lichtspiel does not ask");
        assert_eq!(App::id_tag_of(&db, &db.items[&3].clone()), None, "an episode has no tag of its own");
        // An episode lying right in the library folder: the show has no folder of its own to read.
        let loose = root.join("serien").join("S01E01 {tvdb-5}.mkv");
        db.items.get_mut(&3).unwrap().file.as_mut().unwrap().path = loose.to_string_lossy().to_string();
        db.items.get_mut(&4).unwrap().file = None;
        let mut plain = show.clone();
        plain.extra.remove("plex_id");
        assert_eq!(App::id_tag_of(&db, &plain), None);
        drop(db);
        // Details switched off: nothing is queued unless asked for by hand.
        app.db.lock().unwrap().settings.metadata_enabled = false;
        app.queue_online_details(&[3], false);
        assert!(app.meta_queue.lock().unwrap().is_empty());
        app.queue_online_details(&[3], true);
        assert!(app.meta_queue.lock().unwrap().iter().any(|q| *q == (1, true)), "the episode's show was not queued");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refetching_queues_the_matched_titles_of_the_libraries_chosen() {
        let (app, root) = show_library("online-refetch", "Breaking Bad");
        app.db.lock().unwrap().items.get_mut(&1).unwrap().extra.insert("metadata_status".into(), json!("matched"));
        assert_eq!(app.refetch_details(|s| s.id == 2), 0);
        assert_eq!(app.refetch_details(|s| s.id == 1), 1);
        assert!(app.meta_queue.lock().unwrap().iter().any(|q| *q == (1, true)));
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A movie looked up on TMDB (with a key) against the stand-in for the internet.
#[cfg(test)]
mod tmdb_tests {
    use super::*;
    use crate::library::metadata::fake_internet::{self, jpeg, Answer};
    use crate::server::tests::test_app;

    /// A movie library in German with a TMDB key: "Heat" (1) in `folder`.
    fn movie_library(name: &str, folder: &str) -> (Arc<App>, PathBuf) {
        let (app, root) = test_app(name);
        let media = root.join("filme");
        std::fs::create_dir_all(media.join(folder)).unwrap();
        let f = media.join(folder).join("Heat.1995.mkv");
        std::fs::write(&f, "x").unwrap();
        let mut db = app.db.lock().unwrap();
        db.settings.tmdb_api_key = "abc123".into();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "language": "de", "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
        let mut it: Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat", "year": 1995, "added_at": 0, "updated_at": 0})).unwrap();
        it.file = Some(db::MediaFile { path: f.to_string_lossy().to_string(), ..Default::default() });
        db.items.insert(1, it);
        drop(db);
        (app, root)
    }

    fn tmdb(path: &str) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        assert!(!p.starts_with("api.themoviedb.org") || q.contains("api_key=abc123"), "TMDB asked without the key: {path}");
        match p {
            "api.themoviedb.org/3/search/movie" => fake_internet::json(json!({"results": [
                {"id": 949, "title": "Heat", "original_title": "Heat", "release_date": "1995-12-15", "overview": "", "poster_path": "/p.jpg"},
            ]})),
            "api.themoviedb.org/3/find/tt0113277" => fake_internet::json(json!({"movie_results": [{"id": 949}], "tv_results": []})),
            "api.themoviedb.org/3/movie/949" if q.starts_with("language=en") => fake_internet::json(json!({"overview": "Cops and robbers."})),
            "api.themoviedb.org/3/movie/949" => fake_internet::json(json!({
                "id": 949, "title": "Heat", "original_title": "Heat", "overview": "", "tagline": "A Los Angeles crime saga", "release_date": "1995-12-15", "runtime": 170,
                "genres": [{"name": "Krimi"}, {"name": "Drama"}], "production_companies": [{"name": "Warner Bros."}], "production_countries": [{"name": "USA"}],
                "vote_average": 7.94, "vote_count": 7000, "poster_path": null, "backdrop_path": "/b.jpg",
                "release_dates": {"results": [{"iso_3166_1": "US", "release_dates": [{"certification": "R"}]}, {"iso_3166_1": "DE", "release_dates": [{"certification": ""}, {"certification": "16"}]}]},
                "credits": {
                    "cast": [{"id": 1158, "name": "Al Pacino", "character": "Vincent Hanna", "profile_path": "/al.jpg"}, {"id": 380, "name": "Robert De Niro", "character": "Neil McCauley", "profile_path": null}],
                    "crew": [{"job": "Director", "department": "Directing", "name": "Michael Mann"}, {"job": "Screenplay", "department": "Writing", "name": "Michael Mann"},
                             {"job": "Writer", "department": "Writing", "name": "Michael Mann"}, {"job": "Producer", "department": "Production", "name": "Art Linson"}],
                },
                "external_ids": {"imdb_id": "tt0113277"},
                "videos": {"results": []},
                "images": {"logos": [{"file_path": "/l.svg", "iso_639_1": "de"}, {"file_path": "/l.png", "iso_639_1": "en", "vote_average": 5.0}, {"file_path": "/x.png", "iso_639_1": "fr"}]},
                "belongs_to_collection": null,
            })),
            "api.themoviedb.org/3/movie/949/images" => fake_internet::json(json!({"posters": [{"file_path": "/en.jpg"}], "backdrops": []})),
            "query.wikidata.org/sparql" => fake_internet::json(json!({"results": {"bindings": []}})),
            _ if p.starts_with("image.tmdb.org/t/p/") => jpeg(),
            _ => None,
        }
    }

    #[test]
    fn a_movie_is_matched_on_tmdb_in_the_librarys_language_with_english_where_german_is_missing() {
        let (app, root) = movie_library("tmdb-movie", "Heat (1995)");
        let net = fake_internet::serve(tmdb);
        assert_eq!(app.match_online(1, None, false), Ok("Heat: details from tmdb".into()));
        let asked = net.asked.lock().unwrap().clone();
        assert!(asked.iter().any(|a| a.starts_with("api.themoviedb.org/3/search/movie?query=Heat&language=de&include_adult=false&year=1995")), "{asked:?}");
        let db = app.db.lock().unwrap();
        let it = &db.items[&1];
        // The German plot is empty: the English one. The German age rating, not the American.
        assert_eq!((it.summary.as_str(), it.content_rating.as_str(), it.studio.as_str(), it.tagline.as_str()), ("Cops and robbers.", "FSK 16", "Warner Bros.", "A Los Angeles crime saga"));
        assert_eq!((it.year, it.rating), (Some(1995), Some(7.9)));
        let x = &it.extra;
        assert_eq!(x["directors"], json!(["Michael Mann"]));
        assert_eq!(x["writers"], json!(["Michael Mann"]), "a writer named twice");
        assert_eq!(x["producers"], json!(["Art Linson"]));
        assert_eq!((x["runtime_minutes"].as_u64(), x["metadata_language"].as_str()), (Some(170), Some("de")));
        assert_eq!(x["ids"], json!({"tmdb": "949", "imdb": "tt0113277"}));
        assert_eq!(x["ratings"]["tmdb"]["score"], "7.9/10");
        assert_eq!(x["countries"], json!(["USA"]));
        assert_eq!(x["cast"][0]["thumb"], "/library/people/tmdb-1158/thumb");
        assert!(x["cast"][1].get("thumb").is_none(), "a photo for someone without one");
        // No German poster: the English one; the logo a picture in English, never the drawing.
        assert!(asked.iter().any(|a| a == "image.tmdb.org/t/p/w500/en.jpg"));
        assert!(asked.iter().any(|a| a == "image.tmdb.org/t/p/w500/l.png"));
        assert!(!asked.iter().any(|a| a.contains("l.svg")));
        assert!(it.poster.as_deref().is_some_and(|p| Path::new(p).is_file()));
        assert!(x["logo"].as_str().is_some_and(|p| p.ends_with("logo.png")));
        assert!(x["art"].as_str().is_some_and(|p| Path::new(p).is_file()));
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_imdb_id_in_the_folder_name_is_found_on_tmdb() {
        let (app, root) = movie_library("tmdb-tag", "Heat (1995) {imdb-tt0113277}");
        let net = fake_internet::serve(tmdb);
        assert!(app.match_online(1, None, false).is_ok());
        let asked = net.asked.lock().unwrap().clone();
        assert!(asked.iter().any(|a| a.starts_with("api.themoviedb.org/3/find/tt0113277?external_source=imdb_id")), "{asked:?}");
        assert!(!asked.iter().any(|a| a.contains("/search/")), "searched although the folder names the movie");
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_id"], "949");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_poster_that_cannot_be_downloaded_is_counted_and_tried_again_later() {
        let (app, root) = movie_library("tmdb-no-poster", "Heat (1995)");
        let _net = fake_internet::serve(|p| if p.starts_with("image.tmdb.org/t/p/w500/en.jpg") { Some((200, "text/html", b"<html>".to_vec())) } else { tmdb(p) });
        assert!(app.match_online(1, None, false).is_ok());
        assert_eq!(app.db.lock().unwrap().items[&1].extra["poster_tries"], 1);
        assert!(app.match_online(1, None, true).is_ok());
        let db = app.db.lock().unwrap();
        assert_eq!(db.items[&1].extra["poster_tries"], 2);
        assert_eq!(db.items[&1].poster, None);
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }
}
