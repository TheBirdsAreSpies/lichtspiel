//! Tests of the API routes as the apps use them: playlists, libraries, a title's details, the account.
//! Each sends real requests through `handle` against a small library (see [`library`]).

use super::tests::{ask, test_app};
use super::*;

/// The admin (1) and a profile (2) who may see only "Filme" (1), not "Privat" (2). In "Filme": the movies 10,
/// 11 and 12 and the show 30 with its season 31 and the episodes 32 and 33; in "Privat" the movie 20.
pub(crate) struct Lib { pub app: Arc<App>, pub root: PathBuf, pub admin: String, pub kid: String }

pub(crate) fn library(name: &str) -> Lib {
    let (app, root) = test_app(name);
    let (admin, kid) = {
        let mut db = app.db.lock().unwrap();
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": [], "created_at": 0})).unwrap());
        db.sections.push(serde_json::from_value(json!({"id": 2, "name": "Privat", "kind": "movie", "paths": [], "created_at": 0})).unwrap());
        db.users[1].allowed_sections = Some(vec![1]);
        let add = |db: &mut db::Db, id: u64, section: u64, kind: &str, title: &str, year: u32, parent: Option<u64>, index: Option<u32>| {
            let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": section, "kind": kind, "title": title, "year": year, "added_at": id, "updated_at": 0})).unwrap();
            i.parent_id = parent;
            i.index = index;
            i.sort_title = db::sort_title(title);
            db.items.insert(id, i);
        };
        add(&mut db, 10, 1, "movie", "Heat", 1995, None, None);
        add(&mut db, 11, 1, "movie", "Alien", 1979, None, None);
        add(&mut db, 12, 1, "movie", "Up", 2009, None, None);
        add(&mut db, 20, 2, "movie", "Geheim", 2000, None, None);
        add(&mut db, 30, 1, "show", "Lost", 2004, None, None);
        add(&mut db, 31, 1, "season", "Season 1", 2004, Some(30), Some(1));
        add(&mut db, 32, 1, "episode", "Pilot", 2004, Some(31), Some(1));
        add(&mut db, 33, 1, "episode", "Tabula Rasa", 2004, Some(31), Some(2));
        db.next_id = db.next_id.max(100);
        (crate::api::handlers::new_token(&mut db, 1, "test"), crate::api::handlers::new_token(&mut db, 2, "test"))
    };
    Lib { app, root, admin, kid }
}

impl Lib {
    /// Sends a request as the one with token `tok`; gives the status and the answer's JSON (null when none).
    pub fn send(&self, tok: &str, m: &str, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { String::new() } else { body.to_string() };
        let got = ask(&self.app, &format!("{m} {path} HTTP/1.1\r\nHost: x\r\nX-Token: {tok}\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()));
        let status = got.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
        let json = got.split("\r\n\r\n").nth(1).and_then(|b| serde_json::from_str(b).ok()).unwrap_or(Value::Null);
        (status, json)
    }
    pub fn admin(&self, m: &str, path: &str, body: Value) -> (u16, Value) { self.send(&self.admin, m, path, body) }
    pub fn kid(&self, m: &str, path: &str, body: Value) -> (u16, Value) { self.send(&self.kid, m, path, body) }
}

impl Drop for Lib {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.root); }
}

/// The ids in a MediaContainer's list (`Metadata` or another key).
pub(crate) fn ids(v: &Value, key: &str) -> Vec<u64> {
    v["MediaContainer"][key].as_array().map(|a| a.iter().filter_map(|x| x["ratingKey"].as_str().and_then(|s| s.parse().ok()).or(x["id"].as_u64())).collect()).unwrap_or_default()
}

