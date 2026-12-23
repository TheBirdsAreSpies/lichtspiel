//! Tests for the scanner.

use super::*;

#[test]
fn trailing_article_moves_to_the_front() {
    assert_eq!(parse_title_year("Affe im Menschen, Der").0, "Der Affe im Menschen");
    assert_eq!(parse_title_year("Affe im Menschen, Der (1990)"), ("Der Affe im Menschen".to_string(), Some(1990)));
    assert_eq!(parse_title_year("Simpsons, The").0, "The Simpsons");
    assert_eq!(parse_title_year("Hallo, Welt (2001)").0, "Hallo, Welt");
}

#[test]
fn subtitle_kinds_are_told_apart() {
    let j = |t: &str| serde_json::from_str::<Value>(t).unwrap();
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"subtitle","disposition":{"forced":1}}"#)), (true, false));
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"subtitle","disposition":{"hearing_impaired":1}}"#)), (false, true));
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"subtitle","tags":{"title":"English SDH"}}"#)), (false, true));
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"subtitle","tags":{"title":"Deutsch (Erzwungen)"}}"#)), (true, false));
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"subtitle","tags":{"title":"Descriptive"}}"#)), (false, false));
    // MP4: the title is called "name".
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"subtitle","tags":{"name":"English SDH"}}"#)), (false, true));
    assert_eq!(subtitle_flags(&j(r#"{"codec_type":"audio","disposition":{"forced":1}}"#)), (false, false));
}

#[test]
fn chapters_are_read_with_titles() {
    let v: Value = serde_json::from_str(r#"{"chapters":[{"start_time":"0.000000","end_time":"60.5","tags":{"title":"Intro"}},{"start_time":"60.5","end_time":"120","tags":{}}]}"#).unwrap();
    assert_eq!(parse_chapters(&v), vec![(0, 60500, "Intro".to_string()), (60500, 120000, "Chapter 2".to_string())]);
}

#[test]
fn chapters_of_a_real_file() {
    let dir = std::env::temp_dir().join("lichtspiel-chapter-test");
    let _ = std::fs::create_dir_all(&dir);
    let meta = dir.join("m.txt");
    std::fs::write(&meta, ";FFMETADATA1
[CHAPTER]
TIMEBASE=1/1000
START=0
END=3000
title=One
[CHAPTER]
TIMEBASE=1/1000
START=3000
END=6000
title=Two
").unwrap();
    let f = dir.join("c.mkv");
    let ok = Command::new("ffmpeg").args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=10:duration=6", "-i"]).arg(&meta)
        .args(["-map_metadata", "1", "-c:v", "libx264", "-preset", "ultrafast"]).arg(&f).status().map(|s| s.success()).unwrap_or(false);
    if !ok { return; } // no ffmpeg here
    let ch = read_chapters("ffprobe", &f.to_string_lossy()).unwrap();
    assert_eq!(ch.iter().map(|c| (c.0, c.2.as_str())).collect::<Vec<_>>(), vec![(0, "One"), (3000, "Two")]);
    // Remembered: the second time needs no ffprobe; a changed file is read again.
    let path = f.to_string_lossy().to_string();
    assert_eq!(read_chapters_cached("ffprobe", &path), Some(ch.clone()));
    assert_eq!(read_chapters_cached("no-such-ffprobe", &path), Some(ch));
    std::fs::OpenOptions::new().append(true).open(&f).and_then(|mut x| std::io::Write::write_all(&mut x, b"more")).unwrap();
    assert_eq!(read_chapters_cached("no-such-ffprobe", &path), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ignore_patterns() {
    assert!(glob_match("*.sample.mkv", "film.sample.mkv"));
    assert!(!glob_match("*.mkv", "a/b.mkv"));
    assert!(glob_match("extras/**", "extras/2019/a.mkv"));
    assert!(glob_match("**/b.mkv", "a/x/b.mkv"));
    assert!(glob_match("c?1", "cd1"));
}

#[test]
fn a_cancelled_scan_keeps_what_it_read_takes_nothing_out_and_the_next_one_goes_on() {
    let root = std::env::temp_dir().join(format!("lichtspiel-scan-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let add = |n: &str| std::fs::write(root.join(n), b"x").unwrap();
    for n in ["A (2001).mkv", "B (2002).mkv", "C (2003).mkv"] { add(n); }
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 7701, "name": "Filme", "kind": "movie", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    let titles = |db: &Db| { let mut v: Vec<String> = db.items.values().map(|i| i.title.clone()).collect(); v.sort(); v };
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!(titles(&db), ["A", "B", "C"]);
    // One gone, two new; cancelled at once, while listing: nothing changes.
    std::fs::remove_file(root.join("A (2001).mkv")).unwrap();
    add("D (2004).mkv");
    add("E (2005).mkv");
    scan_section_in(&section, "no-such-ffprobe", None, &|| true, |f| f(&mut db));
    assert_eq!(titles(&db), ["A", "B", "C"]);
    // Cancelled once D was read: it stays, E is not read, A is not taken out.
    let has_d = std::cell::Cell::new(false);
    scan_section_in(&section, "no-such-ffprobe", None, &|| has_d.get(), |f| { f(&mut db); has_d.set(db.items.values().any(|i| i.title == "D")); });
    assert_eq!(titles(&db), ["A", "B", "C", "D"]);
    // The next scan does the rest.
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!(titles(&db), ["B", "C", "D", "E"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scan_follows_plex_naming() {
    let root = std::env::temp_dir().join(format!("lichtspiel-scan-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let files = [
        "Avatar (2009)/Avatar (2009).mkv",
        "Avatar (2009)/Avatar (2009)-trailer.mkv",
        "Avatar (2009)/Featurettes/Making of.mkv",
        "The Dark Knight (2008)/The Dark Knight (2008) - pt2.mkv",
        "The Dark Knight (2008)/The Dark Knight (2008) - pt1.mkv",
        "Shorts/Some Short (2010).mkv",
        "Skip me/Hidden (2001).mkv",
        "Avatar (2009)/junk.sample.mkv.part.mkv",
        "Lonely/Trailers/Teaser (2015).mkv",
    ];
    for f in files {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    std::fs::write(root.join(IGNORE_FILE), "# test\nSkip me/\n*.part.mkv\n").unwrap();
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| { scan_section(&section, "no-such-ffprobe", |f| f(db)); };
    scan(&mut db);
    let titles = |db: &Db| {
        let mut v: Vec<(String, usize, Option<String>)> = db.items.values().map(|i| {
            let parent = i.parent_id.and_then(|p| db.items.get(&p)).map(|p| p.title.clone());
            (format!("{}:{}", if i.is_extra() { i.extra["extra_type"].as_str().unwrap() } else { i.kind.as_str() }, i.title), i.parts.len(), parent)
        }).collect();
        v.sort();
        v
    };
    let want = vec![
        ("featurette:Making of".to_string(), 0, Some("Avatar".to_string())),
        ("movie:Avatar".into(), 0, None),
        ("movie:Some Short".into(), 0, None),
        // An extras folder without a movie next to it: read as a movie.
        ("movie:Teaser".into(), 0, None),
        ("movie:The Dark Knight".into(), 1, None),
        ("trailer:Trailer".into(), 0, Some("Avatar".to_string())),
    ];
    assert_eq!(titles(&db), want);
    let knight = db.items.values().find(|i| i.title == "The Dark Knight").unwrap();
    assert!(knight.file.as_ref().unwrap().path.ends_with("pt1.mkv"));
    // A second scan changes nothing.
    let ids: Vec<u64> = db.items.keys().copied().collect();
    scan(&mut db);
    assert_eq!(titles(&db), want);
    assert_eq!(db.items.keys().copied().collect::<Vec<_>>(), ids);
    // A third part shows up: still one movie, now with two further parts.
    std::fs::write(root.join("The Dark Knight (2008)/The Dark Knight (2008) - pt3.mkv"), b"x").unwrap();
    scan(&mut db);
    assert_eq!(db.items.values().find(|i| i.title == "The Dark Knight").unwrap().parts.len(), 2);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn files_of_one_movie_become_versions() {
    let root = std::env::temp_dir().join(format!("lichtspiel-versions-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for f in ["Exit 8 (2025)/Exit.8.2025.1080p.WebRip.mkv", "Exit 8 (2025)/Exit.8.2025.1080p.BD.mkv", "Heat (1995)/Heat (1995).mkv",
              "Dune (2021)/Dune (2021) {edition-Extended}.mkv", "Dune (2021)/Dune (2021).mkv"] {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| { scan_section(&section, "no-such-ffprobe", |f| f(db)); };
    scan(&mut db);
    let shown = |db: &Db| { let mut v: Vec<String> = db.items.values().filter(|i| !i.hidden()).map(|i| i.title.clone()).collect(); v.sort(); v };
    // Exit 8 is one title with two versions; Heat is alone; the {edition} file stays a title of its own.
    assert_eq!(shown(&db), vec!["Dune", "Dune", "Exit 8", "Heat"]);
    let main = db.items.values().find(|i| i.title == "Exit 8" && !i.hidden()).unwrap().id;
    assert_eq!(db.items.values().filter(|i| i.version_of() == Some(main)).count(), 1);
    // A second scan changes nothing; one split by hand stays apart.
    scan(&mut db);
    assert_eq!(shown(&db), vec!["Dune", "Dune", "Exit 8", "Heat"]);
    let v = db.items.values().find(|i| i.version_of() == Some(main)).unwrap().id;
    let it = db.items.get_mut(&v).unwrap();
    it.extra.remove("version_of");
    it.extra.insert("no_merge".into(), serde_json::json!(true));
    scan(&mut db);
    assert_eq!(shown(&db), vec!["Dune", "Dune", "Exit 8", "Exit 8", "Heat"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn links_to_files_outside_the_library_are_skipped() {
    let root = std::env::temp_dir().join(format!("lichtspiel-links-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let lib = root.join("lib");
    for f in ["Heat (1995)/Heat (1995).mkv", "Inside (2002)/x", "Leak (2001)/x"] {
        std::fs::create_dir_all(lib.join(f).parent().unwrap()).unwrap();
    }
    std::fs::write(lib.join("Heat (1995)/Heat (1995).mkv"), b"x").unwrap();
    std::fs::write(root.join("secret.mkv"), b"x").unwrap();
    std::os::unix::fs::symlink(root.join("secret.mkv"), lib.join("Leak (2001)/Leak (2001).mkv")).unwrap();
    std::os::unix::fs::symlink(lib.join("Heat (1995)/Heat (1995).mkv"), lib.join("Inside (2002)/Inside (2002).mkv")).unwrap();
    // A link into another library is fine: that file can be seen there anyway.
    let other = root.join("other");
    std::fs::create_dir_all(other.join("Kids (2000)")).unwrap();
    std::fs::create_dir_all(lib.join("Curated (2003)")).unwrap();
    std::fs::write(other.join("Kids (2000)/Kids (2000).mkv"), b"x").unwrap();
    std::os::unix::fs::symlink(other.join("Kids (2000)/Kids (2000).mkv"), lib.join("Curated (2003)/Curated (2003).mkv")).unwrap();
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": [lib.to_string_lossy()], "created_at": 0},
            {"id": 2, "name": "Andere", "kind": "movie", "paths": [other.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    let mut titles: Vec<String> = db.items.values().map(|i| i.title.clone()).collect();
    titles.sort();
    assert_eq!(titles, vec!["Curated", "Heat", "Inside"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn subtitles_in_the_store_are_found_next_to_those_beside_the_video() {
    let root = std::env::temp_dir().join(format!("lichtspiel-substore-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (media, store) = (root.join("media").join("Movies").join("Heat (1995)"), root.join("data").join("subtitles"));
    std::fs::create_dir_all(&media).unwrap();
    std::fs::write(media.join("Heat (1995).mkv"), b"x").unwrap();
    std::fs::write(media.join("Heat (1995).en.srt"), b"x").unwrap();
    let mirrored = store_dir(&store, &media);
    assert!(mirrored.starts_with(&store) && mirrored.ends_with(Path::new("media").join("Movies").join("Heat (1995)")), "{}", mirrored.display());
    std::fs::create_dir_all(&mirrored).unwrap();
    std::fs::write(mirrored.join("Heat (1995).de.srt"), b"x").unwrap();
    std::fs::write(mirrored.join("Other (2000).de.srt"), b"x").unwrap();
    let found = find_subtitles_in(&media, "Heat (1995)", Some(&store));
    let _ = std::fs::remove_dir_all(&root);
    let names: Vec<String> = found.iter().map(|p| Path::new(p).file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(names.len(), 2, "{found:?}");
    assert!(names.contains(&"Heat (1995).de.srt".to_string()) && names.contains(&"Heat (1995).en.srt".to_string()));
    #[cfg(windows)]
    assert_eq!(store_dir(Path::new("S"), Path::new(r"C:\Movies\X")), Path::new("S").join("C").join("Movies").join("X"));
}

/// A library in a temporary folder with these files, scanned once, and a scan function.
fn library_with(name: &str, kind: &str, files: &[&str], auto: bool) -> (PathBuf, Db) {
    let root = std::env::temp_dir().join(format!("lichtspiel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for f in files {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    let mut settings = crate::data::db::Settings::default();
    settings.empty_trash_automatically = auto;
    let db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": settings,
        "sections": [{"id": 1, "name": "L", "kind": kind, "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    (root, db)
}

fn watched(db: &mut Db, id: u64) {
    db.views.insert(format!("1:{id}"), crate::data::db::ViewState { view_count: 1, finished: true, ..Default::default() });
}

fn listed(db: &Db, kind: ItemKind) -> Vec<(u64, String, bool)> {
    let mut v: Vec<(u64, String, bool)> = db.items.values().filter(|i| i.kind == kind && i.version_of().is_none())
        .map(|i| (i.id, i.file.as_ref().map(|f| Path::new(&f.path).file_name().unwrap().to_string_lossy().to_string()).unwrap_or_default(), i.extra.contains_key(MISSING))).collect();
    v.sort();
    v
}

#[test]
fn a_movie_file_swapped_for_another_keeps_its_title_and_watched_state() {
    for auto in [false, true] {
        let (root, mut db) = library_with("swap", "movie", &["The Invite (2023)/The Invite (2023).mkv", "Heat (1995).mkv"], auto);
        let section = db.sections[0].clone();
        let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
        scan(&mut db);
        let id = listed(&db, ItemKind::Movie).into_iter().find(|t| t.1.starts_with("The Invite")).unwrap().0;
        watched(&mut db, id);
        // Swapped at once, with another name (a better version).
        std::fs::remove_file(root.join("The Invite (2023)/The Invite (2023).mkv")).unwrap();
        std::fs::write(root.join("The Invite (2023)/The.Invite.2023.2160p.mkv"), b"xx").unwrap();
        let r = scan(&mut db);
        assert_eq!(listed(&db, ItemKind::Movie).iter().filter(|t| t.0 == id).map(|t| (t.1.as_str(), t.2)).collect::<Vec<_>>(), vec![("The.Invite.2023.2160p.mkv", false)], "auto {auto}");
        assert_eq!(listed(&db, ItemKind::Movie).len(), 2);
        assert!(r.added.is_empty() && r.updated.contains(&id), "{r:?}");
        assert_eq!(db.views.get(&format!("1:{id}")).map(|v| v.view_count), Some(1));
        // Copied in first, the old one deleted later: the same.
        std::fs::write(root.join("The Invite (2023)/The Invite (2023) 1080p.mkv"), b"xxx").unwrap();
        scan(&mut db);
        std::fs::remove_file(root.join("The Invite (2023)/The.Invite.2023.2160p.mkv")).unwrap();
        let r = scan(&mut db);
        assert_eq!(listed(&db, ItemKind::Movie).iter().filter(|t| t.0 == id).map(|t| (t.1.as_str(), t.2)).collect::<Vec<_>>(), vec![("The Invite (2023) 1080p.mkv", false)], "auto {auto}");
        assert_eq!(db.items.values().filter(|i| i.kind == ItemKind::Movie).count(), 2, "no version left behind");
        assert_eq!(r.removed.len(), 1, "the title the new file had for a while goes: {r:?}");
        assert_eq!(db.views.get(&format!("1:{id}")).map(|v| v.view_count), Some(1));
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_subtitle_file_put_next_to_a_known_video_is_noticed_and_found() {
    let (root, mut db) = library_with("latesrt", "movie", &["Heat (1995)/Heat (1995).mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let subs = |db: &Db| db.items.values().find_map(|i| i.file.as_ref().map(|f| f.external_subtitles.len())).unwrap();
    assert_eq!(subs(&db), 0);
    let paths = vec![root.to_string_lossy().to_string()];
    let before = folder_signature(&paths, false);
    // Folder times count in seconds.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(root.join("Heat (1995)/Heat (1995).de.srt"), b"1").unwrap();
    let after = folder_signature(&paths, false);
    let r = scan(&mut db);
    let added = subs(&db);
    std::fs::remove_file(root.join("Heat (1995)/Heat (1995).de.srt")).unwrap();
    scan(&mut db);
    let removed = subs(&db);
    let _ = std::fs::remove_dir_all(&root);
    assert_ne!(before, after, "the folder watcher must notice the new subtitle file");
    assert_eq!((added, removed), (1, 0));
    assert_eq!(r.updated.len(), 1);
    assert!(r.added.is_empty());
}

#[test]
fn another_movie_in_the_same_library_folder_is_not_taken_for_a_swap() {
    let (root, mut db) = library_with("noswap", "movie", &["Heat (1995).mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let id = listed(&db, ItemKind::Movie)[0].0;
    watched(&mut db, id);
    std::fs::remove_file(root.join("Heat (1995).mkv")).unwrap();
    std::fs::write(root.join("Ronin (1998).mkv"), b"x").unwrap();
    let r = scan(&mut db);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(r.added.len(), 1);
    let t = listed(&db, ItemKind::Movie);
    assert_eq!(t.iter().map(|t| (t.1.as_str(), t.2)).collect::<Vec<_>>(), vec![("Heat (1995).mkv", true), ("Ronin (1998).mkv", false)]);
    assert!(db.views.get(&format!("1:{}", r.added[0])).is_none());
}

// An online match renames the show; episodes added later (and a second show made before this fix) end up in it.
#[test]
fn a_show_renamed_by_its_match_takes_in_later_episodes() {
    let (root, mut db) = library_with("showrename", "show", &["Ringe der Macht/Season 1/Ringe der Macht - S01E01.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let show = db.items.values().find(|i| i.kind == ItemKind::Show).unwrap().id;
    let rename = |db: &mut Db, id: u64| {
        let it = db.items.get_mut(&id).unwrap();
        it.extra.insert("file_title".into(), Value::from(it.title.clone()));
        it.title = "Der Herr der Ringe: Die Ringe der Macht".into();
        it.sort_title = sort_title(&it.title);
    };
    rename(&mut db, show);
    std::fs::write(root.join("Ringe der Macht/Season 1/Ringe der Macht - S01E02.mkv"), b"x").unwrap();
    std::fs::create_dir_all(root.join("Ringe der Macht/Season 2")).unwrap();
    std::fs::write(root.join("Ringe der Macht/Season 2/Ringe der Macht - S02E01.mkv"), b"x").unwrap();
    scan(&mut db);
    let shows: Vec<u64> = db.items.values().filter(|i| i.kind == ItemKind::Show).map(|i| i.id).collect();
    assert_eq!(shows, vec![show]);
    // A second show as the old scanner made it: its season 2 and episodes go into the first, it goes.
    let s2 = db.items.values().find(|i| i.kind == ItemKind::Season && i.index == Some(2)).unwrap().id;
    let s1 = db.items.values().find(|i| i.kind == ItemKind::Season && i.index == Some(1)).unwrap().id;
    let dup = db.new_id();
    let mut d = db.items[&show].clone();
    d.id = dup;
    d.extra.remove("file_title");
    d.title = "Ringe der Macht".into();
    d.sort_title = sort_title(&d.title);
    db.items.insert(dup, d);
    rename(&mut db, dup);
    let dup_s1 = db.new_id();
    let mut s = db.items[&s1].clone();
    s.id = dup_s1;
    s.parent_id = Some(dup);
    db.items.insert(dup_s1, s);
    let e2 = db.items.values().find(|i| i.kind == ItemKind::Episode && i.parent_id == Some(s1) && i.index == Some(2)).unwrap().id;
    db.items.get_mut(&e2).unwrap().parent_id = Some(dup_s1);
    db.items.get_mut(&s2).unwrap().parent_id = Some(dup);
    scan(&mut db);
    let _ = std::fs::remove_dir_all(&root);
    assert!(!db.items.contains_key(&dup) && !db.items.contains_key(&dup_s1));
    assert_eq!(db.items[&e2].parent_id, Some(s1));
    assert_eq!(db.items[&s2].parent_id, Some(show));
}

#[test]
fn an_episode_file_swapped_for_another_keeps_its_watched_state() {
    let (root, mut db) = library_with("epswap", "show", &["Dark/Season 1/Dark - S01E01.mkv", "Dark/Season 1/Dark - S01E02.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let id = listed(&db, ItemKind::Episode).into_iter().find(|t| t.1.contains("E01")).unwrap().0;
    watched(&mut db, id);
    std::fs::remove_file(root.join("Dark/Season 1/Dark - S01E01.mkv")).unwrap();
    std::fs::write(root.join("Dark/Season 1/Dark.S01E01.Secrets.1080p.mkv"), b"xx").unwrap();
    scan(&mut db);
    let _ = std::fs::remove_dir_all(&root);
    let t = listed(&db, ItemKind::Episode);
    assert_eq!(t.len(), 2);
    assert!(t.contains(&(id, "Dark.S01E01.Secrets.1080p.mkv".into(), false)), "{t:?}");
    assert_eq!(db.views.get(&format!("1:{id}")).map(|v| v.view_count), Some(1));
}

#[test]
fn trash_keeps_gone_files_until_emptied() {
    let root = std::env::temp_dir().join(format!("lichtspiel-trash-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for f in ["Avatar (2009)/Avatar (2009).mkv", "Avatar (2009)/Avatar (2009)-trailer.mkv", "Heat (1995)/Heat (1995).mkv"] {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    let mut settings = crate::data::db::Settings::default();
    settings.empty_trash_automatically = false;
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": settings,
        "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    assert_eq!(db.items.len(), 3);
    let missing = |db: &Db| { let mut v: Vec<String> = db.items.values().filter(|i| i.extra.contains_key(MISSING)).map(|i| i.title.clone()).collect(); v.sort(); v };
    // Gone from disk: kept, marked unavailable.
    std::fs::remove_file(root.join("Avatar (2009)/Avatar (2009).mkv")).unwrap();
    assert!(scan(&mut db).removed.is_empty());
    assert_eq!(missing(&db), vec!["Avatar"]);
    // Back again: available again.
    std::fs::write(root.join("Avatar (2009)/Avatar (2009).mkv"), b"x").unwrap();
    scan(&mut db);
    assert!(missing(&db).is_empty());
    // Gone again and the trash emptied: the movie and its trailer leave.
    std::fs::remove_file(root.join("Avatar (2009)/Avatar (2009).mkv")).unwrap();
    scan(&mut db);
    assert_eq!(empty_trash(&mut db, 1).len(), 2);
    assert_eq!(db.items.values().map(|i| i.title.clone()).collect::<Vec<_>>(), vec!["Heat"]);
    // A library folder that cannot be read empties nothing, even with the automatic setting.
    db.settings.empty_trash_automatically = true;
    std::fs::remove_dir_all(&root).unwrap();
    scan(&mut db);
    assert_eq!(missing(&db), vec!["Heat"]);
}

#[test]
fn music_library_makes_artists_albums_and_tracks() {
    let root = std::env::temp_dir().join(format!("lichtspiel-music-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for f in ["Queen/Opera/02 - Death on Two Legs.mp3", "Queen/Opera/01 - Intro.mp3", "Queen/Jazz/01 - Mustapha.flac", "Blur/Blur/03 - Song 2.ogg", "notes.txt"] {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 1, "name": "Musik", "kind": "music", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    let r = scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!(r.files_seen, 4);
    let count = |db: &Db, k: ItemKind| db.items.values().filter(|i| i.kind == k).count();
    assert_eq!((count(&db, ItemKind::Artist), count(&db, ItemKind::Album), count(&db, ItemKind::Track)), (2, 3, 4));
    let opera = db.items.values().find(|i| i.kind == ItemKind::Album && i.title == "Opera").unwrap();
    let songs: Vec<String> = db.children(opera.id).iter().map(|t| t.title.clone()).collect();
    assert_eq!(songs, vec!["Intro", "Death on Two Legs"]);
    // The filters of a music library know the kind of release.
    let tr = db.children(opera.id)[0].clone();
    assert!(matches!(crate::library::query::field(&db, 0, &tr, "release"), crate::library::query::FieldValue::Text(v) if v == vec!["album".to_string()]));
    let albums: Vec<&Item> = db.items.values().filter(|i| i.kind == ItemKind::Album).collect();
    let f = crate::library::query::section_filters(&db, 0, &albums, ItemKind::Album, true, false);
    assert!(f.iter().any(|x| x["filter"] == "release" && x["values"][0]["value"] == "album" && x["values"][0]["count"] == 3));
    // Playing an artist means all its songs, in album order.
    let queen = db.items.values().find(|i| i.kind == ItemKind::Artist && i.title == "Queen").unwrap();
    assert_eq!(db.leaves(queen.id).len(), 3);
    // Taking a file away leaves no empty album behind.
    std::fs::remove_file(root.join("Queen/Jazz/01 - Mustapha.flac")).unwrap();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!((count(&db, ItemKind::Artist), count(&db, ItemKind::Album), count(&db, ItemKind::Track)), (2, 2, 3));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn partial_scan_only_touches_its_folder() {
    let root = std::env::temp_dir().join(format!("lichtspiel-partial-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for f in ["Avatar (2009)/Avatar (2009).mkv", "Heat (1995)/Heat (1995).mkv"] {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    assert_eq!(section.scan_interval_minutes, None);
    let only = root.join("Heat (1995)");
    // Only Heat is looked at: Avatar is not added yet.
    let r = scan_section_in(&section, "no-such-ffprobe", Some(&only), &|| false, |f| f(&mut db));
    assert_eq!(r.files_seen, 1);
    assert_eq!(db.items.values().map(|i| i.title.clone()).collect::<Vec<_>>(), vec!["Heat"]);
    // A full scan finds both; then a file gone from the other folder is not noticed by a partial scan.
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!(db.items.len(), 2);
    std::fs::remove_file(root.join("Avatar (2009)/Avatar (2009).mkv")).unwrap();
    let r = scan_section_in(&section, "no-such-ffprobe", Some(&only), &|| false, |f| f(&mut db));
    assert!(r.removed.is_empty());
    assert_eq!(db.items.len(), 2);
    // The full scan sees it.
    assert_eq!(scan_section(&section, "no-such-ffprobe", |f| f(&mut db)).removed.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

/// A rescan with nothing changed of 5,000 movie folders, 3,000 of them with a trailer: the time the
/// library is locked (all of it, and the longest single stretch).
/// `cargo test --release --no-default-features -- --ignored --nocapture rescan_lock_cost`
#[test]
#[ignore]
fn rescan_lock_cost() {
    let root = std::env::temp_dir().join(format!("lichtspiel-rescan-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for n in 0..5000 {
        let dir = root.join(format!("Film {n} ({})", 1950 + n % 70));
        std::fs::create_dir_all(dir.join("Trailers")).unwrap();
        std::fs::write(dir.join(format!("Film {n} ({}).mkv", 1950 + n % 70)), b"x").unwrap();
        if n % 5 < 3 { std::fs::write(dir.join("Trailers").join("Trailer.mkv"), b"x").unwrap(); }
    }
    let mut db: Db = serde_json::from_value(serde_json::json!({"version": 1, "machine_id": "x", "next_id": 1, "settings": crate::data::db::Settings::default(),
        "sections": [{"id": 1, "name": "Filme", "kind": "movie", "paths": [root.to_string_lossy()], "created_at": 0}],
        "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
    let section = db.sections[0].clone();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!(db.items.values().filter(|i| i.is_extra()).count(), 3000);
    let (mut sums, mut longest) = (vec![], vec![]);
    for _ in 0..5 {
        let (mut sum, mut top) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        scan_section(&section, "no-such-ffprobe", |f| {
            let t0 = std::time::Instant::now();
            f(&mut db);
            let d = t0.elapsed();
            sum += d;
            top = top.max(d);
        });
        sums.push(sum);
        longest.push(top);
    }
    sums.sort();
    longest.sort();
    println!("rescan_lock_cost: library locked {:?} in all, longest stretch {:?} (medians of 5)", sums[2], longest[2]);
    assert_eq!(db.items.values().filter(|i| i.is_extra()).count(), 3000);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plex_split_parts_and_id_tags() {
    assert_eq!(split_part("The Dark Knight (2008) - pt1"), ("The Dark Knight (2008)".into(), Some(1)));
    assert_eq!(split_part("The Dark Knight (2008) - cd2"), ("The Dark Knight (2008)".into(), Some(2)));
    assert_eq!(split_part("Movie.2008.part3"), ("Movie.2008".into(), Some(3)));
    assert_eq!(split_part("Deathly Hallows Part 2"), ("Deathly Hallows Part 2".into(), None));
    assert_eq!(split_part("Apt 2"), ("Apt 2".into(), None));
    assert_eq!(split_part("Script1"), ("Script1".into(), None));
    assert_eq!(id_tag("Batman Begins (2005) {imdb-tt0372784}"), Some(("imdb", "tt0372784".into())));
    assert_eq!(id_tag("Avatar (2009) {edition-Extended} {tmdb-19995}"), Some(("tmdb", "19995".into())));
    assert_eq!(id_tag("Show [tvdbid=81189]"), Some(("tvdb", "81189".into())));
    assert_eq!(id_tag("Film {imdb-12}"), None);
    assert_eq!(id_tag("Film {edition-Final Cut}"), None);
    assert_eq!(parse_title_year("Apocalypse.Now.1979.Final.Cut.Remastered.German.AC3.DL.1080p.BluRay.x265-FuN {edition-Final Cut}"), ("Apocalypse Now".into(), Some(1979)));
    assert_eq!(parse_title_year("Batman Begins (2005) {imdb-tt0372784}"), ("Batman Begins".into(), Some(2005)));
}
#[test]
fn credits_in_picture() {
    let frame = |dark: u8, text_px: usize| {
        let mut f = vec![dark; FRAME_W * FRAME_H];
        for p in f.iter_mut().take(text_px) {
            *p = 230;
        }
        f
    };
    assert_eq!(frame_kind(&frame(10, 400)), FrameKind::Credits);
    assert_eq!(frame_kind(&frame(5, 0)), FrameKind::Black);
    assert_eq!(frame_kind(&frame(120, 0)), FrameKind::Picture);
    // 60 s of film, 5 s black, 40 s of credits with one bright flash, 10 s black.
    let mut k = vec![FrameKind::Picture; 60];
    k.extend([FrameKind::Black; 5]);
    k.extend([FrameKind::Credits; 20]);
    k.push(FrameKind::Picture);
    k.extend([FrameKind::Credits; 19]);
    k.extend([FrameKind::Black; 10]);
    assert_eq!(credits_start(&k, 20), Some(65));
    // A dark scene of a few seconds is not credits.
    let mut short = vec![FrameKind::Picture; 60];
    short.extend([FrameKind::Credits; 8]);
    short.extend([FrameKind::Picture; 30]);
    assert_eq!(credits_start(&short, 20), None);
}
#[test]
fn season_folders_and_video_files() {
    for (name, n) in [("Season 1", Some(1)), ("season01", Some(1)), ("Staffel 02", Some(2)), ("Series 3", Some(3)), ("S04", Some(4)), ("Season 1 (2008)", Some(1)), ("Specials", Some(0)), ("Season 00", Some(0))] {
        assert_eq!(season_from_folder(name), n, "{name}");
    }
    // A folder that only starts with an s, or a season without its number, is no season.
    for name in ["Sample", "Season", "Sonstiges", "Extras", "Saison 2"] {
        assert_eq!(season_from_folder(name), None, "{name}");
    }
    assert!(is_video(Path::new("/m/Heat (1995).MKV")));
    assert!(is_video(Path::new("/m/a.mp4")));
    assert!(!is_video(Path::new("/m/a.srt")));
    assert!(!is_video(Path::new("/m/mkv")));
}

#[test]
fn titles() {
    assert_eq!(parse_title_year("The.Matrix.1999.1080p.BluRay.x264"), ("The Matrix".into(), Some(1999)));
    assert_eq!(parse_title_year("Abyss.-.Abgrund.des.Todes.THEATRICAL.1989.German.DL.AC3D.1080p.WebHD.x265-FuN"), ("Abyss - Abgrund des Todes".into(), Some(1989)));
    assert_eq!(parse_title_year("Blade Runner 2049 (2017)"), ("Blade Runner 2049".into(), Some(2017)));
    assert_eq!(parse_title_year("Up (2009)"), ("Up".into(), Some(2009)));
}
#[test]
fn episodes() {
    assert_eq!(parse_episode("Show - S01E02 - Title").map(|e| (e.0, e.1)), Some((1, 2)));
    assert_eq!(parse_episode("show.s10e05.720p").map(|e| (e.0, e.1)), Some((10, 5)));
    assert_eq!(parse_episode("Show 3x07 Name").map(|e| (e.0, e.1)), Some((3, 7)));
    // Several episodes in one file: the first and last one, and what is left for the title.
    for (name, first, last, rest) in [
        ("Sam & Max - Freelance Police - S01E04E06 - Bad Day", 4, 6, " - Bad Day"),
        ("Show S01E04E05E06", 4, 6, ""),
        ("Show S01E04-E06 Name", 4, 6, " Name"),
        ("Show.S01E04.E05.720p", 4, 5, ".720p"),
        ("Show S01E04 - S01E06 - Name", 4, 6, " - Name"),
        ("Show S01E04-06", 4, 6, ""),
        ("Show 1x04-05", 4, 5, ""),
        ("Show S01E04-720p", 4, 4, "-720p"),
        ("Show S01E04-2019", 4, 4, "-2019"),
        ("Show S01E04 - 24 Hours", 4, 4, " - 24 Hours"),
        ("Show S01E04-Edge", 4, 4, "-Edge"),
        ("Show S01E04 - E.T", 4, 4, " - E.T"),
        ("Show S01E04E02", 4, 4, "E02"),
        ("Show S01E04-", 4, 4, "-"),
        ("Show S01E04-e", 4, 4, "-e"),
        ("Show S01E04 ü", 4, 4, " ü"),
        ("Mdgp-Alones03e08-720P-23", 8, 8, "-720P-23"),
        ("Mdgp-Alones03e08e09", 8, 9, ""),
        ("Apokalypse.Aegypten.E02.German.Doku.720P.Hdtv.X264-Dokumania-1", 2, 2, ".German.Doku.720P.Hdtv.X264-Dokumania-1"),
        ("Show EP05 Name", 5, 5, " Name"),
        ("s0-e1-Adam.West.-.Die.Batman-Vision.German.Subbed", 1, 1, "-Adam.West.-.Die.Batman-Vision.German.Subbed"),
        ("Show S01-E02-E03", 2, 3, ""),
        ("Show E01E02", 1, 2, ""),
        ("Calimero.-.E.015.-.Piero.und.der.Drachen.-.Schauspielunterricht", 15, 15, ".-.Piero.und.der.Drachen.-.Schauspielunterricht"),
        ("bloodlad s01-e07", 7, 7, ""),
        ("Die.Muppet.Show.S04-06.-.Gaststar.James.Coco", 6, 6, ".-.Gaststar.James.Coco"),
        ("Show S2 - 05 Name", 5, 5, " Name"),
    ] {
        let e = parse_episode(name).unwrap();
        assert_eq!((e.1, e.4, &name[e.3..]), (first, last, rest), "{name}");
    }
    assert_eq!(parse_episode("Mdgp-Alones03e08-720P-23").map(|e| (e.0, e.2)), Some((3, 10)));
    assert_eq!(parse_episode("Die.Muppet.Show.S04-01.-.Gaststar.John.Cleese").map(|e| (e.0, e.1)), Some((4, 1)));
    assert_eq!(parse_episode("Show S2 Episode 5").map(|e| e.1), Some(5));
    for name in ["Show.S04.1080p.x264", "Show S04 - 2019", "Show S04 - 5 Freunde", "Heroes 04-01", "Guess2e1", "Hash as01e12f9", "Heroes2020e10", "Wall-E 2008", "Wall.E.2008.720p", "Wall-E 720p", "E.T. 1982", "Show E5 Name", "Route66 Me02", "75 - Der Hotdog-Mann"] { assert_eq!(parse_episode(name), None, "{name}"); }
}

#[cfg(test)]
mod trailer_tests {
    use super::*;

    #[test]
    fn original_extra_folders_and_trailer_names() {
        for (name, kind) in [("Trailers", "trailer"), ("trailer", "trailer"), ("Trailer_", "trailer"), ("Deleted Scenes", "deleted"), ("deleted", "deleted"),
            ("Behind the Scenes", "behindthescenes"), ("behind-the-scenes", "behindthescenes"), ("Featurettes", "featurette"), ("Interviews", "interview"),
            ("Scenes", "scene"), ("Shorts", "short"), ("Other", "other"), ("Bonus Extras", "other"), ("extra", "other")] {
            assert_eq!(extra_folder_kind(name), Some(kind), "{name}");
        }
        for name in ["Trailer Park Boys", "Shortcuts", "Scenery", "Extraordinary", "Others Here"] {
            assert_eq!(extra_folder_kind(name), None, "{name}");
        }
        let root = Path::new("/m");
        let x = extra_of(root, Path::new("/m/Heat (1995)/trailer.mkv")).expect("trailer.mkv");
        assert_eq!((x.kind, x.prefix.clone()), ("trailer", None));
        assert_eq!(x.movie_dir, Path::new("/m/Heat (1995)"));
        assert_eq!(extra_of(root, Path::new("/m/Heat (1995)/movie-trailer.mp4")).map(|x| x.kind), Some("trailer"));
        assert_eq!(extra_of(root, Path::new("/m/Heat (1995)/Trailer_/Teaser.mkv")).map(|x| x.kind), Some("trailer"));
        assert_eq!(extra_of(root, Path::new("/m/Heat (1995)/Heat (1995)-trailer.mkv")).map(|x| x.kind), Some("trailer"));
        assert!(extra_of(root, Path::new("/m/Heat (1995)/Heat (1995).mkv")).is_none());
    }
}

#[cfg(test)]
mod watch_bench {
    /// How long one look of folder watching takes on 50,000 files (500 folders of 100).
    /// Run with `cargo test --release folder_signature_on_50k_files -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn folder_signature_on_50k_files() {
        let root = std::env::temp_dir().join("lichtspiel-watch-bench");
        if !root.join("done").exists() {
            for d in 0..500 {
                let dir = root.join(format!("Show {d}")).join("Season 1");
                std::fs::create_dir_all(&dir).unwrap();
                for f in 0..100 { std::fs::write(dir.join(format!("Show {d} S01E{f:03}.mkv")), b"").unwrap(); }
            }
            std::fs::write(root.join("done"), b"").unwrap();
        }
        let paths = vec![root.to_string_lossy().to_string()];
        let _ = super::folder_signature(&paths, false);
        let t = std::time::Instant::now();
        for _ in 0..5 { let _ = super::folder_signature(&paths, false); }
        eprintln!("folder_signature over 50,000 files: {:.0} ms per look", t.elapsed().as_secs_f64() * 1000.0 / 5.0);
    }
}

/// The episodes of a library: number, file name, and whether it shares its file with an earlier one.
fn episode_files(db: &Db) -> Vec<(u32, String, bool)> {
    let mut v: Vec<_> = db.items.values().filter(|i| i.kind == ItemKind::Episode)
        .map(|i| (i.index.unwrap(), Path::new(&i.file.as_ref().unwrap().path).file_name().unwrap().to_string_lossy().to_string(), i.file_of().is_some())).collect();
    v.sort();
    v
}

#[test]
fn a_file_with_several_episodes_is_listed_as_each_of_them() {
    let file = "Sam & Max/Season 1/Sam & Max - S01E04E06 - Bad Day.avi";
    let (root, mut db) = library_with("multi", "show", &["Sam & Max/Season 1/Sam & Max - S01E03.avi", file], true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let r = scan(&mut db);
    let name = |f: &str| f.rsplit('/').next().unwrap().to_string();
    let three = |f: &str| vec![(3, "Sam & Max - S01E03.avi".to_string(), false), (4, name(f), false), (5, name(f), true), (6, name(f), true)];
    assert_eq!(episode_files(&db), three(file));
    let id = |db: &Db, n: u32| db.items.values().find(|i| i.kind == ItemKind::Episode && i.index == Some(n)).unwrap().id;
    assert!([4, 5, 6].iter().all(|n| r.added.contains(&id(&db, *n))));
    assert_eq!(db.file_mates(id(&db, 5)), vec![id(&db, 4), id(&db, 6)]);
    assert_eq!(db.file_mates(id(&db, 3)), Vec::<u64>::new());
    assert_eq!(db.file_owner(&db.items[&id(&db, 6)]).id, id(&db, 4));
    // The intro found for the file counts for each of them.
    db.items.get_mut(&id(&db, 4)).unwrap().file.as_mut().unwrap().intro_ms = vec![1000, 30_000];
    assert_eq!(db.intro_marker(&db.items[&id(&db, 6)]), Some((1000, 30_000)));

    // Scanned again: nothing new. A library from before (one item for the file): the others are added.
    let r = scan(&mut db);
    assert!(r.added.is_empty() && r.updated.is_empty() && r.removed.is_empty());
    let (e4, e5) = (id(&db, 4), id(&db, 5));
    db.items.get_mut(&e4).unwrap().title = "From TMDB".into();
    db.items.get_mut(&e4).unwrap().extra.remove("file_episodes");
    for n in [5, 6] { let i = id(&db, n); db.items.remove(&i); }
    let r = scan(&mut db);
    assert_eq!((r.added.len(), episode_files(&db)), (2, three(file)));
    assert_eq!((id(&db, 4), db.items[&e4].title.as_str()), (e4, "From TMDB"));
    assert_ne!(id(&db, 5), e5);

    // The file under another name: the same items.
    let (e5, e6) = (id(&db, 5), id(&db, 6));
    let renamed = "Sam & Max/Season 1/Sam & Max - S01E04-E06.mkv";
    std::fs::rename(root.join(file), root.join(renamed)).unwrap();
    scan(&mut db);
    assert_eq!(episode_files(&db), three(renamed));
    assert_eq!((id(&db, 4), id(&db, 5), id(&db, 6)), (e4, e5, e6));
    assert_eq!((db.items[&e5].file_of(), db.items[&e6].file_of()), (Some(e4), Some(e4)));
    let r = scan(&mut db);
    assert!(r.added.is_empty() && r.updated.is_empty() && r.removed.is_empty());

    // Split into single files: each takes its own, the sharing ends.
    std::fs::remove_file(root.join(renamed)).unwrap();
    for n in 4..=6 { std::fs::write(root.join(format!("Sam & Max/Season 1/Sam & Max - S01E0{n}.mkv")), b"x").unwrap(); }
    scan(&mut db);
    assert_eq!((id(&db, 4), id(&db, 5), id(&db, 6)), (e4, e5, e6));
    assert!(episode_files(&db).iter().all(|e| !e.2) && db.items.values().all(|i| i.file_episodes().is_none()));
    for n in 4..=6 { std::fs::remove_file(root.join(format!("Sam & Max/Season 1/Sam & Max - S01E0{n}.mkv"))).unwrap(); }
    scan(&mut db);
    assert_eq!(episode_files(&db).len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

// "Scrubs (2026)" is a show of its own, not more of "Scrubs"; episodes the old scanner put into "Scrubs" move out.
#[test]
fn a_show_folder_with_another_year_is_another_show() {
    let (root, mut db) = library_with("showyear", "show", &["Scrubs/Season 1/Scrubs - S01E01.mkv", "Scrubs (2026) {tvdb-465690}/Season 1/Scrubs (2026) - S01E01.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let shows = |db: &Db| {
        let mut v: Vec<(Option<u32>, usize)> = db.items.values().filter(|i| i.kind == ItemKind::Show).map(|i| {
            let eps = db.items.values().filter(|e| e.kind == ItemKind::Episode && e.parent_id.and_then(|s| db.items[&s].parent_id) == Some(i.id)).count();
            (i.year, eps)
        }).collect();
        v.sort();
        v
    };
    assert_eq!(shows(&db), vec![(None, 1), (Some(2026), 1)]);
    // As the old scanner left it: both in "Scrubs", which a match gave the year 2001 (without a kept folder year).
    let old = db.items.values().find(|i| i.kind == ItemKind::Show && i.year.is_none()).unwrap().id;
    let new = db.items.values().find(|i| i.kind == ItemKind::Show && i.year.is_some()).unwrap().id;
    let new_season = db.items.values().find(|i| i.parent_id == Some(new)).unwrap().id;
    db.items.get_mut(&new_season).unwrap().parent_id = Some(old);
    db.items.remove(&new);
    // … where the 2026 S01E01 became a version of the 2001 one, which hid it after the move.
    let eps: Vec<u64> = { let mut v: Vec<u64> = db.items.values().filter(|i| i.kind == ItemKind::Episode).map(|i| i.id).collect(); v.sort(); v };
    db.items.get_mut(&eps[1]).unwrap().extra.insert("version_of".into(), serde_json::json!(eps[0]));
    let it = db.items.get_mut(&old).unwrap();
    it.extra.remove("file_year");
    it.year = Some(2001);
    scan(&mut db);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(shows(&db), vec![(Some(2001), 1), (Some(2026), 1)]);
    assert!(db.items.values().all(|i| i.version_of().is_none()), "an episode of another show is no version");
}

#[test]
fn a_bare_number_is_the_episode_s_when_the_files_of_a_folder_differ_in_it() {
    let (root, mut db) = library_with("bare-numbers", "show", &[
        "Animaniacs/75 - Der Hotdog-Mann.avi", "Animaniacs/77 - Der Praesidentensong.avi", "Animaniacs/82 - Wakkos Zweitonmusik.avi",
        "Deadman Wonderland/[TnF]Deadman_Wonderland_04_H264.mp4", "Deadman Wonderland/[TnF]Deadman_Wonderland_09_H264.mp4",
        "Die Dinos/Staffel 1/Tvs-Die-Dinos-Dd20-Dl-Dvd-X264-101-2.mkv", "Die Dinos/Staffel 1/Tvs-Die-Dinos-Dd20-Dl-Dvd-X264-102-3.mkv",
        "Odyssey/tvs-ody-ded-dl-ithd-x264-101.mkv", "Odyssey/tvs-ody-ded-dl-ithd-x264-112.mkv", "Odyssey/tvs-ody-ded-dl-ithd-x264-201.mkv",
        "Outer Limits/Outer.Limits.0102.avi", "Outer Limits/Outer.Limits.0118.avi", "Outer Limits/Outer.Limits.0203.avi",
        // Counted through with four digits, and years.
        "Pirates/Pirates - 0099.mkv", "Pirates/Pirates - 0102.mkv", "Years/Review 2019.mkv", "Years/Review 2020.mkv",
        // Counted through, in a folder of another season.
        "Long/Season 5/Long - 101.mkv", "Long/Season 5/Long - 102.mkv",
        // One alone, numbers in titles, and what would be an episode that is there.
        "Alone/07 - Title.mkv",
        "Mixed/3 Engel.mkv", "Mixed/7 Zwerge.mkv", "Mixed/Intro.mkv", "Mixed/Outro.mkv",
        "Bonus/Season 1/Bonus S01E01.mkv", "Bonus/Season 1/Interview 1.mkv", "Bonus/Season 1/Interview 2.mkv",
    ], true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let of = |db: &Db, show: &str| {
        let mut v: Vec<(u32, u32, String)> = db.items.values().filter(|i| i.kind == ItemKind::Episode && i.version_of().is_none()).filter_map(|i| {
            let season = &db.items[&i.parent_id.unwrap()];
            (db.items[&season.parent_id.unwrap()].title == show).then(|| (season.index.unwrap(), i.index.unwrap(), i.title.clone()))
        }).collect();
        v.sort();
        v
    };
    let numbers = |db: &Db, show: &str| of(db, show).into_iter().map(|e| (e.0, e.1)).collect::<Vec<_>>();
    let check = |db: &Db| {
        assert_eq!(of(db, "Animaniacs"), [(1, 75, "Der Hotdog-Mann".to_string()), (1, 77, "Der Praesidentensong".into()), (1, 82, "Wakkos Zweitonmusik".into())]);
        assert_eq!(of(db, "Deadman Wonderland"), [(1, 4, "Episode 4".to_string()), (1, 9, "Episode 9".into())]);
        assert_eq!(of(db, "Die Dinos"), [(1, 1, "Episode 1".to_string()), (1, 2, "Episode 2".into())]);
        assert_eq!(numbers(db, "Odyssey"), [(1, 1), (1, 12), (2, 1)]);
        assert_eq!(numbers(db, "Outer Limits"), [(1, 2), (1, 18), (2, 3)]);
        assert_eq!(numbers(db, "Pirates"), [(1, 99), (1, 102)]);
        assert_eq!(numbers(db, "Years"), [(1, 0), (1, 0)]);
        assert_eq!(numbers(db, "Long"), [(5, 101), (5, 102)]);
        assert_eq!(numbers(db, "Alone"), [(1, 0)]);
        assert_eq!(numbers(db, "Mixed"), [(1, 0); 4]);
        assert_eq!(numbers(db, "Bonus"), [(1, 0), (1, 0), (1, 1)]);
    };
    scan(&mut db);
    check(&db);
    // As an older version left them: without a number, versions of the first.
    let dinos: Vec<u64> = db.items.values().filter(|i| i.file.as_ref().is_some_and(|f| f.path.contains("Dinos"))).map(|i| i.id).collect();
    for i in &dinos {
        let it = db.items.get_mut(i).unwrap();
        it.index = Some(0);
        if *i != dinos[0] { it.extra.insert("version_of".into(), serde_json::json!(dinos[0])); }
    }
    scan(&mut db);
    check(&db);
    let r = scan(&mut db);
    assert!(r.updated.is_empty() && r.added.is_empty() && r.removed.is_empty(), "{r:?}");
    // A second one comes, seen by a look at its folder only.
    std::fs::write(root.join("Alone/08 - Other.mkv"), b"x").unwrap();
    scan_section_in(&section, "no-such-ffprobe", Some(&root.join("Alone")), &|| false, |f| f(&mut db));
    assert_eq!(numbers(&db, "Alone"), [(1, 7), (1, 8)]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_counter_after_the_episode_is_no_range_when_the_files_would_share_episodes() {
    assert_eq!(parse_episode("4Sf-Easy-1080P-S03e01-17").map(|e| (e.0, e.1, e.4)), Some((3, 1, 1)));
    let (root, mut db) = library_with("counter", "show", &["Alone/Owg-Alone.S01e07-10.mkv", "Real/Real S01E01-02.mkv", "Real/Real S01E03-04.mkv"], true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let numbers = |db: &Db, show: &str| {
        let mut v: Vec<u32> = db.items.values().filter(|i| i.kind == ItemKind::Episode && i.version_of().is_none() && i.file.as_ref().is_some_and(|f| f.path.contains(show))).map(|i| i.index.unwrap()).collect();
        v.sort();
        v
    };
    scan(&mut db);
    // One alone could be 7 to 10.
    assert_eq!((numbers(&db, "Alone"), numbers(&db, "Real")), (vec![7, 8, 9, 10], vec![1, 2, 3, 4]));
    // As an older version read the next ones: ranges too, with versions of each other. (Read in folders of their
    // own, where that still happens, then moved together behind the scanner's back.)
    let names = ["S01e08-11", "S01e09-12"].map(|f| format!("Owg-Alone.{f}.mkv"));
    for n in &names {
        std::fs::create_dir_all(root.join("Alone").join(&n[..n.len() - 4])).unwrap();
        std::fs::write(root.join("Alone").join(&n[..n.len() - 4]).join(n), b"x").unwrap();
    }
    scan(&mut db);
    assert_eq!(numbers(&db, "Alone"), (7..=12).collect::<Vec<_>>());
    assert!(db.items.values().filter(|i| i.version_of().is_some()).count() > 3);
    for n in &names {
        let (from, to) = (root.join("Alone").join(&n[..n.len() - 4]).join(n), root.join("Alone").join(n));
        std::fs::rename(&from, &to).unwrap();
        for i in db.items.values_mut() {
            if let Some(f) = i.file.as_mut().filter(|f| Path::new(&f.path) == from) { f.path = to.to_string_lossy().to_string(); }
        }
    }
    scan(&mut db);
    assert_eq!((numbers(&db, "Alone"), numbers(&db, "Real")), (vec![7, 8, 9], vec![1, 2, 3, 4]));
    assert!(db.items.values().filter(|i| i.file.as_ref().is_some_and(|f| f.path.contains("Alone"))).all(|i| i.file_episodes().is_none() && i.version_of().is_none()));
    let r = scan(&mut db);
    assert!(r.updated.is_empty() && r.added.is_empty() && r.removed.is_empty(), "{r:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_counter_is_no_range_next_to_a_file_of_one_of_its_episodes() {
    let (root, mut db) = library_with("counter-single", "show", &["Alone/Owg-Alone.S01e07-10.mkv", "Real/Real S01E01-02.mkv", "Real/Other.Rip.S01E02.mkv"], true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let numbers = |db: &Db, show: &str| {
        let mut v: Vec<(u32, bool)> = db.items.values().filter(|i| i.kind == ItemKind::Episode && i.file.as_ref().is_some_and(|f| f.path.contains(show))).map(|i| (i.index.unwrap(), i.version_of().is_some())).collect();
        v.sort();
        v
    };
    scan(&mut db);
    assert_eq!(numbers(&db, "Alone").len(), 4, "alone it could be 7 to 10");
    // The range was read first, and episode 8 went to it as a version (as an older version left it).
    let range = db.items.values().find(|i| i.index == Some(8)).unwrap().id;
    std::fs::write(root.join("Alone/Owg-Alone.S01e08.mkv"), b"x").unwrap();
    scan(&mut db);
    assert!(!db.items.contains_key(&range));
    assert_eq!(numbers(&db, "Alone"), [(7, false), (8, false)]);
    assert!(crate::library::query::duplicate_groups(&db).iter().all(|g| g.iter().all(|i| !db.items[i].file.as_ref().unwrap().path.contains("Alone"))));
    // Named otherwise it is another copy of the second half.
    assert_eq!(numbers(&db, "Real").len(), 3);
    let r = scan(&mut db);
    assert!(r.updated.is_empty() && r.added.is_empty() && r.removed.is_empty(), "{r:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_of_several_episodes_renamed_to_one_is_no_copy_of_the_others_any_more() {
    for auto in [true, false] {
        let (root, mut db) = library_with(&format!("renamed-range-{auto}"), "show", &["Alone/Other.S01E08.mkv"], auto);
        let section = db.sections[0].clone();
        let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
        scan(&mut db);
        std::fs::write(root.join("Alone/Owg-Alone.S01e07-10.mkv"), b"xy").unwrap();
        scan(&mut db);
        assert_eq!(crate::library::query::duplicate_groups(&db).len(), 1, "8 is in both");
        std::fs::rename(root.join("Alone/Owg-Alone.S01e07-10.mkv"), root.join("Alone/Owg-Alone.S01E07.mkv")).unwrap();
        scan(&mut db);
        let left: Vec<_> = db.items.values().filter(|i| i.kind == ItemKind::Episode).map(|i| (i.index, i.file.as_ref().unwrap().path.contains("e07-10"), i.extra.contains_key(MISSING), i.version_of().is_some())).collect();
        assert!(crate::library::query::duplicate_groups(&db).is_empty(), "auto {auto}: {left:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_special_once_filed_in_season_1_leaves_it_and_the_episode_there_whichever_was_the_title() {
    for main in 0..2 {
        let names = ["Kickers.S00E05.OVA.German.mkv", "Kickers.S01E05.German.mkv"];
        let (root, mut db) = library_with(&format!("special-out-{main}"), "show", &[&format!("Kickers/{}", names[0]), &format!("Kickers/{}", names[1])], true);
        let section = db.sections[0].clone();
        let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
        scan(&mut db);
        let ids = names.map(|n| db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.ends_with(n))).unwrap().id);
        // As an older version left them.
        let season = db.items[&ids[1]].parent_id;
        db.items.get_mut(&ids[0]).unwrap().parent_id = season;
        db.items.get_mut(&ids[1 - main]).unwrap().extra.insert("version_of".into(), serde_json::json!(ids[main]));
        scan(&mut db);
        let at = ids.map(|i| (db.items[&db.items[&i].parent_id.unwrap()].index, db.items[&i].index, db.items[&i].version_of()));
        assert_eq!(at, [(Some(0), Some(5), None), (Some(1), Some(5), None)], "title {main}");
        let r = scan(&mut db);
        assert!(r.updated.is_empty() && r.added.is_empty() && r.removed.is_empty(), "{r:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Two folders an older version put into one show, whose folder year it did not keep: whatever year the show has
/// by now, they come apart, and stay so.
#[test]
fn two_show_folders_once_filed_as_one_show_come_apart_whatever_year_it_has() {
    for (n, year) in [None, Some(1998), Some(2021)].into_iter().enumerate() {
        let (root, mut db) = library_with(&format!("bebop-{n}"), "show", &["Cowboy Bebop/Season 1/Cowboy.Bebop.REMASTERED.S01E01.German.mkv", "Cowboy Bebop (2021)/Season 1/Cowboy.Bebop.2021.S01E01.German.mkv"], true);
        let section = db.sections[0].clone();
        let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
        scan(&mut db);
        let show_of = |db: &Db, name: &str| {
            let e = db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.contains(name))).unwrap();
            (e.id, db.items[&e.parent_id.unwrap()].parent_id.unwrap())
        };
        let ((old_ep, old), (new_ep, new)) = (show_of(&db, "REMASTERED"), show_of(&db, "Bebop.2021"));
        assert_ne!(old, new);
        let season = db.items[&old_ep].parent_id;
        let gone = db.items[&new_ep].parent_id.unwrap();
        db.items.get_mut(&new_ep).unwrap().parent_id = season;
        db.items.get_mut(&new_ep).unwrap().extra.insert("version_of".into(), serde_json::json!(old_ep));
        db.items.remove(&gone);
        db.items.remove(&new);
        let it = db.items.get_mut(&old).unwrap();
        it.extra.remove("file_year");
        it.year = year;
        scan(&mut db);
        assert_ne!(show_of(&db, "REMASTERED").1, show_of(&db, "Bebop.2021").1, "the show has the year {year:?}");
        assert!(db.items.values().all(|i| i.version_of().is_none()), "{year:?}");
        // The show keeps the folder its year belongs to.
        assert_eq!(show_of(&db, if year == Some(2021) { "Bebop.2021" } else { "REMASTERED" }).1, old, "{year:?}");
        let r = scan(&mut db);
        assert!(r.updated.is_empty() && r.removed.is_empty(), "{year:?}: {r:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Makes a test video of `picture` seconds of a test picture and then `credits` seconds of black with a small
/// white bar (as credits look to `frame_kind`), one key frame a second. None without ffmpeg.
fn credits_video(path: &Path, picture: u32, credits: u32, chapters: Option<&Path>) -> Option<()> {
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc=size=160x90:rate=1:duration={picture}")]);
    if credits > 0 {
        c.args(["-f", "lavfi", "-i", &format!("color=black:size=160x90:rate=1:duration={credits},drawbox=x=60:y=40:w=40:h=6:color=white:t=fill")]);
    }
    if let Some(meta) = chapters { c.arg("-i").arg(meta).args(["-map_metadata", if credits > 0 { "2" } else { "1" }]); }
    if credits > 0 { c.args(["-filter_complex", "[0:v][1:v]concat=n=2:v=1[v]", "-map", "[v]"]); }
    c.args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "1", "-pix_fmt", "yuv420p"]).arg(path);
    c.status().ok().filter(|s| s.success()).map(|_| ())
}

#[test]
fn the_end_credits_are_found_in_the_picture_of_the_last_minutes() {
    let dir = std::env::temp_dir().join(format!("lichtspiel-credits-in-picture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let short = dir.join("short.mp4");
    if credits_video(&short, 100, 50, None).is_none() { let _ = std::fs::remove_dir_all(&dir); return; } // no ffmpeg here
    let s = short.to_string_lossy().to_string();
    // The last 30 % (at least a minute): credits from 100 s on.
    let got = detect_credits_in_video("ffmpeg", &s, 150_000).unwrap().unwrap();
    assert!((99_000..=102_000).contains(&got), "{got}");
    assert_eq!(find_credits("ffmpeg", "ffprobe", &s, 150_000, true).map(|(c, how)| (c.len(), how)), Ok((1, "picture")));
    // Without looking at the picture: the chapters only, none here.
    assert_eq!(find_credits("ffmpeg", "ffprobe", &s, 150_000, false), Ok((vec![], "chapters")));
    // Shorter than a minute: not looked at.
    assert_eq!(detect_credits_in_video("ffmpeg", &s, 59_000), Ok(None));
    // Longer than 5 minutes for the window: the last 5 minutes first, found there well after their start.
    let long = dir.join("long.mp4");
    credits_video(&long, 1040, 60, None).unwrap();
    let got = detect_credits_in_video("ffmpeg", &long.to_string_lossy(), 1_100_000).unwrap().unwrap();
    assert!((1_039_000..=1_042_000).contains(&got), "{got}");
    // No credits at all, in the last 5 minutes nor before.
    let none = dir.join("none.mp4");
    credits_video(&none, 1100, 0, None).unwrap();
    assert_eq!(detect_credits_in_video("ffmpeg", &none.to_string_lossy(), 1_100_000), Ok(None));
    // What is no video, and an ffmpeg that is not there.
    let text = dir.join("text.mp4");
    std::fs::write(&text, "not a video").unwrap();
    let t = text.to_string_lossy().to_string();
    assert_eq!(read_credits("ffprobe", &t), None);
    assert!(find_credits("ffmpeg", "ffprobe", &t, 150_000, false).unwrap_err().contains("ffprobe could not read"));
    assert!(detect_credits_in_video("ffmpeg", &t, 150_000).unwrap_err().contains("could not read the picture"));
    assert!(detect_credits_in_video("no-such-ffmpeg-here", &s, 150_000).unwrap_err().contains("could not be started"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chapters_named_credits_come_before_the_picture() {
    let dir = std::env::temp_dir().join(format!("lichtspiel-credit-chapters-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let meta = dir.join("meta.txt");
    std::fs::write(&meta, ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=20000\ntitle=Film\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=20000\nEND=30000\ntitle=Abspann\n").unwrap();
    let f = dir.join("c.mkv");
    if credits_video(&f, 30, 0, Some(&meta)).is_none() { let _ = std::fs::remove_dir_all(&dir); return; } // no ffmpeg here
    let p = f.to_string_lossy().to_string();
    assert_eq!(read_credits("ffprobe", &p), Some(vec![20_000]));
    assert_eq!(find_credits("no-such-ffmpeg-here", "ffprobe", &p, 30_000, true), Ok((vec![20_000], "chapters")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn too_few_seconds_are_no_credits() {
    assert_eq!(credits_start(&[FrameKind::Credits; 5], 20), None);
}

#[test]
fn a_file_is_read_with_its_streams_languages_cover_chapters_and_tags() {
    let dir = std::env::temp_dir().join(format!("lichtspiel-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("s.srt"), "1\n00:00:00,500 --> 00:00:01,500\nHallo\n").unwrap();
    std::fs::write(dir.join("m.txt"), ";FFMETADATA1\ntitle=Testfilm\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Film\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=3000\ntitle=End Credits\n").unwrap();
    // A picture, a German stereo sound, a forced German subtitle, a cover picture and two chapters.
    let f = dir.join("film.mp4");
    let made = Command::new("ffmpeg").current_dir(&dir)
        .args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=10:duration=3", "-f", "lavfi", "-i", "sine=frequency=440:duration=3",
            "-i", "s.srt", "-f", "lavfi", "-i", "color=red:size=64x64:duration=0.1", "-i", "m.txt",
            "-map", "0:v", "-map", "1:a", "-map", "2:s", "-map", "3:v", "-map_metadata", "4",
            "-c:v:0", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:v:1", "png", "-disposition:v:1", "attached_pic",
            "-c:a", "aac", "-ac", "2", "-metadata:s:a:0", "language=ger", "-c:s", "mov_text", "-metadata:s:s:0", "language=ger",
            "-metadata:s:s:0", "title=Deutsch (Erzwungen)", "-disposition:s:0", "forced", "film.mp4"])
        .status().is_ok_and(|s| s.success());
    if !made { let _ = std::fs::remove_dir_all(&dir); return; } // no ffmpeg here
    let mut file = MediaFile { path: f.to_string_lossy().to_string(), ..Default::default() };
    let tags = probe_tags("ffprobe", &mut file).expect("the file was not read");
    assert!(file.probed && file.probe_version == crate::data::db::PROBE_VERSION);
    assert!(file.format_name.contains("mp4") && (2900..=3200).contains(&file.duration_ms) && file.bitrate > 0, "{} {} {}", file.format_name, file.duration_ms, file.bitrate);
    // "Media info" reads more than the library keeps.
    let d = media_details("ffprobe", &file.path).unwrap();
    let (v, a, s) = (&d["streams"][0], &d["streams"][1], &d["streams"][2]);
    assert_eq!((&v["frame_rate"], &v["aspect"], &v["chroma"], &v["width"]), (&serde_json::json!(10.0), &serde_json::json!(1.78), &serde_json::json!("4:2:0"), &serde_json::json!(320)), "{v}");
    assert!(v["level"].as_str().is_some_and(|l| l.contains('.')) && v["bitrate"].as_u64() > Some(0) && v.get("pixel_aspect").is_none(), "{v}");
    assert!(a["sample_rate"].as_u64() > Some(0) && a["language"] == "ger" && a.get("frame_rate").is_none(), "{a}");
    assert_eq!((&s["forced"], d["streams"].as_array().unwrap().len()), (&serde_json::json!(true), 3));
    assert!(media_details("ffprobe", "no-such-file.mkv").is_none());
    // The cover is no video stream of its own.
    let kinds: Vec<(&str, &str)> = file.streams.iter().map(|s| (s.kind.as_str(), s.codec.as_str())).collect();
    assert_eq!(kinds, [("video", "h264"), ("audio", "aac"), ("subtitle", "mov_text")]);
    let (v, a, s) = (&file.streams[0], &file.streams[1], &file.streams[2]);
    assert_eq!((v.width, v.height, v.bit_depth, v.hdr10plus, v.dovi), (320, 180, 8, false, false));
    assert_eq!((a.language.as_str(), a.channels, a.channel_layout.as_str(), a.bit_depth), ("ger", 2, "stereo", 0));
    // An older ffmpeg (Debian's 5.1, in the Docker build) does not keep a subtitle's title in MP4:
    // then there is none to read.
    let written = Command::new("ffprobe").args(["-v", "error", "-select_streams", "s:0", "-show_entries", "stream_tags", "-of", "json"]).arg(&f)
        .output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Deutsch (Erzwungen)"));
    assert_eq!((s.language.as_str(), s.title.as_str(), s.forced, s.sdh), ("ger", if written { "Deutsch (Erzwungen)" } else { "" }, true, false));
    assert_eq!(file.credits_ms, vec![2000], "the chapter named credits");
    assert_eq!(tags["title"], "Testfilm", "{tags}");
    assert!(probe("ffprobe", &mut file));
    // HDR (PQ): its first frame is looked at for HDR10+ (none here).
    let hdr = dir.join("hdr.mkv");
    assert!(Command::new("ffmpeg").args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=10:duration=1", "-c:v", "libx264", "-preset", "ultrafast",
        "-pix_fmt", "yuv420p", "-bsf:v", "h264_metadata=colour_primaries=9:transfer_characteristics=16:matrix_coefficients=9"]).arg(&hdr).status().is_ok_and(|s| s.success()));
    let mut file = MediaFile { path: hdr.to_string_lossy().to_string(), ..Default::default() };
    assert!(probe("ffprobe", &mut file));
    assert_eq!((file.streams[0].color_transfer.as_str(), file.streams[0].hdr10plus), ("smpte2084", false));
    // What is no video, and an ffprobe that is not there.
    std::fs::write(dir.join("text.mkv"), "not a video").unwrap();
    let mut bad = MediaFile { path: dir.join("text.mkv").to_string_lossy().to_string(), ..Default::default() };
    assert!(!probe("ffprobe", &mut bad) && !bad.probed);
    assert!(!probe("no-such-ffprobe-here", &mut file));
    assert_eq!(read_chapters("ffprobe", &bad.path), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_trailer_that_came_before_its_movie_becomes_the_movies_extra() {
    let (root, mut db) = library_with("extra-late", "movie", &["Heat (1995)/Trailers/Teaser.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let of = |db: &Db, name: &str| db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.ends_with(name))).cloned();
    scan(&mut db);
    // Without its movie it is a movie of its own.
    let teaser = of(&db, "Teaser.mkv").unwrap();
    assert!(teaser.extra.get("extra_type").is_none(), "{:?}", teaser.extra);
    std::fs::write(root.join("Heat (1995)/Heat (1995).mkv"), b"x").unwrap();
    let r = scan(&mut db);
    let heat = of(&db, "Heat (1995).mkv").unwrap();
    let teaser = of(&db, "Teaser.mkv").unwrap();
    assert_eq!((teaser.extra.get("extra_type").and_then(|v| v.as_str()), teaser.parent_id), (Some("trailer"), Some(heat.id)), "{r:?}");
    // A second movie put into the folder before it (by id): the trailer stays with Heat, its name says so.
    std::fs::write(root.join("Heat (1995)/Trailers/Heat (1995)-trailer.mkv"), b"x").unwrap();
    scan(&mut db);
    assert_eq!(of(&db, "Heat (1995)-trailer.mkv").unwrap().parent_id, Some(heat.id));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_episode_under_a_show_of_another_year_moves_to_its_own_show() {
    let (root, mut db) = library_with("show-year", "show", &["Scrubs (2026)/Season 01/Scrubs (2026) - S01E01.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let show_of = |db: &Db| {
        let ep = db.items.values().find(|i| i.kind == ItemKind::Episode).unwrap();
        let season = &db.items[&ep.parent_id.unwrap()];
        db.items[&season.parent_id.unwrap()].clone()
    };
    let right = show_of(&db);
    assert_eq!(right.year, Some(2026));
    // As an older version filed it: under "Scrubs" of 2001.
    {
        let show = db.items.get_mut(&right.id).unwrap();
        show.year = Some(2001);
        show.title = "Scrubs".into();
        show.extra.remove("file_year");
    }
    scan(&mut db);
    let now = show_of(&db);
    assert_eq!(now.year, Some(2026), "{:?}", now.title);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_trailer_whose_movie_was_deleted_goes_to_the_other_movie_in_its_folder() {
    let (root, mut db) = library_with("extra-moves", "movie", &["Filme/Alien (1979).mkv", "Filme/Heat (1995).mkv", "Filme/Trailers/Teaser.mkv"], true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let of = |db: &Db, name: &str| db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.ends_with(name))).cloned();
    scan(&mut db);
    let (alien, heat) = (of(&db, "Alien (1979).mkv").unwrap().id, of(&db, "Heat (1995).mkv").unwrap().id);
    // (Without a name to go by, the first movie of the folder has it.)
    let first = alien.min(heat);
    assert_eq!(of(&db, "Teaser.mkv").unwrap().parent_id, Some(first));
    let gone = if first == alien { "Filme/Alien (1979).mkv" } else { "Filme/Heat (1995).mkv" };
    std::fs::remove_file(root.join(gone)).unwrap();
    scan(&mut db);
    scan(&mut db);
    let teaser = of(&db, "Teaser.mkv").unwrap();
    let _ = std::fs::remove_dir_all(&root);
    // (Heat is not taken for Alien's new file: they only share a folder of several movies.)
    let left = if first == alien { "Heat (1995).mkv" } else { "Alien (1979).mkv" };
    assert_eq!(listed(&db, ItemKind::Movie).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), vec![left]);
    assert!(!db.items.contains_key(&first), "the deleted movie went (the trash is emptied by itself)");
    assert_eq!((teaser.parent_id, teaser.extra.get("extra_type").and_then(|v| v.as_str())), (Some(alien.max(heat)), Some("trailer")));
}

#[test]
fn in_a_movies_own_folder_a_file_of_any_name_stands_in_for_the_gone_one() {
    let (root, mut db) = library_with("own-folder", "movie", &["Heat (1995)/Heat (1995).mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let id = listed(&db, ItemKind::Movie)[0].0;
    watched(&mut db, id);
    std::fs::remove_file(root.join("Heat (1995)/Heat (1995).mkv")).unwrap();
    std::fs::write(root.join("Heat (1995)/final-cut-remux.mkv"), b"xx").unwrap();
    scan(&mut db);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(listed(&db, ItemKind::Movie), vec![(id, "final-cut-remux.mkv".into(), false)]);
    assert_eq!(db.views.get(&format!("1:{id}")).map(|v| v.view_count), Some(1));
}

#[test]
fn a_movie_file_that_turns_out_to_be_a_later_part_joins_the_first() {
    let (root, mut db) = library_with("later-part", "movie", &["Heat (1995)/Heat (1995) - pt2.mkv", "Alien (1979)/Alien (1979) - pt1.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    // A part alone is a movie of its own.
    assert_eq!(listed(&db, ItemKind::Movie).len(), 2);
    let pt2 = listed(&db, ItemKind::Movie).into_iter().find(|t| t.1.contains("Heat")).unwrap().0;
    // The first part comes: the second one is its later part, no movie of its own any more.
    std::fs::write(root.join("Heat (1995)/Heat (1995) - pt1.mkv"), b"x").unwrap();
    let r = scan(&mut db);
    let heat: Vec<&Item> = db.items.values().filter(|i| i.kind == ItemKind::Movie && i.title == "Heat").collect();
    assert_eq!(heat.len(), 1, "{r:?}");
    let parts: Vec<String> = heat[0].all_files().iter().map(|f| Path::new(&f.path).file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(parts, ["Heat (1995) - pt1.mkv", "Heat (1995) - pt2.mkv"]);
    assert!(r.removed.contains(&pt2) || !db.items.contains_key(&pt2), "{r:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_episode_s_part_is_told_from_its_name() {
    let cut = |s: &str| split_episode_part(s);
    assert_eq!(cut("21 Jump Street - S04E10 - Wheels and Deals - part1"), Some(("21 Jump Street - S04E10 - Wheels and Deals".into(), 1)));
    assert_eq!(cut("Agatha.Christies.Poirot.S02E01-pt2.German.AC3D.DL.1080p.BDRip.x265-FuN"), Some(("Agatha.Christies.Poirot.S02E01.German.AC3D.DL.1080p.BDRip.x265-FuN".into(), 2)));
    assert_eq!(cut("Call.the.Midwife.Ruf.des.Lebens.S00E01.Teil.2.German.AC3.DL.1080p.Web.x265-FuN"), Some(("Call.the.Midwife.Ruf.des.Lebens.S00E01.German.AC3.DL.1080p.Web.x265-FuN".into(), 2)));
    assert_eq!(cut("Show S01E02 Title (Part 2)"), Some(("Show S01E02 Title".into(), 2)));
    assert_eq!(cut("Show S01E02 - Part 1 - cd2"), Some(("Show S01E02 - Part 1".into(), 2)));
    // No episode number, a marker before it, no number of its own, or a word that only ends that way.
    for s in ["Show - part1", "Show Part 1 - S01E02 - Title", "Show S01E02 - Part One", "Show S01E02 - Apt 2", "Show S01E02 - Part 1080p", "Show S01E02 - Party 2", "Show S01E02 - Vorteil 2"] {
        assert_eq!(cut(s), None, "{s}");
    }
}

fn split_eps(db: &Db) -> Vec<(u32, String, usize)> {
    let mut v: Vec<_> = db.items.values().filter(|i| i.kind == ItemKind::Episode && i.version_of().is_none()).map(|i| (i.index.unwrap(), i.title.clone(), i.all_files().len())).collect();
    v.sort();
    v
}

#[test]
fn an_episode_split_over_files_is_one_episode_with_its_parts() {
    let (root, mut db) = library_with("episode-parts", "show", &[
        "21 Jump Street/Season 4/21 Jump Street - S04E10 - Wheels and Deals - part1.mkv",
        "21 Jump Street/Season 4/21 Jump Street - S04E10 - Wheels and Deals - part2.mkv",
        // A story in two episodes stays two, with their titles.
        "21 Jump Street/Season 4/21 Jump Street - S04E11 - Blackout - part1.mkv",
        "21 Jump Street/Season 4/21 Jump Street - S04E12 - Blackout - part2.mkv",
        "Poirot/Season 2/Agatha.Christies.Poirot.S02E01-pt1.German.AC3D.DL.1080p.BDRip.x265-FuN.mkv",
        "Poirot/Season 2/Agatha.Christies.Poirot.S02E01-pt2.German.AC3D.DL.1080p.BDRip.x265-FuN.mkv",
        // Two versions, one of them split.
        "Poirot/Season 2/Poirot - S02E02 - 720p.mkv",
        "Poirot/Season 2/Poirot - S02E02 - 1080p - pt1.mkv",
        "Poirot/Season 2/Poirot - S02E02 - 1080p - pt2.mkv",
        // Two episodes in one split file.
        "Poirot/Season 2/Poirot - S02E03E04 - pt1.mkv",
        "Poirot/Season 2/Poirot - S02E03E04 - pt2.mkv",
    ], true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let eps = split_eps(&db);
    let of = |n: u32| eps.iter().filter(|e| e.0 == n).map(|e| (e.1.as_str(), e.2)).collect::<Vec<_>>();
    assert_eq!(of(10), [("Wheels and Deals", 2)]);
    assert_eq!((of(11)[0].1, of(12)[0].1), (1, 1));
    assert!(of(11)[0].0.ends_with("part1") && of(12)[0].0.ends_with("part2"), "{eps:?}");
    assert_eq!((of(1).len(), of(1)[0].1, of(2).len(), of(3)[0].1, of(4)[0].1), (1, 2, 1, 2, 2), "{eps:?}");
    let versions: Vec<usize> = db.items.values().filter(|i| i.version_of().is_some()).map(|i| i.all_files().len()).collect();
    let second: usize = db.items.values().filter(|i| i.index == Some(2) && i.kind == ItemKind::Episode).map(|i| i.all_files().len()).sum();
    assert_eq!((versions.len(), second), (1, 3));
    let jump = db.items.values().find(|i| i.index == Some(10)).unwrap();
    let names: Vec<bool> = jump.all_files().iter().zip(["part1.mkv", "part2.mkv"]).map(|(f, n)| f.path.ends_with(n)).collect();
    assert_eq!(names, [true, true]);
    // Nothing changed: nothing is read again.
    let r = scan(&mut db);
    assert!(r.added.is_empty() && r.updated.is_empty() && r.removed.is_empty(), "{r:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn stories_a_and_b_of_an_episode_are_its_parts_but_a_title_starting_with_a_is_none() {
    let (root, mut db) = library_with("episode-letters", "show", &[
        "Dave/Season 1/Disneys.Barbaren-Dave.-.S01E02.-.a.Kuechenzauber.byEiermann.avi",
        "Dave/Season 1/Disneys.Barbaren-Dave.-.S01E02.-.b.Ordnung.ist.das.halbe.Leben.byEiermann.avi",
        "Dave/Season 1/Dave S01E03a.avi",
        "Dave/Season 1/Dave S01E03b.avi",
        // Two versions of "A Good Day", and an "a" without a "b".
        "Dave/Season 1/Dave - S01E04 - A Good Day 720p.avi",
        "Dave/Season 1/Dave - S01E04 - A Good Day 1080p.avi",
        "Dave/Season 1/Dave - S01E05 - A Bad Day.avi",
    ], true);
    let section = db.sections[0].clone();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    let eps = split_eps(&db);
    assert_eq!(eps.iter().map(|e| (e.0, e.2)).collect::<Vec<_>>(), [(2, 2), (3, 2), (4, 1), (5, 1)], "{eps:?}");
    assert!(eps[0].1.starts_with("Kuechenzauber") && eps[3].1 == "A Bad Day", "{eps:?}");
    let dave = db.items.values().find(|i| i.index == Some(2) && i.kind == ItemKind::Episode).unwrap();
    assert!(dave.file.as_ref().unwrap().path.contains(".a.Kuechen") && dave.parts[0].path.contains(".b.Ordnung"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn episodes_without_a_number_are_no_versions_of_each_other_and_get_theirs_once_it_can_be_read() {
    let names = ["Mdgp-Alones03e01-720P-16.mkv", "Mdgp-Alones03e02-720P-17.mkv", "Making of.mkv", "Interview.mkv", "Alone S03E00 720p.mkv", "Alone S03E00 1080p.mkv"];
    let files: Vec<String> = names.iter().map(|n| format!("Alone/Season 3/{n}")).collect();
    let (root, mut db) = library_with("no-number", "show", &files.iter().map(String::as_str).collect::<Vec<_>>(), true);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    let numbers = |db: &Db| split_eps(db).iter().map(|e| e.0).collect::<Vec<_>>();
    scan(&mut db);
    // Two without a number, one S03E00 in two versions, 1 and 2.
    assert_eq!(numbers(&db), [0, 0, 0, 1, 2]);
    assert_eq!(crate::library::query::copy_groups(&db, true).len(), 1);
    // As an older version left them: all of them number 0 and versions of the first.
    let id = |db: &Db, n: &str| db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.ends_with(n))).unwrap().id;
    let main = id(&db, names[0]);
    for n in &names[..4] {
        let i = id(&db, n);
        let it = db.items.get_mut(&i).unwrap();
        it.index = Some(0);
        it.extra.remove("unnumbered");
        if i != main { it.extra.insert("version_of".into(), serde_json::json!(main)); }
    }
    scan(&mut db);
    assert_eq!(numbers(&db), [0, 0, 0, 1, 2]);
    // Merged by hand they stay so, and nothing is read again.
    let (a, b) = (id(&db, names[2]), id(&db, names[3]));
    db.items.get_mut(&b).unwrap().extra.insert("version_of".into(), serde_json::json!(a));
    let r = scan(&mut db);
    assert!(r.updated.is_empty() && numbers(&db) == [0, 0, 1, 2], "{r:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn specials_named_s0_go_to_the_specials_and_apart_whichever_was_the_title() {
    let names = ["s0-e0-1966.Die.Doku.zur.Serie.avi", "s0-e1-Adam.West.-.Die.Batman-Vision.German.Subbed.mkv"];
    for main in 0..2 {
        let (root, mut db) = library_with(&format!("specials-s0-{main}"), "show", &[&format!("Batman/{}", names[0]), &format!("Batman/{}", names[1]), "Batman/Batman E02.avi"], true);
        let section = db.sections[0].clone();
        let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
        let at = |db: &Db| {
            let mut v: Vec<(u32, u32)> = db.items.values().filter(|i| i.kind == ItemKind::Episode && i.version_of().is_none())
                .map(|i| (db.items[&i.parent_id.unwrap()].index.unwrap(), i.index.unwrap())).collect();
            v.sort();
            v
        };
        scan(&mut db);
        assert_eq!(at(&db), [(0, 0), (0, 1), (1, 2)]);
        // As an older version left them: number 0 of season 1, one a version of the other.
        let season = db.items.values().find(|i| i.kind == ItemKind::Season && i.index == Some(1)).unwrap().id;
        let ids = names.map(|n| db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.ends_with(n))).unwrap().id);
        for i in ids {
            let it = db.items.get_mut(&i).unwrap();
            (it.index, it.parent_id) = (Some(0), Some(season));
            it.extra.remove("unnumbered");
            if i != ids[main] { it.extra.insert("version_of".into(), serde_json::json!(ids[main])); }
        }
        scan(&mut db);
        assert_eq!(at(&db), [(0, 0), (0, 1), (1, 2)], "title {main}");
        let r = scan(&mut db);
        assert!(r.updated.is_empty() && r.added.is_empty() && r.removed.is_empty(), "{r:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// How a library looks that was scanned before parts of episodes were known: each file an item, one of them the title.
#[test]
fn halves_once_taken_for_versions_become_one_episode_and_keep_what_was_watched() {
    for (name, main_part) in [("halves-first", 1), ("halves-second", 2)] {
        let file = |n: u32| format!("Show/Season 1/Show - S01E0{n} - Deals - part{n}.mkv");
        // (Scanned as two episodes, then renamed to the same number by hand below.)
        let (root, mut db) = library_with(name, "show", &[&file(1), &file(2)], true);
        let section = db.sections[0].clone();
        let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
        scan(&mut db);
        let id = |db: &Db, n: u32| db.items.values().find(|i| i.file.as_ref().is_some_and(|f| f.path.ends_with(&format!("part{n}.mkv")))).unwrap().id;
        let (one, two) = (id(&db, 1), id(&db, 2));
        let to = root.join("Show/Season 1/Show - S01E01 - Deals - part2.mkv");
        std::fs::rename(root.join(file(2)), &to).unwrap();
        let x = db.items.get_mut(&two).unwrap();
        (x.index, x.file.as_mut().unwrap().path) = (Some(1), root.join("Show").join("Season 1").join("Show - S01E01 - Deals - part2.mkv").to_string_lossy().to_string());
        let (main, version) = if main_part == 1 { (one, two) } else { (two, one) };
        db.items.get_mut(&version).unwrap().extra.insert("version_of".into(), serde_json::json!(main));
        db.items.get_mut(&main).unwrap().summary = "The plot".into();
        watched(&mut db, main);
        let r = scan(&mut db);
        assert_eq!(split_eps(&db), [(1, "Deals".to_string(), 2)], "{name}: {r:?}");
        let left = db.items.values().find(|i| i.kind == ItemKind::Episode).unwrap();
        assert_eq!((left.id, left.summary.as_str(), r.removed.clone()), (main, "The plot", vec![version]), "{name}");
        assert!(left.file.as_ref().unwrap().path.ends_with("part1.mkv") && left.parts[0].path.ends_with("part2.mkv"), "{name}");
        assert_eq!(db.views.get(&format!("1:{main}")).map(|v| v.view_count), Some(1), "{name}");
        let r = scan(&mut db);
        assert!(r.updated.is_empty() && r.removed.is_empty(), "{name}: {r:?}");
        // The second half goes: the first is an episode of one file again.
        std::fs::remove_file(&to).unwrap();
        scan(&mut db);
        assert_eq!(split_eps(&db).iter().map(|e| e.2).collect::<Vec<_>>(), [1], "{name}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn an_extra_s_kind_is_put_right_on_the_next_scan() {
    let (root, mut db) = library_with("extra-kind", "movie", &["Heat (1995)/Heat (1995).mkv", "Heat (1995)/Trailers/Teaser.mkv"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let movie = db.items.values().find(|i| i.kind == ItemKind::Movie && !i.is_extra()).unwrap().id;
    let extra = db.items.values().find(|i| i.is_extra()).unwrap().id;
    let kind = db.items[&extra].extra["extra_type"].clone();
    assert_eq!(db.items[&extra].parent_id, Some(movie));
    // Changed in the data (an older version told it apart otherwise): the folder decides again.
    let it = db.items.get_mut(&extra).unwrap();
    it.extra.insert("extra_type".into(), serde_json::json!("featurette"));
    it.parent_id = Some(999);
    scan(&mut db);
    assert_eq!((&db.items[&extra].extra["extra_type"], db.items[&extra].parent_id), (&kind, Some(movie)));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_video_read_by_an_older_ffprobe_is_read_again() {
    let (root, mut db) = library_with("reprobe", "movie", &[], false);
    let video = root.join("Heat (1995)/Heat (1995).mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    if credits_video(&video, 2, 0, None).is_none() { let _ = std::fs::remove_dir_all(&root); return; } // no ffmpeg here
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "ffprobe", |f| f(db));
    scan(&mut db);
    let id = db.items.values().find(|i| i.kind == ItemKind::Movie).unwrap().id;
    let streams = db.items[&id].file.as_ref().unwrap().streams.len();
    assert!(streams > 0);
    // As if an older version had read it: no streams known, an older reading.
    let f = db.items.get_mut(&id).unwrap().file.as_mut().unwrap();
    f.streams.clear();
    f.probe_version = 0;
    scan(&mut db);
    let f = db.items[&id].file.as_ref().unwrap();
    assert_eq!((f.streams.len(), f.probe_version), (streams, crate::data::db::PROBE_VERSION));
    let _ = std::fs::remove_dir_all(&root);
}

/// A title's picture of `slot` by its file name (`poster` or an `extra` key), for the picture tests.
fn picture_name(db: &Db, id: u64, slot: &str) -> Option<String> {
    picture_of(&db.items[&id], slot).map(|p| Path::new(&p).file_name().unwrap().to_string_lossy().to_string())
}

fn item_titled(db: &Db, kind: ItemKind, title: &str) -> u64 {
    db.items.values().find(|i| i.kind == kind && i.title == title).map(|i| i.id).unwrap_or_else(|| panic!("no {kind:?} {title}"))
}

#[test]
fn pictures_next_to_movies_are_read_backgrounds_and_logos_too() {
    let (root, mut db) = library_with("moviepics", "movie", &[
        "Heat (1995)/Heat (1995).mkv", "Heat (1995)/folder.jpg", "Heat (1995)/Fanart.jpg", "Heat (1995)/clearlogo.png",
        "Alien (1979).mkv", "Alien (1979)-fanart.jpg", "Alien (1979)-poster.png",
        // In the library folder many movies share, the folder's own names belong to none of them.
        "poster.jpg", "fanart.jpg", "Up (2009).mkv",
    ], false);
    let section = db.sections[0].clone();
    let r = scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    let heat = item_titled(&db, ItemKind::Movie, "Heat");
    let alien = item_titled(&db, ItemKind::Movie, "Alien");
    let up = item_titled(&db, ItemKind::Movie, "Up");
    assert_eq!([picture_name(&db, heat, "poster"), picture_name(&db, heat, "art"), picture_name(&db, heat, "logo")],
        [Some("folder.jpg".into()), Some("Fanart.jpg".into()), Some("clearlogo.png".into())]);
    assert_eq!([picture_name(&db, alien, "poster"), picture_name(&db, alien, "art"), picture_name(&db, alien, "logo")],
        [Some("Alien (1979)-poster.png".into()), Some("Alien (1979)-fanart.jpg".into()), None]);
    assert_eq!([picture_name(&db, up, "poster"), picture_name(&db, up, "art")], [None, None]);
    assert!(r.pictures.contains(&heat) && r.pictures.contains(&alien) && !r.pictures.contains(&up), "{r:?}");
    // Scanned again with nothing changed: nothing to report.
    let r = scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert!(r.pictures.is_empty() && r.updated.is_empty(), "{r:?}");
    // A background put there later, for a movie whose file did not change.
    std::fs::write(root.join("Up (2009)-backdrop.webp"), b"x").unwrap();
    let r = scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert_eq!(picture_name(&db, up, "art").as_deref(), Some("Up (2009)-backdrop.webp"));
    assert_eq!(r.updated, vec![up]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn pictures_next_to_shows_seasons_and_episodes_are_read() {
    let (root, mut db) = library_with("showpics", "show", &[
        "Lost/poster.jpg", "Lost/backdrop.jpg", "Lost/logo.png", "Lost/season01-poster.jpg", "Lost/season-specials-poster.jpg",
        "Lost/Season 1/Lost S01E01.mkv", "Lost/Season 1/Lost S01E01-thumb.jpg", "Lost/Season 1/Lost S01E02.mkv",
        "Lost/Season 2/Lost S02E01.mkv", "Lost/Season 2/poster.jpg", "Lost/Specials/Lost S00E01.mkv",
    ], false);
    let section = db.sections[0].clone();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    let show = item_titled(&db, ItemKind::Show, "Lost");
    assert_eq!([picture_name(&db, show, "poster"), picture_name(&db, show, "art"), picture_name(&db, show, "logo")],
        [Some("poster.jpg".into()), Some("backdrop.jpg".into()), Some("logo.png".into())]);
    let season = |n: u32| db.items.values().find(|i| i.kind == ItemKind::Season && i.index == Some(n)).unwrap().id;
    let poster_path = |id: u64| db.items[&id].poster.clone().unwrap_or_default().replace('\\', "/");
    assert!(poster_path(season(1)).ends_with("Lost/season01-poster.jpg"));
    assert!(poster_path(season(2)).ends_with("Lost/Season 2/poster.jpg"));
    assert!(poster_path(season(0)).ends_with("Lost/season-specials-poster.jpg"));
    let episode = |s: u32, e: u32| db.items.values().find(|i| i.kind == ItemKind::Episode && i.index == Some(e)
        && db.items.get(&i.parent_id.unwrap()).is_some_and(|p| p.index == Some(s))).unwrap().id;
    assert_eq!(picture_name(&db, episode(1, 1), "poster").as_deref(), Some("Lost S01E01-thumb.jpg"));
    assert_eq!(picture_name(&db, episode(1, 2), "poster"), None);
    // The season's poster is not taken for its episodes.
    assert_eq!(picture_name(&db, episode(2, 1), "poster"), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn pictures_from_the_folders_and_online_ones_and_ones_chosen_by_hand() {
    let (root, mut db) = library_with("picsfirst", "movie", &["Heat (1995)/Heat (1995).mkv", "Heat (1995)/fanart.jpg"], false);
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let id = item_titled(&db, ItemKind::Movie, "Heat");
    let online = std::env::temp_dir().join("lichtspiel-data/metadata/1/art.jpg").to_string_lossy().to_string();
    let set = |db: &mut Db, p: &str| { db.items.get_mut(&id).unwrap().extra.insert("art".into(), Value::from(p)); };
    // The online one first: it stays as long as the folder's comes second.
    set(&mut db, &online);
    db.settings.local_pictures_first = false;
    scan(&mut db);
    assert_eq!(picture_of(&db.items[&id], "art").as_deref(), Some(online.as_str()));
    // Pictures from the folders first (the default): the folder's wins.
    db.settings.local_pictures_first = true;
    scan(&mut db);
    assert_eq!(picture_name(&db, id, "art").as_deref(), Some("fanart.jpg"));
    // One chosen by hand is locked and stays.
    set(&mut db, &online);
    db.items.get_mut(&id).unwrap().locked.push("art".into());
    scan(&mut db);
    assert_eq!(picture_of(&db.items[&id], "art").as_deref(), Some(online.as_str()));
    db.items.get_mut(&id).unwrap().locked.clear();
    scan(&mut db);
    assert_eq!(picture_name(&db, id, "art").as_deref(), Some("fanart.jpg"));
    // Reading the folders switched off: the picture from the folder goes, an online one would stay.
    db.settings.local_pictures = false;
    let r = scan(&mut db);
    assert_eq!(picture_of(&db.items[&id], "art"), None);
    assert_eq!(r.pictures, vec![id]);
    db.settings.local_pictures = true;
    scan(&mut db);
    // The picture deleted from the folder goes too.
    std::fs::remove_file(root.join("Heat (1995)/fanart.jpg")).unwrap();
    scan(&mut db);
    assert_eq!(picture_of(&db.items[&id], "art"), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn nfo_files_next_to_the_videos_are_read_again_only_when_they_change() {
    let (root, mut db) = library_with("nfoscan", "show", &["Lost/Season 1/Lost S01E01.mkv", "Lost/Season 1/Lost S01E02.mkv"], false);
    std::fs::write(root.join("Lost/tvshow.nfo"), "<tvshow><title>Lost (NFO)</title><plot>Island.</plot><uniqueid type=\"tvdb\">73739</uniqueid></tvshow>").unwrap();
    let ep = root.join("Lost/Season 1/Lost S01E01.nfo");
    std::fs::write(&ep, "<episodedetails><title>Pilot</title><plot>Crash.</plot></episodedetails>").unwrap();
    let section = db.sections[0].clone();
    let scan = |db: &mut Db| scan_section(&section, "no-such-ffprobe", |f| f(db));
    scan(&mut db);
    let show = db.items.values().find(|i| i.kind == ItemKind::Show).unwrap().id;
    let e1 = db.items.values().find(|i| i.kind == ItemKind::Episode && i.index == Some(1)).unwrap().id;
    assert_eq!((db.items[&show].title.as_str(), db.items[&show].summary.as_str()), ("Lost (NFO)", "Island."));
    assert_eq!(db.items[&show].extra["nfo_ids"], serde_json::json!({"tvdb": "73739"}));
    assert_eq!((db.items[&e1].title.as_str(), db.items[&e1].summary.as_str()), ("Pilot", "Crash."));
    // Unchanged: not read again, so a change made since stays.
    db.items.get_mut(&e1).unwrap().summary = "Edited.".into();
    let r = scan(&mut db);
    assert!(r.updated.is_empty(), "{r:?}");
    assert_eq!(db.items[&e1].summary, "Edited.");
    // Changed: read again.
    std::fs::write(&ep, "<episodedetails><title>Pilot</title><plot>Crash, part 1.</plot></episodedetails>").unwrap();
    std::fs::File::options().write(true).open(&ep).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(10)).unwrap();
    let r = scan(&mut db);
    assert_eq!((r.updated.clone(), db.items[&e1].summary.as_str()), (vec![e1], "Crash, part 1."));
    // Gone: what it said stays, the file is no longer kept.
    std::fs::remove_file(&ep).unwrap();
    scan(&mut db);
    assert!(!db.items[&e1].extra.contains_key("nfo") && db.items[&e1].summary == "Crash, part 1.");
    // Reading switched off: a new file is not read.
    db.settings.nfo_read = false;
    std::fs::write(root.join("Lost/Season 1/Lost S01E02.nfo"), "<episodedetails><title>Tabula Rasa</title></episodedetails>").unwrap();
    scan(&mut db);
    assert!(db.items.values().any(|i| i.kind == ItemKind::Episode && i.index == Some(2) && i.title != "Tabula Rasa"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn places_are_mirrored_before_and_after_those_next_to_the_videos() {
    let video = PathBuf::from("/media/Heat");
    let n = vec!["movie".to_string()];
    let (own, data) = (Path::new("/own"), Path::new("/data/nfo"));
    let dirs = |first, last| { let mut p = vec![(video.clone(), n.clone())]; pictures::add_sides(&mut p, first, last); p.into_iter().map(|x| x.0).collect::<Vec<_>>() };
    assert_eq!(dirs(None, None), vec![video.clone()]);
    assert_eq!(dirs(Some(own), None), vec![store_dir(own, &video), video.clone()]);
    assert_eq!(dirs(None, Some(data)), vec![video.clone(), store_dir(data, &video)]);
}

#[test]
fn pictures_and_nfo_files_in_folders_of_their_own_come_first() {
    let (root, mut db) = library_with("ownfolders", "movie", &["Heat (1995)/Heat (1995).mkv", "Heat (1995)/fanart.jpg", "Heat (1995)/poster.jpg", "Alien (1979)/Alien (1979).mkv"], false);
    let (pics, nfos) = (root.with_extension("pics"), root.with_extension("nfos"));
    let mirror = |base: &Path, rel: &str| -> PathBuf { let p = in_sidecar(base, &root.join(rel)); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); p };
    std::fs::write(mirror(&pics, "Heat (1995)/fanart.jpg"), b"x").unwrap();
    std::fs::write(mirror(&nfos, "Heat (1995)/movie.nfo"), "<movie><plot>From the NFO folder.</plot></movie>").unwrap();
    std::fs::write(mirror(&nfos, "Alien (1979)/Alien (1979).nfo"), "<movie><plot>In space.</plot></movie>").unwrap();
    db.settings.pictures_dir = pics.to_string_lossy().into();
    db.settings.nfo_dir = nfos.to_string_lossy().into();
    let section = db.sections[0].clone();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    let heat = item_titled(&db, ItemKind::Movie, "Heat");
    let alien = item_titled(&db, ItemKind::Movie, "Alien");
    let art = picture_of(&db.items[&heat], "art").unwrap();
    assert!(Path::new(&art).starts_with(&pics), "the pictures' own folder first: {art}");
    let poster = db.items[&heat].poster.clone().unwrap();
    assert!(Path::new(&poster).starts_with(&root), "then next to the video: {poster}");
    assert_eq!((db.items[&heat].summary.as_str(), db.items[&alien].summary.as_str()), ("From the NFO folder.", "In space."));
    // Taken out of its own folder: the one next to the video, which counts as a picture from the folders too.
    std::fs::remove_file(&art).unwrap();
    db.settings.pictures_dir.clear();
    scan_section(&section, "no-such-ffprobe", |f| f(&mut db));
    assert!(picture_of(&db.items[&heat], "art").is_some_and(|a| Path::new(&a).starts_with(&root)));
    for d in [&root, &pics, &nfos] { let _ = std::fs::remove_dir_all(d); }
}
