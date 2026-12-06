//! Tests for the import from the old server.

use super::*;

#[test]
fn reads_plex_external_ids() {
    let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let ext = plex_external_id;
    assert_eq!(ext("plex://movie/5d776", &v(&["imdb://tt0133093", "tmdb://603", "tvdb://169"])), Some(("tmdb", "603".into())));
    assert_eq!(ext("plex://movie/5d776", &v(&["imdb://tt0133093"])), Some(("imdb", "tt0133093".into())));
    assert_eq!(ext("com.plexapp.agents.imdb://tt0133093?lang=en", &[]), Some(("imdb", "tt0133093".into())));
    assert_eq!(ext("com.plexapp.agents.themoviedb://603?lang=de", &[]), Some(("tmdb", "603".into())));
    assert_eq!(ext("com.plexapp.agents.thetvdb://81189?lang=en", &[]), Some(("tvdb", "81189".into())));
    assert_eq!(ext("com.plexapp.agents.none://1", &[]), None);
    assert_eq!(ext("local://5", &v(&["imdb://xx"])), None);
}
#[test]
fn paths() {
    let maps = vec![("D:\\Filme".to_string(), "/media/Filme".to_string()), ("D:\\".to_string(), "/media/other".to_string())];
    assert_eq!(map_path("D:\\Filme\\Alien (1979)\\Alien.mkv", &maps), "/media/Filme/Alien (1979)/Alien.mkv");
    assert_eq!(map_path("d:\\filme\\x.mkv", &maps), "/media/Filme/x.mkv");
    assert_eq!(map_path("D:\\Serien\\a.mkv", &maps), "/media/other/Serien/a.mkv");
    assert_eq!(map_path("/volume1/video/a.mkv", &maps), "/volume1/video/a.mkv");
    assert_eq!(map_path("/volume1/video/a.mkv", &[("/volume1/video".into(), "/media".into())]), "/media/a.mkv");
    assert_eq!(path_key("C:\\Movies\\A.mkv"), path_key("c:/movies/a.mkv"));
    // Plex's own copies are no files of the library.
    assert!(plex_own_copy("/volume1/Plex/Library/Application Support/Plex Media Server/Cache/Transcode/Sync+/32830225/7b/114737.mp4"));
    assert!(plex_own_copy("D:\\Filme\\Alien (1979)\\Plex Versions\\Optimized for Mobile\\Alien.mp4"));
    assert!(!plex_own_copy("/volume1/video/Filme/Alien (1979)/Alien.mkv"));
    assert_eq!(date_to_epoch("1970-01-02 00:00:10"), Some(86410));
    assert_eq!(db_date(86400 * 365), "1971-01-01");
}