/// Makes a playlist as `tok` and gives its id.
fn new_list(l: &Lib, tok: &str, body: Value) -> u64 {
    let (s, v) = l.send(tok, "POST", "/playlists", body);
    assert_eq!(s, 201, "{v}");
    v["MediaContainer"]["Metadata"][0]["ratingKey"].as_str().and_then(|s| s.parse().ok()).unwrap_or_else(|| panic!("no id in {v}"))
}
fn list_items(l: &Lib, tok: &str, id: u64, q: &str) -> Vec<u64> {
    let (s, v) = l.send(tok, "GET", &format!("/playlists/{id}/items{q}"), Value::Null);
    assert_eq!(s, 200, "{v}");
    ids(&v, "Metadata")
}

#[test]
fn a_playlist_is_made_with_what_its_owner_may_see_each_episode_once() {
    let l = library("pl-make");
    assert_eq!(l.kid("POST", "/playlists", json!({"title": "  "})).0, 400);
    // A show stands for its episodes; a title of a library the profile may not see is left out.
    let id = new_list(&l, &l.kid, json!({"title": "Abend", "ids": [10, 30, 32, 20]}));
    assert_eq!(list_items(&l, &l.kid, id, ""), vec![10, 32, 33]);
    // Adding: only what is not in it yet, and what may be seen.
    let (s, v) = l.kid("PUT", &format!("/playlists/{id}/items"), json!({"ids": [11, 10, 20]}));
    assert_eq!((s, v["added"].as_u64()), (200, Some(1)), "{v}");
    assert_eq!(list_items(&l, &l.kid, id, ""), vec![10, 32, 33, 11]);
    // Its own filters and sorting: by title, a search.
    assert_eq!(list_items(&l, &l.kid, id, "?sort=title"), vec![11, 10, 32, 33]);
    assert_eq!(list_items(&l, &l.kid, id, "?q=heat"), vec![10]);
}

#[test]
fn entries_are_moved_and_removed_a_show_with_its_episodes() {
    let l = library("pl-move");
    let id = new_list(&l, &l.kid, json!({"title": "Abend", "ids": [10, 11, 12, 30]}));
    // After 12; to the top (after=0); after something not in it: to the end.
    assert_eq!(l.kid("PUT", &format!("/playlists/{id}/items/10/move?after=12"), Value::Null).0, 200);
    assert_eq!(list_items(&l, &l.kid, id, ""), vec![11, 12, 10, 32, 33]);
    l.kid("PUT", &format!("/playlists/{id}/items/10/move?after=0"), Value::Null);
    assert_eq!(list_items(&l, &l.kid, id, ""), vec![10, 11, 12, 32, 33]);
    l.kid("PUT", &format!("/playlists/{id}/items/11/move?after=999"), Value::Null);
    assert_eq!(list_items(&l, &l.kid, id, ""), vec![10, 12, 32, 33, 11]);
    assert_eq!(l.kid("PUT", &format!("/playlists/{id}/items/99/move"), Value::Null).0, 404);
    // One entry, the show (its episodes), several, then all.
    let (s, v) = l.kid("DELETE", &format!("/playlists/{id}/items/12"), Value::Null);
    assert_eq!((s, v["left"].as_u64()), (200, Some(4)));
    assert_eq!(l.kid("DELETE", &format!("/playlists/{id}/items/30"), Value::Null).1["removed"], 2);
    assert_eq!(l.kid("DELETE", &format!("/playlists/{id}/items/12"), Value::Null).0, 404, "removed twice");
    assert_eq!(l.kid("POST", &format!("/playlists/{id}/items/remove"), json!({})).0, 400, "nothing said");
    assert_eq!(l.kid("DELETE", &format!("/playlists/{id}/items?all=1"), Value::Null).1["removed"], 2);
    assert_eq!(list_items(&l, &l.kid, id, ""), Vec::<u64>::new());
}

