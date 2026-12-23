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
        (json!({"loudness_behaviour": "sometimes"}), "loudness_behaviour"),
        (json!({"transcoder_quality": "best"}), "transcoder_quality"),
        (json!({"refresh_metadata_days": 0}), "refresh_metadata_days"),
        (json!({"refresh_details_old_days": 0}), "refresh_details_old_days"),
        (json!({"refresh_details_max": 0}), "refresh_details_max"),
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
    // When the loudness is measured; the switch older apps know follows, and the other way round.
    let both = |b: Value| { let (s, v) = l.admin("PUT", "/api/settings", b); assert_eq!(s, 200, "{v}"); (v["settings"]["loudness_behaviour"].clone(), v["settings"]["analyze_loudness"].clone()) };
    assert_eq!(both(json!({"loudness_behaviour": "asap"})), (json!("asap"), json!(true)));
    assert_eq!(both(json!({"analyze_loudness": true})), (json!("asap"), json!(true)), "still on: the choice stays");
    assert_eq!(both(json!({"analyze_loudness": false})), (json!("never"), json!(false)));
    assert_eq!(both(json!({"analyze_loudness": true})), (json!("scheduled"), json!(true)));
    // Settings saved before there was the choice.
    let mut old = serde_json::to_value(crate::data::db::Settings::default()).unwrap();
    for k in ["loudness_behaviour", "thumbnails_behaviour", "subtitle_sync_behaviour"] { old.as_object_mut().unwrap().remove(k); }
    old["generate_thumbnails"] = json!(true);
    let mut old: crate::data::db::Settings = serde_json::from_value(old).unwrap();
    old.settle_behaviours();
    assert_eq!((old.loudness_behaviour.as_str(), old.thumbnails_behaviour.as_str(), old.subtitle_sync_behaviour.as_str()), ("never", "scheduled", "scheduled"));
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
fn people_are_added_changed_and_removed_by_an_admin_and_a_refused_change_changes_nothing() {
    let l = library("admin-users");
    assert_eq!(l.kid("GET", "/api/users", Value::Null).0, 403);
    assert_eq!(l.kid("PATCH", "/api/users/2", json!({"admin": true})).0, 403);
    // Added: a name, a password of 6, a PIN of digits; a home profile may go without a password, an admin's needs a PIN.
    for (bad, status) in [(json!({"username": "x", "password": "geheim1"}), 400), (json!({"username": "neu", "password": "kurz"}), 400),
                          (json!({"username": "neu", "home": true, "pin": "12a4"}), 400), (json!({"username": "neu", "home": true, "admin": true}), 400),
                          (json!({"username": "KID", "password": "geheim1"}), 409)] {
        assert_eq!(l.admin("POST", "/api/users", bad.clone()).0, status, "{bad}");
    }
    let (s, made) = l.admin("POST", "/api/users", json!({"username": "oma", "home": true, "pin": "1234", "allowed_sections": [1, "2", "x"]}));
    assert_eq!(s, 201, "{made}");
    let oma = made["id"].as_u64().unwrap();
    assert_eq!(l.admin("GET", "/api/users", Value::Null).1["users"].as_array().map(|a| a.len()), Some(3));
    // A change with a password too short is refused whole.
    let (s, v) = l.admin("PATCH", "/api/users/2", json!({"allow_delete": true, "max_age": 6, "allowed_sections": null, "home": false, "password": "123"}));
    assert_eq!(s, 400, "{v}");
    assert!(v["error"].as_str().unwrap_or("").contains("6 characters"), "{v}");
    {
        let db = l.app.db.lock().unwrap();
        let kid = db.user(2).unwrap();
        assert!(!kid.allow_delete && kid.max_age.is_none() && kid.home && kid.allowed_sections == Some(vec![1]),
            "the refused change was kept: delete {}, age {:?}, home {}, sections {:?}", kid.allow_delete, kid.max_age, kid.home, kid.allowed_sections);
    }
    assert_eq!(l.admin("PATCH", "/api/users/2", json!({"pin": "12"})).0, 400);
    assert_eq!(l.admin("PATCH", "/api/users/99", json!({})).0, 404);
    assert_eq!(l.admin("PATCH", "/api/users/1", json!({"admin": false})).0, 400, "the last admin stays");
    let (s, v) = l.admin("PATCH", "/api/users/2", json!({"max_age": 500, "block_unrated": true, "allow_download": false}));
    assert_eq!(s, 200, "{v}");
    assert_eq!(l.app.db.lock().unwrap().user(2).unwrap().max_age, Some(99));
    // Removed with what was theirs, but not oneself.
    assert_eq!(l.admin("DELETE", "/api/users/1", Value::Null).0, 400);
    assert_eq!(l.admin("DELETE", &format!("/api/users/{oma}/tokens"), Value::Null).1["revoked"], 0);
    assert_eq!(l.admin("DELETE", &format!("/api/users/{oma}"), Value::Null).0, 200);
    assert!(l.app.db.lock().unwrap().user(oma).is_none());
    // Invites: made for some days, listed, taken back.
    let (s, inv) = l.admin("POST", "/api/invites", json!({"days": 9999, "note": "Für Bo", "allowed_sections": [1]}));
    assert_eq!(s, 201, "{inv}");
    let code = inv["code"].as_str().unwrap().to_string();
    let left = l.app.db.lock().unwrap().invites.iter().find(|i| i.code == code).map(|i| i.expires_at - i.created_at);
    assert_eq!(left, Some(365 * 86400), "at most a year");
    assert_eq!(l.admin("POST", "/api/invites", json!({"send_mail": true, "email": "nope"})).0, 400);
    assert_eq!(l.admin("GET", "/api/invites", Value::Null).1["invites"].as_array().map(|a| a.len()), Some(1));
    assert_eq!(l.admin("DELETE", &format!("/api/invites/{code}"), Value::Null).0, 200);
    assert!(l.app.db.lock().unwrap().invites.is_empty());
}

