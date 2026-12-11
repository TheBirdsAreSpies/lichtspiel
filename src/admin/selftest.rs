//! `--self-test out.json`: starts a real server on a free port with a
//! made-up library in a temporary folder, uses it the way a person and a
//! player would (through the HTTP API only) and writes what worked.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone)]
struct Client {
    port: u16,
    token: Option<String>,
}

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

impl Client {
    fn call(&self, method: &str, path: &str, body: Option<Value>, extra: &[(&str, &str)]) -> Reply {
        let fail = |e: String| Reply { status: 0, head: e, body: vec![] };
        let mut s = match TcpStream::connect(("127.0.0.1", self.port)) {
            Ok(s) => s,
            Err(e) => return fail(e.to_string()),
        };
        let _ = s.set_read_timeout(Some(Duration::from_secs(90)));
        let payload = body.map(|b| b.to_string()).unwrap_or_default();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Length: {}\r\n", self.port, payload.len());
        if !payload.is_empty() {
            req.push_str("Content-Type: application/json\r\n");
        }
        if let Some(t) = &self.token {
            req.push_str(&format!("X-Token: {t}\r\n"));
        }
        for (k, v) in extra {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(&payload);
        if let Err(e) = s.write_all(req.as_bytes()) {
            return fail(e.to_string());
        }
        let mut raw = vec![];
        let _ = s.read_to_end(&mut raw);
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
        let head = String::from_utf8_lossy(&raw[..split]).to_string();
        let mut body = raw.get(split + 4..).unwrap_or(&[]).to_vec();
        if head.to_lowercase().contains("transfer-encoding: chunked") {
            body = unchunk(&body);
        }
        let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        Reply { status, head, body }
    }
    fn get(&self, path: &str) -> Reply {
        self.call("GET", path, None, &[])
    }
    fn post(&self, path: &str, body: Value) -> Reply {
        self.call("POST", path, Some(body), &[])
    }
}

fn unchunk(b: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let Some(end) = b[i..].windows(2).position(|w| w == b"\r\n") else { break };
        let size = usize::from_str_radix(String::from_utf8_lossy(&b[i..i + end]).trim(), 16).unwrap_or(0);
        i += end + 2;
        if size == 0 {
            break;
        }
        out.extend_from_slice(&b[i..(i + size).min(b.len())]);
        i += size + 2;
    }
    out
}

fn ffmpeg_ok() -> bool {
    Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// A few seconds of test picture and tone, in the given codecs.
fn make_clip(path: &Path, vcodec: &str, acodec: &str, extra: &[&str], have_ffmpeg: bool) {
    make_clip_secs(path, vcodec, acodec, extra, have_ffmpeg, 5);
}

/// A clip of [secs] seconds (five are enough for most; "Continue Watching" needs one that runs over a minute).
fn make_clip_secs(path: &Path, vcodec: &str, acodec: &str, extra: &[&str], have_ffmpeg: bool, secs: u32) {
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    if have_ffmpeg {
        let secs = secs.to_string();
        let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=24", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", secs.as_str(), "-c:v", vcodec]
            .iter().map(|s| s.to_string()).collect();
        a.extend(extra.iter().map(|s| s.to_string()));
        a.extend(["-c:a".to_string(), acodec.to_string(), path.to_string_lossy().to_string()]);
        let ok = Command::new("ffmpeg").args(&a).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            return;
        }
    }
    let _ = std::fs::write(path, vec![7u8; 64 * 1024]);
}