#[test]
fn someone_elses_playlist_is_seen_only_when_shared_and_changed_only_by_its_owner_or_an_admin() {
    let l = library("pl-owner");
    let mine = new_list(&l, &l.admin, json!({"title": "Admin", "ids": [10]}));
    let seen = |tok: &str| { let (_, v) = l.send(tok, "GET", "/playlists", Value::Null); v["MediaContainer"]["Metadata"].as_array().unwrap().iter().filter_map(|p| p["title"].as_str().map(String::from)).collect::<Vec<_>>() };
    assert!(!seen(&l.kid).contains(&"Admin".to_string()));
    assert_eq!(l.kid("GET", &format!("/playlists/{mine}"), Value::Null).0, 404);
    assert_eq!(l.kid("GET", &format!("/playlists/{mine}/items"), Value::Null).0, 404);
    l.admin("PUT", &format!("/playlists/{mine}"), json!({"shared": true}));
    assert!(seen(&l.kid).contains(&"Admin".to_string()));
    // Shared, but still the admin's.
    for (m, path, body) in [("PUT", format!("/playlists/{mine}"), json!({"title": "Meins"})), ("PUT", format!("/playlists/{mine}/items"), json!({"ids": [11]})),
        ("DELETE", format!("/playlists/{mine}/items/10"), Value::Null), ("PUT", format!("/playlists/{mine}/items/10/move"), Value::Null), ("DELETE", format!("/playlists/{mine}"), Value::Null)] {
        assert_eq!(l.kid(m, &path, body).0, 403, "{m} {path}");
    }
    // A copy is the profile's own, a manual list, with what is in it now.
    let (s, v) = l.kid("POST", &format!("/playlists/{mine}/copy"), Value::Null);
    assert_eq!(s, 201, "{v}");
    let copy = v["id"].as_u64().unwrap();
    assert_eq!(list_items(&l, &l.kid, copy, ""), vec![10]);
    assert!(seen(&l.kid).contains(&"Admin (copy)".to_string()));
    // The admin may change and delete the profile's list.
    assert_eq!(l.admin("PUT", &format!("/playlists/{copy}/items"), json!({"ids": [11]})).0, 200);
    assert_eq!(l.admin("DELETE", &format!("/playlists/{copy}"), Value::Null).0, 200);
    assert_eq!(l.kid("GET", &format!("/playlists/{copy}"), Value::Null).0, 404);
}

#[test]
fn a_smart_playlist_fills_itself_from_its_rules_for_each_one_who_sees_it() {
    let l = library("pl-smart");
    let rules = json!({"match_all": true, "rules": [{"field": "year", "op": "lt", "value": 2005}], "sort": "year", "limit": null, "sections": []});
    let (s, v) = l.admin("POST", "/playlists/preview", json!({"query": rules}));
    assert_eq!(s, 200, "{v}");
    assert_eq!(ids(&v, "Metadata"), vec![11, 10, 20, 32, 33]);
    let id = new_list(&l, &l.admin, json!({"title": "Alt", "kind": "smart", "query": rules, "shared": true}));
    l.admin("PUT", &format!("/playlists/{id}"), json!({"shared": true}));
    // The profile sees only what it may.
    assert_eq!(list_items(&l, &l.kid, id, ""), vec![11, 10, 32, 33]);
    // It cannot be filled or emptied by hand.
    assert_eq!(l.admin("PUT", &format!("/playlists/{id}/items"), json!({"ids": [12]})).0, 400);
    assert_eq!(l.admin("DELETE", &format!("/playlists/{id}/items/10"), Value::Null).0, 400);
    // New rules.
    let (s, _) = l.admin("PUT", &format!("/playlists/{id}"), json!({"query": {"match_all": true, "rules": [{"field": "title", "op": "contains", "value": "a"}], "sort": "title"}}));
    assert_eq!(s, 200);
    assert_eq!(list_items(&l, &l.admin, id, ""), vec![11, 10, 33]);
    assert_eq!(l.admin("POST", "/playlists/preview", json!({"query": {"rules": "x"}})).0, 400);
}

