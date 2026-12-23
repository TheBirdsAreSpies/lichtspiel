//! More tests of the routes through `handle`: what is open to everyone, the play decision and the streams,
//! what the server is busy with, and the pictures (posters, backgrounds, seek-bar stills, TMDB's choice).
//! Pictures that ffmpeg makes are checked only where ffmpeg is on the PATH.

use super::route_tests::{library, Lib};
use super::tests::ask;
use super::*;

/// A real PNG of one pixel.
fn pixel() -> Vec<u8> {
    crate::api::handlers::b64_decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==").unwrap()
}

/// A GET without signing in: the whole answer, headers in lower case. The answer is written on a thread of
/// its own while it is read here: a script is larger than the connection holds, so `ask` would wait for good.
fn anon(app: &Arc<App>, path: &str) -> (u16, String, String) {
    use std::io::Write;
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let mut c = std::net::TcpStream::connect(server.server_addr().to_ip().unwrap()).unwrap();
    c.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
    let (app, req) = (app.clone(), server.recv().unwrap());
    let writer = std::thread::spawn(move || handle(app, req));
    let mut got = Vec::new();
    let _ = c.read_to_end(&mut got);
    writer.join().unwrap();
    let got = String::from_utf8_lossy(&got).into_owned();
    let status = got.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    let (head, body) = got.split_once("\r\n\r\n").map(|(h, b)| (h.to_ascii_lowercase(), b.to_string())).unwrap_or_default();
    (status, head, body)
}

/// A GET as `tok`: status, headers in lower case, body.
fn get(l: &Lib, tok: &str, path: &str) -> (u16, String, String) {
    let got = ask(&l.app, &format!("GET {path} HTTP/1.1\r\nHost: x\r\nX-Token: {tok}\r\nConnection: close\r\n\r\n"));
    let status = got.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    let (head, body) = got.split_once("\r\n\r\n").map(|(h, b)| (h.to_ascii_lowercase(), b.to_string())).unwrap_or_default();
    (status, head, body)
}

/// A folder "media" that is the library "Filme"'s.
fn media(l: &Lib) -> PathBuf {
    let media = l.root.join("media");
    std::fs::create_dir_all(&media).unwrap();
    l.app.db.lock().unwrap().sections[0].paths = vec![media.to_string_lossy().to_string()];
    media
}

fn set_file(l: &Lib, id: u64, path: &Path, container: &str, duration_ms: u64) {
    let mut db = l.app.db.lock().unwrap();
    let it = db.items.get_mut(&id).unwrap();
    it.file = Some(db::MediaFile { path: path.to_string_lossy().to_string(), container: container.into(), duration_ms, ..Default::default() });
    it.duration_ms = duration_ms;
}

/// A short test video made with ffmpeg; None without ffmpeg.
fn video(path: &Path, seconds: u32) -> Option<()> {
    std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc=size=160x90:rate=10:duration={seconds}"), "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"])
        .arg(path).status().ok().filter(|s| s.success()).map(|_| ())
}

// ---- open to everyone

#[test]
fn the_classic_web_apps_scripts_are_kept_for_good_only_with_the_current_fingerprint() {
    let l = library("pub-scripts");
    for s in ["app", "library", "player", "pages", "dashboard", "downloads", "cast", "i18n"] {
        let (code, head, _) = anon(&l.app, &format!("/web/{s}.js"));
        assert!(code == 200 && head.contains("content-type: text/javascript") && head.contains("cache-control: no-cache"), "{s}: {code} {head}");
    }
    let (_, head, _) = anon(&l.app, &format!("/web/app.js?v={}", web_version()));
    assert!(head.contains("immutable"), "{head}");
    assert!(anon(&l.app, "/web/app.js?v=old").1.contains("no-cache"), "an older fingerprint is checked again");
    let (code, _, body) = anon(&l.app, "/web/lang/de.js");
    assert!(code == 200 && !body.is_empty());
    assert_eq!(anon(&l.app, "/web/lang/xx.js").0, 404);
}

#[test]
fn the_classic_page_carries_the_servers_name_and_the_old_vue_address_leads_home() {
    let l = library("pub-pages");
    l.app.db.lock().unwrap().settings.server_name = "Kino <Süd> & \"Co\"".into();
    let (code, head, page) = anon(&l.app, "/classic/");
    assert_eq!(code, 200);
    assert!(page.contains("<title>Kino &lt;Süd&gt; &amp; &quot;Co&quot; · Lichtspiel</title>"), "the tab: {}", page.lines().find(|x| x.contains("<title>")).unwrap_or(""));
    assert!(page.contains("<span id=\"sname\">Kino &lt;Süd&gt; &amp; &quot;Co&quot;</span>"));
    assert!(page.contains(&format!(".js?v={}\"></script>", web_version())) && !page.contains(".js\"></script>"), "every script with its fingerprint");
    assert!(head.contains("content-security-policy:") && head.contains("cache-control: no-cache"), "{head}");
    // Called just like the program: the tab says it once.
    l.app.db.lock().unwrap().settings.server_name = APP_NAME.into();
    assert!(anon(&l.app, "/classic/").2.contains("<title>Lichtspiel</title>"));
    // /vue/ from before: on to the plain address.
    let (code, head, _) = anon(&l.app, "/vue/");
    assert!(code == 302 && head.lines().any(|h| h.trim() == "location: /"), "{code} {head}");
    let (code, head, _) = anon(&l.app, "/favicon.ico");
    assert!(code == 200 && head.contains("image/svg+xml"));
}

#[test]
fn the_servers_identity_and_status_say_who_is_signed_in_only_to_them() {
    let l = library("pub-status");
    let machine = {
        let mut db = l.app.db.lock().unwrap();
        db.settings.server_name = "Wohnzimmer".into();
        db.machine_id.clone()
    };
    let (code, _, body) = anon(&l.app, "/identity");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!((code, &v["MediaContainer"]["friendlyName"], &v["MediaContainer"]["machineIdentifier"]), (200, &json!("Wohnzimmer"), &json!(machine)));
    let v: Value = serde_json::from_str(&anon(&l.app, "/api/status").2).unwrap();
    assert_eq!((&v["name"], &v["setup_needed"], &v["signed_in"], &v["lan_url"]), (&json!("Wohnzimmer"), &json!(false), &Value::Null, &Value::Null), "{v}");
    let (_, v) = l.kid("GET", "/api/status", Value::Null);
    assert_eq!(v["signed_in"], "kid");
    assert!(v["lan_url"].as_str().is_some_and(|u| u.contains("://")), "{v}");
    // The transcode helper's address for a stream that is not there.
    assert_eq!(anon(&l.app, "/helper/source/nothing").0, 404);
}