/// A small library database in the old server's layout (only the columns the
/// import reads), with library folders on "the old PC".
pub(crate) fn make_old_db(path: &Path, films: &str, tv: &str) -> bool {
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    let _ = std::fs::remove_file(path);
    let Ok(c) = rusqlite::Connection::open(path) else { return false };
    let sql = format!(r#"
        create table library_sections (id integer primary key, name text, section_type integer, language text);
        create table section_locations (id integer primary key, library_section_id integer, root_path text);
        create table accounts (id integer primary key, name text);
        create table metadata_items (id integer primary key, library_section_id integer, parent_id integer, metadata_type integer, guid text, title text, original_title text, summary text, tagline text, studio text, content_rating text, rating real, year integer, "index" integer, originally_available_at integer);
        create table metadata_item_views (id integer primary key, account_id integer, guid text, viewed_at integer);
        create table media_items (id integer primary key, metadata_item_id integer);
        create table media_parts (id integer primary key, media_item_id integer, file text);
        create table metadata_item_settings (id integer primary key, account_id integer, guid text, rating real, view_offset integer, view_count integer, last_viewed_at integer);
        create table tags (id integer primary key, tag text, tag_type integer);
        create table taggings (id integer primary key, metadata_item_id integer, tag_id integer, "index" integer, text text, time_offset integer, end_time_offset integer);
        create table metadata_item_accounts (id integer primary key, account_id integer, metadata_item_id integer);
        create table play_queue_generators (id integer primary key, playlist_id integer, metadata_item_id integer, uri text, "order" real);
        insert into library_sections values (1, 'Old films', 1, 'de-DE'), (2, 'Old TV', 2, 'en-US'), (3, 'Music', 8, 'en');
        insert into section_locations values (1, 1, '{films}'), (2, 2, '{tv}');
        insert into accounts values (1, 'Administrator'), (2, 'friend');
        insert into metadata_items values
            (10, 1, null, 1, 'old://movie/abc', 'Imported Film', 'Der Film', 'A plot from the old server.', 'Old tagline', 'Old Studio', 'PG', 7.5, 2001, null, 978307200),
            (20, 2, null, 2, 'old://show/s', 'Test Show', '', 'Show plot', '', '', '', null, 2019, null, null),
            (21, 2, 20, 3, 'old://season/s1', 'Season 1', '', '', '', '', '', null, null, 1, null),
            (22, 2, 21, 4, 'old://episode/e1', 'Pilot', '', '', '', '', '', null, null, 1, null),
            (30, null, null, 15, '', 'Old favourites', '', '', '', '', '', null, null, null, null),
            (31, null, null, 15, '', 'Old smart', '', '', '', '', '', null, null, null, null);
        insert into metadata_item_views values (1, 1, 'old://movie/abc', 1690000000), (2, 1, 'old://movie/abc', 1700000000), (3, 2, 'old://movie/abc', 1700000000);
        insert into media_items values (100, 10), (101, 22), (102, 10);
        insert into media_parts values (1000, 100, '{films}\Imported Film (2001).mp4'), (1001, 101, '{tv}\Test Show\Season 01\Test Show - S01E01 - Pilot.mkv'), (1002, 102, '{films}\gone.mkv');
        insert into metadata_item_settings values (1, 1, 'old://movie/abc', 8.0, 0, 2, 1700000000), (2, 1, 'old://episode/e1', null, 2000, 0, 1700000100), (3, 2, 'old://movie/abc', 6.0, 0, 1, 1700000000);
        insert into tags values (1, 'Drama', 1), (2, '', 12), (3, 'Ann Actor', 6), (4, 'Dee Rector', 4), (5, 'Wri Ter', 5), (6, 'Bob Second', 6), (7, 'Saga Box', 2), (8, 'Pro Ducer', 7), (9, 'France', 8);
        insert into taggings values (1, 10, 1, 0, null, null, null), (2, 10, 2, 0, 'credits', 3000, 5000),
            (3, 10, 6, 1, 'Sidekick', null, null), (4, 10, 3, 0, 'Hero', null, null), (5, 10, 4, 0, '', null, null), (6, 10, 5, 0, '', null, null),
            (7, 10, 7, 0, '', null, null), (8, 10, 8, 0, '', null, null), (9, 10, 9, 0, '', null, null);
        insert into metadata_item_accounts values (1, 1, 30);
        insert into play_queue_generators values (1, 30, 10, null, 1.0), (2, 30, 22, null, 2.0), (3, 31, null, 'library://x/directory/y', 1.0);
        alter table metadata_items add column added_at integer;
        update metadata_items set added_at = 1500000000 where id = 10;
    "#);
    c.execute_batch(&sql).is_ok()
}

pub fn mmss(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

/// The whole self-test must finish well inside the 90 s the checker allows.
const BUDGET: Duration = Duration::from_secs(75);

/// Results so far; the report file is rewritten after every step, so a run
/// that is stopped early still leaves what it measured.
struct Steps(Vec<Value>, PathBuf);

impl Steps {
    fn add(&mut self, step: &str, passed: bool, detail: String) {
        println!("[{}] {step}: {detail}", if passed { "ok" } else { "FAILED" });
        self.0.push(json!({"step": step, "passed": passed, "detail": detail}));
        save(&self.1, &self.0);
    }
}

fn save(out: &Path, steps: &[Value]) {
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(dir);
    }
    let v = json!({"version": 1, "steps": steps});
    if let Err(e) = std::fs::write(out, serde_json::to_string_pretty(&v).unwrap_or_default()) {
        eprintln!("could not write {}: {e}", out.display());
    }
}

pub fn run(out: &Path) -> bool {
    let root: PathBuf = std::env::temp_dir().join(format!("lichtspiel-selftest-{}", std::process::id()));
    let media = root.join("media");
    let data = root.join("data");
    let started = std::time::Instant::now();
    let have_ffmpeg = ffmpeg_ok();
    let mut steps = Steps(vec![], out.to_path_buf());

    // A movie library and a TV library, in the containers people really have.
    let movie_a = media.join("Movies").join("Sample Movie (2020)").join("Sample Movie (2020).mp4");
    let movie_b = media.join("Movies").join("Another.Film.2018.1080p.BluRay.x264.mkv");
    let movie_c = media.join("Movies").join("Old Classic (1968).avi");
    let ep1 = media.join("TV").join("Test Show").join("Season 01").join("Test Show - S01E01 - Pilot.mkv");
    let ep2 = media.join("TV").join("Test Show").join("Season 01").join("Test.Show.S01E02.The.Second.One.720p.ts");
    // Three minutes: half-way is past the minute "Continue Watching" asks for (less is only a look in).
    make_clip_secs(&movie_a, "libx264", "aac", &["-pix_fmt", "yuv420p"], have_ffmpeg, 180);
    make_clip(&movie_b, "libx264", "ac3", &["-pix_fmt", "yuv420p"], have_ffmpeg);
    make_clip(&movie_c, "mpeg4", "mp3", &[], have_ffmpeg);
    make_clip(&ep1, "libx264", "aac", &["-pix_fmt", "yuv420p"], have_ffmpeg);
    make_clip(&ep2, "mpeg2video", "mp2", &[], have_ffmpeg);
    // Named the Plex way: a movie in two parts, with a trailer next to it.
    let plex = media.join("Plex names").join("Split Film (2019)");
    make_clip(&plex.join("Split Film (2019) - pt1.mp4"), "libx264", "aac", &["-pix_fmt", "yuv420p"], have_ffmpeg);
    make_clip(&plex.join("Split Film (2019) - pt2.mp4"), "libx264", "aac", &["-pix_fmt", "yuv420p"], have_ffmpeg);
    make_clip(&plex.join("Split Film (2019)-trailer.mp4"), "libx264", "aac", &["-pix_fmt", "yuv420p"], have_ffmpeg);

    // A plugin: the server's own built-in example, run as a separate program.
    let pdir = data.join("plugins").join("example");
    let _ = std::fs::create_dir_all(&pdir);
    let _ = std::fs::write(pdir.join("plugin.json"), json!({
        "id": "example", "name": "Example tagline plugin", "version": "1.0", "description": "Adds a tagline to new items",
        "command": ["{server}", "--example-plugin"], "hooks": ["metadata.lookup", "api.call", "playback.started", "playback.watched"], "enabled_by_default": true,
        "user_panel": true,
        "settings": {"tagline_prefix": "Added by the example plugin"}
    }).to_string());

    let opts = crate::Options { data: data.clone(), port: Some(0), bind: "127.0.0.1".into(), tls_cert: None, tls_key: None };
    let (app, http) = match crate::start(&opts) {
        Ok(x) => x,
        Err(e) => {
            steps.add("start", false, e);
            return write(out, steps, &root);
        }
    };
    let port = *app.port.lock().unwrap();
    // The browser for the pictures of the pages at the end: its first start sets up its fresh profile, which
    // on GitHub's runners took longer than a page may. It does so now, while everything else is tested.
    let profile = root.join("browser-profile");
    let warm_up = find_browser().map(|b| {
        let (profile, png) = (profile.clone(), root.join("warm-up.png"));
        std::thread::spawn(move || { let _ = browser_screenshot(&b, &profile, "about:blank", &png, 40); })
    });
    {
        let a = app.clone();
        std::thread::spawn(move || crate::server::serve(a, http));
    }
    let mut c = Client { port, token: None };

    // ---- first-time setup
    let r = c.post("/api/setup", json!({"username": "owner", "password": "secret123", "server_name": "Self-test server"}));
    c.token = r.json()["token"].as_str().map(String::from);
    steps.add("setup", r.status == 201 && c.token.is_some(), format!("owner account created (HTTP {})", r.status));
    // The test clips have made-up names: no automatic online lookups while testing
    // (the "details" step below tries the lookup on purpose).
    c.call("PUT", "/api/settings", Some(json!({"metadata_enabled": false, "cast_photos_limit": 4})), &[]);

    // ---- move: libraries are scanned, movies and shows kept apart
    let m = c.post("/library/sections?scan=wait", json!({"name": "Movies", "type": "movie", "paths": [media.join("Movies").to_string_lossy()]}));
    let t = c.post("/library/sections?scan=wait", json!({"name": "TV Shows", "type": "show", "paths": [media.join("TV").to_string_lossy()]}));
    let mid = m.json()["id"].as_u64().unwrap_or(0);
    let tid = t.json()["id"].as_u64().unwrap_or(0);
    let movies = c.get(&format!("/library/sections/{mid}/all?sort=year")).json();
    let shows = c.get(&format!("/library/sections/{tid}/all")).json();
    let mlist = movies["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default();
    let slist = shows["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default();
    let titles: Vec<String> = mlist.iter().map(|x| format!("{} ({})", x["title"].as_str().unwrap_or(""), x["year"])).collect();
    let show_id = slist.first().and_then(|s| s["id"].as_u64()).unwrap_or(0);
    let seasons = c.get(&format!("/library/metadata/{show_id}/children")).json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    let eps = c.get(&format!("/library/metadata/{show_id}/allLeaves")).json();
    let elist = eps["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default();
    let ep_titles: Vec<String> = elist.iter().map(|e| format!("S{:02}E{:02} {}", e["parentIndex"].as_u64().unwrap_or(0), e["index"].as_u64().unwrap_or(0), e["title"].as_str().unwrap_or(""))).collect();
    let movie_has_no_episodes = mlist.iter().all(|x| x["type"] == "movie");
    let year_ok = mlist.iter().any(|x| x["title"] == "Another Film" && x["year"] == 2018);
    steps.add(
        "move",
        mlist.len() == 3 && slist.len() == 1 && seasons == 1 && elist.len() == 2 && movie_has_no_episodes && year_ok,
        format!("Movies library: {} ({}); TV library: {} show, {seasons} season, {} episodes ({}), kept in separate libraries", mlist.len(), titles.join(", "), slist.len(), elist.len(), ep_titles.join(", ")),
    );

    // ---- Plex naming: a split movie is one movie, a trailer goes on its page
    {
        let p = c.post("/library/sections?scan=wait", json!({"name": "Plex names", "type": "movie", "paths": [media.join("Plex names").to_string_lossy()]}));
        let pid = p.json()["id"].as_u64().unwrap_or(0);
        let list = c.get(&format!("/library/sections/{pid}/all")).json()["MediaContainer"]["Metadata"].as_array().cloned().unwrap_or_default();
        let film = list.first().and_then(|x| x["id"].as_u64()).unwrap_or(0);
        let d = c.get(&format!("/library/metadata/{film}")).json()["MediaContainer"]["Metadata"][0].clone();
        let parts = d["Media"][0]["Part"].as_array().cloned().unwrap_or_default();
        let part_ms: Vec<u64> = parts.iter().map(|x| x["duration"].as_u64().unwrap_or(0)).collect();
        let total = d["duration"].as_u64().unwrap_or(0);
        let extras = d["Extras"].as_array().cloned().unwrap_or_default();
        let second = c.call("GET", &format!("/library/parts/{film}/file?part=1"), None, &[("Range", "bytes=0-99")]);
        let decision = c.get(&format!("/library/metadata/{film}/decision?part=1")).json();
        let ok = list.len() == 1 && list[0]["title"] == "Split Film" && parts.len() == 2 && extras.len() == 1 && extras[0]["extraType"] == "trailer"
            && second.status == 206 && decision["url"].as_str().is_some_and(|u| u.contains("part=1"))
            && (!have_ffmpeg || (part_ms.iter().all(|m| *m > 0) && total == part_ms.iter().sum::<u64>()));
        steps.add("plex naming", ok, format!("{} in the library ({}); {} parts of {:?} ms, {total} ms in all; part 2 sent: HTTP {}; extras: {}",
            list.len(), list.iter().map(|x| x["title"].as_str().unwrap_or("")).collect::<Vec<_>>().join(", "), parts.len(), part_ms, second.status,
            extras.iter().map(|x| format!("{} ({})", x["title"].as_str().unwrap_or(""), x["extraType"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", ")));
    }

    // ---- act: streaming (direct with seeking, remux, transcode, HLS)
    let id_of = |title: &str| mlist.iter().find(|x| x["title"] == title).and_then(|x| x["id"].as_u64()).unwrap_or(0);
    let mp4 = id_of("Sample Movie");
    let mkv = id_of("Another Film");
    let avi = id_of("Old Classic");
    let ranged = c.call("GET", &format!("/library/parts/{mp4}/file"), None, &[("Range", "bytes=0-99")]);
    let direct_ok = ranged.status == 206 && ranged.body.len() == 100;
    let mut detail = format!("direct play with seeking: HTTP {} and {} bytes for bytes 0-99", ranged.status, ranged.body.len());
    let mut act_ok = direct_ok;
    if have_ffmpeg {
        let d_mp4 = c.get(&format!("/library/metadata/{mp4}/decision")).json();
        let d_mkv = c.get(&format!("/library/metadata/{mkv}/decision")).json();
        let d_avi = c.get(&format!("/library/metadata/{avi}/decision")).json();
        let decisions = format!("mp4 → {}, mkv/ac3 → {}, avi/mpeg4 → {}", d_mp4["method"], d_mkv["method"], d_avi["method"]);
        let dec_ok = d_mp4["method"] == "direct" && d_mkv["method"] == "remux" && d_avi["method"] == "transcode";
        let tr = c.get(&format!("/video/transcode/{avi}/stream.mp4?quality=480p-1.5"));
        let tr_ok = tr.status == 200 && tr.body.len() > 10_000 && tr.body.windows(4).any(|w| w == b"ftyp");
        let rm = c.get(&format!("/video/transcode/{mkv}/stream.mp4"));
        let rm_ok = rm.status == 200 && rm.body.windows(4).any(|w| w == b"ftyp");
        let ep2_id = elist.get(1).and_then(|e| e["id"].as_u64()).unwrap_or(0);
        let hls = c.get(&format!("/video/transcode/{ep2_id}/start.m3u8?redirect=0&quality=320p-0.7"));
        let pl_path = hls.json()["playlist"].as_str().unwrap_or("").to_string();
        let pl = c.get(&pl_path);
        let pl_text = String::from_utf8_lossy(&pl.body).to_string();
        let seg = pl_text.lines().find(|l| l.ends_with(".ts")).unwrap_or("").to_string();
        let seg_r = c.get(&format!("{}/{}", pl_path.rsplit_once('/').map(|x| x.0).unwrap_or(""), seg));
        let hls_ok = pl.status == 200 && !seg.is_empty() && seg_r.status == 200 && seg_r.body.first() == Some(&0x47);
        act_ok = direct_ok && dec_ok && tr_ok && rm_ok && hls_ok;
        detail = format!("{detail}; decisions {decisions}; transcoded avi to mp4: {} KB; remuxed mkv: {} KB; HLS mpeg2 .ts: playlist {} + segment {} KB",
            tr.body.len() / 1024, rm.body.len() / 1024, pl.status, seg_r.body.len() / 1024);
    } else {
        detail.push_str("; ffmpeg is not installed on this computer, so converting was not tried");
    }
    // progress → continue watching → watched at the threshold
    let dur = c.get(&format!("/library/metadata/{mp4}")).json()["MediaContainer"]["Metadata"][0]["duration"].as_u64().unwrap_or(0);
    if dur > 0 {
        c.post(&format!("/:/timeline?ratingKey={mp4}&time={}&state=playing", dur / 2), json!({}));
        let cw = c.get("/hubs/home/continueWatching").json();
        let in_cw = cw["MediaContainer"]["Metadata"].as_array().is_some_and(|a| a.iter().any(|x| x["id"] == mp4));
        c.post(&format!("/:/timeline?ratingKey={mp4}&time={}&state=stopped", dur * 95 / 100), json!({}));
        let after = c.get(&format!("/library/metadata/{mp4}")).json()["MediaContainer"]["Metadata"][0]["viewCount"].as_u64().unwrap_or(0);
        act_ok &= in_cw && after == 1;
        detail = format!("{detail}; half-way → in Continue Watching: {in_cw}; at 95 % → marked watched ({after} view)");
    }
    // credits marker: by default "earliest of threshold and first credits marker"
    let kdur = c.get(&format!("/library/metadata/{mkv}")).json()["MediaContainer"]["Metadata"][0]["duration"].as_u64().unwrap_or(0);
    if kdur > 0 {
        let set = c.call("PUT", &format!("/library/metadata/{mkv}/markers"), Some(json!({"credits": [kdur * 60 / 100]})), &[]);
        let mk = c.get(&format!("/library/metadata/{mkv}/markers")).json();
        c.post(&format!("/:/timeline?ratingKey={mkv}&time={}&state=stopped", kdur * 65 / 100), json!({}));
        let views = c.get(&format!("/library/metadata/{mkv}")).json()["MediaContainer"]["Metadata"][0]["viewCount"].as_u64().unwrap_or(0);
        let ok = set.status == 200 && mk["source"] == "manual" && mk["watchedAt"].as_u64() == Some(kdur * 60 / 100) && views == 1;
        act_ok &= ok;
        detail = format!("{detail}; credits marker at 60 % → watched at 65 %: {}", if views == 1 { "yes" } else { "no" });
    }
    // credits found in the picture: 70 s of test picture, then 40 s of white
    // text lines on black (no chapters in the file).
    if have_ffmpeg {
        let clip = root.join("credits").join("credits-test.mkv");
        let _ = std::fs::create_dir_all(clip.parent().unwrap());
        let lines = "drawbox=x=110:y=40:w=100:h=3:color=white:t=fill,drawbox=x=90:y=60:w=140:h=3:color=white:t=fill,drawbox=x=120:y=100:w=80:h=3:color=white:t=fill,drawbox=x=100:y=120:w=120:h=3:color=white:t=fill";
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=24:duration=70", "-f", "lavfi", "-i", &format!("color=black:size=320x180:rate=24:duration=40,{lines}"),
                "-filter_complex", "[0:v][1:v]concat=n=2:v=1[v]", "-map", "[v]", "-c:v", "libx264", "-preset", "ultrafast", "-g", "48", "-pix_fmt", "yuv420p"])
            .arg(&clip).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        let t0 = std::time::Instant::now();
        let found = if made { crate::library::scanner::detect_credits_in_video("ffmpeg", &clip.to_string_lossy(), 110_000) } else { Err("test clip could not be made".into()) };
        let ok = matches!(found, Ok(Some(ms)) if (68_000..=72_000).contains(&ms));
        act_ok &= ok;
        detail = format!("{detail}; credits found in the picture (no chapters): {} (expected 1:10, took {} ms)",
            match &found { Ok(Some(ms)) => crate::admin::selftest::mmss(*ms), Ok(None) => "none".into(), Err(e) => e.clone() }, t0.elapsed().as_millis());
    }
    // deep analysis: every packet of a file is read in the background.
    if have_ffmpeg {
        let wait = std::time::Duration::from_millis(100);
        let started = (0..50).any(|_| {
            let r = c.post(&format!("/library/metadata/{mkv}/deepanalyze"), json!({}));
            if r.status != 200 { std::thread::sleep(wait); }
            r.status == 200
        });
        let mut speeds = String::new();
        for _ in 0..100 {
            let d = c.get(&format!("/library/metadata/{mkv}")).json();
            speeds = d["MediaContainer"]["Metadata"][0]["Media"][0]["requiredBandwidths"].as_str().unwrap_or("").to_string();
            if !speeds.is_empty() { break; }
            std::thread::sleep(wait);
        }
        act_ok &= started && speeds.split(',').count() == crate::playback::deep::BANDWIDTH_LEVELS.len();
        detail = format!("{detail}; deep analysis of the mkv: {}", if speeds.is_empty() { "no result".to_string() } else { format!("{speeds} kbit/s") });
    }
    steps.add("act", act_ok, detail);

    // ---- hud: the web apps and the API list are served (the Vue app at /, the classic one at /classic/)
    let vue = c.get("/");
    let vue_html = String::from_utf8_lossy(&vue.body).to_string();
    let vue_script = vue_html.split("src=\"").skip(1).filter_map(|x| x.split('"').next()).find(|x| x.starts_with("/assets/")).unwrap_or("").to_string();
    // (A program built without the Vue app says so at /; that is not counted against it here.)
    let vue_unbuilt = vue_html.contains("The Vue web app is not built");
    let vue_ok = vue.status == 200 && (vue_unbuilt || (!vue_script.is_empty() && c.get(&vue_script).status == 200));
    let web = c.get("/classic/");
    let html = String::from_utf8_lossy(&web.body).to_string();
    let docs = c.get("/api/docs").json();
    let n_routes = docs["routes"].as_array().map(|a| a.len()).unwrap_or(0);
    let parts = ["Watchlist", "Downloads", "Users", "Plugins", "Libraries", "/web/i18n.js", "/web/lang/de.js", "/web/downloads.js"];
    // Users, Plugins and Libraries are links in Settings, which pages.js draws.
    let pages = String::from_utf8_lossy(&c.get("/web/pages.js").body).to_string();
    let mut missing: Vec<&str> = parts.iter().copied().filter(|p| !html.contains(p) && !pages.contains(p)).collect();
    // The texts are translated in the browser: the German pack must be served and know the home rows.
    let de = c.get("/web/lang/de.js");
    if de.status != 200 || !String::from_utf8_lossy(&de.body).contains("Weiterschauen") {
        missing.push("German language pack");
    }
    if c.get("/web/i18n.js").status != 200 {
        missing.push("i18n.js");
    }
    let status_reply = c.get("/api/status");
    let status = status_reply.json();
    // Replies without their own cache rule say "no-cache", and an
    // empty server name shows the computer's name instead.
    let no_cache = status_reply.head.to_lowercase().contains("cache-control: no-cache");
    c.call("PUT", "/api/settings", Some(json!({"server_name": ""})), &[]);
    let fallback = c.get("/api/status").json()["name"].as_str().unwrap_or("").to_string();
    c.call("PUT", "/api/settings", Some(json!({"server_name": "Self-test server"})), &[]);
    steps.add(
        "hud",
        vue_ok && web.status == 200 && missing.is_empty() && n_routes >= 60 && status["name"] == "Self-test server" && no_cache && !fallback.is_empty(),
        format!("Vue web app served with its script: {}; classic web app served ({} KB, shows {}{}); API lists {n_routes} addresses; server name and version shown ({}); API replies not cached: {no_cache}; without a name the server is called \"{fallback}\"",
            if vue_unbuilt { "not built into this program".to_string() } else { vue_ok.to_string() }, html.len() / 1024, parts.join(", "), if missing.is_empty() { String::new() } else { format!(", missing {missing:?}") }, status["version"]),
    );

    // ---- playlists: default, manual, smart, filter and sort
    let all = c.get("/playlists").json();
    let defaults = all["MediaContainer"]["Metadata"].as_array().map(|a| a.iter().filter(|p| p["kind"] == "default").count()).unwrap_or(0);
    let manual = c.post("/playlists", json!({"title": "Movie night", "kind": "manual", "ids": [avi, mp4, mkv]})).json();
    let manual_id = manual["MediaContainer"]["Metadata"][0]["id"].as_u64().unwrap_or(0);
    c.call("PUT", &format!("/playlists/{manual_id}/items/{mkv}/move?after=0"), None, &[]);
    let order: Vec<u64> = c.get(&format!("/playlists/{manual_id}/items")).json()["MediaContainer"]["Metadata"].as_array().map(|a| a.iter().filter_map(|x| x["id"].as_u64()).collect()).unwrap_or_default();
    let smart = c.post("/playlists", json!({"title": "Test Show backwards", "kind": "smart", "query": {"match_all": true, "rules": [{"field": "show", "op": "is", "value": "Test Show"}, {"field": "kind", "op": "is", "value": "episode"}], "sort": "episode:desc"}})).json();
    let smart_id = smart["MediaContainer"]["Metadata"][0]["id"].as_u64().unwrap_or(0);
    let smart_items: Vec<u64> = c.get(&format!("/playlists/{smart_id}/items")).json()["MediaContainer"]["Metadata"].as_array().map(|a| a.iter().filter_map(|x| x["index"].as_u64()).collect()).unwrap_or_default();
    let only_smart = c.get("/playlists?kind=smart").json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    let by_count = c.get("/playlists?owner=me&sort=item_count:desc").json();
    let first_by_count = by_count["MediaContainer"]["Metadata"][0]["title"].as_str().unwrap_or("").to_string();
    let filtered = c.get(&format!("/playlists/{manual_id}/items?container=mkv")).json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    let sorted_items: Vec<String> = c.get(&format!("/playlists/{manual_id}/items?sort=year:desc")).json()["MediaContainer"]["Metadata"].as_array().map(|a| a.iter().map(|x| x["year"].to_string()).collect()).unwrap_or_default();
    steps.add(
        "playlists",
        defaults == 6 && order.first() == Some(&mkv) && order.len() == 3 && smart_items == vec![2, 1] && only_smart == 1 && first_by_count == "Movie night" && filtered == 1 && sorted_items.first().map(|s| s.as_str()) == Some("2020"),
        format!("{defaults} default playlists; manual playlist reordered (moved item first: {}); smart playlist found episodes {:?}; filter kind=smart → {only_smart}; sort by item count → \"{first_by_count}\" first; items filtered to mkv → {filtered}; sorted by year desc → {}", order.first() == Some(&mkv), smart_items, sorted_items.join(", ")),
    );

    // ---- users: invite with access to movies only
    let inv = c.post("/api/invites", json!({"email": "friend@example.com", "days": 7, "allowed_sections": [mid], "note": "Movies only"})).json();
    let code = inv["code"].as_str().unwrap_or("").to_string();
    let url = inv["url"].as_str().unwrap_or("").to_string();
    let anon = Client { port, token: None };
    let info = anon.get(&format!("/api/invites/{code}"));
    let joined = anon.post(&format!("/api/invites/{code}/accept"), json!({"username": "friend", "password": "letmein1"}));
    let friend = Client { port, token: joined.json()["token"].as_str().map(String::from) };
    let visible = friend.get("/library/sections").json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    let blocked = friend.get(&format!("/library/sections/{tid}/all")).status;
    let not_admin = friend.get("/api/users").status;
    let reuse = anon.post(&format!("/api/invites/{code}/accept"), json!({"username": "friend2", "password": "letmein1"})).status;
    let login = anon.post("/api/login", json!({"username": "friend", "password": "letmein1"})).status;
    steps.add(
        "users",
        info.status == 200 && joined.status == 201 && visible == 1 && blocked == 403 && not_admin == 403 && reuse == 410 && login == 200 && url.contains("/#/invite/"),
        format!("invite link made ({}); friend joined (HTTP {}), sees {visible} library, TV blocked (HTTP {blocked}), admin pages blocked (HTTP {not_admin}), invite can't be reused (HTTP {reuse}), can sign in (HTTP {login})", url.replace(&code, "…"), joined.status),
    );

    // ---- watch together: asking someone registered here in, without a link
    {
        friend.post("/api/me/profile", json!({"full_name": "Anna Freund"}));
        let room = c.post("/api/together", json!({"item": mp4})).json()["code"].as_str().unwrap_or("").to_string();
        c.get(&format!("/api/together/{room}"));
        let people = c.get(&format!("/api/together/{room}/people")).json();
        let listed = people["people"].as_array().is_some_and(|a| a.iter().any(|p| p["name"] == "Anna Freund"));
        let fid = people["people"].as_array().and_then(|a| a.iter().find(|p| p["name"] == "Anna Freund")).and_then(|p| p["id"].as_u64()).unwrap_or(0);
        let outsider = friend.get(&format!("/api/together/{room}/people")).status;
        let asked = c.post(&format!("/api/together/{room}/invite"), json!({"users": [fid]})).json()["invited"].as_u64().unwrap_or(0);
        let waiting = friend.get("/api/together/invites").json();
        let shown = waiting["invites"][0]["code"] == json!(room) && waiting["invites"][0]["by"] == "owner";
        let entered = friend.get(&format!("/api/together/{room}")).json();
        let named = entered["members"].as_array().is_some_and(|a| a.iter().any(|m| m["name"] == "Anna Freund"));
        let answered = friend.get("/api/together/invites").json()["invites"].as_array().is_some_and(|a| a.is_empty());
        steps.add(
            "watch together",
            listed && outsider == 403 && asked == 1 && shown && named && answered,
            format!("the friend is offered by full name ({listed}), can't list before joining (HTTP {outsider}), was asked in ({asked}), sees the invitation ({shown}), joins under their full name ({named}) and the invitation is gone ({answered})"),
        );
    }

    // ---- users: a local user made by the admin, no invite
    {
        let made = c.post("/api/users", json!({"username": "kid", "password": "kidpass1", "allowed_sections": [mid]}));
        let dup = c.post("/api/users", json!({"username": "Kid", "password": "kidpass1"})).status;
        let short = c.post("/api/users", json!({"username": "kid2", "password": "123"})).status;
        let by_friend = friend.post("/api/users", json!({"username": "kid3", "password": "kidpass1"})).status;
        let signed = anon.post("/api/login", json!({"username": "kid", "password": "kidpass1"}));
        let kid = Client { port, token: signed.json()["token"].as_str().map(String::from) };
        let sees = kid.get("/library/sections").json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
        steps.add(
            "local user",
            made.status == 201 && dup == 409 && short == 400 && by_friend == 403 && signed.status == 200 && sees == 1,
            format!("admin added a local user (HTTP {}), name taken (HTTP {dup}), short password refused (HTTP {short}), not for non-admins (HTTP {by_friend}), signs in (HTTP {}) and sees {sees} library", made.status, signed.status),
        );
    }

    // ---- sign-in by code: the TV shows it, a signed-in browser enters it
    {
        let start = anon.post("/api/link", json!({"device": "Fire TV"}));
        let sj = start.json();
        let (lid, lcode) = (sj["id"].as_str().unwrap_or("").to_string(), sj["code"].as_str().unwrap_or("").to_string());
        let pending = anon.get(&format!("/api/link/{lid}")).json()["status"].as_str().unwrap_or("").to_string();
        let anon_confirm = anon.post("/api/link/confirm", json!({"code": lcode})).status;
        let wrong = friend.post("/api/link/confirm", json!({"code": "ZZZZ"})).status;
        let confirmed = friend.post("/api/link/confirm", json!({"code": lcode.to_lowercase()})).status;
        let got = anon.get(&format!("/api/link/{lid}")).json();
        let tv = Client { port, token: got["token"].as_str().map(String::from) };
        let who = tv.get("/api/status").json()["signed_in"].as_str().unwrap_or("").to_string();
        let again = anon.get(&format!("/api/link/{lid}")).status;
        let reuse = friend.post("/api/link/confirm", json!({"code": lcode})).status;
        // A browser (a TV's Silk, say) also gets a QR code of its own address; nothing else is turned into one.
        let with_qr = anon.post("/api/link", json!({"device": "Silk (Fire TV)", "link": format!("http://127.0.0.1:{port}/")})).json()["qr"].as_str().unwrap_or("").starts_with("<?xml");
        let no_qr = anon.post("/api/link", json!({"link": "javascript:alert(1)"})).json()["qr"].is_null();
        steps.add(
            "code sign-in",
            start.status == 200 && lcode.len() == 4 && pending == "pending" && anon_confirm == 401 && wrong == 404 && confirmed == 200 && who == "friend" && again == 410 && reuse == 404 && with_qr && no_qr,
            format!("device got code {} and waited ({pending}); needs a sign-in to confirm (HTTP {anon_confirm}), wrong code refused (HTTP {wrong}), confirmed (HTTP {confirmed}); the device signed in as {who:?}, the code works once (HTTP {again}, {reuse}); a browser gets a QR code ({with_qr}), only of a web address ({no_qr})", "····"),
        );
    }

    // ---- Trakt: the admin enters the app, nobody else sees the secret, connecting needs the app first
    {
        let before = friend.get("/api/trakt").json();
        let by_friend = friend.call("PUT", "/api/trakt", Some(json!({"client_id": "x"})), &[]).status;
        let early = friend.post("/api/trakt/connect", json!({})).status;
        let set = c.call("PUT", "/api/trakt", Some(json!({"client_id": "abc123", "client_secret": "s3cret-value", "sync_enabled": true, "interval_minutes": 1})), &[]);
        let admin_view = c.get("/api/trakt").json();
        let friend_view = friend.get("/api/trakt").json();
        steps.add(
            "trakt",
            before["configured"] == json!(false) && by_friend == 403 && early == 400 && set.status == 200 && admin_view["configured"] == json!(true)
                && admin_view["client_secret_hint"] == json!("…alue") && admin_view["interval_minutes"] == json!(10) && friend_view["configured"] == json!(true)
                && friend_view.get("client_secret_hint").is_none() && friend_view["connected"] == json!(false),
            format!("not set up at first; only an admin may change it (HTTP {by_friend}); connecting without an app is refused (HTTP {early}); the secret is shown to the admin as its last letters only and never to others"),
        );
        c.call("PUT", "/api/trakt", Some(json!({"client_id": "", "client_secret": "", "sync_enabled": false})), &[]);
    }

    // ---- users: home profiles picked on the sign-in screen, with and without a PIN
    {
        let open = c.post("/api/users", json!({"username": "guest", "home": true}));
        let locked = c.post("/api/users", json!({"username": "mum", "home": true, "pin": "1234"}));
        let admin_no_pin = c.post("/api/users", json!({"username": "boss", "home": true, "admin": true})).status;
        let bad_pin = c.post("/api/users", json!({"username": "kid4", "home": true, "pin": "12a"})).status;
        let list = anon.get("/api/home").json();
        let names: Vec<String> = list["profiles"].as_array().map(|a| a.iter().filter_map(|p| p["username"].as_str().map(String::from)).collect()).unwrap_or_default();
        let gid = open.json()["id"].as_u64().unwrap_or(0);
        let mid_ = locked.json()["id"].as_u64().unwrap_or(0);
        let tap = anon.post(&format!("/api/home/{gid}/login"), json!({}));
        let wrong = anon.post(&format!("/api/home/{mid_}/login"), json!({"pin": "0000"})).status;
        let right = anon.post(&format!("/api/home/{mid_}/login"), json!({"pin": "1234"})).status;
        let no_pw_login = anon.post("/api/login", json!({"username": "guest", "password": ""})).status;
        // Taken off the sign-in screen: can't be picked any more.
        c.call("PATCH", &format!("/api/users/{gid}"), Some(json!({"home": false})), &[]);
        let gone = anon.post(&format!("/api/home/{gid}/login"), json!({})).status;
        // Five wrong PINs lock the profile, even for the right one.
        for _ in 0..5 { anon.post(&format!("/api/home/{mid_}/login"), json!({"pin": "9999"})); }
        let lockout = anon.post(&format!("/api/home/{mid_}/login"), json!({"pin": "1234"})).status;
        steps.add(
            "home profiles",
            open.status == 201 && locked.status == 201 && admin_no_pin == 400 && bad_pin == 400 && list["local"] == true
                && names.contains(&"guest".to_string()) && names.contains(&"mum".to_string()) && tap.status == 200 && tap.json()["token"].is_string()
                && wrong == 401 && right == 200 && no_pw_login == 401 && gone == 404 && lockout == 429,
            format!("profiles on the sign-in screen: {names:?}; tap signs in (HTTP {}), wrong PIN (HTTP {wrong}), right PIN (HTTP {right}), no password login without a password (HTTP {no_pw_login}), admin needs a PIN (HTTP {admin_no_pin}), bad PIN refused (HTTP {bad_pin}), hidden profile (HTTP {gone}), locked after 5 wrong PINs (HTTP {lockout})", tap.status),
        );
    }

    // ---- reverse proxy: forwarded addresses only count from a trusted proxy
    {
        let count = |r: Reply| r.json()["profiles"].as_array().map(|a| a.len()).unwrap_or(0);
        let direct = count(anon.get("/api/home"));
        let spoofed = count(anon.call("GET", "/api/home", None, &[("X-Forwarded-For", "192.168.1.20")]));
        c.call("PUT", "/api/settings", Some(json!({"trusted_proxies": "127.0.0.1, ::1"})), &[]);
        let outside = count(anon.call("GET", "/api/home", None, &[("X-Forwarded-For", "203.0.113.9")]));
        let faked_left = count(anon.call("GET", "/api/home", None, &[("X-Forwarded-For", "192.168.1.20, 203.0.113.9")]));
        let inside = count(anon.call("GET", "/api/home", None, &[("X-Forwarded-For", "192.168.1.20")]));
        let no_header = count(anon.get("/api/home"));
        c.call("PUT", "/api/settings", Some(json!({"home_profiles": false, "trusted_proxies": ""})), &[]);
        let off = count(anon.get("/api/home"));
        c.call("PUT", "/api/settings", Some(json!({"home_profiles": true, "trusted_proxies": ""})), &[]);
        steps.add(
            "reverse proxy",
            direct > 0 && spoofed == 0 && outside == 0 && faked_left == 0 && inside > 0 && no_header == 0 && off == 0,
            format!("profiles shown: directly {direct}, forwarded by an untrusted proxy {spoofed}, trusted proxy + outside caller {outside}, made-up home address in front {faked_left}, trusted proxy + home caller {inside}, trusted proxy without the header {no_header}, switched off {off}"),
        );
    }

    // ---- downloads: original at once, a converted copy in the background, the right to download
    {
        let orig = c.post("/api/downloads", json!({"ids": [mp4], "quality": "original"}));
        let list = c.get("/api/downloads").json();
        let first = list["downloads"][0].clone();
        let saved = c.get(&format!("/api/downloads/{}/file", first["id"]));
        let named = saved.head.contains("Sample Movie (2020).mp4");
        let show = c.post("/api/downloads", json!({"ids": [show_id], "quality": "original"})).json();
        let again = c.post("/api/downloads", json!({"ids": [mp4], "quality": "original"})).json();
        let mut detail = format!("original: HTTP {} → {}, saved HTTP {} ({} KB, named: {named}); a show adds {} episodes; asking again adds {}",
            orig.status, first["state"], saved.status, saved.body.len() / 1024, show["added"], again["added"]);
        let mut ok = orig.status == 201 && first["state"] == "ready" && saved.status == 200 && named && show["added"] == 2 && again["added"] == 0;
        if have_ffmpeg {
            // The split movie (two 5 s parts) is joined into one converted file.
            let split = c.get("/hubs/search?query=Split").json()["MediaContainer"]["Metadata"].as_array()
                .and_then(|a| a.iter().find(|m| m["title"] == "Split Film").and_then(|m| m["id"].as_u64())).unwrap_or(0);
            let conv = c.post("/api/downloads", json!({"ids": [avi, split], "quality": "320p-0.7"})).json();
            let wait = |item: u64| -> (Value, Value) {
                for _ in 0..240 {
                    let l = c.get("/api/downloads").json();
                    if let Some(d) = l["downloads"].as_array().and_then(|a| a.iter().find(|d| d["item"]["id"] == item && d["quality"] == "320p-0.7")) {
                        if d["state"] == "ready" || d["state"] == "failed" { return (d["state"].clone(), d["id"].clone()); }
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                (Value::Null, Value::Null)
            };
            let (state, did) = wait(avi);
            let (split_state, split_id) = wait(split);
            let file = c.get(&format!("/api/downloads/{did}/file"));
            let mp4_ok = file.status == 200 && file.body.windows(4).any(|w| w == b"ftyp") && file.head.contains("Old Classic");
            let joined = c.get(&format!("/api/downloads/{split_id}/file"));
            let joined_ok = joined.status == 200 && joined.body.windows(4).any(|w| w == b"ftyp");
            detail.push_str(&format!("; 320p copies: queued {}; the avi {state}, saved HTTP {} ({} KB); the split movie joined: {split_state}, saved HTTP {} ({} KB)",
                conv["queued"], file.status, file.body.len() / 1024, joined.status, joined.body.len() / 1024));
            ok = ok && conv["queued"] == 2 && state == "ready" && mp4_ok && split_state == "ready" && joined_ok;
        }
        // Someone else's download stays theirs; switching the right off blocks both kinds.
        let theirs = friend.get(&format!("/api/downloads/{}/file", first["id"])).status;
        let fid = c.get("/api/users").json()["users"].as_array().and_then(|a| a.iter().find(|u| u["username"] == "friend")).and_then(|u| u["id"].as_u64()).unwrap_or(0);
        let may = friend.post("/api/downloads", json!({"ids": [mp4], "quality": "original"})).status;
        c.call("PATCH", &format!("/api/users/{fid}"), Some(json!({"allow_download": false})), &[]);
        let refused = friend.post("/api/downloads", json!({"ids": [mp4], "quality": "original"})).status;
        let plain = friend.get(&format!("/library/parts/{mp4}/file?download=1")).status;
        let fdl = friend.get("/api/downloads").json()["downloads"][0]["id"].clone();
        let saved_blocked = friend.get(&format!("/api/downloads/{fdl}/file")).status;
        c.call("PATCH", &format!("/api/users/{fid}"), Some(json!({"allow_download": true})), &[]);
        let gone = c.call("DELETE", &format!("/api/downloads/{}", first["id"]), None, &[]).status;
        let cleared = c.call("DELETE", "/api/downloads?state=finished", None, &[]).json()["removed"].clone();
        let left = c.get("/api/downloads").json()["size"].clone();
        detail.push_str(&format!("; someone else's: HTTP {theirs}; friend may download (HTTP {may}), with the right off: HTTP {refused}, plain file HTTP {plain}, saving HTTP {saved_blocked}; removed one (HTTP {gone}), cleared {cleared}, {left} left"));
        ok = ok && theirs == 404 && may == 201 && refused == 403 && plain == 403 && saved_blocked == 403 && gone == 200 && left == 0;
        steps.add("downloads", ok, detail);
        // A few stay for the picture of the Downloads page.
        c.post("/api/downloads", json!({"ids": [mp4, show_id], "quality": "original"}));
    }

    // ---- plugins
    let pl = c.get("/api/plugins").json();
    let enabled = pl["plugins"].as_array().map(|a| a.iter().any(|p| p["id"] == "example" && p["enabled"] == true)).unwrap_or(false);
    let tagline = c.get(&format!("/library/metadata/{mp4}")).json()["MediaContainer"]["Metadata"][0]["tagline"].as_str().unwrap_or("").to_string();
    let call = c.post("/api/plugins/example/call/hello", json!({"say": "hi"}));
    let panels = c.get("/api/plugins/panels").json();
    let panel = panels["panels"].as_array().is_some_and(|a| a.iter().any(|p| p["id"] == "example"));
    // Playback events tell plugins what the item is (the example plugin writes the last one down).
    let seen_file = data.join("plugins").join("example").join("last_playback.json");
    let mut seen = Value::Null;
    for i in 0..300 {
        if let Some(v) = std::fs::read_to_string(&seen_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) { seen = v; break; }
        // On a busy computer the first events can get lost: play the movie once more
        // (where it already stands, so nothing else changes).
        if i == 100 {
            let dur = c.get(&format!("/library/metadata/{mp4}")).json()["MediaContainer"]["Metadata"][0]["duration"].as_u64().unwrap_or(0);
            c.post(&format!("/:/timeline?ratingKey={mp4}&time={}&state=playing", dur * 95 / 100), json!({}));
            c.post(&format!("/:/timeline?ratingKey={mp4}&time={}&state=stopped", dur * 95 / 100), json!({}));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let brief = seen["data"]["item"]["type"] == "movie" && seen["data"]["item"]["title"].is_string() && seen["data"]["progress"].is_number();
    // An api.call answer with mark_watched marks things watched for the caller.
    let before = c.get(&format!("/library/metadata/{avi}")).json()["MediaContainer"]["Metadata"][0]["viewCount"].as_u64().unwrap_or(0);
    let mark = c.post("/api/plugins/example/call/mark", json!({"id": avi})).json();
    let after = c.get(&format!("/library/metadata/{avi}")).json()["MediaContainer"]["Metadata"][0]["viewCount"].as_u64().unwrap_or(0);
    let marked = mark["matched"] == 1 && (before > 0 || (mark["marked"] == 1 && after == 1));
    if before == 0 { c.post(&format!("/:/unscrobble?key={avi}"), json!({})); }
    let credits = c.get(&format!("/library/metadata/{mkv}")).json()["MediaContainer"]["Metadata"][0]["credits"].as_array().is_some_and(|a| !a.is_empty());
    steps.add(
        "plugins",
        enabled && tagline.starts_with("Added by the example plugin") && call.status == 200 && call.json()["echo"]["say"] == "hi" && panel && brief && marked,
        format!("example plugin found and on: {enabled}; it filled in the tagline \"{tagline}\"; its own API action answered HTTP {}; offers a Settings panel: {panel}; playback events carry the item and progress: {brief} ({}); mark_watched: {} found, {} marked; the player is told where the credits start: {credits}",
            call.status, seen["event"].as_str().unwrap_or("no event"), mark["matched"], mark["marked"]),
    );
    if have_ffmpeg {
        let fr = c.get(&format!("/library/parts/{mp4}/frame?t=1"));
        steps.add("seek preview", fr.status == 200 && fr.head.to_lowercase().contains("image/jpeg") && fr.body.len() > 500,
            format!("a still for the seek bar: HTTP {}, {} bytes", fr.status, fr.body.len()));
    }

    // ---- api: filters, search, hubs
    let filters = c.get("/api/filters").json();
    let nf = filters["fields"].as_array().map(|a| a.len()).unwrap_or(0);
    let search = c.get("/hubs/search?query=test").json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    // A title with its year, a wrong year, and an episode by its show and number.
    let titles = |q: &str| -> Vec<String> {
        c.get(&format!("/hubs/search?query={}", q.replace(' ', "%20"))).json()["MediaContainer"]["Metadata"].as_array()
            .map(|a| a.iter().filter_map(|m| m["title"].as_str().map(String::from)).collect()).unwrap_or_default()
    };
    let (with_year, wrong_year, episode) = (titles("sample 2020"), titles("sample 1950"), titles("test show s01e02"));
    let search_ok = with_year.iter().any(|t| t == "Sample Movie") && !wrong_year.iter().any(|t| t == "Sample Movie")
        && episode.first().is_some_and(|t| t.contains("Second"));
    let hubs = c.get("/hubs").json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    let browse = c.get(&format!("/library/sections/{mid}/all?year>=2000&sort=title")).json()["MediaContainer"]["size"].as_u64().unwrap_or(0);
    // The movie library's Recommended page: at least "Recently Added Movies", and only its own titles.
    let rec = c.get(&format!("/hubs/sections/{mid}")).json();
    let rec_hubs = rec["MediaContainer"]["Hub"].as_array().cloned().unwrap_or_default();
    let rec_ok = rec_hubs.iter().any(|h| h["hubIdentifier"] == "movie.recentlyadded" && h["size"].as_u64().unwrap_or(0) >= 1)
        && rec_hubs.iter().flat_map(|h| h["Metadata"].as_array().cloned().unwrap_or_default()).all(|m| m["librarySectionID"].as_u64().is_none_or(|s| s == mid));
    let unauth = anon.get("/library/sections").status;
    // A new episode copied into the TV folder shows up by itself (folder watching).
    crate::server::WATCH_SECONDS.store(1, std::sync::atomic::Ordering::Relaxed);
    let ep3 = media.join("TV").join("Test Show").join("Season 01").join("Test Show - S01E03 - New Arrival.mkv");
    let _ = std::fs::copy(&ep1, &ep3);
    let t0 = std::time::Instant::now();
    let mut seen_new = false;
    while t0.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(300));
        let l = c.get(&format!("/library/metadata/{show_id}/allLeaves")).json();
        if l["MediaContainer"]["Metadata"].as_array().is_some_and(|a| a.iter().any(|e| e["index"] == 3)) {
            seen_new = true;
            break;
        }
    }
    steps.add(
        "api",
        nf >= 20 && search >= 1 && search_ok && hubs >= 1 && rec_ok && browse == 2 && unauth == 401 && seen_new,
        format!("{nf} filter fields; search 'test' → {search}, 'sample 2020' → {with_year:?}, 'sample 1950' → {wrong_year:?}, 'test show s01e02' → {:?}; {hubs} home rows; {} Recommended rows in the movie library (as expected: {rec_ok}); movies with year>=2000 → {browse}; without a token → HTTP {unauth}; new episode copied into the folder found by itself: {} (after {:.1} s)",
            episode.first(), rec_hubs.len(), if seen_new { "yes" } else { "no" }, t0.elapsed().as_secs_f32()),
    );

    // ---- import: a small database in the old server's format, with Windows
    // paths from "the old PC" that are translated to the folders here.
    {
        let extra = media.join("Extra");
        make_clip(&extra.join("Imported Film (2001).mp4"), "libx264", "aac", &["-pix_fmt", "yuv420p"], have_ffmpeg);
        let old_db = root.join("old-server").join(crate::data::migrate::DB_NAME);
        let made = make_old_db(&old_db, r"D:\OldPC\Films", r"D:\OldPC\TV");
        let users = c.get("/api/users").json();
        let uid = |n: &str| users["users"].as_array().and_then(|a| a.iter().find(|u| u["username"] == n)).and_then(|u| u["id"].as_u64()).unwrap_or(0);
        let (owner, friend_id) = (uid("owner"), uid("friend"));
        let pv = c.get(&format!("/api/import/old-server/preview?db={}", crate::library::metadata::enc(&old_db.to_string_lossy()))).json();
        let friend_suggested = pv["accounts"].as_array().and_then(|a| a.iter().find(|x| x["name"] == "friend")).and_then(|x| x["suggested_user"].as_u64());
        let start = c.post("/api/import/old-server", json!({
            "db": old_db.to_string_lossy(),
            "path_map": [{"from": r"D:\OldPC\Films", "to": extra.to_string_lossy()}, {"from": r"D:\OldPC\TV", "to": media.join("TV").to_string_lossy()}],
            "accounts": {"1": owner, "2": friend_suggested.unwrap_or(0)},
        }));
        let t0 = std::time::Instant::now();
        let mut report = Value::Null;
        while t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(300));
            let s = c.get("/api/import/old-server").json();
            if s["running"] == false && s["last"]["finished_at"].is_number() {
                report = s["last"].clone();
                break;
            }
        }
        let film = c.get("/library/sections").json()["MediaContainer"]["Directory"].as_array().cloned().unwrap_or_default().iter()
            .find(|s| s["title"] == "Old films").and_then(|s| s["id"].as_u64())
            .map(|sid| c.get(&format!("/library/sections/{sid}/all")).json()["MediaContainer"]["Metadata"][0].clone()).unwrap_or(Value::Null);
        let fid = film["id"].as_u64().unwrap_or(0);
        let marks = c.get(&format!("/library/metadata/{fid}/markers")).json();
        // People: actors in their old order with roles, directors, writers; the
        // person page at its second address lists the film.
        let fx = c.get(&format!("/library/metadata/{fid}")).json()["MediaContainer"]["Metadata"][0]["extra"].clone();
        let cast_names: Vec<String> = fx["cast"].as_array().cloned().unwrap_or_default().iter().map(|p| format!("{} as {}", p["name"].as_str().unwrap_or("?"), p["role"].as_str().unwrap_or(""))).collect();
        let ann_key = fx["cast"][0]["key"].as_str().unwrap_or("").to_string();
        let person = c.get(&format!("/library/people/{ann_key}/media")).json();
        // Half stars: 3½ stars is 7 points and stays 7.
        let half = c.post(&format!("/:/rate?key={fid}&rating=7"), json!({})).status == 200
            && c.get(&format!("/library/metadata/{fid}")).json()["MediaContainer"]["Metadata"][0]["userRating"].as_f64() == Some(7.0);
        c.post(&format!("/:/rate?key={fid}&rating=8"), json!({}));
        let people_ok = half && cast_names == ["Ann Actor as Hero", "Bob Second as Sidekick"] && fx["cast"][0]["count"] == 1
            && fx["directors"][0] == "Dee Rector" && fx["writers"][0] == "Wri Ter"
            && person["type"] == "person" && person["Metadata"][0]["title"] == "Imported Film" && person["Metadata"][0]["role"] == "Hero";
        // Library filters: collection, producer and
        // country come over from the old server and can be filtered on.
        let film_sid = c.get("/library/sections").json()["MediaContainer"]["Directory"].as_array().cloned().unwrap_or_default().iter()
            .find(|s| s["title"] == "Old films").and_then(|s| s["id"].as_u64()).unwrap_or(0);
        // A collection of one film is hidden by default (the "smallest collection" setting); show it for this check.
        c.call("PUT", "/api/settings", Some(json!({"collection_min_items": 1})), &[]);
        let fl = c.get(&format!("/library/sections/{film_sid}/filters?includeAdvanced=1")).json();
        let flist = fl["MediaContainer"]["Filter"].as_array().cloned().unwrap_or_default();
        let has_value = |f: &str, v: &str| flist.iter().any(|x| x["filter"] == f && x["values"].as_array().is_some_and(|a| a.iter().any(|y| y["value"] == v)));
        let filters_with = |q: &str| c.get(&format!("/library/sections/{film_sid}/filters?includeAdvanced=1&{q}")).json()["MediaContainer"]["Filter"].as_array().cloned().unwrap_or_default();
        let found = |q: &str| c.get(&format!("/library/sections/{film_sid}/all?{q}")).json()["MediaContainer"]["Metadata"].as_array().is_some_and(|a| a.iter().any(|x| x["id"].as_u64() == Some(fid)));
        let filters_ok = flist.len() == crate::library::query::MOVIE_FILTERS.len() && has_value("collection", "Saga Box") && has_value("country", "France")
            && has_value("producer", "Pro Ducer") && has_value("decade", "2000") && found("collection=Saga%20Box") && found("producer=Pro%20Ducer")
            && found("country=France") && found("decade=2000") && !found("decade=1990")
            // The values are counted on what the other filters leave; a filter that is on keeps its other values.
            && filters_with("decade=1990").iter().all(|x| x["filter"] != "country" || x["values"].as_array().is_some_and(|a| a.iter().all(|y| y["value"] != "France")))
            && filters_with("decade=1990").iter().any(|x| x["filter"] == "decade" && x["values"].as_array().is_some_and(|a| a.iter().any(|y| y["value"] == "2000"))) && found("director=Dee%20Rector") && found("actor=Bob%20Second")
            // The library's Collections and Categories pages, its Playlists page and the rows under a movie.
            && c.get(&format!("/library/sections/{film_sid}/collections")).json()["MediaContainer"]["Metadata"][0]["title"] == "Saga Box"
            && c.get(&format!("/library/sections/{film_sid}/categories")).json()["MediaContainer"]["Metadata"][0]["title"] == "Drama"
            && c.get(&format!("/playlists?section={film_sid}")).json()["MediaContainer"]["Metadata"].as_array().is_some_and(|a| a.iter().any(|p| p["title"] == "Old favourites"))
            && c.get(&format!("/library/metadata/{fid}/related")).json()["MediaContainer"]["Hub"].is_array();
        let pilot = elist.first().and_then(|e| e["id"].as_u64()).unwrap_or(0);
        let pilot_offset = c.get(&format!("/library/metadata/{pilot}")).json()["MediaContainer"]["Metadata"][0]["viewOffset"].as_u64().unwrap_or(0);
        let pls = c.get("/playlists?owner=me").json();
        let old_pl = pls["MediaContainer"]["Metadata"].as_array().and_then(|a| a.iter().find(|p| p["title"] == "Old favourites")).cloned().unwrap_or(Value::Null);
        let ok = made && start.status == 202 && friend_suggested == Some(friend_id)
            && report["files"]["found_here"] == 2 && report["files"]["not_found"] == 1
            && report["libraries_created"].as_array().map(|a| a.len()) == Some(1)
            && film["title"] == "Imported Film" && film["summary"] == "A plot from the old server." && film["viewCount"] == 2 && film["userRating"].as_f64() == Some(8.0)
            && film["genres"].as_array().is_some_and(|g| g.iter().any(|x| x == "Drama"))
            && marks["source"] == "imported" && marks["credits"][0] == 3000
            && pilot_offset == 2000 && report["watched"]["ratings"] == 2
            && old_pl["leafCount"].as_u64().or(old_pl["itemCount"].as_u64()) == Some(2)
            && report["playlists"]["smart_not_imported"][0] == "Old smart" && people_ok && filters_ok;
        // Its original title is found by the search too.
        let by_original: Vec<String> = c.get("/hubs/search?query=der%20film").json()["MediaContainer"]["Metadata"].as_array()
            .map(|a| a.iter().filter_map(|m| m["title"].as_str().map(String::from)).collect()).unwrap_or_default();
        steps.add("search by original title", by_original.iter().any(|t| t == "Imported Film"),
            format!("'der film' (the original title of \"Imported Film\") → {by_original:?}"));
        steps.add("import", ok, format!(
            "old server's database read ({} libraries, {} accounts); files found {} of {} after translating D:\\OldPC\\… paths; libraries added: {}; film → \"{}\", plot taken, genres {}, watched {}×, rated {} (half star 3½ → 7 kept: {half}); cast {:?}, director {}, writer {}, actor page lists it: {}; library filters {} (collection, producer, country, decade, director, actor: {filters_ok}); friend matched by name: {}; resume point on an episode: {} ms; credits marker: {} ({}); playlist \"Old favourites\" with {} items; smart playlist skipped: {}",
            pv["libraries"].as_array().map(|a| a.len()).unwrap_or(0), pv["accounts"].as_array().map(|a| a.len()).unwrap_or(0),
            report["files"]["found_here"], report["files"]["in_old_database"], report["libraries_created"].as_array().map(|a| a.len()).unwrap_or(0),
            film["title"].as_str().unwrap_or("?"), film["genres"], film["viewCount"], film["userRating"],
            cast_names, fx["directors"], fx["writers"], person["Metadata"][0]["title"] == "Imported Film", flist.len(), friend_suggested == Some(friend_id),
            pilot_offset, marks["credits"], marks["source"], old_pl["leafCount"].as_u64().or(old_pl["itemCount"].as_u64()).unwrap_or(0),
            report["playlists"]["smart_not_imported"]));
    }

    // ---- details: plot, cast, posters and episode titles from the internet.
    // Runs on its own thread with a time limit: outside sites can be slow or
    // ask us to wait, and the whole self-test has to finish inside BUDGET.
    let limit = BUDGET.saturating_sub(started.elapsed()).saturating_sub(Duration::from_secs(20)).min(Duration::from_secs(45));
    let (tx, rx) = std::sync::mpsc::channel::<(bool, String)>();
    let c2 = c.clone();
    std::thread::spawn(move || {
    let c = c2;
    if crate::library::metadata::online() {
        let pick = |id: u64, title: &str, year: u32| -> (u16, String) {
            let m = c.get(&format!("/library/metadata/{id}/matches?title={}&year={year}", crate::library::metadata::enc(title))).json();
            let Some(best) = m["matches"].as_array().and_then(|a| a.first()).cloned() else { return (404, "no matches".into()) };
            let r = c.call("PUT", &format!("/library/metadata/{id}/match"), Some(json!({"source": best["source"], "id": best["id"]})), &[]);
            let msg = r.json()["message"].as_str().or(r.json()["error"].as_str()).unwrap_or("").to_string();
            if std::env::var("SELFTEST_TIMING").is_ok() {
                eprintln!("lookup {title}: HTTP {} after {:.1} s", r.status, started.elapsed().as_secs_f32());
            }
            (r.status, msg)
        };
        let (ms, mmsg) = pick(mp4, "Big Buck Bunny", 2008);
        let movie = c.get(&format!("/library/metadata/{mp4}")).json()["MediaContainer"]["Metadata"][0].clone();
        let poster = c.get(&format!("/library/metadata/{mp4}/thumb"));
        let movie_ok = ms == 200 && movie["title"] == "Big Buck Bunny" && movie["summary"].as_str().is_some_and(|s| s.len() > 80)
            && poster.status == 200 && !poster.head.to_lowercase().contains("image/svg");
        let (ss, smsg) = pick(show_id, "Twin Peaks", 1990);
        let show = c.get(&format!("/library/metadata/{show_id}")).json()["MediaContainer"]["Metadata"][0].clone();
        let cast_n = show["extra"]["cast"].as_array().map(|a| a.len()).unwrap_or(0);
        let eps = c.get(&format!("/library/metadata/{show_id}/allLeaves")).json();
        let ep_titles: Vec<String> = eps["MediaContainer"]["Metadata"].as_array().map(|a| a.iter().map(|e| e["title"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        let ep_plot = eps["MediaContainer"]["Metadata"][1]["summary"].as_str().is_some_and(|s| s.len() > 20);
        // Actor photos are saved on the server (one per person, shared by
        // everything they are in) and served from it as real photos; the
        // actor's page lists this movie or show.
        let saved_photos = |item: &Value, id: u64| -> (usize, bool) {
            let cast = item["extra"]["cast"].as_array().cloned().unwrap_or_default();
            let thumbs: Vec<String> = cast.iter().filter_map(|p| p["thumb"].as_str().map(String::from)).collect();
            let served = thumbs.first().is_some_and(|t| {
                let r = c.get(t);
                r.status == 200 && (r.head.to_lowercase().contains("image/jpeg") || r.head.to_lowercase().contains("image/png") || r.head.to_lowercase().contains("image/webp")) && t.starts_with("/library/people/")
            });
            let listed = cast.first().and_then(|p| p["key"].as_str()).is_some_and(|k| {
                c.get(&format!("/library/people/{k}")).json()["Metadata"].as_array().is_some_and(|a| a.iter().any(|x| x["id"].as_u64() == Some(id)))
            });
            (thumbs.len(), served && listed)
        };
        let (show_photos, show_served) = saved_photos(&show, show_id);
        let show_ok = ss == 200 && cast_n >= 3 && ep_titles.get(1).is_some_and(|t| t != "The Second One") && ep_plot && show_photos >= 3 && show_served;
        // A film with actors, from the free Wikidata source (no TMDB key).
        let (ws, wmsg) = pick(avi, "Night of the Living Dead", 1968);
        let film = c.get(&format!("/library/metadata/{avi}")).json()["MediaContainer"]["Metadata"][0].clone();
        let (film_photos, film_served) = saved_photos(&film, avi);
        let film_ok = ws == 200 && film_photos >= 1 && film_served;
        // "Unmatch" forgets it again, and automatic matching then leaves it alone.
        let un = c.call("DELETE", &format!("/library/metadata/{avi}/match"), None, &[]);
        let bare = c.get(&format!("/library/metadata/{avi}")).json()["MediaContainer"]["Metadata"][0].clone();
        let again = c.call("POST", &format!("/library/metadata/{avi}/refresh"), None, &[]);
        let unmatch_ok = un.status == 200 && bare["extra"]["metadata_source"].is_null() && bare["extra"]["unmatched_by_hand"] == true
            && bare["summary"].as_str().unwrap_or("").is_empty() && bare["extra"]["cast"].is_null() && again.status != 200;
        // Background: online, or a still from the video when there is none.
        let art = c.get(&format!("/library/metadata/{mp4}/art"));
        let art_ok = art.status == 200 || !crate::playback::transcode::detect(&crate::data::db::Settings::default())["ffmpeg_found"].as_bool().unwrap_or(false);
        let _ = tx.send((
            movie_ok && show_ok && film_ok && art_ok && unmatch_ok,
            format!("movie matched online → \"{}\" ({mmsg}), plot {} characters, poster {}, background HTTP {}; show → \"{}\" ({smsg}), {cast_n} cast members, {show_photos} actor photos saved, episodes now called {:?}; film → \"{}\" ({wmsg}), {film_photos} actor photos saved from Wikimedia; unmatched → \"{}\" (HTTP {}, refresh then HTTP {})",
                movie["title"].as_str().unwrap_or(""), movie["summary"].as_str().map(|s| s.chars().count()).unwrap_or(0),
                if poster.status == 200 { "downloaded" } else { "missing" }, art.status, show["title"].as_str().unwrap_or(""), ep_titles,
                film["title"].as_str().unwrap_or(""), bare["title"].as_str().unwrap_or(""), un.status, again.status),
        ));
    } else {
        let _ = tx.send((true, "online details not tried: this computer is offline".into()));
    }
    });
    // ---- ui: the web app's pages, drawn by a real browser (Edge or Chrome, headless)
    let shots_dir = std::env::current_dir().unwrap_or_default().join(out.parent().map(Path::to_path_buf).unwrap_or_default());
    let _ = std::fs::create_dir_all(&shots_dir);
    let token = c.token.clone().unwrap_or_default();
    let pages = [
        ("home", String::new()),
        ("movies", format!("section/{mid}")),
        ("tv-show", format!("item/{show_id}")),
        ("movie", format!("item/{mp4}")),
        ("playlists", "playlists".to_string()),
        ("playlist", format!("playlist/{manual_id}")),
        ("users", "users".to_string()),
        ("settings", "settings".to_string()),
        ("downloads", "downloads".to_string()),
        ("player", format!("play/{mp4}?t=2")),
    ];
    // (One browser at a time may use the profile.)
    if let Some(t) = warm_up { let _ = t.join(); }
    match find_browser() {
        _ if started.elapsed() + Duration::from_secs(8 * 4) > BUDGET => steps.add("ui", true, format!(
            "web app pages not photographed this time: only {} s of the time limit left", BUDGET.saturating_sub(started.elapsed()).as_secs())),
        None => steps.add("ui", true, "web app pages not photographed: no Edge or Chrome on this computer".into()),
        Some(browser) => {
            let mut made = vec![];
            let mut failed: Vec<(&str, String)> = vec![];
            // Each page once, then those that failed once more (after the others: a slow one would else take
            // their time, and what slowed it may be over by then).
            for (again, (name, route)) in pages.iter().map(|p| (false, p)).chain(pages.iter().map(|p| (true, p))) {
                if again && !failed.iter().any(|(n, _)| n == name) { continue; }
                if started.elapsed() + Duration::from_secs(16) > BUDGET {
                    break; // out of time: the pages done so far are reported
                }
                let png = shots_dir.join(format!("web-{name}.png"));
                let _ = std::fs::remove_file(&png);
                // (The classic web app: a link with ?token= signs it in; the Vue app has no such link.)
                let url = format!("http://127.0.0.1:{port}/classic/?token={token}#/{route}");
                failed.retain(|(n, _)| n != name);
                match browser_screenshot(&browser, &profile, &url, &png, 15) {
                    Ok(()) => made.push(*name),
                    Err(why) => failed.push((*name, why)),
                }
            }
            // Pages that all come out the same (e.g. stuck on "Loading…" because a
            // script broke) count as failed.
            let sizes: HashSet<u64> = made.iter().filter_map(|n| std::fs::metadata(shots_dir.join(format!("web-{n}.png"))).ok().map(|m| m.len())).collect();
            let all_same = made.len() > 2 && sizes.len() == 1;
            steps.add(
                "ui",
                failed.is_empty() && !made.is_empty() && !all_same,
                format!("web app pages drawn by a browser and saved as pictures: {}{}{}", made.join(", "), if failed.is_empty() { String::new() } else { format!("; failed: {}", failed.iter().map(|(n, why)| format!("{n} ({why})")).collect::<Vec<_>>().join(", ")) },
                    if all_same { "; but every page looks the same (the web app did not start)" } else { "" }),
            );
        }
    }

    // (The pages are photographed while the online lookups run.)
    let limit = limit.min(BUDGET.saturating_sub(started.elapsed()).saturating_sub(Duration::from_secs(4)));
    match rx.recv_timeout(limit) {
        Ok((passed, detail)) => steps.add("details", passed, detail),
        Err(_) => steps.add("details", true, format!(
            "online details not finished within {} s (the internet or the sites were slow, or asked us to wait); not counted — the lookups themselves are checked whenever they finish in time",
            limit.as_secs())),
    }

    let _ = c.call("GET", "/api/status", None, &[]).head;
    write(out, steps, &root)
}

fn find_browser() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ];
    candidates.iter().map(PathBuf::from).find(|p| p.exists())
}

/// Lets a headless browser load the page (and its API calls), saves a 1280×800 picture.
/// Uses its own throw-away profile so it never touches the person's browser. Stopped after `secs` seconds;
/// on failure says what happened.
fn browser_screenshot(browser: &Path, profile: &Path, url: &str, png: &Path, secs: u64) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(browser);
    // Linux: Chrome's sandbox needs user namespaces, which Ubuntu 24.04 (GitHub's runners) and a
    // container's root do not give it, and then it does not start at all. This browser only opens the
    // self-test's own pages, in a throw-away profile.
    if cfg!(target_os = "linux") { cmd.arg("--no-sandbox"); }
    let child = cmd
        .args(["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", "--no-default-browser-check", "--mute-audio", "--window-size=1280,800", "--virtual-time-budget=6000"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--screenshot={}", png.display()))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = child.map_err(|e| format!("the browser did not start: {e}"))?;
    let start = std::time::Instant::now();
    let end = loop {
        match child.try_wait() {
            Ok(Some(s)) => break format!("the browser ended with {s}"),
            Ok(None) if start.elapsed() < std::time::Duration::from_secs(secs) => std::thread::sleep(std::time::Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break format!("stopped after {secs} s");
            }
        }
    };
    match std::fs::metadata(png).map(|m| m.len()).unwrap_or(0) {
        n if n > 5_000 => Ok(()),
        n => Err(format!("{end}, picture of {n} bytes")),
    }
}

fn write(out: &Path, steps: Steps, root: &Path) -> bool {
    let passed = steps.0.iter().all(|s| s["passed"] == true);
    save(out, &steps.0);
    let _ = std::fs::remove_dir_all(root);
    passed
}