#[test]
fn a_change_that_is_refused_changes_nothing() {
    let l = library("pl-refused");
    let id = new_list(&l, &l.admin, json!({"title": "Abend", "ids": [10]}));
    // Rules for a manual list: refused, and its title and description stay.
    let (s, _) = l.admin("PUT", &format!("/playlists/{id}"), json!({"title": "Neu", "summary": "x", "pinned": true, "query": {"rules": []}}));
    assert_eq!(s, 400);
    let (_, v) = l.admin("GET", &format!("/playlists/{id}"), Value::Null);
    let p = &v["MediaContainer"]["Metadata"][0];
    assert_eq!((p["title"].as_str(), p["summary"].as_str()), (Some("Abend"), Some("")), "{p}");
    // Unreadable rules for a smart list: refused, the old ones stay.
    let smart = new_list(&l, &l.admin, json!({"title": "Smart", "kind": "smart", "query": {"rules": [{"field": "year", "op": "gt", "value": 2000}]}}));
    assert_eq!(l.admin("PUT", &format!("/playlists/{smart}"), json!({"title": "Kaputt", "query": {"rules": 5}})).0, 400);
    assert_eq!(list_items(&l, &l.admin, smart, ""), vec![32, 33, 12]);
    let (_, v) = l.admin("GET", &format!("/playlists/{smart}"), Value::Null);
    assert_eq!(v["MediaContainer"]["Metadata"][0]["title"], "Smart");
}

#[test]
fn the_playlists_of_one_library_and_their_filters() {
    let l = library("pl-section");
    let movies = new_list(&l, &l.admin, json!({"title": "Filme", "ids": [10, 11]}));
    let private = new_list(&l, &l.admin, json!({"title": "Privat", "ids": [20]}));
    let (_, v) = l.admin("GET", "/playlists?section=2", Value::Null);
    let titles: Vec<&str> = v["MediaContainer"]["Metadata"].as_array().unwrap().iter().filter_map(|p| p["title"].as_str()).collect();
    assert!(titles.contains(&"Privat") && !titles.contains(&"Filme"), "{titles:?}");
    let (s, v) = l.admin("GET", &format!("/playlists/{movies}/filters"), Value::Null);
    assert_eq!((s, v["MediaContainer"]["type"].as_str()), (200, Some("movie")), "{v}");
    let years = v["MediaContainer"]["Filter"].as_array().unwrap().iter().find(|f| f["filter"] == "year").map(|f| f["values"].clone()).unwrap_or_default();
    assert!(years.to_string().contains("1995") && !years.to_string().contains("2000"), "{years}");
    let _ = private;
    // The default playlists cannot be deleted.
    let default = l.app.db.lock().unwrap().playlists.iter().find(|p| p.is_default()).map(|p| p.id);
    if let Some(d) = default { assert_eq!(l.admin("DELETE", &format!("/playlists/{d}"), Value::Null).0, 400); }
}

// ---- libraries

/// A path as a query value.
fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

#[test]
fn a_library_is_added_with_folders_that_exist_and_only_by_an_admin() {
    let l = library("lib-add");
    let dir = l.root.join("media-neu");
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.to_string_lossy().to_string();
    assert_eq!(l.kid("POST", "/library/sections?scan=0", json!({"name": "X", "type": "movie", "paths": [d]})).0, 403);
    assert_eq!(l.admin("POST", "/library/sections?scan=0", json!({"name": "X", "type": "comics", "paths": [d]})).0, 400);
    assert_eq!(l.admin("POST", "/library/sections?scan=0", json!({"name": "X", "type": "movie", "paths": []})).0, 400);
    let (s, v) = l.admin("POST", "/library/sections?scan=0", json!({"name": "X", "type": "movie", "paths": [l.root.join("gibt-es-nicht").to_string_lossy()]}));
    assert_eq!(s, 400);
    assert!(v["error"].as_str().unwrap_or("").starts_with("Folder not found"), "{v}");
    // Without a name: one after its kind; the folders also one per line.
    let (s, v) = l.admin("POST", "/library/sections?scan=0", json!({"type": "show", "paths": format!("{d}\n")}));
    assert_eq!(s, 201, "{v}");
    assert_eq!(v["title"], "TV Shows");
    // The profile sees only its library; the admin all three.
    assert_eq!(ids(&l.kid("GET", "/library/sections", Value::Null).1, "Directory").len(), 1);
    assert_eq!(ids(&l.admin("GET", "/library/sections", Value::Null).1, "Directory").len(), 3);
    assert_eq!(l.kid("GET", "/library/sections/2", Value::Null).0, 404);
}