// ---- the play decision and the streams

#[test]
fn the_play_decision_hands_out_ticket_addresses_an_optimized_copy_and_where_a_stream_starts() {
    let l = library("play-decision");
    let media = media(&l);
    std::fs::write(media.join("Heat.mp4"), "0123456789").unwrap();
    std::fs::write(media.join("Alien.mkv"), "0123456789").unwrap();
    set_file(&l, 10, &media.join("Heat.mp4"), "mp4", 6_000_000);
    set_file(&l, 11, &media.join("Alien.mkv"), "matroska", 6_000_000);
    // An MP4 plays as it is, at its own address with a ticket, never the sign-in token.
    let (s, v) = l.kid("GET", "/library/metadata/10/decision", Value::Null);
    assert_eq!((s, v["method"].as_str(), v["allowed"].as_bool()), (200, Some("direct"), Some(true)), "{v}");
    let url = v["url"].as_str().unwrap();
    assert!(url.starts_with("/library/parts/10/file?x=1&ticket=") && !url.contains(&l.kid), "{url}");
    assert!(v["hls"].as_str().unwrap().contains("quality=original"));
    assert_eq!(l.kid("GET", "/library/metadata/10/decision?part=1", Value::Null).0, 404, "a part it does not have");
    assert_eq!(l.kid("GET", "/library/metadata/30/decision", Value::Null).0, 400, "a show has no file");
    assert_eq!(l.kid("GET", "/library/metadata/20/decision", Value::Null).0, 404, "not the profile's");
    // A chosen sound track travels with the addresses; ?offset= says where the stream starts.
    let (_, v) = l.kid("GET", "/library/metadata/10/decision?audio=2&offset=30", Value::Null);
    assert!(v["hls"].as_str().unwrap().contains("&audio=2&ticket="), "{v}");
    assert!(v["start"].as_f64().is_some_and(|s| (0.0..=30.0).contains(&s)), "{v}");
    // An MKV needs repackaging, unless an optimized copy is there: that plays as it is.
    let (_, v) = l.kid("GET", "/library/metadata/11/decision", Value::Null);
    assert_ne!(v["method"], "direct", "{v}");
    assert!(v["url"].as_str().unwrap().starts_with("/video/transcode/11/stream.mp4?quality=original"), "{v}");
    let copy = crate::api::actions::optimized_path(&l.app, 11);
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(&copy, "mp4").unwrap();
    l.app.db.lock().unwrap().items.get_mut(&11).unwrap().extra.insert("optimized".into(), json!({"preset": "1080"}));
    let (_, v) = l.kid("GET", "/library/metadata/11/decision", Value::Null);
    assert_eq!((v["method"].as_str(), v["optimized"].as_bool(), v["decisionCode"].as_u64()), (Some("direct"), Some(true), Some(1000)), "{v}");
    assert!(v["url"].as_str().unwrap().starts_with("/library/parts/11/file?optimized=1&ticket="), "{v}");
    // Another sound track: the original converted after all.
    assert_ne!(l.kid("GET", "/library/metadata/11/decision?audio=1", Value::Null).1["optimized"], true);
}

#[test]
fn a_subtitles_timing_is_changed_only_by_an_admin_and_a_stream_needs_a_file() {
    let l = library("play-admin");
    assert_eq!(l.kid("POST", "/library/parts/10/subtitles/0/sync", Value::Null).0, 403);
    assert_eq!(l.kid("PUT", "/library/parts/10/subtitles/0/timing", json!({"offset_ms": 500})).0, 403);
    assert_eq!(l.kid("GET", "/video/transcode/30/start.m3u8", Value::Null).0, 400, "a show has no file");
    assert_eq!(l.kid("GET", "/library/parts/30/frame?t=5", Value::Null).0, 400);
}

#[test]
fn streams_are_listed_for_an_admin_and_stopped_by_their_owner_or_an_admin() {
    let l = library("play-sessions");
    assert_eq!(l.kid("GET", "/video/transcode/sessions", Value::Null).0, 403);
    let start = |id: &str, user: u64| {
        let dir = l.root.join("hls").join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.m3u8"), "#EXTM3U").unwrap();
        // A "converter" that is done at once (this test program listing its tests).
        let child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--list")
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        l.app.hls.lock().unwrap().insert(id.into(), HlsSession { id: id.into(), item_id: 10, user_id: user, dir: dir.clone(), child: crate::playback::helper::Runner::Local(child),
            last_access: Instant::now(), started_at: 5, method: Method::Remux, height: 720, audio: None, viewer: Viewer::default() });
        dir
    };
    let admins = start("a1", 1);
    let kids = start("k1", 2);
    let (s, v) = l.admin("GET", "/video/transcode/sessions", Value::Null);
    let mut listed: Vec<(String, u64)> = v["sessions"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap().to_string(), x["user"].as_u64().unwrap())).collect();
    listed.sort();
    assert_eq!((s, listed), (200, vec![("a1".into(), 1), ("k1".into(), 2)]));
    // Someone else's stream is not there for the profile; its own is stopped and its files go.
    assert_eq!(l.kid("DELETE", "/video/transcode/sessions/a1", Value::Null).0, 404);
    assert_eq!(l.kid("DELETE", "/video/transcode/sessions/nope", Value::Null).0, 404);
    assert_eq!(l.kid("DELETE", "/video/transcode/sessions/k1", Value::Null).0, 200);
    assert!(!kids.exists() && admins.exists());
    assert_eq!(l.admin("DELETE", "/video/transcode/sessions/a1", Value::Null).0, 200);
    assert!(!admins.exists() && l.app.hls.lock().unwrap().is_empty());
}