#[test]
fn tokens_for_scripts_rotated_and_taken_back() {
    let l = library("admin-tokens");
    let (s, made) = l.kid("POST", "/api/tokens", json!({"device": "Skript"}));
    assert_eq!(s, 201);
    let script = made["token"].as_str().unwrap().to_string();
    let list = l.kid("GET", "/api/tokens", Value::Null).1;
    assert_eq!(list["tokens"].as_array().map(|a| a.len()), Some(2));
    assert_eq!(list["tokens"].as_array().unwrap().iter().filter(|t| t["current"] == true).count(), 1);
    // A new token for this sign-in: the old one stops, the script's goes on.
    let (_, r) = l.send(&script, "POST", "/api/tokens/rotate", json!({}));
    assert_eq!(r["revoked"], 1);
    assert_eq!(l.send(&script, "GET", "/api/tokens", Value::Null).0, 401);
    let fresh = r["token"].as_str().unwrap().to_string();
    assert_eq!(l.kid("GET", "/api/tokens", Value::Null).0, 200);
    // All: every other sign-in ends too.
    let (_, r) = l.send(&fresh, "POST", "/api/tokens/rotate", json!({"all": true}));
    assert_eq!(r["revoked"], 2);
    assert_eq!(l.kid("GET", "/api/tokens", Value::Null).0, 401);
    let newest = r["token"].as_str().unwrap().to_string();
    assert_eq!(l.send(&newest, "DELETE", "/api/tokens/nope", Value::Null).0, 404);
    // Tickets: for a title one may see, an address made for one, or for pictures.
    assert_eq!(l.send(&newest, "GET", "/api/ticket?item=20", Value::Null).0, 404);
    assert_eq!(l.send(&newest, "GET", "/api/ticket?item=10", Value::Null).0, 200);
    assert_eq!(l.send(&newest, "GET", "/api/ticket?path=/api/me", Value::Null).0, 400);
    assert!(l.send(&newest, "GET", "/api/ticket", Value::Null).1["ticket"].as_str().is_some());
    let id = l.send(&newest, "GET", "/api/tokens", Value::Null).1["tokens"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(l.send(&newest, "DELETE", &format!("/api/tokens/{id}"), Value::Null).0, 200);
    assert_eq!(l.send(&newest, "GET", "/api/tokens", Value::Null).0, 401);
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