#[test]
fn a_librarys_settings_change_and_a_refused_change_changes_nothing() {
    let l = library("lib-put");
    let get = |id: u64| l.admin("GET", &format!("/library/sections/{id}"), Value::Null).1;
    let (s, v) = l.admin("PUT", "/library/sections/1", json!({"credits_detection": false, "scan_interval_minutes": 60}));
    assert_eq!(s, 200, "{v}");
    assert_eq!((get(1)["creditsDetection"].as_bool(), get(1)["scanIntervalMinutes"].as_u64()), (Some(false), Some(60)));
    // null = the server's, 0 = never; under 5 minutes or text refused.
    l.admin("PUT", "/library/sections/1", json!({"scan_interval_minutes": null}));
    assert!(get(1)["scanIntervalMinutes"].is_null());
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"scan_interval_minutes": 0})).0, 200);
    for bad in [json!(2), json!("60"), json!(99999)] {
        assert_eq!(l.admin("PUT", "/library/sections/1", json!({"name": "Kino", "credits_detection": true, "scan_interval_minutes": bad})).0, 400, "{bad}");
    }
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"name": "Kino", "language": "xx-XX"})).0, 400);
    let now = get(1);
    assert_eq!((now["title"].as_str(), now["creditsDetection"].as_bool(), now["scanIntervalMinutes"].as_u64()), (Some("Filme"), Some(false), Some(0)), "a refused change changed it: {now}");
    // A folder that is not there is refused too.
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"paths": [l.root.join("weg").to_string_lossy()]})).0, 400);
    assert_eq!(l.kid("PUT", "/library/sections/1", json!({"name": "Meins"})).0, 403);
}

#[test]
fn removing_a_library_takes_its_titles_with_it() {
    let l = library("lib-del");
    assert_eq!(l.kid("DELETE", "/library/sections/2", Value::Null).0, 403);
    assert_eq!(l.admin("DELETE", "/library/sections/2", Value::Null).0, 200);
    let db = l.app.db.lock().unwrap();
    assert!(!db.items.contains_key(&20) && db.items.contains_key(&10));
    assert_eq!(db.sections.len(), 1);
}

#[test]
fn a_scan_of_one_folder_only_inside_the_library() {
    let l = library("lib-scan");
    let media = l.root.join("media");
    std::fs::create_dir_all(media.join("Neu")).unwrap();
    l.app.db.lock().unwrap().sections[0].paths = vec![media.to_string_lossy().to_string()];
    let outside = l.root.join("anderswo");
    std::fs::create_dir_all(&outside).unwrap();
    let q = |p: &std::path::Path| format!("/library/sections/1/refresh?wait=1&path={}", enc(&p.to_string_lossy()));
    assert_eq!(l.admin("POST", &q(&outside), Value::Null).0, 400);
    assert_eq!(l.admin("POST", &q(&media.join("..").join("anderswo")), Value::Null).0, 400);
    let (s, v) = l.admin("POST", &q(&media.join("Neu")), Value::Null);
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["files"], 0);
    assert_eq!(l.kid("POST", "/library/sections/1/refresh", Value::Null).0, 403);
}