// ---- import, Plex, Trakt and what the server is busy with

#[test]
fn the_import_from_the_old_server_and_plex_and_trakt_refuse_what_is_missing() {
    let l = library("cn-refused");
    assert_eq!(l.kid("GET", "/api/import/old-server", Value::Null).0, 403);
    assert_eq!(l.kid("GET", "/api/import/old-server/preview", Value::Null).0, 403);
    assert_eq!(l.kid("POST", "/api/import/old-server", json!({})).0, 403);
    let (s, v) = l.admin("GET", "/api/import/old-server", Value::Null);
    assert_eq!((s, &v["running"], &v["last"]), (200, &json!(false), &Value::Null), "{v}");
    assert!(v["looked_in"].is_array());
    // A folder without the old database: said, and nothing starts.
    let nope = l.root.join("nope").to_string_lossy().to_string();
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let (s, v) = l.admin("GET", &format!("/api/import/old-server/preview?db={}", enc(&nope)), Value::Null);
    assert_eq!(s, 404, "{v}");
    let (s, v) = l.admin("POST", "/api/import/old-server", json!({"db": nope}));
    assert_eq!(s, 400, "{v}");
    assert!(l.app.job.lock().unwrap().is_none());
    // Plex: no address yet.
    let (s, v) = l.admin("POST", "/api/plex-sync/test", json!({}));
    assert_eq!(s, 400, "{v}");
    // Trakt: waiting for a code that was never asked for; leaving when never connected.
    assert_eq!(l.kid("POST", "/api/trakt/poll", Value::Null).0, 400);
    assert_eq!(l.kid("POST", "/api/trakt/disconnect", Value::Null).0, 200);
}