#[cfg(test)]
mod credits_index_tests {
    use super::*;
    #[test]
    fn finds_files_under_another_root() {
        let mut idx = CreditsIndex::default();
        let v = vec![2_648_297u64];
        let k = path_key("/volume1/Serien/Daisy Jones/Season 1/S01E01.mkv");
        for (n, t) in [&mut idx.tail3, &mut idx.tail2].into_iter().enumerate() {
            t.insert(path_tail(&k, 3 - n), Some(v.clone()));
        }
        idx.exact.insert(k, v.clone());
        assert_eq!(idx.get("/data/tv/Daisy Jones/Season 1/S01E01.mkv"), Some(&v));
        assert_eq!(idx.get(r"D:\Daisy Jones\Season 1\S01E01.mkv"), Some(&v));
        assert_eq!(idx.get("/data/tv/Other/Season 1/S01E02.mkv"), None);
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::data::db::{Item, MediaFile};

    /// A tiny old-server database: two old movies with the same guid ("Movies" and "Movies 4K"),
    /// watched and rated by account 1, with two logged viewings.
    fn old_db(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let f = dir.join("plex.db");
        let c = Connection::open(&f).unwrap();
        c.execute_batch("create table metadata_items (id, parent_id, metadata_type, guid, title, original_title, summary, tagline, studio, content_rating, rating, year, originally_available_at, added_at);
            create table media_items (id, metadata_item_id); create table media_parts (id, media_item_id, file);
            create table metadata_item_settings (account_id, guid, rating, view_offset, view_count, last_viewed_at);
            create table metadata_item_views (account_id, guid, viewed_at); create table accounts (id, name);
            insert into accounts values (1, 'ste');
            insert into metadata_items values (100, null, 1, 'plex://movie/x', 'X', '', '', '', '', '', null, 2000, null, 0), (101, null, 1, 'plex://movie/x', 'X', '', '', '', '', '', null, 2000, null, 0);
            insert into media_items values (1, 100), (2, 101); insert into media_parts values (1, 1, '/m/a.mkv'), (2, 2, '/m4k/a.mkv');
            insert into metadata_item_settings values (1, 'plex://movie/x', 8, 0, 1, 1000);
            insert into metadata_item_views values (1, 'plex://movie/x', 500), (1, 'plex://movie/x', 900);").unwrap();
        f
    }

    fn app_with_two_copies(name: &str) -> (Arc<App>, PathBuf, Options) {
        let (app, root) = crate::server::tests::test_app(name);
        {
            let mut db = app.db.lock().unwrap();
            for (id, path) in [(10u64, "/m/a.mkv"), (11, "/m4k/a.mkv")] {
                let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": "X", "sort_title": "x", "added_at": 0, "updated_at": 0})).unwrap();
                i.file = Some(MediaFile { path: path.into(), ..Default::default() });
                db.items.insert(id, i);
            }
        }
        let o = Options { db: old_db(&root.join("old")), path_map: vec![], libraries: false, watched: true, playlists: false, markers: false, details: false, accounts: HashMap::from([(1, 1)]) };
        (app, root, o)
    }

    #[test]
    fn the_same_movie_in_two_old_libraries_is_watched_in_both() {
        let (app, root, o) = app_with_two_copies("import-guid");
        run(&app, &o).unwrap();
        let db = app.db.lock().unwrap();
        let got: Vec<(u32, Option<f32>, usize)> = [10, 11].iter().map(|i| (db.view(1, *i).view_count, db.view(1, *i).rating, db.history.iter().filter(|h| h.item_id == *i).count())).collect();
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got, vec![(1, Some(8.0), 2), (1, Some(8.0), 2)], "(watched, rating, history entries) of each copy");
    }

    #[test]
    fn importing_twice_keeps_the_play_history_as_it_was() {
        let (app, root, o) = app_with_two_copies("import-twice");
        run(&app, &o).unwrap();
        let first = app.db.lock().unwrap().history.len();
        run(&app, &o).unwrap();
        let second = app.db.lock().unwrap().history.len();
        let _ = std::fs::remove_dir_all(&root);
        assert!(first > 0);
        assert_eq!(second, first, "the second import added the viewings again");
    }

    #[test]
    fn the_old_database_is_copied_again_only_when_it_changed() {
        let root = std::env::temp_dir().join(format!("lichtspiel-open-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = old_db(&root);
        let work = root.join("work");
        drop(open_copy(&src, &work).unwrap());
        // Something only the copy has: a fresh copy would lose it.
        Connection::open(work.join("library.db")).unwrap().execute_batch("create table only_in_copy (x)").unwrap();
        let kept = open_copy(&src, &work).unwrap().prepare("select * from only_in_copy").is_ok();
        // The old server writes to its database: copied again.
        std::thread::sleep(std::time::Duration::from_millis(20));
        Connection::open(&src).unwrap().execute_batch("insert into accounts values (2, 'kid')").unwrap();
        let fresh = open_copy(&src, &work).unwrap().prepare("select * from only_in_copy").is_err();
        let _ = std::fs::remove_dir_all(&root);
        assert!(kept, "the unchanged old database was copied again");
        assert!(fresh, "a changed old database was not copied again");
    }

    #[test]
    fn a_copy_of_another_file_is_not_taken_for_the_old_database() {
        let root = std::env::temp_dir().join(format!("lichtspiel-open-other-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = old_db(&root);
        let work = root.join("work");
        // A wrong file looked at first (its copy is newer than the old database), then the right one.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let wrong = root.join("wrong.db");
        std::fs::write(&wrong, b"not a database").unwrap();
        assert!(open_copy(&wrong, &work).is_err());
        let right = open_copy(&src, &work).map(|_| ());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(right, Ok(()));
    }

    #[test]
    fn the_import_options_find_the_old_database_and_read_the_choices() {
        let root = std::env::temp_dir().join(format!("lichtspiel-import-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dbs = root.join("Plug-in Support").join("Databases");
        std::fs::create_dir_all(&dbs).unwrap();
        std::fs::write(dbs.join(DB_NAME), b"x").unwrap();
        let body = json!({"db": format!("  {}  ", root.display()), "path_map": [{"from": "/data", "to": "/volume1"}, {"from": " ", "to": "/x"}, {"from": "/a"}],
            "accounts": {"1": 5, "7": 9, "x": 3, "8": 0}, "playlists": false, "markers": "no"});
        let o = options_from(&body, 2);
        let file = options_from(&json!({"db": dbs.join(DB_NAME).to_string_lossy()}), 2);
        let missing = options_from(&json!({"db": root.join("nothing").to_string_lossy()}), 2);
        let _ = std::fs::remove_dir_all(&root);
        let o = o.unwrap();
        assert_eq!(o.db, dbs.join(DB_NAME));
        assert_eq!(o.path_map, vec![("/data".to_string(), "/volume1".to_string())]);
        assert_eq!(o.accounts, HashMap::from([(1, 5), (7, 9)]));
        // Everything is imported unless switched off (only a real false counts).
        assert_eq!((o.libraries, o.watched, o.playlists, o.markers, o.details), (true, true, false, true, true));
        // Without a choice of accounts the old owner's things become the caller's.
        let file = file.unwrap();
        assert_eq!((file.db, file.accounts), (dbs.join(DB_NAME), HashMap::from([(1, 2)])));
        assert!(missing.is_err_and(|e| e.starts_with("No com.plexapp.plugins.library.db found at")));
    }

    #[test]
    fn the_preview_counts_what_the_old_database_holds() {
        let (app, root) = crate::server::tests::test_app("import-preview");
        let f = old_db(&root.join("old"));
        let p = preview(&app, &f);
        let _ = std::fs::remove_dir_all(&root);
        let p = p.unwrap();
        assert_eq!(p["counts"]["movies"], 2);
        assert_eq!(p["counts"]["files"], 2);
        assert_eq!((p["counts"]["watched_states"].as_u64(), p["counts"]["ratings"].as_u64(), p["counts"]["resume_points"].as_u64()), (Some(1), Some(1), Some(0)));
        let accounts = p["accounts"].as_array().unwrap();
        assert_eq!(accounts.len(), 1, "{p}");
        assert_eq!((accounts[0]["name"].as_str(), accounts[0]["owner"].as_bool(), accounts[0]["watched"].as_u64()), (Some("ste"), Some(true), Some(1)));
    }

    #[test]
    fn an_old_account_given_to_nobody_brings_nothing() {
        let (app, root, mut o) = app_with_two_copies("import-no-account");
        o.accounts.clear();
        let r = run(&app, &o);
        let (views, history) = { let db = app.db.lock().unwrap(); (db.view(1, 10).view_count, db.history.len()) };
        let _ = std::fs::remove_dir_all(&root);
        let r = r.unwrap();
        assert_eq!((views, history), (0, 0), "{r}");
        assert!(summary(&r).starts_with("Import finished: "), "{}", summary(&r));
    }

    /// An old server with a movie library (in German) and a show library, a music library not taken; Heat
    /// (watched twice, rated, with credits, cast, crew and its TMDB id), Lost with its season and pilot (half
    /// seen), a movie whose file is not here; three accounts, one given to nobody; a normal, a smart and an
    /// already imported playlist.
    fn full_old_db(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let f = dir.join("full.db");
        let c = Connection::open(&f).unwrap();
        c.execute_batch("create table library_sections (id, name, section_type, language); create table section_locations (id, library_section_id, root_path);
            insert into library_sections values (1, 'Filme', 1, 'de-DE'), (2, 'Serien', 2, 'en'), (3, 'Musik', 8, 'en');
            insert into section_locations values (1, 1, '/old/Filme'), (2, 2, '/old/Serien'), (3, 3, '/old/Musik');
            create table metadata_items (id, parent_id, metadata_type, guid, title, original_title, summary, tagline, studio, content_rating, rating, year, originally_available_at, added_at, \"index\");
            insert into metadata_items values
                (100, null, 1, 'plex://movie/heat', 'Heat', 'Heat', 'Ein Bankraub.', 'A Los Angeles crime saga', 'Warner', 'R', 8.27, 1995, '1995-12-15 00:00:00', 1000, null),
                (103, null, 1, 'plex://movie/gone', 'Gone', '', '', '', '', '', null, 2001, null, 0, null),
                (200, null, 2, 'plex://show/lost', 'Lost', 'Lost: Verschollen', '', '', '', '', null, 2004, null, 0, null),
                (201, 200, 3, 'plex://season/lost1', 'Staffel 1', '', 'Die erste Staffel.', '', '', '', null, null, null, 0, 1),
                (202, 201, 4, 'plex://episode/p1', 'Pilot', '', '', '', '', '', null, null, null, 0, 1),
                (300, null, 15, '', 'Abends', '', 'Für heute', '', '', '', null, null, null, 0, null),
                (301, null, 15, '', 'Neu', '', '', '', '', '', null, null, null, 0, null),
                (302, null, 15, '', 'Krimis', '', '', '', '', '', null, null, null, 0, null);
            create table media_items (id, metadata_item_id); create table media_parts (id, media_item_id, file);
            insert into media_items values (1, 100), (2, 103), (3, 202), (4, 100);
            insert into media_parts values (1, 1, '/old/Filme/Heat.mkv'), (2, 2, '/old/Filme/Gone.mkv'), (3, 3, '/old/Serien/Lost/S01E01.mkv'),
                (4, 4, '/old/Filme/Plex Versions/Optimized for Mobile/Heat.mp4');
            create table accounts (id, name); insert into accounts values (1, 'ste'), (2, 'Kid'), (3, 'gast');
            create table metadata_item_settings (account_id, guid, rating, view_offset, view_count, last_viewed_at);
            insert into metadata_item_settings values (1, 'plex://movie/heat', 9, 0, 2, 5000), (1, 'plex://episode/p1', null, 600000, 0, 6000), (3, 'plex://movie/heat', null, 0, 1, 7000);
            create table metadata_item_views (account_id, guid, viewed_at); insert into metadata_item_views values (1, 'plex://movie/heat', 4000), (1, 'plex://movie/heat', 5000);
            create table tags (id, tag, tag_type, user_thumb_url);
            insert into tags values (1, 'Krimi', 1, ''), (2, 'Al Pacino', 6, 'https://image.tmdb.org/pacino.jpg'), (3, 'Robert De Niro', 6, ''), (4, 'Michael Mann', 4, ''),
                (5, 'Michael Mann', 5, ''), (6, 'USA', 8, ''), (7, 'tmdb://949', 314, ''), (8, 'tvdb://73739', 314, ''), (9, 'credits', 12, ''), (10, 'intro', 12, '');
            create table taggings (id, metadata_item_id, tag_id, text, time_offset, end_time_offset, \"index\");
            insert into taggings values (1, 100, 1, '', null, null, 0), (2, 100, 2, 'Vincent Hanna', null, null, 0), (3, 100, 3, 'Neil McCauley', null, null, 1),
                (4, 100, 4, '', null, null, 0), (5, 100, 5, '', null, null, 0), (6, 100, 6, '', null, null, 0), (7, 100, 7, '', null, null, 0), (8, 200, 8, '', null, null, 0),
                (9, 100, 9, '', 9000000, 9100000, 0), (10, 100, 9, '', 9000000, 9100000, 0), (11, 100, 9, '', 8800000, 9100000, 0), (12, 202, 10, '', 30000, 90000, 0);
            create table metadata_item_accounts (metadata_item_id, account_id); insert into metadata_item_accounts values (300, 1), (301, 1), (302, 1);
            create table play_queue_generators (playlist_id, metadata_item_id, uri, \"order\");
            insert into play_queue_generators values (300, 202, '', 1), (300, 100, '', 2), (300, 103, '', 3), (301, null, 'library://x/directory/%2Flibrary%2Fsections%2F1%2Fall', 1), (302, 100, '', 1);").unwrap();
        f
    }

    /// Here: the show library already (its folder translated), Heat, and Lost with its season and pilot.
    fn app_for_full(name: &str) -> (Arc<App>, PathBuf, Options) {
        let (app, root) = crate::server::tests::test_app(name);
        {
            let mut db = app.db.lock().unwrap();
            db.settings.metadata_language = "en".into();
            db.sections.push(serde_json::from_value(json!({"id": 2, "name": "TV", "kind": "show", "paths": ["/here/Serien"], "created_at": 0})).unwrap());
            for (id, kind, title, parent, path) in [(10u64, "movie", "Heat (Datei)", None, "/here/Filme/Heat.mkv"), (20, "show", "Lost", None, ""), (21, "season", "Season 1", Some(20u64), ""),
                (22, "episode", "Episode 1", Some(21), "/here/Serien/Lost/S01E01.mkv")] {
                let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 77, "kind": kind, "title": title, "sort_title": title, "parent_id": parent, "index": 1,
                    "added_at": 9999, "updated_at": 0})).unwrap();
                if !path.is_empty() { i.file = Some(MediaFile { path: path.into(), ..Default::default() }); }
                db.items.insert(id, i);
            }
            db.playlists.push(Playlist { id: 900, owner_id: 1, title: "Krimis".into(), summary: String::new(), kind: PlaylistKind::Manual, items: vec![], query: None, default_key: None, shared: false, pinned: false, created_at: 0, updated_at: 0 });
        }
        let o = Options { db: full_old_db(&root.join("old")), path_map: vec![("/old/Filme".into(), "/here/Filme".into()), ("/old/Serien".into(), "/here/Serien".into())],
            libraries: true, watched: true, playlists: true, markers: true, details: true, accounts: HashMap::from([(1, 1), (2, 2)]) };
        (app, root, o)
    }

    /// The whole import: the missing movie library made (with its language) and both scanned; files found by
    /// their translated paths, the season and show following their episode; when things were added there;
    /// watched state, the viewings, a resume point and a rating, an account given to nobody named; the
    /// credits markers; titles, plots, cast and crew (a season keeps its name); Plex's match for the movie and
    /// the show, looked up at once; the playlists; the actors' photos.
    #[test]
    fn a_whole_import_brings_libraries_files_viewings_details_and_playlists() {
        use crate::library::metadata::fake_internet;
        let (app, root, o) = app_for_full("import-full");
        let net = fake_internet::serve(|p| if p == "image.tmdb.org/pacino.jpg" { fake_internet::jpeg() } else { None });
        let r = run(&app, &o).unwrap();
        let asked = net.asked.lock().unwrap().clone();
        let last: Value = serde_json::from_slice(&std::fs::read(app.data_dir.join("cache/old-server/last-import.json")).unwrap()).unwrap();
        let db = app.db.lock().unwrap();
        let created = db.sections.iter().find(|s| s.name == "Filme").cloned();
        let (heat, lost, season, pilot) = (db.items[&10].clone(), db.items[&20].clone(), db.items[&21].clone(), db.items[&22].clone());
        let (v_heat, v_pilot) = (db.view(1, 10), db.view(1, 22));
        let history: Vec<(u64, u64, u64)> = db.history.iter().map(|e| (e.user_id, e.item_id, e.at)).collect();
        let lists: Vec<(String, String, Vec<u64>)> = db.playlists.iter().filter(|p| p.kind == PlaylistKind::Manual).map(|p| (p.title.clone(), p.summary.clone(), p.items.clone())).collect();
        let sections = db.sections.len();
        drop(db);
        let mut queued: Vec<u64> = app.meta_queue.lock().unwrap().iter().map(|q| q.0).collect();
        queued.sort();
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(last, r, "the report is kept");
        let created = created.expect("the movie library was not made");
        assert_eq!((created.kind, created.paths.clone(), created.language.as_str()), (SectionKind::Movie, vec!["/here/Filme".to_string()], "de"));
        assert_eq!(sections, 2, "the show library here is taken, music is not imported");
        assert_eq!(r["libraries_created"], json!([{"id": created.id, "name": "Filme", "folders": ["/here/Filme"]}]));
        assert_eq!(r["libraries_scanned"], json!(["Filme", "Serien"]));
        assert_eq!(r["files"], json!({"in_old_database": 3, "found_here": 2, "not_found": 1, "not_found_examples": ["/here/Filme/Gone.mkv"]}));
        assert_eq!(heat.added_at, 1000, "added when the old server added it");
        assert_eq!(r["watched"], json!({"watched": 1, "history_entries": 2, "resume_points": 1, "ratings": 1, "accounts_skipped": ["gast"]}));
        assert_eq!((v_heat.view_count, v_heat.rating, v_heat.last_viewed_at), (2, Some(9.0), 5000));
        assert_eq!((v_pilot.view_count, v_pilot.view_offset_ms), (0, 600_000));
        assert_eq!(history, [(1, 10, 4000), (1, 10, 5000)]);
        assert_eq!(r["credits_markers"], json!(1));
        let f = heat.file.clone().unwrap();
        assert_eq!((f.credits_ms, f.credits_source.as_str()), (vec![8_800_000, 9_000_000], "imported"));
        assert_eq!((&r["details"], &r["cast_entries"]), (&json!(4), &json!(2)));
        assert_eq!((heat.title.as_str(), heat.year, heat.extra["file_title"].as_str()), ("Heat", Some(1995), Some("Heat (Datei)")));
        assert_eq!((heat.tagline.as_str(), heat.studio.as_str(), heat.content_rating.as_str(), heat.rating, &heat.genres), ("A Los Angeles crime saga", "Warner", "R", Some(8.3), &vec!["Krimi".to_string()]));
        assert_eq!((heat.summary.as_str(), &heat.extra["originally_available"]), ("Ein Bankraub.", &json!("1995-12-15")));
        assert!(!heat.extra.contains_key("original_title"), "the same as the title");
        let cast = heat.extra["cast"].as_array().unwrap();
        assert_eq!(cast.iter().map(|c| (c["name"].as_str().unwrap(), c["role"].as_str().unwrap())).collect::<Vec<_>>(), [("Al Pacino", "Vincent Hanna"), ("Robert De Niro", "Neil McCauley")]);
        assert_eq!(cast[0]["thumb"], json!(format!("/library/people/{}/thumb", cast[0]["key"].as_str().unwrap())), "the photo was taken");
        assert!(cast[1]["thumb"].is_null());
        assert_eq!((&heat.extra["directors"], &heat.extra["writers"], &heat.extra["countries"]), (&json!(["Michael Mann"]), &json!(["Michael Mann"]), &json!(["USA"])));
        assert_eq!(r["actor_photos"], json!(1));
        assert_eq!(asked, ["image.tmdb.org/pacino.jpg"]);
        assert_eq!(lost.extra["original_title"], json!("Lost: Verschollen"));
        assert_eq!((season.title.as_str(), season.summary.as_str()), ("Season 1", "Die erste Staffel."));
        assert_eq!(pilot.title, "Pilot");
        assert_eq!((&r["matches"], &r["match_candidates"]), (&json!(2), &json!(2)));
        assert_eq!((&heat.extra["plex_id"], &lost.extra["plex_id"]), (&json!({"source": "tmdb", "id": "949"}), &json!({"source": "tvdb", "id": "73739"})));
        assert_eq!(queued, [10, 20]);
        assert_eq!(r["playlists"], json!({"created": ["Abends"], "updated": ["Krimis"], "smart_not_imported": ["Neu"]}));
        assert_eq!(lists, [("Krimis".to_string(), String::new(), vec![10]), ("Abends".to_string(), "Für heute".to_string(), vec![22, 10])]);
        assert!(summary(&r).starts_with("Import finished: 2 of 3 files found, 1 libraries added, 1 watched, 1 resume points, 1 ratings, 2 playlists, 1 credits markers"), "{}", summary(&r));
    }

    /// The preview of a fuller database: each library's kind and whether it is taken, the accounts with an
    /// account here of the same name suggested, and what there is of each kind.
    #[test]
    fn the_preview_names_the_libraries_and_suggests_accounts() {
        let (app, root, o) = app_for_full("import-full-preview");
        let p = preview(&app, &o.db);
        let _ = std::fs::remove_dir_all(&root);
        let p = p.unwrap();
        let libs: Vec<(&str, &str, bool)> = p["libraries"].as_array().unwrap().iter().map(|l| (l["name"].as_str().unwrap(), l["type"].as_str().unwrap(), l["imported"].as_bool().unwrap())).collect();
        assert_eq!(libs, [("Filme", "movie", true), ("Serien", "show", true), ("Musik", "music", false)]);
        assert_eq!(p["libraries"][0]["folders"][0]["old"], json!("/old/Filme"));
        let accounts: Vec<(i64, bool, u64, Value)> = p["accounts"].as_array().unwrap().iter()
            .map(|a| (a["id"].as_i64().unwrap(), a["owner"].as_bool().unwrap(), a["watched"].as_u64().unwrap(), a["suggested_user"].clone())).collect();
        assert_eq!(accounts, [(1, true, 1, Value::Null), (2, false, 0, json!(2)), (3, false, 1, Value::Null)], "the owner is never matched by name");
        assert_eq!(p["counts"], json!({"movies": 2, "shows": 1, "episodes": 1, "files": 3, "watched_states": 2, "resume_points": 1, "ratings": 1,
            "playlists": 2, "smart_playlists": 1, "credits_markers": 3}));
    }

    /// A cancelled import stops between its steps, before anything is changed.
    #[test]
    fn a_cancelled_import_stops_before_changing_anything() {
        let (app, root, mut o) = app_for_full("import-cancel");
        o.libraries = false;
        app.job_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let r = run(&app, &o);
        let v = app.db.lock().unwrap().view(1, 10);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert_eq!(v.view_count, 0);
    }

    #[test]
    fn the_summary_of_an_import_in_one_line() {
        let r = json!({"files": {"found_here": 9, "in_old_database": 10}, "libraries_created": ["Filme", "Serien"],
            "watched": {"watched": 3, "resume_points": 1, "ratings": 2}, "playlists": {"created": ["a"], "updated": ["b", "c"]}, "credits_markers": 4, "details": 5});
        assert_eq!(summary(&r), "Import finished: 9 of 10 files found, 2 libraries added, 3 watched, 1 resume points, 2 ratings, 3 playlists, 4 credits markers, details for 5 items");
    }
}