#[test]
fn a_persons_titles_are_only_those_one_may_see() {
    let l = library("lib-person");
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, role) in [(10u64, "Neil"), (20, "Er selbst"), (11, "")] {
            let cast = if role.is_empty() { json!([{"name": "Sigourney Weaver", "key": "sw"}]) } else { json!([{"name": "Robert De Niro", "key": "rdn", "role": role}]) };
            db.items.get_mut(&id).unwrap().extra.insert("cast".into(), cast);
        }
    }
    let (s, v) = l.kid("GET", "/library/people/rdn", Value::Null);
    assert_eq!(s, 200);
    assert_eq!(v["name"], "Robert De Niro");
    let titles: Vec<(&str, &str)> = v["Metadata"].as_array().unwrap().iter().map(|m| (m["title"].as_str().unwrap(), m["role"].as_str().unwrap_or(""))).collect();
    assert_eq!(titles, vec![("Heat", "Neil")]);
    assert_eq!(l.admin("GET", "/library/people/rdn", Value::Null).1["size"], 2);
    // By name too (another details source), newest first.
    assert_eq!(l.admin("GET", "/library/people/x?name=robert%20de%20niro", Value::Null).1["size"], 2);
    assert_eq!(l.kid("GET", "/library/people/..%2Fx/thumb", Value::Null).0, 404);
}

// ---- a title's details

fn give_file(l: &Lib, id: u64) {
    let mut db = l.app.db.lock().unwrap();
    let it = db.items.get_mut(&id).unwrap();
    it.file = Some(db::MediaFile { path: format!("/m/{id}.mkv"), container: "matroska".into(), ..Default::default() });
    it.duration_ms = 6_000_000;
}

#[test]
fn details_changed_by_hand_are_kept_and_only_by_an_admin() {
    let l = library("it-edit");
    assert_eq!(l.kid("PUT", "/library/metadata/10", json!({"title": "X"})).0, 403);
    let (s, v) = l.admin("PUT", "/library/metadata/10", json!({"title": " Heat ", "year": "1996", "rating": "8.5", "genres": "Krimi, , Drama", "directors": "Michael Mann", "edition": " Director's Cut "}));
    assert_eq!(s, 200, "{v}");
    let db = l.app.db.lock().unwrap();
    let it = &db.items[&10];
    assert_eq!((it.title.as_str(), it.year, it.rating), ("Heat", Some(1996), Some(8.5)));
    assert_eq!(it.genres, vec!["Krimi", "Drama"]);
    assert_eq!((it.extra["directors"].clone(), it.extra["edition"].clone()), (json!(["Michael Mann"]), json!("Director's Cut")));
    for k in ["title", "year", "rating", "genres", "directors"] { assert!(it.locked.iter().any(|x| x == k), "{k} not locked: {:?}", it.locked); }
    drop(db);
    // Unlocked again on request; an empty year or rating clears it.
    l.admin("PUT", "/library/metadata/10", json!({"unlock": true, "year": "", "rating": null}));
    let db = l.app.db.lock().unwrap();
    assert_eq!((db.items[&10].year, db.items[&10].rating), (None, None));
}

#[test]
fn a_year_or_rating_that_is_not_one_is_refused_and_changes_nothing() {
    let l = library("it-bad");
    for body in [json!({"title": "Neu", "year": "199o"}), json!({"title": "Neu", "rating": "acht"}), json!({"title": "Neu", "rating": 15}), json!({"title": "Neu", "year": -3}),
        json!({"title": "Neu", "language_override": "klingonisch"})] {
        let (s, v) = l.admin("PUT", "/library/metadata/10", body.clone());
        assert_eq!(s, 400, "{body} → {v}");
    }
    let db = l.app.db.lock().unwrap();
    let it = &db.items[&10];
    assert_eq!((it.title.as_str(), it.year, it.rating), ("Heat", Some(1995), None), "a refused change changed it");
    assert!(it.locked.is_empty(), "{:?}", it.locked);
}