#[test]
fn the_import_from_the_old_server_shows_what_it_would_take_runs_once_at_a_time_and_says_how_it_went() {
    let l = library("cn-import");
    let old = l.root.join("old").join("com.plexapp.plugins.library.db");
    assert!(crate::admin::selftest::make_old_db(&old, r"D:\Filme", r"D:\Serien"));
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    // The preview: the old libraries with their folders, and the accounts to match.
    let (s, v) = l.admin("GET", &format!("/api/import/old-server/preview?db={}", enc(&old.to_string_lossy())), Value::Null);
    assert_eq!(s, 200, "{v}");
    assert!(v.to_string().contains("Old films") && v.to_string().contains("friend"), "{v}");
    // A look that takes longer than the wait goes on in the background; asked again, its answer is there.
    let wait = std::time::Duration::from_secs(20);
    {
        let _slow = l.app.db.lock().unwrap();
        assert!(crate::data::migrate::look(&l.app, &old, std::time::Duration::from_millis(50)).is_none());
        let first = l.app.old_look.lock().unwrap().clone().unwrap();
        assert!(crate::data::migrate::look(&l.app, &old, std::time::Duration::from_millis(50)).is_none());
        assert!(Arc::ptr_eq(&first, l.app.old_look.lock().unwrap().as_ref().unwrap()), "the same look, not a second one");
    }
    let v = crate::data::migrate::look(&l.app, &old, wait).unwrap().unwrap();
    assert!(v.to_string().contains("Old films"), "{v}");
    assert!(l.app.old_look.lock().unwrap().is_none(), "given out once");
    // A file that is no database of the old server.
    let junk = l.root.join("junk.db");
    std::fs::write(&junk, b"not sqlite at all, just bytes").unwrap();
    let (s, v) = l.admin("GET", &format!("/api/import/old-server/preview?db={}", enc(&junk.to_string_lossy())), Value::Null);
    assert!(s == 400 || s == 404, "{s} {v}");
    // While another job runs, nothing starts.
    *l.app.job.lock().unwrap() = Some(("Analyzing".into(), 0, 1));
    let body = json!({"db": old.to_string_lossy(), "libraries": false, "details": false, "playlists": false, "markers": false});
    assert_eq!(l.admin("POST", "/api/import/old-server", body.clone()).0, 409);
    *l.app.job.lock().unwrap() = None;
    // Started: runs on its own, then says how it went and frees the job.
    let before = l.app.meta_progress.lock().unwrap().done;
    let (s, v) = l.admin("POST", "/api/import/old-server", body);
    assert_eq!((s, &v["started"]), (202, &json!(true)), "{v}");
    let t = std::time::Instant::now();
    while l.app.meta_progress.lock().unwrap().done == before && t.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let last = l.app.meta_progress.lock().unwrap().last.clone();
    assert_eq!((&last["title"], &last["ok"]), (&json!("Import"), &json!(true)), "{last}");
    assert!(l.app.job.lock().unwrap().is_none());
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn what_is_planned_says_why_it_waits_and_a_job_is_cancelled() {
    let l = library("cn-held");
    let held = || l.admin("GET", "/api/activity", Value::Null).1["next"]["held"].clone();
    assert_eq!(held(), Value::Null);
    // After an automatic run was cancelled.
    l.app.auto_paused.store(true, AtomicOrdering::SeqCst);
    assert_eq!(held(), "paused");
    l.app.auto_paused.store(false, AtomicOrdering::SeqCst);
    // While details are fetched.
    l.app.meta_queue.lock().unwrap().push_back((10, false));
    let (_, v) = l.admin("GET", "/api/activity", Value::Null);
    assert_eq!((&v["next"]["held"], &v["details"]["total"], v["details"]["queued"].as_array().map(|a| a.len())), (&json!("details"), &json!(1), Some(1)), "{v}");
    l.app.meta_queue.lock().unwrap().clear();
    // The detection itself running: nothing holds it.
    for label in ["Detecting intros", "Detecting credits"] {
        *l.app.job.lock().unwrap() = Some((label.into(), 0, 2));
        *l.app.job_items.lock().unwrap() = (label.into(), vec!["Pilot".into(), "Tabula Rasa".into()], vec![32, 33]);
        let (_, v) = l.admin("GET", "/api/activity", Value::Null);
        assert_eq!((&v["next"]["held"], &v["job"]["items"]), (&Value::Null, &json!(["Pilot", "Tabula Rasa"])), "{label}: {v}");
    }
    // Optimizing counts in hundredths of a video.
    *l.app.job.lock().unwrap() = Some(("Optimizing".into(), 150, 300));
    *l.app.job_items.lock().unwrap() = ("Optimizing".into(), vec!["Heat".into(), "Alien".into(), "Up".into()], vec![10, 11, 12]);
    let (_, v) = l.admin("GET", "/api/activity", Value::Null);
    assert_eq!((&v["job"]["step"], &v["job"]["steps"], &v["job"]["items"]), (&json!(1), &json!(3), &json!(["Alien", "Up"])), "{v}");
    // Cancelled: asked to stop, and the details waiting are dropped.
    l.app.meta_queue.lock().unwrap().push_back((11, false));
    assert_eq!(l.admin("POST", "/api/job/cancel", Value::Null).0, 200);
    assert!(l.app.job_cancel.load(AtomicOrdering::SeqCst) && l.app.meta_queue.lock().unwrap().is_empty());
    *l.app.job.lock().unwrap() = None;
}

#[test]
fn a_scan_is_shown_only_to_who_may_see_the_library() {
    let l = library("cn-scanning");
    l.app.scanning.lock().unwrap().extend([1, 2]);
    let (_, v) = l.kid("GET", "/api/metadata/status", Value::Null);
    assert_eq!((&v["scanning"], &v["playing"]), (&json!(["Filme"]), &Value::Null), "{v}");
    let (_, v) = l.admin("GET", "/api/metadata/status", Value::Null);
    assert_eq!(v["scanning"], json!(["Filme", "Privat"]));
    assert!(v["playing"].is_u64() && v["scan_progress"].is_array(), "{v}");
    let (_, v) = l.admin("GET", "/api/activity", Value::Null);
    assert_eq!(v["scanning"], json!(["Filme", "Privat"]));
    // Details being fetched: the title worked on.
    l.app.meta_busy.lock().unwrap().push(12);
    let (_, v) = l.kid("GET", "/api/metadata/status", Value::Null);
    assert_eq!((&v["working_on"], &v["working_title"]), (&json!(12), &json!("Up")), "{v}");
    l.app.meta_busy.lock().unwrap().clear();
    l.app.scanning.lock().unwrap().clear();
}

// ---- pictures

#[test]
fn a_poster_a_background_and_a_cast_photo_from_the_data_folder() {
    let l = library("pic-files");
    let dir = l.app.data_dir.join("metadata").join("10");
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("poster.jpg"); // a PNG under another name: read from the file itself
    std::fs::write(&png, pixel()).unwrap();
    // (The test's folder is the data folder: "elsewhere" is next to it.)
    let elsewhere = std::env::temp_dir().join(format!("lichtspiel-pic-elsewhere-{}", std::process::id()));
    std::fs::create_dir_all(&elsewhere).unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        let it = db.items.get_mut(&10).unwrap();
        it.poster = Some(png.to_string_lossy().to_string());
        it.extra.insert("art".into(), json!(png.to_string_lossy()));
        // A poster outside the data and library folders is never sent.
        db.items.get_mut(&12).unwrap().poster = Some(elsewhere.join("poster.png").to_string_lossy().to_string());
    }
    std::fs::write(elsewhere.join("poster.png"), pixel()).unwrap();
    let (code, head, _) = get(&l, &l.kid, "/library/metadata/10/thumb");
    assert!(code == 200 && head.contains("content-type: image/png") && head.contains("max-age=86400"), "{head}");
    let (code, head, _) = get(&l, &l.kid, "/library/metadata/10/art");
    assert!(code == 200 && head.contains("content-type: image/png"), "{head}");
    let (_, head, body) = get(&l, &l.kid, "/library/metadata/12/thumb");
    assert!(head.contains("image/svg+xml") && body.contains("Up"), "the drawn stand-in: {head}");
    let _ = std::fs::remove_dir_all(&elsewhere);
    // A poster made before for a title without one is kept in the cache.
    let thumbs = l.app.data_dir.join("cache").join("thumbs");
    std::fs::create_dir_all(&thumbs).unwrap();
    std::fs::write(thumbs.join("12.jpg"), "made before").unwrap();
    let (_, head, body) = get(&l, &l.kid, "/library/metadata/12/thumb");
    assert!(head.contains("image/jpeg") && body == "made before", "{head}");
    // A song shows its album's picture.
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, kind, parent) in [(40, "album", None), (41, "track", Some(40))] {
            let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": "Lied", "added_at": 0, "updated_at": 0})).unwrap();
            i.parent_id = parent;
            db.items.insert(id, i);
        }
        db.items.get_mut(&40).unwrap().poster = Some(png.to_string_lossy().to_string());
    }
    assert!(get(&l, &l.kid, "/library/metadata/41/thumb").1.contains("image/png"));
    // An actor photo: saved with the show, asked for through an episode.
    let cast = l.app.metadata_dir(30).join("cast");
    std::fs::create_dir_all(&cast).unwrap();
    std::fs::write(cast.join("0.jpg"), pixel()).unwrap();
    std::fs::write(cast.join("1.jpg"), "not a photo").unwrap();
    assert!(get(&l, &l.kid, "/library/metadata/32/cast/0").1.contains("image/png"));
    assert_eq!(get(&l, &l.kid, "/library/metadata/32/cast/1").0, 404);
    assert_eq!(get(&l, &l.kid, "/library/metadata/32/cast/x").0, 404);
    assert_eq!(get(&l, &l.kid, "/library/metadata/20/cast/0").0, 403);
    assert_eq!(get(&l, &l.kid, "/library/metadata/999/cast/0").0, 404);
    assert_eq!(get(&l, &l.kid, "/library/metadata/999/art").0, 404);
    assert_eq!(get(&l, &l.kid, "/library/metadata/20/art").0, 403);
}

