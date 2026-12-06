//! Tests of the owner's routes: the server's settings, picking a folder, the plugins' list and switches.

use super::route_tests::library;
use super::*;

fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

#[test]
fn settings_only_for_an_admin_and_a_wrong_one_changes_nothing() {
    let l = library("admin-settings");
    assert_eq!(l.kid("GET", "/api/settings", Value::Null).0, 403);
    assert_eq!(l.kid("PUT", "/api/settings", json!({"server_name": "Meins"})).0, 403);
    let (s, v) = l.admin("GET", "/api/settings", Value::Null);
    assert_eq!(s, 200);
    assert!(v["settings"]["port"].as_u64().is_some() && v["languages"].as_array().is_some_and(|a| !a.is_empty()), "{v}");
    for (bad, why) in [
        (json!({"hw_accel": "turbo"}), "hw_accel"),
        (json!({"h264_preset": "glacial"}), "h264_preset"),
        (json!({"h264_minimum_crf": 0}), "h264_minimum_crf"),
        (json!({"played_at_behaviour": 4}), "played_at_behaviour"),
        (json!({"credits_markers_behaviour": "sometimes"}), "credits_markers_behaviour"),
        (json!({"transcoder_quality": "best"}), "transcoder_quality"),
        (json!({"port": 0}), "port"),
        (json!({"bind_address": "my card"}), "network card address"),
        (json!({"relay_server": "relay.example.com", "relay_secret": "short"}), "relay"),
        (json!({"hw_device": "/dev/../etc/passwd"}), "graphics device"),
        (json!({"metadata_language": "xx-XX"}), "Unknown language"),
        (json!({"port": "many"}), "could not be read"),
    ] {
        let mut b = bad.clone();
        b["server_name"] = json!("Nicht gespeichert");
        let (s, v) = l.admin("PUT", "/api/settings", b);
        assert_eq!(s, 400, "{bad}: {v}");
        assert!(v["error"].as_str().unwrap_or("").contains(why), "{bad}: {v}");
        assert_ne!(l.app.db.lock().unwrap().settings.server_name, "Nicht gespeichert", "{bad}");
    }
    let port = l.app.db.lock().unwrap().settings.port;
    assert_eq!(l.admin("PUT", "/api/settings", json!({"http_redirect_port": port})).0, 400, "the redirect port must differ");
    // A good change; keys it does not know are left out.
    let (s, v) = l.admin("PATCH", "/api/settings", json!({"server_name": "Kino", "no_such_setting": 1}));
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["settings"]["server_name"], "Kino");
    assert!(v["settings"].get("no_such_setting").is_none());
}

#[test]
fn other_articles_sort_every_title_again() {
    let l = library("admin-articles");
    // (The articles hold for the whole program: only a made-up one is added, so other tests run on as they were.)
    let default = crate::data::db::Settings::default().sort_articles;
    l.app.db.lock().unwrap().items.get_mut(&10).unwrap().title = "Zyx Boot".into();
    let (s, v) = l.admin("PUT", "/api/settings", json!({"sort_articles": format!("{default}, zyx")}));
    assert_eq!(s, 200, "{v}");
    let sort = l.app.db.lock().unwrap().items[&10].sort_title.clone();
    assert!(sort.to_lowercase().starts_with("boot"), "{sort}");
    let (s, _) = l.admin("PUT", "/api/settings", json!({"sort_articles": default}));
    assert_eq!(s, 200);
    let sort = l.app.db.lock().unwrap().items[&10].sort_title.clone();
    assert!(sort.to_lowercase().starts_with("zyx"), "{sort}");
}

#[test]
fn picking_a_folder_shows_its_folders_and_videos_for_an_admin() {
    let l = library("admin-browse");
    let dir = l.root.join("pick");
    for d in ["b-Serien", "A-Filme", ".hidden", "@eaDir", "#recycle", "System Volume Information"] { std::fs::create_dir_all(dir.join(d)).unwrap(); }
    for f in ["heat.mkv", "up.MP4", "notes.txt"] { std::fs::write(dir.join(f), b"x").unwrap(); }
    let path = dir.to_string_lossy().to_string();
    assert_eq!(l.kid("GET", &format!("/api/browse?path={}", enc(&path)), Value::Null).0, 403);
    let (s, v) = l.admin("GET", &format!("/api/browse?path={}", enc(&path)), Value::Null);
    assert_eq!(s, 200, "{v}");
    let names: Vec<&str> = v["dirs"].as_array().unwrap().iter().filter_map(|d| d["name"].as_str()).collect();
    assert_eq!(names, ["A-Filme", "b-Serien"]);
    assert_eq!(v["videos_here"], 2);
    assert_eq!(v["parent"], json!(l.root.to_string_lossy()));
    assert_eq!(l.admin("GET", &format!("/api/browse?path={}", enc(&dir.join("nope").to_string_lossy())), Value::Null).0, 404);
    // Nothing given: the drives (Windows) or the root.
    let (s, v) = l.admin("GET", "/api/browse", Value::Null);
    assert_eq!(s, 200);
    assert!(v["dirs"].as_array().is_some_and(|a| !a.is_empty()), "{v}");
}

#[test]
fn plugins_only_for_an_admin_and_only_ones_that_exist() {
    let l = library("admin-plugins");
    for (m, p) in [("GET", "/api/plugins"), ("POST", "/api/plugins/reload"), ("GET", "/api/plugins/log"), ("POST", "/api/plugins/x/enable"),
                   ("PUT", "/api/plugins/x/settings"), ("DELETE", "/api/plugins/x"), ("PUT", "/api/plugins/x/placement"), ("POST", "/api/plugins/upload")] {
        assert_eq!(l.kid(m, p, json!({})).0, 403, "{m} {p}");
    }
    assert_eq!(l.admin("GET", "/api/plugins", Value::Null).0, 200);
    assert_eq!(l.admin("GET", "/api/plugins/log", Value::Null).1["log"], json!([]));
    assert_eq!(l.admin("POST", "/api/plugins/reload", Value::Null).0, 200);
    for (m, p) in [("POST", "/api/plugins/nope/enable"), ("POST", "/api/plugins/nope/disable"), ("PUT", "/api/plugins/nope/settings"),
                   ("PUT", "/api/plugins/nope/placement"), ("DELETE", "/api/plugins/nope")] {
        assert_eq!(l.admin(m, p, json!({})).0, 404, "{m} {p}");
    }
    assert!(!l.app.db.lock().unwrap().plugins.contains_key("nope"), "nothing is kept for a plugin that is not there");
    let (s, v) = l.admin("POST", "/api/plugins/upload", json!({"data": "not base64 !"}));
    assert_eq!(s, 400, "{v}");
    let (s, v) = l.admin("POST", "/api/plugins/upload", json!({"data": "data:application/zip;base64,aGVsbG8="}));
    assert_eq!(s, 400, "not a zip: {v}");
    assert!(l.admin("GET", "/api/plugins/panels", Value::Null).1["panels"].as_array().is_some());
    assert_eq!(l.kid("POST", "/api/plugins/nope/call/panel", json!({})).0, 404);
}