#[test]
fn a_shows_seasons_and_its_episodes_in_order() {
    let l = library("it-tree");
    let (s, v) = l.kid("GET", "/library/metadata/30/children", Value::Null);
    assert_eq!((s, ids(&v, "Metadata")), (200, vec![31]));
    assert_eq!(v["MediaContainer"]["parentTitle"], "Lost");
    assert_eq!(ids(&l.kid("GET", "/library/metadata/30/allLeaves", Value::Null).1, "Metadata"), vec![32, 33]);
    // Not for the profile: what it may not see is not there.
    assert_eq!(l.kid("GET", "/library/metadata/20", Value::Null).0, 403);
    assert_eq!(l.kid("GET", "/library/metadata/20/children", Value::Null).0, 403);
    assert_eq!(l.admin("GET", "/library/metadata/20", Value::Null).0, 200);
}

#[test]
fn credits_and_intro_set_by_hand_and_given_back() {
    let l = library("it-markers");
    give_file(&l, 32);
    let (s, v) = l.admin("PUT", "/library/metadata/32/markers", json!({"credits": [5_400_000], "intro": [60_000, 120_000]}));
    assert_eq!(s, 200, "{v}");
    let (_, m) = l.kid("GET", "/library/metadata/32/markers", Value::Null);
    assert_eq!((m["source"].as_str(), m["introSource"].as_str(), m["intro"].clone()), (Some("manual"), Some("manual"), json!([60000, 120000])), "{m}");
    // An intro that ends before it starts, or anything else, is refused; nothing changes.
    for body in [json!({"intro": [120_000, 60_000]}), json!({"credits": [1], "intro": [5]}), json!({"credits": "x"}), json!({})] {
        assert_eq!(l.admin("PUT", "/library/metadata/32/markers", body.clone()).0, 400, "{body}");
    }
    assert_eq!(l.kid("GET", "/library/metadata/32/markers", Value::Null).1["intro"], json!([60000, 120000]));
    // null: back to what was found.
    l.admin("PUT", "/library/metadata/32/markers", json!({"credits": null, "intro": null}));
    let (_, m) = l.kid("GET", "/library/metadata/32/markers", Value::Null);
    assert!(m["intro"].is_null() && m["source"] != "manual", "{m}");
    assert_eq!(l.admin("PUT", "/library/metadata/30/markers", json!({"credits": [1]})).0, 400, "a show has no credits");
    assert_eq!(l.kid("PUT", "/library/metadata/32/markers", json!({"credits": [1]})).0, 403);
}

#[test]
fn versions_merged_and_split_again_for_good() {
    let l = library("it-merge");
    for i in [10, 11, 12, 32] { give_file(&l, i); }
    assert_eq!(l.admin("POST", "/api/merge", json!({"ids": [10]})).0, 400);
    assert_eq!(l.admin("POST", "/api/merge", json!({"ids": [10, 32]})).0, 400, "a movie with an episode");
    assert_eq!(l.admin("POST", "/api/merge", json!({"ids": [30, 10]})).0, 400, "into a show");
    assert_eq!(l.admin("POST", "/api/merge", json!({"ids": [10, 999]})).0, 404);
    assert_eq!(l.kid("POST", "/api/merge", json!({"ids": [10, 11]})).0, 403);
    // 12 is a version of 11 already: it moves along to 10.
    l.app.db.lock().unwrap().items.get_mut(&12).unwrap().extra.insert("version_of".into(), json!(11));
    let (s, v) = l.admin("POST", "/api/merge", json!({"ids": ["10", 11]}));
    assert_eq!((s, v["merged"].as_u64()), (200, Some(2)), "{v}");
    assert_eq!(l.app.db.lock().unwrap().items[&12].version_of(), Some(10));
    // One split off; then the rest. The next scan must not merge them again.
    assert_eq!(l.admin("POST", "/library/metadata/10/split?version=12", Value::Null).1["split"], 1);
    assert_eq!(l.admin("POST", "/library/metadata/10/split", Value::Null).1["split"], 1);
    let db = l.app.db.lock().unwrap();
    assert!([11, 12].iter().all(|i| db.items[i].version_of().is_none() && db.items[i].extra.get("no_merge") == Some(&json!(true))));
}