#[test]
fn a_smaller_poster_is_made_in_the_background_and_the_original_given_meanwhile() {
    let l = library("pic-small");
    let src = l.app.data_dir.join("poster-src.jpg");
    if std::process::Command::new("ffmpeg").args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=400x600:duration=1", "-frames:v", "1"])
        .arg(&src).status().map(|s| !s.success()).unwrap_or(true) { return; } // no ffmpeg here
    l.app.db.lock().unwrap().items.get_mut(&10).unwrap().poster = Some(src.to_string_lossy().to_string());
    // The first time: the original, kept only briefly.
    let (code, head, _) = get(&l, &l.kid, "/library/metadata/10/thumb?w=200");
    assert!(code == 200 && head.contains("max-age=60"), "{head}");
    let small = l.app.data_dir.join("cache").join("thumbs").join("10_w200.jpg");
    let t = Instant::now();
    while !small.exists() && t.elapsed() < Duration::from_secs(20) { std::thread::sleep(Duration::from_millis(50)); }
    assert!(small.exists(), "no small copy was made");
    // Then the small copy, kept for a day; tiny widths get the original.
    let (_, head, _) = get(&l, &l.kid, "/library/metadata/10/thumb?w=200");
    let size = std::fs::metadata(&small).unwrap().len();
    assert!(head.contains("max-age=86400") && head.contains(&format!("content-length: {size}")) && size != std::fs::metadata(&src).unwrap().len(), "{head}");
    assert!(get(&l, &l.kid, "/library/metadata/10/thumb?w=10").1.contains("max-age=86400"));
}

#[test]
fn pictures_from_the_video_itself_a_poster_a_background_and_a_seek_bar_still() {
    let l = library("pic-video");
    let media = media(&l);
    let v = media.join("clip.mp4");
    if video(&v, 3).is_none() { return; } // no ffmpeg here
    // A movie in two parts of 3 s each; the show's pictures come from its first episode.
    set_file(&l, 12, &v, "mp4", 3000);
    l.app.db.lock().unwrap().items.get_mut(&12).unwrap().parts = vec![db::MediaFile { path: v.to_string_lossy().to_string(), container: "mp4".into(), duration_ms: 3000, ..Default::default() }];
    set_file(&l, 32, &v, "mp4", 3000);
    let jpeg = |path: &str| { let (code, head, _) = get(&l, &l.kid, path); code == 200 && head.contains("content-type: image/jpeg") };
    assert!(jpeg("/library/metadata/12/thumb"), "a still of the movie");
    assert!(l.app.data_dir.join("cache/thumbs/12.jpg").exists());
    assert!(jpeg("/library/metadata/30/thumb"), "the show's from its first episode");
    assert!(jpeg("/library/metadata/12/art"), "a background from the video");
    assert!(l.app.data_dir.join("cache/art/12.jpg").exists());
    assert!(jpeg("/library/metadata/31/art"), "a season's from its show's episode");
    // The seek bar: 4 s is 1 s into the second part, kept by the second; else rounded to 10 s.
    let (code, head, _) = get(&l, &l.kid, "/library/parts/12/frame?t=4.6&exact=1");
    assert!(code == 200 && head.contains("max-age=86400"), "{code} {head}");
    assert!(l.app.data_dir.join("cache/frames/12-4.jpg").exists());
    assert!(jpeg("/library/parts/12/frame?t=1"));
    assert!(l.app.data_dir.join("cache/frames/12-0.jpg").exists());
    // Past the end: the last part's; a file that is not a video has no picture.
    std::fs::write(media.join("broken.mp4"), "not a video").unwrap();
    set_file(&l, 11, &media.join("broken.mp4"), "mp4", 3000);
    assert_eq!(get(&l, &l.kid, "/library/parts/11/frame?t=1").0, 404);
    assert!(get(&l, &l.kid, "/library/metadata/11/thumb").1.contains("image/svg+xml"), "the drawn stand-in");
    assert_eq!(get(&l, &l.kid, "/library/metadata/11/art").0, 404);
}

#[test]
fn tmdbs_pictures_to_choose_from_for_a_show_also_through_its_episodes() {
    let l = library("pic-tmdb");
    let _net = crate::library::metadata::fake_internet::serve(|p| p.contains("/tv/1399/images").then(|| (200, "application/json", json!({"posters": [
        {"file_path": "/en.jpg", "iso_639_1": "en", "vote_count": 50, "width": 500, "height": 750},
        {"file_path": "/de.jpg", "iso_639_1": "de", "vote_count": 1, "width": 500, "height": 750},
        {"file_path": "/none.jpg", "iso_639_1": null, "vote_count": 99}]}).to_string().into_bytes())));
    assert_eq!(l.kid("GET", "/library/metadata/30/images/poster", Value::Null).0, 403);
    assert_eq!(l.admin("GET", "/library/metadata/x/images/poster", Value::Null).0, 404);
    let (s, v) = l.admin("GET", "/library/metadata/32/images/poster", Value::Null);
    assert_eq!((s, &v["error"]), (404, &json!("This title is not matched with TMDB")), "{v}");
    {
        let mut db = l.app.db.lock().unwrap();
        let x = &mut db.items.get_mut(&30).unwrap().extra;
        x.insert("ids".into(), json!({"tmdb": "1399"}));
        x.insert("language_override".into(), json!("de"));
    }
    let (s, v) = l.admin("GET", "/library/metadata/32/images/poster", Value::Null);
    assert_eq!(s, 502, "no TMDB key: {v}");
    l.app.db.lock().unwrap().settings.tmdb_api_key = "key".into();
    // The show's language first, then English, then those without words.
    let (s, v) = l.admin("GET", "/library/metadata/31/images/poster", Value::Null);
    assert_eq!(s, 200, "{v}");
    let urls: Vec<&str> = v["images"].as_array().unwrap().iter().map(|i| i["url"].as_str().unwrap()).collect();
    assert_eq!(urls.len(), 3);
    assert!(urls[0].ends_with("/de.jpg") && urls[1].ends_with("/en.jpg") && urls[2].ends_with("/none.jpg"), "{urls:?}");
    assert_eq!(l.admin("GET", "/library/metadata/30/images/square", Value::Null).0, 502, "TMDB has no square posters");
}

