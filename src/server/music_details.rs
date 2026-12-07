//! Online details for music libraries: an artist is matched on MusicBrainz and gets its picture, biography
//! and genres; its albums get their covers (Cover Art Archive), the year of their first release, its date and
//! their kind (album, EP, single, live …). Covers in the album folders stay, as do fields edited by hand.

use super::*;

/// An album of the artist as it stands before the lookup.
struct AlbumHere {
    id: u64,
    title: String,
    year: Option<u32>,
    /// The release group it was matched with before.
    matched: Option<String>,
    /// Its cover stays (chosen by hand, or from its folder while those come first).
    keeps_cover: bool,
}

impl App {
    /// Looks up an artist and its albums (`choice`: a MusicBrainz artist id picked by hand).
    pub fn match_music(self: &Arc<Self>, id: u64, choice: Option<(String, String)>, force: bool) -> Result<String, String> {
        use crate::library::metadata;
        let (settings, name, stored, recent, albums, keeps_picture) = {
            let db = self.db.lock().unwrap();
            let it = db.items.get(&id).ok_or("No such item")?;
            if it.kind != ItemKind::Artist {
                return Err("Music details are looked up for artists".into());
            }
            let settings = db.settings_for_section(it.section_id);
            let s = |it: &Item, k: &str| it.extra.get(k).and_then(|v| v.as_str()).map(String::from);
            let stored = (s(it, "metadata_source").as_deref() == Some("musicbrainz")).then(|| s(it, "metadata_id")).flatten();
            let recent = s(it, "metadata_status").as_deref() == Some("unmatched")
                && it.extra.get("match_version").and_then(|v| v.as_u64()) == Some(MATCH_VERSION)
                && it.extra.get("metadata_checked_at").and_then(|v| v.as_u64()).is_some_and(|t| now().saturating_sub(t) < 7 * 86400);
            // (Pictures downloaded before are in metadata/; any other is from the folders.)
            let downloaded = self.data_dir.join("metadata");
            let ours = |p: &Option<String>| p.as_deref().is_some_and(|p| Path::new(p).starts_with(&downloaded));
            let keeps = |it: &Item| it.locked.iter().any(|l| l == "poster")
                || (it.poster.is_some() && !ours(&it.poster) && settings.local_pictures_first);
            let albums = db.children(id).iter().filter(|a| a.kind == ItemKind::Album).map(|a| AlbumHere {
                id: a.id, title: a.title.clone(), year: a.year,
                matched: (s(a, "metadata_source").as_deref() == Some("musicbrainz")).then(|| s(a, "metadata_id")).flatten(),
                keeps_cover: keeps(a),
            }).collect::<Vec<_>>();
            (settings.clone(), s(it, "file_title").unwrap_or_else(|| it.title.clone()), stored, recent, albums, keeps(it))
        };
        if !settings.music_details {
            return Err("Music details are switched off (Settings → Movie and show details)".into());
        }
        if !metadata::source_on(&settings, "musicbrainz") {
            return Err("MusicBrainz is switched off for this library".into());
        }
        if let Some((src, _)) = choice.as_ref().filter(|(s, _)| s != "musicbrainz") {
            return Err(format!("unknown source {src}"));
        }
        let n = metadata::normalize(&name);
        if choice.is_none() && (name == crate::library::music::UNKNOWN_ARTIST || n == "various artists" || n == "various" || n.is_empty()) {
            return Err(format!("{name}: not looked up online"));
        }
        if choice.is_none() && stored.is_none() && recent && !force {
            return Err("No match was found recently; use Refresh metadata".into());
        }
        let had_stored = choice.is_none() && stored.is_some();
        let mut groups = None;
        let mbid = match choice.map(|c| c.1).or(stored) {
            Some(m) => m,
            None => {
                let found = metadata::mb_artist_search(&name)?;
                let sure: Vec<&metadata::Candidate> = found.iter().filter(|c| metadata::acceptable(c)).take(3).collect();
                match sure.len() {
                    0 => {
                        if let Some(it) = self.db.lock().unwrap().items.get_mut(&id) {
                            it.extra.insert("metadata_status".into(), json!("unmatched"));
                            it.extra.insert("metadata_checked_at".into(), json!(now()));
                            it.extra.insert("match_version".into(), json!(MATCH_VERSION));
                        }
                        return Err(match found.first() {
                            None => format!("Nothing found on MusicBrainz for \"{name}\""),
                            Some(c) => format!("No sure match on MusicBrainz for \"{name}\" (closest: {})", c.title),
                        });
                    }
                    1 => sure[0].id.clone(),
                    // Several artists of this name: the one with most of the albums here.
                    _ => {
                        let mut best: Option<(usize, String, Vec<metadata::ReleaseGroup>)> = None;
                        for c in sure {
                            let g = metadata::mb_release_groups(&c.id)?;
                            let hits = albums.iter().filter(|a| metadata::mb_album_match(&g, &a.title, a.year).is_some()).count();
                            if best.as_ref().is_none_or(|(b, _, _)| hits > *b) { best = Some((hits, c.id.clone(), g)); }
                        }
                        let (_, m, g) = best.expect("at least two");
                        groups = Some(g);
                        m
                    }
                }
            }
        };
        let artist = match metadata::mb_artist(&settings, &mbid) {
            Ok(a) => a,
            Err(e) if e.ends_with("HTTP 404") && had_stored => {
                // The artist kept from before is gone (merged into another): looked for again.
                elog!("details for item {id}: musicbrainz-{mbid} is gone online; looking the artist up again");
                if let Some(it) = self.db.lock().unwrap().items.get_mut(&id) {
                    it.extra.remove("metadata_source");
                    it.extra.remove("metadata_id");
                }
                return self.match_music(id, None, force);
            }
            Err(e) => return Err(e),
        };
        let groups = match groups {
            Some(g) => g,
            None => metadata::mb_release_groups(&mbid).unwrap_or_else(|e| { elog!("albums of item {id} ({name}): {e}"); vec![] }),
        };
        // Pictures, downloaded without holding the library lock.
        let picture = artist.picture_url.as_ref().filter(|_| settings.meta_artwork && !keeps_picture).and_then(|u| {
            let dest = self.metadata_dir(id).join("poster.jpg");
            match metadata::download_why(u, &dest) {
                Ok(()) => Some(dest.to_string_lossy().to_string()),
                Err(e) => { elog!("picture of item {id} ({name}): {e}"); None }
            }
        });
        let mut found: Vec<(u64, metadata::ReleaseGroup, Option<String>)> = vec![];
        for a in &albums {
            let Some(g) = metadata::mb_album_match(&groups, &a.title, a.year) else { continue };
            let mut cover = None;
            if settings.meta_artwork && !a.keeps_cover {
                let dest = self.metadata_dir(a.id).join("poster.jpg");
                // The same album as before keeps the cover it has; a new one (or one without) asks the archive.
                let have = a.matched.as_deref() == Some(g.id.as_str()) && metadata::file_image_type(&dest).is_some();
                // (An album without a cover in the archive answers 404: nothing to say about it.)
                if have || metadata::download_why(&metadata::cover_url(&g.id), &dest).is_ok() {
                    cover = Some(dest.to_string_lossy().to_string());
                }
            }
            found.push((a.id, g.clone(), cover));
        }
        let mut db = self.db.lock().unwrap();
        let Some(it) = db.items.get_mut(&id) else { return Err("The item went away".into()) };
        if !it.extra.contains_key("file_title") {
            it.extra.insert("file_title".into(), json!(it.title));
        }
        it.extra.remove("metadata_checked_at");
        let mut ids = json!({"musicbrainz": artist.id});
        if let Some(q) = &artist.wikidata { ids["wikidata"] = json!(q); }
        let mut meta = json!({"extra": {
            "metadata_source": "musicbrainz", "metadata_id": artist.id, "metadata_status": "matched", "matched_at": now(),
            "match_version": MATCH_VERSION, "ids": ids,
        }});
        if !artist.summary.is_empty() {
            meta["summary"] = json!(artist.summary);
            meta["extra"]["metadata_language"] = json!(artist.language);
        }
        if !artist.genres.is_empty() { meta["genres"] = json!(artist.genres); }
        if let Some(p) = &picture { meta["poster"] = json!(p); }
        apply_metadata(it, &meta, false);
        let mut changed = vec![id];
        for (aid, g, cover) in &found {
            let Some(a) = db.items.get_mut(aid) else { continue };
            let mut m = json!({"extra": {"metadata_source": "musicbrainz", "metadata_id": g.id, "ids": {"musicbrainz_release_group": g.id}}});
            if let Some(y) = g.date.get(..4).and_then(|y| y.parse::<u32>().ok()).filter(|y| *y > 1800) { m["year"] = json!(y); }
            if g.date.len() == 10 { m["extra"]["originally_available"] = json!(g.date); }
            if let Some(r) = g.release { m["extra"]["release"] = json!(r); }
            if let Some(c) = cover { m["poster"] = json!(c); }
            apply_metadata(a, &m, false);
            changed.push(*aid);
        }
        drop(db);
        for i in changed {
            let _ = std::fs::remove_file(self.data_dir.join("cache").join("thumbs").join(format!("{i}.jpg")));
        }
        Ok(format!("{}: details from musicbrainz, {} of {} albums", if artist.name.is_empty() { &name } else { &artist.name }, found.len(), albums.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::metadata::fake_internet::{self, jpeg, json as answer, Answer};
    use crate::server::tests::test_app;

    /// A music library with Nirvana's "Nevermind (Remastered)" (cover in its folder or not) and "Bleach".
    fn music_library(name: &str, folder_cover: bool) -> (Arc<App>, PathBuf) {
        let (app, root) = test_app(name);
        let media = root.join("musik");
        let dir = media.join("Nirvana").join("Nevermind");
        std::fs::create_dir_all(&dir).unwrap();
        let mut db = app.db.lock().unwrap();
        db.settings.metadata_language = "en".into();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Musik", "kind": "music", "paths": [media.to_string_lossy()], "created_at": 0})).unwrap());
        let item = |id: u64, kind: &str, parent: Option<u64>, title: &str, year: Option<u32>| -> Item {
            serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "parent_id": parent, "title": title, "sort_title": title, "year": year, "added_at": 0, "updated_at": 0})).unwrap()
        };
        db.items.insert(1, item(1, "artist", None, "Nirvana", None));
        let mut nevermind = item(2, "album", Some(1), "Nevermind (Remastered)", Some(2011));
        if folder_cover {
            let c = dir.join("cover.jpg");
            std::fs::write(&c, jpeg().unwrap().2).unwrap();
            nevermind.poster = Some(c.to_string_lossy().to_string());
        }
        db.items.insert(2, nevermind);
        db.items.insert(3, item(3, "album", Some(1), "Bleach", Some(1989)));
        db.items.insert(4, item(4, "album", Some(1), "Some Bootleg", None));
        drop(db);
        (app, root)
    }