#[test]
fn a_picture_from_an_address_on_this_computer_is_refused_and_an_unknown_one_not_taken_away() {
    let l = library("pic-refused");
    let (s, v) = l.admin("PUT", "/library/metadata/11/image/poster", json!({"url": "http://127.0.0.1:1/x.png"}));
    assert_eq!(s, 502, "{v}");
    assert!(!l.app.data_dir.join("custom").join("11").join("poster").exists());
    assert_eq!(l.admin("PUT", "/library/metadata/x/image/poster", json!({"data": "aGFsbG8="})).0, 404);
    assert_eq!(l.admin("DELETE", "/library/metadata/11/image/cover", Value::Null).0, 404);
    assert_eq!(l.admin("DELETE", "/library/metadata/999/image/poster", Value::Null).0, 404);
    assert_eq!(l.admin("DELETE", "/library/metadata/x/image/poster", Value::Null).0, 404);
}

// ---- plugins

/// A plugin folder with plugin.json in the server's plugin folder.
fn put_plugin(l: &Lib, id: &str, command: Vec<String>) {
    let dir = l.app.plugins.lock().unwrap().dir.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.json"), json!({"id": id, "name": format!("Plugin {id}"), "version": "1.0", "command": command, "settings": {"tagline_prefix": "Hi"}}).to_string()).unwrap();
}

fn plugin_of<'a>(list: &'a Value, id: &str) -> &'a Value {
    list["plugins"].as_array().and_then(|a| a.iter().find(|p| p["id"] == id)).unwrap_or_else(|| panic!("{id} is not listed: {list}"))
}

#[test]
fn a_plugin_is_switched_on_set_up_placed_and_called_only_by_an_admin() {
    let l = library("plug-routes");
    put_plugin(&l, "standin", crate::admin::plugins::tests::stand_in_command());
    put_plugin(&l, "gone", vec!["no-such-program-here".into()]);
    for (m, path) in [("GET", "/api/plugins"), ("POST", "/api/plugins/reload"), ("GET", "/api/plugins/log"), ("POST", "/api/plugins/standin/enable"),
        ("PUT", "/api/plugins/standin/settings"), ("PUT", "/api/plugins/standin/placement"), ("DELETE", "/api/plugins/standin")] {
        assert_eq!(l.kid(m, path, json!({})).0, 403, "{m} {path}");
    }
    let (s, v) = l.admin("POST", "/api/plugins/reload", Value::Null);
    assert_eq!(s, 200, "{v}");
    assert!(v["count"].as_u64().unwrap() >= 2);
    let (_, list) = l.admin("GET", "/api/plugins", Value::Null);
    assert_eq!((&plugin_of(&list, "standin")["enabled"], &plugin_of(&list, "standin")["settings"]["tagline_prefix"]), (&json!(false), &json!("Hi")));
    // Switched off, it is not called.
    assert_eq!(l.kid("POST", "/api/plugins/standin/call/hello", json!({})).0, 409);
    assert_eq!(l.admin("POST", "/api/plugins/nope/enable", Value::Null).0, 404);
    let (s, v) = l.admin("POST", "/api/plugins/standin/enable", Value::Null);
    assert_eq!((s, &v["enabled"]), (200, &json!(true)));
    assert!(l.app.db.lock().unwrap().plugins["standin"].enabled);
    // Its settings: an object, kept next to the plugin's own.
    assert_eq!(l.admin("PUT", "/api/plugins/nope/settings", json!({})).0, 404);
    assert_eq!(l.admin("PUT", "/api/plugins/standin/settings", json!([1])).0, 400);
    assert_eq!(l.admin("PUT", "/api/plugins/standin/settings", json!({"tagline_prefix": "Hallo"})).0, 200);
    // Where it shows: one of the places, or the plugin's own choice.
    assert_eq!(l.admin("PUT", "/api/plugins/nope/placement", json!({"placement": "sidebar"})).0, 404);
    assert_eq!(l.admin("PUT", "/api/plugins/standin/placement", json!({"placement": "nowhere"})).0, 400);
    assert_eq!(l.admin("PUT", "/api/plugins/standin/placement", json!({"placement": "sidebar"})).0, 200);
    let (_, list) = l.admin("GET", "/api/plugins", Value::Null);
    let p = plugin_of(&list, "standin");
    assert_eq!((&p["settings"]["tagline_prefix"], &p["placement"]), (&json!("Hallo"), &json!("sidebar")), "{p}");
    assert_eq!(list["plugins"][0]["enabled"], true, "switched-on plugins first");
    // Called by anyone signed in: it gets the body, and what it answers comes back.
    let (s, v) = l.kid("POST", "/api/plugins/standin/call/hello", json!({"a": 1}));
    assert_eq!((s, &v["action"], &v["echo"]), (200, &json!("hello"), &json!({"a": 1})), "{v}");
    // One that cannot start: said, and written in the log.
    l.admin("POST", "/api/plugins/gone/enable", Value::Null);
    let (s, v) = l.kid("POST", "/api/plugins/gone/call/hello", json!({}));
    assert!(s == 502 && v["error"].as_str().is_some_and(|e| e.contains("could not start")), "{s} {v}");
    assert_eq!(l.kid("POST", "/api/plugins/nope/call/hello", json!({})).0, 404);
    let (_, v) = l.admin("GET", "/api/plugins/log", Value::Null);
    let log: Vec<(String, bool)> = v["log"].as_array().unwrap().iter().map(|e| (e["plugin"].as_str().unwrap().to_string(), e["ok"].as_bool().unwrap())).collect();
    assert_eq!(&log[..2], [("gone".to_string(), false), ("standin".to_string(), true)], "newest first");
    l.admin("POST", "/api/plugins/standin/disable", Value::Null);
    assert!(!l.app.db.lock().unwrap().plugins["standin"].enabled);
}

#[test]
fn a_plugin_is_uploaded_as_a_zip_replaced_only_when_asked_and_deleted_with_its_settings() {
    let l = library("plug-upload");
    let zip = |version: &str| b64(&crate::admin::unzip::tests::make(&[
        ("plugin.json", json!({"id": "uploaded", "name": "Uploaded", "version": version, "command": ["x"]}).to_string().as_bytes(), true),
        ("main.py", b"print(1)", false),
    ]));
    assert_eq!(l.kid("POST", "/api/plugins/upload", json!({"data": zip("1")})).0, 403);
    assert_eq!(l.admin("POST", "/api/plugins/upload", json!({})).0, 400);
    assert_eq!(l.admin("POST", "/api/plugins/upload", json!({"data": "aGFsbG8="})).0, 400, "not a zip");
    let (s, v) = l.admin("POST", "/api/plugins/upload", json!({"data": format!("data:application/zip;base64,{}", zip("1"))}));
    assert_eq!((s, &v["id"], &v["version"], &v["replaced"], &v["files"]), (200, &json!("uploaded"), &json!("1"), &json!(false), &json!(2)), "{v}");
    let (s, v) = l.admin("POST", "/api/plugins/upload", json!({"data": zip("2")}));
    assert_eq!((s, &v["exists"], &v["version"]), (409, &json!(true), &json!("1")), "{v}");
    let (s, v) = l.admin("POST", "/api/plugins/upload", json!({"data": zip("2"), "replace": true}));
    assert_eq!((s, &v["replaced"], &v["version"]), (200, &json!(true), &json!("2")), "{v}");
    // Deleted: its folder and its settings go.
    l.admin("PUT", "/api/plugins/uploaded/settings", json!({"token": "secret"}));
    let (s, v) = l.admin("DELETE", "/api/plugins/uploaded", Value::Null);
    assert_eq!((s, &v["name"]), (200, &json!("Uploaded")));
    assert!(!l.app.db.lock().unwrap().plugins.contains_key("uploaded"));
    assert_eq!(l.admin("DELETE", "/api/plugins/uploaded", Value::Null).0, 404);
}

// ---- watching, the log, maintenance and the dashboard

#[test]
fn titles_leave_continue_watching_and_the_watchlist_has_its_filters() {
    let l = library("watch-more");
    assert_eq!(l.kid("POST", "/api/continue/remove", json!({"ids": []})).0, 400);
    assert_eq!(l.kid("POST", "/api/continue/remove", json!({"ids": [20]})).0, 404, "not the profile's");
    assert_eq!(l.kid("POST", "/api/continue/remove", json!({"ids": ["30"]})).0, 200);
    {
        let db = l.app.db.lock().unwrap();
        assert!(db.view(2, 32).cw_hidden_at > 0 && db.view(2, 33).cw_hidden_at > 0, "a show: each episode");
        assert_eq!(db.view(1, 32).cw_hidden_at, 0, "only for who asked");
    }
    assert_eq!(l.kid("POST", "/api/items/10/watchlist", json!({"watchlist": true})).0, 200);
    let (s, v) = l.kid("GET", "/api/watchlist/filters?type=movie", Value::Null);
    assert!(s == 200 && v["MediaContainer"]["Filter"].is_array(), "{v}");
    let (s, v) = l.kid("GET", "/api/short?minutes=5000&limit=5", Value::Null);
    assert!(s == 200 && v["MediaContainer"].is_object(), "{v}");
}

#[test]
fn the_log_maintenance_and_the_dashboard_only_for_an_admin() {
    let l = library("watch-admin");
    for (m, path) in [("GET", "/api/log"), ("GET", "/api/log/download"), ("POST", "/api/maintenance/restore"), ("POST", "/api/maintenance/themes"),
        ("GET", "/api/dashboard/stats"), ("POST", "/api/dashboard/stop"), ("GET", "/api/dashboard/history"), ("POST", "/library/metadata/30/theme")] {
        assert_eq!(l.kid(m, path, json!({})).0, 403, "{m} {path}");
    }
    crate::admin::log::add("a line for the route test".into());
    let (s, v) = l.admin("GET", "/api/log", Value::Null);
    assert!(s == 200 && v["lines"].as_array().unwrap().iter().any(|x| x["msg"].as_str().is_some_and(|m| m.contains("a line for the route test"))), "{v}");
    // (Saved from the log file, which tests do not write.)
    let (code, head, _) = get(&l, &l.admin, "/api/log/download");
    assert!(code == 200 && head.contains("text/plain") && head.contains("lichtspiel-server-log.txt"), "{head}");
    let (code, head, _) = get(&l, &l.admin, "/api/log/download?gz=1");
    assert!(code == 200 && head.contains("application/gzip") && head.contains("lichtspiel-server-log.txt.gz"), "{head}");
    // A backup that is not there; theme music while it is switched off.
    assert_eq!(l.admin("POST", "/api/maintenance/restore", json!({"name": "nope.json.gz"})).0, 400);
    l.app.db.lock().unwrap().settings.theme_from_intros = false;
    assert_eq!(l.admin("POST", "/api/maintenance/themes", Value::Null).0, 409);
    assert_eq!(l.admin("POST", "/library/metadata/30/theme", Value::Null).0, 400);
    assert_eq!(l.admin("POST", "/library/metadata/x/theme", Value::Null).0, 404);
    l.app.db.lock().unwrap().settings.theme_from_intros = true;
    let (s, v) = l.admin("POST", "/api/maintenance/themes", Value::Null);
    assert_eq!((s, &v["started"], &v["shows"]), (200, &json!(false), &json!(0)), "no show has an intro: {v}");
    let (s, v) = l.admin("POST", "/library/metadata/10/theme", Value::Null);
    assert_eq!(s, 400, "a movie: {v}");
    // The dashboard: stopping needs whom and what.
    assert_eq!(l.admin("POST", "/api/dashboard/stop", json!({"user": 2})).0, 400);
    let (s, v) = l.admin("POST", "/api/dashboard/stop", json!({"user": 2, "item": 10, "message": "Schlafenszeit"}));
    assert_eq!((s, &v["stopped"]), (200, &json!(0)));
    assert_eq!(l.admin("GET", "/api/dashboard/stats?range=realtime", Value::Null).0, 200);
    assert_eq!(l.admin("GET", "/api/dashboard/history?days=7", Value::Null).0, 200);
    // The statistics: anyone their own.
    assert_eq!(l.kid("GET", "/api/stats/plays?days=30&user=1", Value::Null).0, 200);
    assert_eq!(l.admin("GET", "/api/stats/plays?user=2", Value::Null).0, 200);
}

// ---- pre-roll, chapters and lyrics