    /// MusicBrainz knowing two bands called Nirvana; the American one has "Nevermind" and "Bleach".
    fn musicbrainz(path: &str) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "musicbrainz.org/ws/2/artist" if q.contains("Nirvana") => answer(json!({"artists": [
                {"id": "uk", "name": "Nirvana", "score": 100, "disambiguation": "60s band from the UK"},
                {"id": "us", "name": "Nirvana", "score": 100, "disambiguation": "90s US grunge band"},
            ]})),
            "musicbrainz.org/ws/2/artist" => answer(json!({"artists": []})),
            "musicbrainz.org/ws/2/release-group" if q.contains("artist=uk") => answer(json!({"release-group-count": 1, "release-groups": [
                {"id": "uk1", "title": "The Story of Simon Simopath", "first-release-date": "1967", "primary-type": "Album"}]})),
            "musicbrainz.org/ws/2/release-group" if q.contains("artist=us") => answer(json!({"release-group-count": 2, "release-groups": [
                {"id": "nm", "title": "Nevermind", "first-release-date": "1991-09-24", "primary-type": "Album", "secondary-types": []},
                {"id": "bl", "title": "Bleach", "first-release-date": "1989-06", "primary-type": "Album", "secondary-types": []}]})),
            "musicbrainz.org/ws/2/artist/us" => answer(json!({"id": "us", "name": "Nirvana", "genres": [{"name": "grunge", "count": 20}],
                "relations": [{"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q11649"}}]})),
            "www.wikidata.org/w/api.php" => answer(json!({"entities": {"Q11649": {
                "claims": {"P18": [{"mainsnak": {"datavalue": {"value": "Nirvana 1992.jpg"}}}]},
                "sitelinks": {"enwiki": {"title": "Nirvana (band)"}}}}})),
            "en.wikipedia.org/w/api.php" => answer(json!({"query": {"pages": [{"extract": "Nirvana was an American rock band formed in Aberdeen, Washington, in 1987."}]}})),
            "commons.wikimedia.org/wiki/Special:FilePath/Nirvana%201992.jpg" => jpeg(),
            "coverartarchive.org/release-group/nm/front-500" | "coverartarchive.org/release-group/bl/front-500" => jpeg(),
            _ => None,
        }
    }

    #[test]
    fn an_artist_is_matched_on_musicbrainz_with_its_picture_biography_and_albums() {
        let (app, root) = music_library("music-details", true);
        let net = fake_internet::serve(musicbrainz);
        // Two bands of the name: the one with the albums here.
        assert_eq!(app.match_music(1, None, false), Ok("Nirvana: details from musicbrainz, 2 of 3 albums".into()));
        {
            let db = app.db.lock().unwrap();
            let a = &db.items[&1];
            assert!(a.summary.starts_with("Nirvana was an American rock band"));
            assert_eq!(a.genres, vec!["Grunge"]);
            assert_eq!(a.extra["metadata_id"], "us");
            assert_eq!(a.extra["ids"]["wikidata"], "Q11649");
            assert!(a.poster.as_deref().is_some_and(|p| p.ends_with("poster.jpg") && Path::new(p).starts_with(&app.data_dir)));
            // The cover in the album's folder stays; the original year and date come from MusicBrainz.
            let nm = &db.items[&2];
            assert!(nm.poster.as_deref().is_some_and(|p| p.ends_with("cover.jpg")));
            assert_eq!((nm.year, nm.extra["originally_available"].as_str(), nm.extra["release"].as_str()), (Some(1991), Some("1991-09-24"), Some("album")));
            let bl = &db.items[&3];
            assert!(bl.poster.as_deref().is_some_and(|p| Path::new(p).starts_with(app.metadata_dir(3))));
            assert_eq!((bl.year, bl.extra.get("originally_available")), (Some(1989), None));
            assert!(!db.items[&4].extra.contains_key("metadata_id"));
        }
        // Asked again, the match from before is used and a cover already there is not downloaded again.
        net.asked.lock().unwrap().clear();
        assert!(app.match_music(1, None, false).is_ok());
        let asked = net.asked.lock().unwrap().clone();
        assert!(!asked.iter().any(|a| a.starts_with("musicbrainz.org/ws/2/artist?") || a.starts_with("coverartarchive.org")), "{asked:?}");
        drop(net);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_artist_gone_from_musicbrainz_is_looked_for_again_and_one_picked_by_hand_is_not() {
        let (app, root) = music_library("music-details-gone", false);
        let net = fake_internet::serve(musicbrainz);
        // Matched before with an artist since merged into another (MusicBrainz answers 404 for it).
        if let Some(a) = app.db.lock().unwrap().items.get_mut(&1) {
            a.extra.insert("metadata_source".into(), json!("musicbrainz"));
            a.extra.insert("metadata_id".into(), json!("merged"));
        }
        assert_eq!(app.match_music(1, None, false), Ok("Nirvana: details from musicbrainz, 2 of 3 albums".into()));
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_id"], "us");
        let asked = net.asked.lock().unwrap().clone();
        let at = |s: &str| asked.iter().position(|a| a.starts_with(s)).unwrap_or_else(|| panic!("{s} not asked: {asked:?}"));
        assert!(at("musicbrainz.org/ws/2/artist/merged") < at("musicbrainz.org/ws/2/artist?"));
        // One picked by hand that is not there is said so, and the match from before stays.
        assert_eq!(app.match_music(1, Some(("musicbrainz".into(), "nobody".into())), false), Err("musicbrainz.org answered HTTP 404".into()));
        assert_eq!(app.db.lock().unwrap().items[&1].extra["metadata_id"], "us");
        assert_eq!(app.match_music(1, Some(("tmdb".into(), "1".into())), false), Err("unknown source tmdb".into()));
        drop(net);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_music_librarys_sources_are_musicbrainz_and_plugins_and_a_change_reloads_its_artists() {
        let (app, root) = music_library("music-details-sources", false);
        let sec = app.db.lock().unwrap().sections[0].clone();
        assert_eq!(sec.sources_view(), vec![("musicbrainz", true), ("plugins", true)]);
        assert!(sec.check_sources(&["tmdb".into()]).is_err());
        assert_eq!(sec.check_sources(&["MusicBrainz".into()]), Ok(vec!["musicbrainz".to_string()]));
        // Only artists matched before are downloaded again (albums come with their artist).
        assert_eq!(app.refetch_details(|_| true), 0);
        if let Some(a) = app.db.lock().unwrap().items.get_mut(&1) { a.extra.insert("metadata_status".into(), json!("matched")); }
        assert_eq!(app.refetch_details(|_| true), 1);
        assert_eq!(app.meta_queue.lock().unwrap().pop_front(), Some((1, true)));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn music_details_are_left_out_when_switched_off_and_a_miss_waits_a_week() {
        let (app, root) = music_library("music-details-off", false);
        let _net = fake_internet::serve(musicbrainz);
        app.db.lock().unwrap().settings.music_details = false;
        assert!(app.match_music(1, None, true).unwrap_err().starts_with("Music details are switched off"));
        app.db.lock().unwrap().settings.music_details = true;
        app.db.lock().unwrap().sections[0].sources = Some(vec!["plugins".into()]);
        assert_eq!(app.match_music(1, None, true), Err("MusicBrainz is switched off for this library".into()));
        // The queue leaves out what would only be turned away.
        app.queue_online_details(&[2], false);
        assert!(app.meta_queue.lock().unwrap().is_empty());
        app.db.lock().unwrap().sections[0].sources = None;
        app.queue_online_details(&[2], false);
        assert_eq!(app.meta_queue.lock().unwrap().pop_front(), Some((1, false)));
        // Unknown artists are not asked for; an artist MusicBrainz does not know is tried again only after a week.
        if let Some(a) = app.db.lock().unwrap().items.get_mut(&1) { a.title = "Gibt Es Nicht".into(); }
        assert_eq!(app.match_music(1, None, false), Err("Nothing found on MusicBrainz for \"Gibt Es Nicht\"".into()));
        assert_eq!(app.match_music(1, None, false), Err("No match was found recently; use Refresh metadata".into()));
        assert!(details_retry_list(&app.db.lock().unwrap()).is_empty());
        // Through the general lookup, as "Refresh metadata" does it.
        if let Some(a) = app.db.lock().unwrap().items.get_mut(&1) { a.title = crate::library::music::UNKNOWN_ARTIST.into(); }
        assert_eq!(app.match_online(1, None, true), Err("Unknown Artist: not looked up online".into()));
        // An album is not looked up by itself.
        assert!(app.match_music(2, None, true).is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