#[test]
fn a_pre_roll_video_at_random_from_those_that_exist() {
    let l = library("extras-preroll");
    let media = media(&l);
    for n in ["a.mp4", "b.mp4"] { std::fs::write(media.join(n), "v").unwrap(); }
    {
        let mut db = l.app.db.lock().unwrap();
        db.settings.preroll_paths = format!("{};{};{}", media.join("a.mp4").display(), media.join("gone.mp4").display(), media.join("b.mp4").display());
        db.settings.preroll_mode = "random".into();
    }
    let (s, v) = l.kid("GET", "/api/preroll", Value::Null);
    assert_eq!((s, &v["count"], v["urls"].as_array().map(|u| u.len())), (200, &json!(2), Some(1)), "{v}");
    let url = v["url"].as_str().unwrap();
    assert!((url.starts_with("/api/preroll/0/file?ticket=") || url.starts_with("/api/preroll/1/file?ticket=")) && !url.contains(&l.kid), "{url}");
}

#[test]
fn a_split_movies_chapters_count_on_over_its_parts() {
    let l = library("extras-chapters");
    let media = media(&l);
    let meta = l.root.join("chapters.txt");
    std::fs::write(&meta, ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Anfang\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=4000\ntitle=Ende\n").unwrap();
    let f = media.join("part.mkv");
    let made = std::process::Command::new("ffmpeg").args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=5:duration=4", "-i"]).arg(&meta)
        .args(["-map_metadata", "1", "-c:v", "libx264", "-preset", "ultrafast"]).arg(&f).status().is_ok_and(|s| s.success());
    if !made { return; } // no ffmpeg here
    set_file(&l, 12, &f, "matroska", 4000);
    l.app.db.lock().unwrap().items.get_mut(&12).unwrap().parts = vec![db::MediaFile { path: f.to_string_lossy().to_string(), container: "matroska".into(), duration_ms: 4000, ..Default::default() }];
    // The media info has both files, the path only for the admin.
    let (s, v) = l.kid("GET", "/library/metadata/12/mediainfo", Value::Null);
    assert!(s == 200 && v["size"] == 2 && v["files"][1]["part"] == 1 && v["files"][0]["name"].is_string() && v["files"][0].get("file").is_none(), "{v}");
    let (s, v) = l.kid("GET", "/library/metadata/12/chapters", Value::Null);
    assert_eq!(s, 200, "{v}");
    let got: Vec<(u64, u64, String)> = v["MediaContainer"]["Chapter"].as_array().unwrap().iter()
        .map(|c| (c["start"].as_u64().unwrap(), c["end"].as_u64().unwrap(), c["title"].as_str().unwrap().to_string())).collect();
    assert_eq!(got, [(0, 2000, "Anfang".to_string()), (2000, 4000, "Ende".into()), (4000, 6000, "Anfang".into()), (6000, 8000, "Ende".into())]);
    assert_eq!(v["MediaContainer"]["Chapter"][2]["thumb"], "/library/parts/12/frame?exact=1&t=5", "a picture a little after its start");
    assert_eq!(l.kid("GET", "/library/metadata/30/chapters", Value::Null).0, 400, "a show has no file");
}

#[test]
fn a_songs_lyrics_from_the_file_next_to_it() {
    let l = library("extras-lyrics");
    let media = media(&l);
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, kind) in [(40u64, "album"), (41, "track"), (42, "track")] {
            let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": format!("Lied {id}"), "added_at": 0, "updated_at": 0})).unwrap();
            if kind == "track" { i.parent_id = Some(40); }
            db.items.insert(id, i);
        }
    }
    for (id, name) in [(41u64, "song.mp3"), (42, "quiet.mp3")] {
        std::fs::write(media.join(name), "not really music").unwrap();
        set_file(&l, id, &media.join(name), "mp3", 3000);
    }
    std::fs::write(media.join("song.lrc"), "[00:01.00]Hallo\n[00:02.50]Welt\n").unwrap();
    let (s, v) = l.kid("GET", "/library/metadata/41/lyrics", Value::Null);
    assert_eq!((s, &v["synced"], &v["lines"]), (200, &json!(true), &json!([{"t": 1000, "text": "Hallo"}, {"t": 2500, "text": "Welt"}])), "{v}");
    assert_eq!(l.kid("GET", "/library/metadata/42/lyrics", Value::Null).0, 404, "no words anywhere");
    let media_file = media.join("Heat.mp4");
    std::fs::write(&media_file, "v").unwrap();
    set_file(&l, 10, &media_file, "mp4", 3000);
    let (s, v) = l.kid("GET", "/library/metadata/10/lyrics", Value::Null);
    assert_eq!((s, &v["error"]), (404, &json!("Only songs have lyrics")));
}

#[test]
fn a_playback_event_tells_plugins_the_title_how_far_and_who_by_name() {
    let l = library("fire-playback");
    let dir = l.app.plugins.lock().unwrap().dir.join("watcher");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.json"), json!({"id": "watcher", "name": "Watcher", "hooks": ["playback.started"], "command": crate::admin::plugins::tests::stand_in_command()}).to_string()).unwrap();
    l.app.plugins.lock().unwrap().reload();
    {
        let mut db = l.app.db.lock().unwrap();
        db.plugins.entry("watcher".into()).or_default().enabled = true;
        db.users[1].full_name = "Lena".into();
        db.items.get_mut(&10).unwrap().duration_ms = 6_000_000;
    }
    // Nobody listens to another event: nothing runs.
    l.app.fire_now("playback.stopped", json!({"id": 10}));
    assert!(!dir.join("last_playback.json").exists());
    l.app.fire_now("playback.started", json!({"id": 10, "time": 600_000, "user": "kid"}));
    let got: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("last_playback.json")).unwrap()).unwrap();
    let d = &got["data"];
    assert_eq!((&d["item"]["title"], &d["item"]["year"], &d["progress"], &d["user_name"]), (&json!("Heat"), &json!(1995), &json!(10.0), &json!("Lena")), "{d}");
    let log = l.app.plugins.lock().unwrap().log.back().cloned().unwrap();
    assert_eq!((&log["plugin"], &log["event"], &log["ok"]), (&json!("watcher"), &json!("playback.started"), &json!(true)));
}
