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
        let (head, mut body) = got.split_once("\r\n\r\n").map(|(h, b)| (h.to_ascii_lowercase(), b.to_string())).unwrap_or_default();
        if head.contains("transfer-encoding: chunked") {
            // Size line, part, size line, part …, 0.
            let (mut rest, mut whole) = (body.as_str(), String::new());
            while let Some((size, after)) = rest.split_once("\r\n") {
                let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
                if n == 0 || after.len() < n { break; }
                whole.push_str(&after[..n]);
                rest = after[n..].trim_start_matches("\r\n");
            }
            body = whole;
        }
        let json = serde_json::from_str(&body).unwrap_or(Value::Null);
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
fn a_librarys_details_sources_are_switched_and_ordered() {
    let l = library("lib-sources");
    let get = || l.admin("GET", "/library/sections/1", Value::Null).1;
    let shown = |v: &Value| v["sources"].as_array().unwrap().iter().map(|s| format!("{}{}", s["id"].as_str().unwrap(), if s["on"] == true { "" } else { " off" })).collect::<Vec<_>>();
    assert_eq!((shown(&get()), get()["sourcesOwn"].as_bool()), (vec!["tmdb".to_string(), "wikidata".into(), "omdb".into(), "plugins".into()], Some(false)));
    let (s, v) = l.admin("PUT", "/library/sections/1", json!({"sources": ["wikidata", "TMDB", "wikidata"]}));
    assert_eq!(s, 200, "{v}");
    assert_eq!(shown(&get()), vec!["wikidata", "tmdb", "omdb off", "plugins off"]);
    // TVmaze is for shows; something else than a list is refused, and changes nothing.
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"sources": ["tvmaze"]})).0, 400);
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"sources": "tmdb"})).0, 400);
    assert_eq!(shown(&get()), vec!["wikidata", "tmdb", "omdb off", "plugins off"]);
    // null: all again, in the usual order.
    l.admin("PUT", "/library/sections/1", json!({"sources": null}));
    assert_eq!((get()["sourcesOwn"].as_bool(), get()["sources"][0]["id"].as_str()), (Some(false), Some("tmdb")));
    assert_eq!(l.kid("PUT", "/library/sections/1", json!({"sources": []})).0, 403);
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

// ---- the account

/// Gives the admin the password "geheim1".
fn admin_password(l: &Lib) {
    let (h, s) = crate::accounts::auth::hash_password("geheim1");
    let mut db = l.app.db.lock().unwrap();
    db.users[0].password_hash = h;
    db.users[0].salt = s;
}

#[test]
fn ones_own_name_mail_and_settings() {
    let l = library("acc-profile");
    let (s, v) = l.kid("GET", "/api/me", Value::Null);
    assert_eq!((s, v["username"].as_str(), v["admin"].as_bool()), (200, Some("kid"), Some(false)));
    assert_eq!(l.kid("POST", "/api/me/profile", json!({"email": "kein mail"})).0, 400);
    let (s, v) = l.kid("POST", "/api/me/profile", json!({"full_name": format!("  {}  ", "K".repeat(100)), "email": " kid@example.com "}));
    assert_eq!((s, v["email"].as_str()), (200, Some("kid@example.com")));
    assert_eq!(v["full_name"].as_str().unwrap().chars().count(), 80);
    // Settings: merged; null removes one; keys that are not names are left out.
    l.kid("POST", "/api/me/prefs", json!({"theme": "dark", "speed": "1.5", "bad key": "x", "": "y"}));
    l.kid("POST", "/api/me/prefs", json!({"speed": null, "lang": "de"}));
    let prefs = l.kid("GET", "/api/me", Value::Null).1["prefs"].clone();
    assert_eq!(prefs, json!({"theme": "dark", "lang": "de"}));
    assert_eq!(l.kid("POST", "/api/me/prefs", json!(["x"])).0, 400);
    // At most 64; one already there can still be changed.
    let many: serde_json::Map<String, Value> = (0..80).map(|i| (format!("k{i}"), json!("v"))).collect();
    l.kid("POST", "/api/me/prefs", Value::Object(many));
    assert_eq!(l.app.db.lock().unwrap().users[1].prefs.len(), 64);
    l.kid("POST", "/api/me/prefs", json!({"theme": "light"}));
    assert_eq!(l.app.db.lock().unwrap().users[1].prefs["theme"], "light");
    // Not someone else's: the admin's settings stay empty.
    assert!(l.app.db.lock().unwrap().users[0].prefs.is_empty());
}

#[test]
fn the_sidebar_keeps_short_keys_only() {
    let l = library("acc-sidebar");
    let (s, v) = l.kid("PUT", "/api/me/sidebar", json!({"order": ["s1", "playlists", 5, "x".repeat(41)], "hidden": ["p:wrapped"]}));
    assert_eq!(s, 200);
    assert_eq!(v["sidebar"], json!({"order": ["s1", "playlists"], "hidden": ["p:wrapped"]}));
    assert_eq!(l.kid("GET", "/api/me", Value::Null).1["sidebar"], v["sidebar"]);
}

#[test]
fn a_new_password_needs_the_old_one_and_six_letters() {
    let l = library("acc-password");
    admin_password(&l);
    assert_eq!(l.admin("POST", "/api/me/password", json!({"old": "falsch", "new": "neues-pw"})).0, 403);
    assert_eq!(l.admin("POST", "/api/me/password", json!({"old": "geheim1", "new": "kurz"})).0, 400);
    assert_eq!(l.admin("POST", "/api/me/password", json!({"old": "geheim1", "new": "neues-pw"})).0, 200);
    let db = l.app.db.lock().unwrap();
    assert!(crate::accounts::auth::verify("neues-pw", &db.users[0].salt, &db.users[0].password_hash));
}

#[test]
fn two_step_sign_in_switched_on_with_a_code_and_off_with_password_and_code() {
    let l = library("acc-2fa");
    admin_password(&l);
    assert_eq!(l.admin("POST", "/api/me/2fa/enable", json!({"code": "123456"})).0, 400, "before the setup");
    let (s, v) = l.admin("POST", "/api/me/2fa/setup", Value::Null);
    assert_eq!(s, 200);
    let secret = v["secret"].as_str().unwrap().to_string();
    assert!(v["uri"].as_str().unwrap().starts_with("otpauth://totp/") && v["qr"].as_str().unwrap().contains("<svg"), "{v}");
    let code = |s: &str| crate::accounts::totp::code_now(s, now());
    let wrong = format!("{:06}", (code(&secret).parse::<u32>().unwrap() + 500_000) % 1_000_000);
    assert_eq!(l.admin("POST", "/api/me/2fa/enable", json!({"code": wrong})).0, 400);
    assert!(l.app.db.lock().unwrap().users[0].totp_secret.is_empty());
    assert_eq!(l.admin("POST", "/api/me/2fa/enable", json!({"code": code(&secret)})).0, 200);
    assert_eq!(l.app.db.lock().unwrap().users[0].totp_secret, secret);
    // Off: the password and a code are both needed.
    assert_eq!(l.admin("POST", "/api/me/2fa/disable", json!({"password": "falsch", "code": code(&secret)})).0, 403);
    assert_eq!(l.admin("POST", "/api/me/2fa/disable", json!({"password": "geheim1", "code": wrong})).0, 403);
    assert_eq!(l.admin("POST", "/api/me/2fa/disable", json!({"password": "geheim1", "code": code(&secret)})).0, 200);
    assert!(l.app.db.lock().unwrap().users[0].totp_secret.is_empty());
}

#[test]
fn signing_out_ends_only_this_device() {
    let l = library("acc-logout");
    let other = crate::api::handlers::new_token(&mut l.app.db.lock().unwrap(), 2, "tv");
    assert_eq!(l.kid("POST", "/api/logout", Value::Null).0, 200);
    assert_eq!(l.kid("GET", "/api/me", Value::Null).0, 401);
    assert_eq!(l.send(&other, "GET", "/api/me", Value::Null).0, 200);
    assert_eq!(l.admin("GET", "/api/me", Value::Null).0, 200);
}

#[test]
fn the_api_docs_and_filter_lists() {
    let l = library("acc-docs");
    let (s, v) = l.kid("GET", "/api/docs", Value::Null);
    assert_eq!(s, 200);
    assert!(v["routes"].as_array().unwrap().len() > 50 && v["groups"].as_array().unwrap().iter().all(|g| g["routes"].as_array().is_some_and(|r| !r.is_empty())), "a group without routes");
    let (_, f) = l.kid("GET", "/api/filters", Value::Null);
    assert!(f["fields"].as_array().unwrap().iter().any(|x| x["field"] == "year") && f["operators"].as_array().unwrap().len() > 3);
    assert_eq!(l.kid("GET", "/mcp", Value::Null).0, 405);
}

// ---- history, problem reports, deleting files, the trash, watching together

#[test]
fn a_titles_history_everyones_for_an_admin_ones_own_otherwise() {
    let l = library("act-history");
    {
        let mut db = l.app.db.lock().unwrap();
        for (u, i, at) in [(1u64, 32u64, 100u64), (2, 33, 200), (2, 10, 300), (1, 20, 400)] {
            db.history.push(db::PlayEvent { user_id: u, item_id: i, at, manual: false });
        }
    }
    let seen = |r: (u16, Value)| r.1["history"].as_array().unwrap().iter().map(|e| e["at"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(seen(l.admin("GET", "/library/metadata/30/history", Value::Null)), vec![200, 100], "the show: its episodes, newest first");
    assert_eq!(seen(l.kid("GET", "/library/metadata/30/history", Value::Null)), vec![200]);
    assert_eq!(l.kid("GET", "/library/metadata/20/history", Value::Null).0, 403);
}

#[test]
fn problems_reported_and_dealt_with_by_an_admin() {
    let l = library("act-reports");
    assert_eq!(l.kid("POST", "/library/metadata/10/report", json!({"kind": "smell"})).0, 400);
    assert_eq!(l.kid("POST", "/library/metadata/20/report", json!({"kind": "audio"})).0, 403);
    let (s, v) = l.kid("POST", "/library/metadata/32/report", json!({"kind": "subtitles", "note": format!(" {} ", "x".repeat(3000))}));
    assert_eq!(s, 201, "{v}");
    let rid = v["id"].as_u64().unwrap();
    assert_eq!(l.kid("GET", "/api/reports", Value::Null).0, 403);
    let (_, r) = l.admin("GET", "/api/reports", Value::Null);
    let first = &r["reports"][0];
    assert_eq!((r["open"].as_u64(), first["kind"].as_str(), first["item"]["grandparentTitle"].as_str(), first["note"].as_str().unwrap().len()), (Some(1), Some("subtitles"), Some("Lost"), 2000));
    l.admin("PUT", &format!("/api/reports/{rid}"), json!({"resolved": true}));
    assert_eq!(l.admin("GET", "/api/reports?open=1", Value::Null).1["size"], 0);
    assert_eq!(l.admin("DELETE", &format!("/api/reports/{rid}"), Value::Null).0, 200);
    assert_eq!(l.admin("DELETE", &format!("/api/reports/{rid}"), Value::Null).0, 404);
    // Not more than 50 open at a time.
    for _ in 0..crate::api::actions::REPORTS_OPEN_MAX { l.kid("POST", "/library/metadata/10/report", Value::Null); }
    assert_eq!(l.kid("POST", "/library/metadata/10/report", Value::Null).0, 429);
}

#[test]
fn files_are_deleted_only_when_allowed_and_only_inside_the_library() {
    let l = library("act-delete");
    let media = l.root.join("media");
    std::fs::create_dir_all(&media).unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        db.sections[0].paths = vec![media.to_string_lossy().to_string()];
        db.settings.allow_media_deletion = false;
        for (id, path) in [(10u64, media.join("Heat.mkv")), (11, l.root.join("Alien.mkv")), (32, media.join("Lost 1.mkv")), (33, media.join("Lost 2.mkv"))] {
            std::fs::write(&path, "x").unwrap();
            db.items.get_mut(&id).unwrap().file = Some(db::MediaFile { path: path.to_string_lossy().to_string(), ..Default::default() });
        }
    }
    assert_eq!(l.admin("DELETE", "/library/metadata/10", Value::Null).0, 403, "switched off in the settings");
    l.app.db.lock().unwrap().settings.allow_media_deletion = true;
    assert_eq!(l.kid("DELETE", "/library/metadata/10", Value::Null).0, 403, "a profile without the right");
    let (s, v) = l.admin("DELETE", "/library/metadata/10", Value::Null);
    assert_eq!((s, v["deleted"].as_u64()), (200, Some(1)), "{v}");
    assert!(!media.join("Heat.mkv").exists() && !l.app.db.lock().unwrap().items.contains_key(&10));
    // A file outside the library's folders stays, and so does its title.
    let (s, _) = l.admin("DELETE", "/library/metadata/11", Value::Null);
    assert_eq!(s, 500);
    assert!(l.root.join("Alien.mkv").exists() && l.app.db.lock().unwrap().items.contains_key(&11));
    // A show: its episodes' files, and the empty season and show go too.
    l.app.db.lock().unwrap().users[1].allow_delete = true;
    let (s, v) = l.kid("DELETE", "/library/metadata/30", Value::Null);
    assert_eq!((s, v["deleted"].as_u64(), v["removed"].as_u64()), (200, Some(2), Some(4)), "{v}");
    assert!(![30, 31, 32, 33].iter().any(|i| l.app.db.lock().unwrap().items.contains_key(i)));
    assert_eq!(l.kid("DELETE", "/library/metadata/20", Value::Null).0, 404, "what the profile may not see");
}

#[test]
fn duplicates_side_by_side_and_the_worse_copy_deleted_with_what_hangs_on_it_moved() {
    let l = library("act-duplicates");
    let media = l.root.join("media");
    std::fs::create_dir_all(&media).unwrap();
    let list = new_list(&l, &l.admin, json!({"title": "Krimis"}));
    {
        let mut db = l.app.db.lock().unwrap();
        db.sections[0].paths = vec![media.to_string_lossy().to_string()];
        let file = |name: &str, w: u32, h: u32, ch: u32| {
            let path = media.join(name);
            std::fs::write(&path, "x").unwrap();
            serde_json::from_value::<db::MediaFile>(json!({"path": path.to_string_lossy(), "size": 1, "modified": 0, "container": "mkv", "probed": true,
                "streams": [{"kind": "video", "index": 0, "codec": "hevc", "width": w, "height": h}, {"kind": "audio", "index": 1, "codec": "ac3", "language": "deu", "channels": ch}]})).unwrap()
        };
        db.items.get_mut(&10).unwrap().file = Some(file("Heat.mkv", 1920, 1080, 6));
        // Another copy in 4K, and a 720p version merged into the first.
        let mut four_k = db.items.get(&10).unwrap().clone();
        four_k.id = 13;
        four_k.file = Some(file("Heat.2160p.mkv", 3840, 2160, 6));
        db.items.insert(13, four_k);
        let mut small = db.items.get(&10).unwrap().clone();
        small.id = 14;
        small.file = Some(file("Heat.720p.mkv", 1280, 720, 2));
        small.extra.insert("version_of".into(), json!(10));
        db.items.insert(14, small);
        db.items.get_mut(&11).unwrap().file = Some(file("Alien.mkv", 1920, 1080, 6));
        // What hangs on the copy that goes: the profile watched it and rated it, it is in a playlist and the history.
        db.views.insert("2:10".into(), serde_json::from_value(json!({"view_count": 1, "last_viewed_at": 5, "rating": 8.0})).unwrap());
        db.views.insert("2:13".into(), serde_json::from_value(json!({"view_count": 1, "last_viewed_at": 3})).unwrap());
        db.history.push(serde_json::from_value(json!({"user_id": 2, "item_id": 10, "at": 5})).unwrap());
        db.playlists.iter_mut().find(|p| p.id == list).unwrap().items = vec![12, 10, 13];
    }
    assert_eq!(l.kid("GET", "/api/duplicates", Value::Null).0, 403, "only for admins");
    let (s, v) = l.admin("GET", "/api/duplicates", Value::Null);
    assert_eq!((s, v["size"].as_u64()), (200, Some(1)), "{v}");
    let g = &v["groups"][0];
    let copies: Vec<u64> = g["copies"].as_array().unwrap().iter().map(|c| c["id"].as_u64().unwrap()).collect();
    assert_eq!((g["id"].as_u64(), g["title"].as_str(), g["best"].as_u64(), copies), (Some(13), Some("Heat"), Some(13), vec![13, 10, 14]), "the best first: {g}");
    assert_eq!((g["copies"][0]["resolution"].as_str(), g["copies"][1]["watchedBy"].as_u64(), g["copies"][1]["playlists"].as_u64()), (Some("4k"), Some(1), Some(1)));
    assert_eq!(l.admin("GET", "/api/duplicates?section=2", Value::Null).1["size"], 0);
    // Not both kept and deleted; nothing outside the group.
    assert_eq!(l.admin("POST", "/api/duplicates/resolve", json!({"keep": 13, "remove": [13]})).0, 400);
    assert_eq!(l.admin("POST", "/api/duplicates/resolve", json!({"keep": 13, "remove": [11]})).0, 400);
    let (s, v) = l.admin("POST", "/api/duplicates/resolve", json!({"keep": 13, "remove": [10]}));
    assert_eq!((s, v["kept"].as_u64(), v["removed"].as_u64(), v["deleted"].as_u64()), (200, Some(13), Some(1), Some(1)), "{v}");
    assert!(!media.join("Heat.mkv").exists() && media.join("Heat.2160p.mkv").exists());
    {
        let db = l.app.db.lock().unwrap();
        assert!(!db.items.contains_key(&10));
        assert_eq!(db.items.get(&14).unwrap().version_of(), Some(13), "the version goes with the one kept");
        let st = db.view(2, 13);
        assert_eq!((st.view_count, st.last_viewed_at, st.rating), (2, 5, Some(8.0)), "the viewings add up, the rating comes along");
        assert!(db.views.get("2:10").is_none());
        assert_eq!(db.history[0].item_id, 13);
        assert_eq!(db.playlists.iter().find(|p| p.id == list).unwrap().items, vec![12, 13], "in the playlist once");
    }
    // The 4K one with its merged 720p version is still more than one copy, until marked as meant to be.
    assert_eq!(l.admin("GET", "/api/duplicates", Value::Null).1["size"], 1);
    assert_eq!(l.admin("POST", "/api/duplicates/keep", json!({"ids": [13, 14]})).1["marked"], 2);
    assert_eq!(l.admin("GET", "/api/duplicates", Value::Null).1["size"], 0);
    l.app.db.lock().unwrap().settings.duplicate_cleanup = false;
    assert_eq!(l.admin("GET", "/api/duplicates", Value::Null).0, 403, "switched off in the settings");
}

#[test]
fn a_channel_runs_for_everyone_with_what_they_may_see_and_watching_on_it_leaves_no_resume_point() {
    let l = library("channels");
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, minutes) in [(10, 120), (11, 110), (20, 90), (32, 40), (33, 45)] {
            let it = db.items.get_mut(&id).unwrap();
            it.duration_ms = minutes * 60_000;
            it.file = Some(db::MediaFile { path: format!("/m/{id}.mkv"), ..Default::default() });
            if id < 30 { it.genres = vec!["Krimi".into()]; }
        }
    }
    // Made by an admin only, of something there is.
    assert_eq!(l.kid("POST", "/api/channels", json!({"name": "Krimi", "source": "genre", "value": "Krimi"})).0, 403);
    assert_eq!(l.admin("POST", "/api/channels", json!({"name": "Leer", "source": "genre", "value": "Western"})).0, 400);
    assert_eq!(l.admin("POST", "/api/channels", json!({"name": "", "source": "genre", "value": "Krimi"})).0, 400);
    let (s, v) = l.admin("POST", "/api/channels", json!({"name": "Krimi-Abend", "source": "genre", "value": "krimi"}));
    assert_eq!(s, 200, "{v}");
    // It began now: the first by year is on, from its start.
    assert_eq!((v["now"]["item"]["title"].as_str(), v["next"]["item"]["title"].as_str()), (Some("Alien"), Some("Heat")), "{v}");
    let (s, v) = l.admin("POST", "/api/channels", json!({"name": "Lost", "source": "show", "value": 30}));
    assert_eq!((s, v["label"].as_str(), v["now"]["item"]["title"].as_str()), (200, Some("Lost"), Some("Pilot")), "{v}");
    // The kid gets them too, without what they may not see (Geheim is in a library they have not).
    let (_, v) = l.kid("GET", "/api/channels/1?hours=8", Value::Null);
    let guide: Vec<&str> = v["channel"]["guide"].as_array().unwrap().iter().map(|g| g["item"]["title"].as_str().unwrap()).collect();
    assert!(!guide.contains(&"Geheim") && guide.starts_with(&["Alien", "Heat", "Alien"]), "{guide:?}");
    let (_, v) = l.admin("GET", "/api/channels/1?hours=8", Value::Null);
    let guide: Vec<&str> = v["channel"]["guide"].as_array().unwrap().iter().map(|g| g["item"]["title"].as_str().unwrap()).collect();
    assert!(guide.starts_with(&["Alien", "Heat", "Geheim"]), "{guide:?}");
    // All channels' guides at once, only when asked for.
    let (_, v) = l.kid("GET", "/api/channels?hours=8", Value::Null);
    let all = v["channels"].as_array().unwrap();
    assert!(all.len() == 2 && all.iter().all(|c| c["guide"].as_array().unwrap().len() > 2), "{v}");
    assert!(!all[0]["guide"].to_string().contains("Geheim"));
    assert!(l.kid("GET", "/api/channels", Value::Null).1["channels"][0]["guide"].is_null());
    let (_, v) = l.kid("GET", "/api/channels", Value::Null);
    assert_eq!((v["channels"].as_array().map(|a| a.len()), v["can_edit"].as_bool()), (Some(2), Some(false)), "{v}");
    // Watched on a channel to its end: counted as played, but no resume point and not watched.
    l.kid("POST", "/:/timeline?ratingKey=11&time=600000&state=playing&channel=1", Value::Null);
    l.kid("POST", "/:/timeline?ratingKey=11&time=6600000&state=stopped&channel=1", Value::Null);
    let view = l.app.db.lock().unwrap().view(2, 11);
    assert_eq!((view.view_offset_ms, view.view_count), (0, 0));
    // With "Channels mark watched": switched on late (a few minutes played) still not; played nearly whole, watched.
    l.app.db.lock().unwrap().settings.channels_mark_watched = true;
    l.kid("POST", "/:/timeline?ratingKey=11&time=6000000&state=playing&channel=1", Value::Null);
    l.kid("POST", "/:/timeline?ratingKey=11&time=6600000&state=stopped&channel=1", Value::Null);
    assert_eq!(l.app.db.lock().unwrap().view(2, 11).view_count, 0, "joined late");
    l.kid("POST", "/:/timeline?ratingKey=11&time=60000&state=playing&channel=1", Value::Null);
    l.app.playing.lock().unwrap().get_mut("2:11").unwrap().watched_ms = 105 * 60_000;
    l.kid("POST", "/:/timeline?ratingKey=11&time=6600000&state=stopped&channel=1", Value::Null);
    let view = l.app.db.lock().unwrap().view(2, 11);
    assert_eq!((view.view_offset_ms, view.view_count), (0, 1), "seen from its beginning");
    // Suggestions: collections of three or more (not the genre with only three movies, nor the show already there).
    {
        let mut db = l.app.db.lock().unwrap();
        for id in [10, 11, 12] {
            let it = db.items.get_mut(&id).unwrap();
            it.extra.insert("collections".into(), json!(["Klassiker"]));
            it.duration_ms = 100 * 60_000;
            it.file = Some(db::MediaFile { path: format!("/m/{id}.mkv"), ..Default::default() });
        }
    }
    assert_eq!(l.kid("GET", "/api/channels/suggestions", Value::Null).0, 403);
    let (_, v) = l.admin("GET", "/api/channels/suggestions", Value::Null);
    assert_eq!(v["suggestions"], json!([{"name": "Klassiker", "source": "collection", "value": "Klassiker", "shuffle": false, "count": 3}]));
    // Changed and removed by an admin.
    assert_eq!(l.admin("PATCH", "/api/channels/1", json!({"name": "Krimis", "shuffle": true})).1["name"], "Krimis");
    assert_eq!(l.kid("DELETE", "/api/channels/1", Value::Null).0, 403);
    assert_eq!(l.admin("DELETE", "/api/channels/1", Value::Null).0, 200);
    assert_eq!(l.admin("GET", "/api/channels/1", Value::Null).0, 404);
    // Switched off: no channels.
    l.app.db.lock().unwrap().settings.channels = false;
    assert_eq!(l.kid("GET", "/api/channels", Value::Null).0, 404);
}

#[test]
fn screen_time_is_set_by_an_admin_and_stops_a_profile_when_used_up() {
    let l = library("screen-time");
    // Set by an admin; a time that is not one, or a bedtime with one end only, is refused.
    assert_eq!(l.kid("PATCH", "/api/users/2", json!({"screen_time": {"minutes": 30}})).0, 403);
    assert_eq!(l.admin("PATCH", "/api/users/2", json!({"screen_time": {"bedtime": "abends", "until": "07:00"}})).0, 400);
    assert_eq!(l.admin("PATCH", "/api/users/2", json!({"screen_time": {"bedtime": "20:00"}})).0, 400);
    let (s, v) = l.admin("PATCH", "/api/users/2", json!({"screen_time": {"minutes": 30, "weekend_minutes": null, "bedtime": "", "until": ""}}));
    assert_eq!((s, &v["screen_time"]), (200, &json!({"minutes": 30, "weekend_minutes": null, "bedtime": "", "until": ""})), "{v}");
    // With time left the progress report says how much.
    let (_, v) = l.kid("POST", "/:/timeline?ratingKey=10&time=60000&state=playing", Value::Null);
    assert_eq!((v["ok"].as_bool(), v["minutesLeft"].as_u64()), (Some(true), Some(30)), "{v}");
    // Used up today: nothing starts, and the next report stops the player.
    l.app.db.lock().unwrap().sessions.push(db::PlaySession { user_id: 2, item_id: 11, at: db::now(), watched_ms: 31 * 60_000 });
    let (s, v) = l.kid("GET", "/library/metadata/10/decision", Value::Null);
    assert_eq!((s, v["screenTime"].as_bool(), v["error"].as_str()), (403, Some(true), Some("Today's screen time is used up. See you tomorrow!")), "{v}");
    let (_, v) = l.kid("POST", "/:/timeline?ratingKey=10&time=70000&state=playing", Value::Null);
    assert_eq!((v["stopped"].as_bool(), v["screenTime"].as_bool()), (Some(true), Some(true)), "{v}");
    assert!(l.app.playing.lock().unwrap().is_empty(), "the play has ended");
    // Not for an admin, and not with the switch off.
    assert_ne!(l.admin("GET", "/library/metadata/10/decision", Value::Null).0, 403);
    l.app.db.lock().unwrap().settings.screen_time = false;
    assert_ne!(l.kid("GET", "/library/metadata/10/decision", Value::Null).0, 403);
    // Taken away again with null.
    l.app.db.lock().unwrap().settings.screen_time = true;
    assert_eq!(l.admin("PATCH", "/api/users/2", json!({"screen_time": null})).1["screen_time"]["minutes"], Value::Null);
    assert_ne!(l.kid("GET", "/library/metadata/10/decision", Value::Null).0, 403);
}

#[test]
fn the_trash_takes_out_only_what_is_missing() {
    let l = library("act-trash");
    {
        let mut db = l.app.db.lock().unwrap();
        for i in [11u64, 32, 33] { db.items.get_mut(&i).unwrap().extra.insert(crate::library::scanner::MISSING.into(), json!(1)); }
    }
    let (s, v) = l.admin("POST", "/library/sections/1/emptyTrash", Value::Null);
    assert_eq!((s, v["removed"].as_u64()), (200, Some(5)), "11, both episodes, the season and the show: {v}");
    assert!(l.app.db.lock().unwrap().items.contains_key(&10));
    assert_eq!(l.admin("POST", "/library/sections/9/emptyTrash", Value::Null).0, 409);
}

#[test]
fn watching_together_a_room_its_people_and_invitations() {
    let l = library("act-together");
    for i in [10, 11, 20] { give_file(&l, i); }
    assert_eq!(l.admin("POST", "/api/together", json!({"item": "30"})).0, 400, "a show has no video");
    assert_eq!(l.kid("POST", "/api/together", json!({"item": "20"})).0, 403);
    // A room for a movie the profile may not see: it cannot join or be asked in.
    let (s, v) = l.admin("POST", "/api/together", json!({"item": "20", "position": "-5"}));
    assert_eq!((s, v["position"].as_u64(), v["paused"].as_bool()), (201, Some(0), Some(true)), "{v}");
    let private = v["code"].as_str().unwrap().to_string();
    assert_eq!(l.kid("GET", &format!("/api/together/{private}"), Value::Null).0, 403);
    assert_eq!(l.admin("POST", &format!("/api/together/{private}/invite"), json!({"users": [2]})).1["invited"], 0);
    // One for Heat: asked in, seen in the list, joins.
    let code = l.admin("POST", "/api/together", json!({"item": 10})).1["code"].as_str().unwrap().to_string();
    assert_eq!(l.kid("POST", &format!("/api/together/{code}"), json!({"paused": false})).0, 403, "not in it yet");
    let people = l.admin("GET", &format!("/api/together/{code}/people"), Value::Null).1;
    assert_eq!(people["people"].as_array().unwrap().iter().map(|p| p["id"].as_u64().unwrap()).collect::<Vec<_>>(), vec![2]);
    assert_eq!(l.admin("POST", &format!("/api/together/{code}/invite"), json!({"users": [2, 1, 99]})).1["invited"], 1);
    let inv = l.kid("GET", "/api/together/invites", Value::Null).1;
    assert_eq!((inv["invites"][0]["code"].as_str(), inv["invites"][0]["title"].as_str(), inv["invites"][0]["by"].as_str()), (Some(code.as_str()), Some("Heat"), Some("admin")), "{inv}");
    let (_, room) = l.kid("GET", &format!("/api/together/{code}"), Value::Null);
    assert_eq!(room["members"].as_array().unwrap().len(), 2);
    assert!(l.kid("GET", "/api/together/invites", Value::Null).1["invites"].as_array().unwrap().is_empty(), "still asked after joining");
    // Play from 1 minute on: everyone follows; another video only one everyone in it may see.
    let (_, r) = l.kid("POST", &format!("/api/together/{code}"), json!({"position": 60000, "paused": false}));
    assert_eq!((r["paused"].as_bool(), r["by"].as_str(), r["seq"].as_u64()), (Some(false), Some("kid"), Some(2)));
    assert!(l.admin("GET", &format!("/api/together/{code}"), Value::Null).1["position"].as_u64().unwrap() >= 60000);
    assert_eq!(l.kid("POST", &format!("/api/together/{code}"), json!({"item": 20})).0, 404);
    assert_eq!(l.kid("POST", &format!("/api/together/{code}"), json!({"item": "11"})).1["item"], 11);
    // Leaving: the last one out ends it.
    l.kid("DELETE", &format!("/api/together/{code}"), Value::Null);
    l.admin("DELETE", &format!("/api/together/{code}"), Value::Null);
    assert_eq!(l.admin("GET", &format!("/api/together/{code}"), Value::Null).0, 404);
}

#[test]
fn guests_watch_along_in_a_room_with_a_name_only_as_long_as_it_plays_their_title() {
    let l = library("act-guest-room");
    for i in [10, 11, 20, 32, 33] { give_file(&l, i); }
    // Someone who is no admin asks guests in: only from inside the room.
    let code = l.kid("POST", "/api/together", json!({"item": 32})).1["code"].as_str().unwrap().to_string();
    let guest = format!("/api/together/{code}/guest");
    assert_eq!(l.admin("POST", &guest, json!({})).0, 403, "not in the room");
    assert!(l.kid("GET", &guest, Value::Null).1["guest"].is_null());
    let (s, v) = l.kid("POST", &guest, json!({}));
    assert_eq!((s, v["guest"]["control"].as_bool()), (200, Some(false)), "{v}");
    let gcode = v["guest"]["link"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    let at = format!("/api/guest-room/{gcode}");
    // The guest sees the title and joins with a name; a second one of that name gets a number.
    let (s, v) = l.send("", "GET", &at, Value::Null);
    assert_eq!((s, v["title"].as_str(), v["episodeTitle"].as_str(), v["playing"].as_bool()), (200, Some("Lost"), Some("Pilot"), Some(false)), "{v}");
    assert!(v.get("audio").is_none() && !v.to_string().contains(".mp4"), "{v}");
    assert_eq!(l.send("", "POST", &format!("{at}/join"), json!({"name": " "})).0, 400);
    let (s, v) = l.send("", "POST", &format!("{at}/join"), json!({"name": "Oma"}));
    assert_eq!((s, v["name"].as_str(), v["audio"].is_array()), (200, Some("Oma"), true), "{v}");
    let key = v["key"].as_str().unwrap().to_string();
    assert_eq!(l.send("", "POST", &format!("{at}/join"), json!({"key": key})).1["key"].as_str(), Some(key.as_str()), "the same guest again");
    assert_eq!(l.send("", "POST", &format!("{at}/join"), json!({"name": "Oma"})).1["name"], "Oma 2");
    let (_, room) = l.kid("GET", &format!("/api/together/{code}"), Value::Null);
    let names: Vec<&str> = room["members"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["kid", "Oma", "Oma 2"], "{room}");
    // They follow; steering only when the room lets them.
    let update = |b: Value| l.send("", "POST", &format!("{at}/update"), b);
    assert_eq!(update(json!({"key": key, "paused": false})).0, 403);
    l.kid("POST", &guest, json!({"control": true}));
    assert_eq!(update(json!({"key": "wrong", "paused": false})).0, 403);
    assert_eq!(update(json!({"key": key, "position": 5000, "paused": true})).0, 200);
    let (_, room) = l.kid("GET", &format!("/api/together/{code}"), Value::Null);
    assert_eq!((room["by"].as_str(), room["position"].as_u64()), (Some("Oma"), Some(5000)), "{room}");
    // The video only with their key.
    assert_eq!(l.send("", "GET", &format!("{at}/wrong/stream/decision"), Value::Null).0, 404);
    assert_eq!(l.send("", "GET", &format!("{at}/{key}/stream/decision"), Value::Null).0, 200);
    // On to the next episode: the guest goes along. Another title: they wait, and get nothing of it.
    l.kid("POST", &format!("/api/together/{code}"), json!({"item": 33}));
    let (_, v) = l.send("", "GET", &format!("{at}?key={key}&item=32"), Value::Null);
    assert_eq!((v["item"].as_u64(), v["episodeTitle"].as_str()), (Some(33), Some("Tabula Rasa")), "{v}");
    assert!(l.send("", "GET", &format!("{at}?key={key}&item=33"), Value::Null).1.get("title").is_none(), "known already");
    l.kid("POST", &format!("/api/together/{code}"), json!({"item": 10}));
    let (_, v) = l.send("", "GET", &format!("{at}?key={key}"), Value::Null);
    assert!(v["room"]["elsewhere"] == true && v["item"].is_null() && !v.to_string().contains("Heat"), "{v}");
    assert_eq!(l.send("", "GET", &format!("{at}/{key}/stream/decision"), Value::Null).0, 404);
    assert_eq!(l.send("", "GET", &format!("{at}/poster"), Value::Null).0, 404);
    l.kid("POST", &format!("/api/together/{code}"), json!({"item": 32}));
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 200);
    // Only admins may ask guests in: the profile's link ends at once, and they are told so.
    l.app.db.lock().unwrap().settings.guest_rooms_all = false;
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 404);
    assert_eq!(l.kid("POST", &guest, json!({})).0, 403);
    assert_eq!((l.kid("GET", "/api/me", Value::Null).1["guest_rooms"].as_bool(), l.admin("GET", "/api/me", Value::Null).1["guest_rooms"].as_bool()), (Some(false), Some(true)));
    l.app.db.lock().unwrap().settings.guest_rooms_all = true;
    // Nor may a profile in kids mode.
    l.app.db.lock().unwrap().users[1].kids = true;
    assert_eq!(l.kid("POST", &guest, json!({})).0, 403);
    l.app.db.lock().unwrap().users[1].kids = false;
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 200);
    // The room over: so is the link.
    l.kid("DELETE", &format!("/api/together/{code}"), Value::Null);
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 404);
}

// ---- a library's pages

#[test]
fn a_librarys_titles_sorted_paged_and_by_first_letter() {
    let l = library("br-all");
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, t) in [(40u64, "Ärger"), (41, "12 Monkeys"), (42, "Zodiac")] {
            let mut i: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": t, "year": 2000, "added_at": id, "updated_at": 0})).unwrap();
            i.sort_title = db::sort_title(t);
            db.items.insert(id, i);
        }
    }
    let (s, v) = l.kid("GET", "/library/sections/1/all", Value::Null);
    assert_eq!(s, 200);
    let all = ids(&v, "Metadata");
    assert_eq!(all.len(), 6, "only the movies: {all:?}");
    assert_eq!(v["MediaContainer"]["librarySectionTitle"], "Filme");
    let (_, p) = l.kid("GET", "/library/sections/1/all?offset=2&limit=2", Value::Null);
    assert_eq!((ids(&p, "Metadata"), p["MediaContainer"]["totalSize"].as_u64()), (all[2..4].to_vec(), Some(6)));
    let (_, y) = l.kid("GET", "/library/sections/1/all?sort=year:desc", Value::Null);
    assert_eq!(ids(&y, "Metadata")[0], 12);
    // Where each letter's titles are in that list: they add up, and Ä is under A.
    let (_, f) = l.kid("GET", "/library/sections/1/firstCharacter", Value::Null);
    let runs = f["MediaContainer"]["Directory"].as_array().unwrap();
    assert_eq!(runs.iter().map(|r| r["size"].as_u64().unwrap()).sum::<u64>(), 6);
    assert!(runs.iter().any(|r| r["key"] == "#") && runs.iter().filter(|r| r["key"] == "A").map(|r| r["size"].as_u64().unwrap()).sum::<u64>() == 2, "{runs:?}");
    for r in runs {
        let (_, one) = l.kid("GET", &format!("/library/sections/1/all?offset={}&limit={}", r["start"], r["size"]), Value::Null);
        let titles: Vec<String> = one["MediaContainer"]["Metadata"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap().to_string()).collect();
        let key = r["key"].as_str().unwrap();
        assert!(titles.iter().all(|t| { let c = t.chars().next().unwrap().to_uppercase().next().unwrap(); if key == "#" { !c.is_alphabetic() } else { c.to_string() == key || (key == "A" && c == 'Ä') } }), "{key}: {titles:?}");
    }
    for path in ["all", "firstCharacter", "genres", "collections", "filters"] {
        assert_eq!(l.kid("GET", &format!("/library/sections/2/{path}"), Value::Null).0, 403, "{path}");
    }
    assert_eq!(l.admin("GET", "/library/sections/9/all", Value::Null).0, 404);
}

#[test]
fn genres_collections_and_a_collection_on_the_home_page() {
    let l = library("br-genres");
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, g, c) in [(10u64, vec!["Krimi", "Drama"], "Mann"), (11, vec!["Horror"], "Alien"), (12, vec!["Drama"], "Mann")] {
            let it = db.items.get_mut(&id).unwrap();
            it.genres = g.into_iter().map(String::from).collect();
            if !c.is_empty() { it.extra.insert("collections".into(), json!([c])); }
        }
    }
    let (_, g) = l.kid("GET", "/library/sections/1/genres", Value::Null);
    assert_eq!(g["MediaContainer"]["Directory"], json!([{"title": "Drama", "count": 2}, {"title": "Horror", "count": 1}, {"title": "Krimi", "count": 1}]));
    assert_eq!(g["MediaContainer"]["years"], json!([1979, 1995, 2004, 2009]));
    let (_, c) = l.kid("GET", "/library/sections/1/collections", Value::Null);
    let names: Vec<&str> = c["MediaContainer"]["Metadata"].as_array().unwrap().iter().filter_map(|x| x["title"].as_str()).collect();
    assert_eq!(names, vec!["Mann"], "Alien has one title: too few for a collection");
    // On the home page: a pinned smart list of the profile's own; off again removes it.
    assert_eq!(l.kid("PUT", "/library/sections/1/collections/home", json!({"title": " "})).0, 400);
    assert_eq!(l.kid("PUT", "/library/sections/2/collections/home", json!({"title": "Mann"})).0, 403);
    assert_eq!(l.kid("PUT", "/library/sections/1/collections/home", json!({"title": "Mann", "on": true})).1["onHome"], true);
    let mine = |db: &db::Db| db.playlists.iter().filter(|p| p.owner_id == 2 && p.pinned).count();
    assert_eq!(mine(&l.app.db.lock().unwrap()), 1);
    l.kid("PUT", "/library/sections/1/collections/home", json!({"title": "Mann", "on": true}));
    assert_eq!(mine(&l.app.db.lock().unwrap()), 1, "twice on is still one row");
    l.kid("PUT", "/library/sections/1/collections/home?on=0", json!({"title": "Mann"}));
    assert_eq!(mine(&l.app.db.lock().unwrap()), 0);
}

#[test]
fn a_librarys_filters_count_what_is_left() {
    let l = library("br-filters");
    let (s, v) = l.kid("GET", "/library/sections/1/filters", Value::Null);
    assert_eq!((s, v["MediaContainer"]["type"].as_str()), (200, Some("movie")));
    let year = |v: &Value| v["MediaContainer"]["Filter"].as_array().unwrap().iter().find(|f| f["filter"] == "year").map(|f| f["values"].to_string()).unwrap_or_default();
    assert!(year(&v).contains("1979") && year(&v).contains("2009") && !year(&v).contains("2004"), "a show's year among the movies: {}", year(&v));
    let shows = l.kid("GET", "/library/sections/1/filters?type=show", Value::Null).1;
    assert!(year(&shows).contains("2004") && !year(&shows).contains("1979"), "{}", year(&shows));
}

#[test]
fn related_rows_for_a_title() {
    let l = library("br-related");
    {
        let mut db = l.app.db.lock().unwrap();
        for id in [10u64, 11, 12] { db.items.get_mut(&id).unwrap().genres = vec!["Drama".into()]; }
        db.items.get_mut(&20).unwrap().genres = vec!["Drama".into()];
    }
    let (s, v) = l.kid("GET", "/library/metadata/10/related", Value::Null);
    assert_eq!(s, 200, "{v}");
    let shown: Vec<u64> = v["MediaContainer"]["Hub"].as_array().unwrap().iter().flat_map(|h| ids(&json!({"MediaContainer": h}), "Metadata")).collect();
    assert!(!shown.contains(&10) && !shown.contains(&20), "itself or what the profile may not see: {shown:?}");
    assert_eq!(l.kid("GET", "/library/metadata/20/related", Value::Null).0, 403);
}

// ---- Trakt, Plex sync, what the server is busy with

#[test]
fn trakt_set_up_by_an_admin_the_secret_never_shown() {
    let l = library("cn-trakt");
    let (_, v) = l.kid("GET", "/api/trakt", Value::Null);
    assert_eq!((v["configured"].as_bool(), v["connected"].as_bool()), (Some(false), Some(false)));
    assert_eq!(l.kid("POST", "/api/trakt/connect", Value::Null).0, 400, "not set up yet");
    assert_eq!(l.kid("POST", "/api/trakt/poll", Value::Null).0, 400, "not started");
    assert_eq!(l.kid("PUT", "/api/trakt", json!({"client_id": "x"})).0, 403);
    let (s, v) = l.admin("PUT", "/api/trakt", json!({"client_id": " id1 ", "client_secret": " geheimes-secret ", "interval_minutes": 1, "sync_ratings": true}));
    assert_eq!(s, 200, "{v}");
    assert_eq!((v["configured"].as_bool(), v["client_id"].as_str(), v["interval_minutes"].as_u64(), v["sync_ratings"].as_bool()), (Some(true), Some("id1"), Some(10), Some(true)));
    assert!(!v.to_string().contains("geheimes-secret"), "the secret is shown: {v}");
    // An empty secret keeps the old one.
    l.admin("PUT", "/api/trakt", json!({"client_secret": "  "}));
    assert_eq!(l.admin("GET", "/api/trakt", Value::Null).1["client_secret_hint"], v["client_secret_hint"]);
    let (_, kid) = l.kid("GET", "/api/trakt", Value::Null);
    assert!(kid.get("client_id").is_none() && kid.get("accounts").is_none(), "{kid}");
    assert_eq!(l.kid("POST", "/api/trakt/disconnect", Value::Null).0, 200, "not connected: nothing to do");
}

#[test]
fn plex_sync_settings_a_refused_change_saves_nothing() {
    let l = library("cn-plex");
    assert_eq!(l.kid("GET", "/api/plex-sync", Value::Null).0, 403);
    let (s, v) = l.admin("PUT", "/api/plex-sync", json!({"url": " http://plex:32400 ", "interval_minutes": 0, "direction": "from_plex", "path_map": [{"from": "/data", "to": "/volume1"}, {"from": "", "to": "/x"}]}));
    assert_eq!(s, 200, "{v}");
    assert_eq!((v["url"].as_str(), v["interval_minutes"].as_u64(), v["direction"].as_str(), v["path_map"].as_array().unwrap().len()), (Some("http://plex:32400"), Some(1), Some("from_plex"), 1));
    for body in [json!({"url": "http://neu", "direction": "sideways"}), json!({"url": "", "enabled": true}), json!({"url": "http://neu", "accounts": [{"user_id": 99, "token": "t"}]}),
        json!({"url": "http://neu", "accounts": [{"user_id": 2}]}), json!({"url": "http://neu", "accounts": [{"token": "t"}]})] {
        assert_eq!(l.admin("PUT", "/api/plex-sync", body.clone()).0, 400, "{body}");
    }
    let (_, now) = l.admin("GET", "/api/plex-sync", Value::Null);
    assert_eq!((now["url"].as_str(), now["direction"].as_str(), now["enabled"].as_bool()), (Some("http://plex:32400"), Some("from_plex"), Some(false)), "{now}");
}

#[test]
fn what_the_server_is_busy_with() {
    let l = library("cn-activity");
    assert_eq!(l.kid("GET", "/api/activity", Value::Null).0, 403);
    assert_eq!(l.kid("POST", "/api/job/cancel", Value::Null).0, 403);
    let (s, v) = l.admin("GET", "/api/activity", Value::Null);
    assert_eq!((s, v["job"].clone(), v["scanning"].clone()), (200, Value::Null, json!([])));
    assert_eq!(l.admin("POST", "/api/job/cancel", Value::Null).0, 409, "nothing runs");
    // A job running: shown with what is still to come; another one is refused.
    *l.app.job.lock().unwrap() = Some(("Analyzing".into(), 1, 3));
    *l.app.job_items.lock().unwrap() = ("Analyzing".into(), vec!["Heat".into(), "Alien".into(), "Up".into()], vec![10, 11, 12]);
    let (_, v) = l.admin("GET", "/api/activity", Value::Null);
    assert_eq!((v["job"]["label"].as_str(), v["job"]["items"].clone(), v["next"]["held"].as_str()), (Some("Analyzing"), json!(["Alien", "Up"]), Some("job")), "{v}");
    assert_eq!(l.admin("POST", "/api/imdb-ratings/refresh", Value::Null).0, 409);
    let (_, st) = l.kid("GET", "/api/metadata/status", Value::Null);
    assert!(st.is_object(), "{st}");
    *l.app.job.lock().unwrap() = None;
}

// ---- downloads

#[test]
fn downloads_original_at_once_converted_queued_only_with_the_right() {
    let l = library("dl");
    let media = l.root.join("media");
    std::fs::create_dir_all(&media).unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        db.sections[0].paths = vec![media.to_string_lossy().to_string()];
        for (id, name) in [(10u64, "Heat.mkv"), (32, "Lost 1.mkv"), (33, "Lost 2.mkv")] {
            std::fs::write(media.join(name), "video").unwrap();
            db.items.get_mut(&id).unwrap().file = Some(db::MediaFile { path: media.join(name).to_string_lossy().to_string(), container: "matroska".into(), size: 5, bitrate: 40_000_000, ..Default::default() });
        }
    }
    assert_eq!(l.kid("POST", "/api/downloads", json!({"ids": []})).0, 400);
    assert_eq!(l.kid("POST", "/api/downloads", json!({"ids": [10], "quality": "8k"})).0, 400);
    assert_eq!(l.kid("POST", "/api/downloads", json!({"ids": [20]})).0, 404, "what the profile may not see");
    assert_eq!(l.kid("POST", "/api/downloads", json!({"ids": [11]})).0, 400, "no file");
    // The original: ready at once, under a name of its own; the show is its episodes.
    let (s, v) = l.kid("POST", "/api/downloads", json!({"ids": ["10", 30]}));
    assert_eq!((s, v["ready"].as_u64(), v["added"].as_u64()), (201, Some(3), Some(3)), "{v}");
    assert_eq!(l.kid("POST", "/api/downloads", json!({"ids": [10]})).1["already"], 1);
    let (_, list) = l.kid("GET", "/api/downloads", Value::Null);
    assert_eq!((list["size"].as_u64(), list["ready"].as_u64()), (Some(3), Some(3)));
    let heat = list["downloads"].as_array().unwrap().iter().find(|d| d["item"]["id"] == 10).unwrap()["id"].as_u64().unwrap();
    let got = ask(&l.app, &format!("GET /api/downloads/{heat}/file HTTP/1.1\r\nHost: x\r\nX-Token: {}\r\nConnection: close\r\n\r\n", l.kid));
    assert!(got.starts_with("HTTP/1.1 200") && got.contains("Heat (1995).mkv") && got.ends_with("video"), "{got}");
    // Someone else's is not found; the admin sees everyone's with ?all=1.
    assert_eq!(l.admin("GET", "/api/downloads", Value::Null).1["size"], 0);
    assert_eq!(l.admin("GET", "/api/downloads?all=1", Value::Null).1["size"], 3);
    // Converted: queued; not for a profile that may not have videos converted.
    l.app.db.lock().unwrap().users[1].allow_transcode = Some(false);
    let (s, v) = l.kid("POST", "/api/downloads", json!({"ids": [10], "quality": "720p-2"}));
    assert_eq!((s, v["error"].is_string()), (403, true), "{v}");
    let (s, v) = l.admin("POST", "/api/downloads", json!({"ids": [10], "quality": "720p-2"}));
    assert_eq!((s, v["queued"].as_u64()), (201, Some(1)), "{v}");
    let mine = l.admin("GET", "/api/downloads", Value::Null).1["downloads"][0]["id"].as_u64().unwrap();
    assert_eq!(l.admin("GET", &format!("/api/downloads/{mine}/file"), Value::Null).0, 409, "not ready yet");
    assert_eq!(l.admin("POST", &format!("/api/downloads/{mine}/retry"), Value::Null).0, 409, "only a failed one");
    // A profile without the right to download.
    l.app.db.lock().unwrap().users[1].allow_download = Some(false);
    assert_eq!(l.kid("POST", "/api/downloads", json!({"ids": [10]})).0, 403);
    assert_eq!(l.kid("GET", &format!("/api/downloads/{heat}/file"), Value::Null).0, 403);
}

#[test]
fn downloads_removed_one_or_several_failed_ones_tried_again() {
    let l = library("dl-remove");
    {
        let mut db = l.app.db.lock().unwrap();
        for (id, user, state) in [(1u64, 2u64, "ready"), (2, 2, "failed"), (3, 2, "queued"), (4, 1, "ready")] {
            db.downloads.push(db::Download { id, user_id: user, item_id: 10, quality: "720p-2".into(), state: state.into(), original: false, size: 0, error: "x".into(), created_at: 0, finished_at: 0 });
        }
    }
    std::fs::create_dir_all(l.app.downloads_dir()).unwrap();
    std::fs::write(crate::playback::downloads::copy_path(&l.app, 1), "x").unwrap();
    assert_eq!(l.kid("POST", "/api/downloads/4/retry", Value::Null).0, 404, "the admin's");
    assert_eq!(l.kid("POST", "/api/downloads/2/retry", Value::Null).0, 200);
    let states = |l: &Lib| l.app.db.lock().unwrap().downloads.iter().map(|d| (d.id, d.state.clone())).collect::<Vec<_>>();
    assert_eq!(states(&l)[1], (2, "queued".to_string()));
    assert_eq!(l.kid("DELETE", "/api/downloads/4", Value::Null).0, 404);
    // The finished ones (ready or failed) of one's own; the copy goes with it.
    let (_, v) = l.kid("DELETE", "/api/downloads", Value::Null);
    assert_eq!(v["removed"], 1);
    assert!(!crate::playback::downloads::copy_path(&l.app, 1).exists());
    assert_eq!(states(&l), vec![(2, "queued".into()), (3, "queued".into()), (4, "ready".into())]);
    assert_eq!(l.kid("DELETE", "/api/downloads?state=all", Value::Null).1["removed"], 2);
    assert_eq!(l.admin("DELETE", "/api/downloads/4", Value::Null).0, 200);
    assert!(states(&l).is_empty());
}

// ---- pictures

/// A real PNG of one pixel, as base64.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

fn raw_get(l: &Lib, tok: &str, path: &str) -> String {
    ask(&l.app, &format!("GET {path} HTTP/1.1\r\nHost: x\r\nX-Token: {tok}\r\nConnection: close\r\n\r\n"))
}

#[test]
fn pictures_chosen_by_hand_kept_shown_and_taken_away_again() {
    let l = library("pic");
    // Without a poster or a video: a drawn stand-in with its title.
    let got = raw_get(&l, &l.kid, "/library/metadata/11/thumb");
    assert!(got.starts_with("HTTP/1.1 200") && got.to_ascii_lowercase().contains("content-type: image/svg+xml") && got.contains("Alien"), "{}", got.lines().next().unwrap_or(""));
    assert_eq!(l.kid("PUT", "/library/metadata/11/image/poster", json!({"data": PIXEL})).0, 403);
    assert_eq!(l.admin("PUT", "/library/metadata/11/image/cover", json!({"data": PIXEL})).0, 404);
    assert_eq!(l.admin("PUT", "/library/metadata/11/image/poster", json!({"data": "aGFsbG8="})).0, 415, "not a picture");
    assert_eq!(l.admin("PUT", "/library/metadata/11/image/poster", json!({"data": "!!"})).0, 400);
    assert_eq!(l.admin("PUT", "/library/metadata/11/image/poster", json!({"url": "file:///etc/passwd"})).0, 400);
    // As a data: URL; locked, so a refresh keeps it; shown as the poster.
    let (s, v) = l.admin("PUT", "/library/metadata/11/image/poster", json!({"data": format!("data:image/png;base64,{PIXEL}")}));
    assert_eq!(s, 200, "{v}");
    assert!(l.app.db.lock().unwrap().items[&11].locked.contains(&"poster".to_string()));
    assert!(raw_get(&l, &l.kid, "/library/metadata/11/thumb").to_ascii_lowercase().contains("content-type: image/png"));
    // A logo: shown at its own address; taken away, there is none.
    l.admin("PUT", "/library/metadata/11/image/logo", json!({"data": PIXEL}));
    assert!(raw_get(&l, &l.kid, "/library/metadata/11/logo").starts_with("HTTP/1.1 200"));
    assert_eq!(l.admin("DELETE", "/library/metadata/11/image/logo", Value::Null).0, 200);
    assert_eq!(l.kid("GET", "/library/metadata/11/logo", Value::Null).0, 404);
    l.admin("DELETE", "/library/metadata/11/image/poster", Value::Null);
    let it = l.app.db.lock().unwrap().items[&11].clone();
    assert!(it.poster.is_none() && it.locked.is_empty());
    assert!(!l.app.data_dir.join("custom").join("11").join("poster").exists());
    // What the profile may not see, and a cast photo that is not there.
    assert_eq!(l.kid("GET", "/library/metadata/20/thumb", Value::Null).0, 403);
    assert_eq!(l.kid("GET", "/library/metadata/20/logo", Value::Null).0, 403);
    assert_eq!(l.kid("GET", "/library/metadata/10/cast/0", Value::Null).0, 404);
    assert_eq!(l.kid("GET", "/library/metadata/10/art", Value::Null).0, 404, "no background and no video");
}

#[test]
fn a_picture_for_a_title_that_is_not_there_leaves_nothing_behind() {
    let l = library("pic-none");
    assert_eq!(l.admin("PUT", "/library/metadata/999/image/poster", json!({"data": PIXEL})).0, 404);
    assert!(!l.app.data_dir.join("custom").join("999").exists(), "a picture was saved for nothing");
}

#[test]
fn a_season_without_a_poster_shows_its_shows() {
    let l = library("pic-season");
    l.admin("PUT", "/library/metadata/30/image/poster", json!({"data": PIXEL}));
    assert!(raw_get(&l, &l.kid, "/library/metadata/31/thumb").to_ascii_lowercase().contains("content-type: image/png"));
}

// ---- "Play on …" and the remote control

#[test]
fn a_player_is_started_and_controlled_by_its_own_account_or_the_household() {
    let l = library("players");
    give_file(&l, 10);
    give_file(&l, 20);
    // A second home profile (3) and the kid's TV waiting for orders.
    let other = {
        let mut db = l.app.db.lock().unwrap();
        db.users.push(serde_json::from_value(json!({"id": 3, "username": "mama", "password_hash": "x", "salt": "x", "admin": false, "home": true, "created_at": 0})).unwrap());
        crate::api::handlers::new_token(&mut db, 3, "test")
    };
    assert_eq!(l.kid("GET", "/api/players/wait?id=a/b&wait=0", Value::Null).0, 400);
    let (s, v) = l.kid("GET", "/api/players/wait?id=tv-kid-1&name=Wohnzimmer&wait=0", Value::Null);
    assert_eq!((s, v["orders"].clone()), (200, json!([])));
    let names = |tok: &str| l.send(tok, "GET", "/api/players", Value::Null).1["players"].as_array().unwrap().iter().filter_map(|p| p["id"].as_str().map(String::from)).collect::<Vec<_>>();
    assert!(names(&l.kid).contains(&"tv-kid-1".to_string()) && names(&other).contains(&"tv-kid-1".to_string()));
    assert!(!names(&l.admin).contains(&"tv-kid-1".to_string()), "the admin is not of the household");
    assert!(!l.send(&l.kid, "GET", "/api/players?self=tv-kid-1", Value::Null).1.to_string().contains("tv-kid-1"), "the asking device itself");
    // Starting: only a title with a video that the player's account may see.
    assert_eq!(l.admin("POST", "/api/players/tv-kid-1/play", json!({"item": "10"})).0, 403);
    assert_eq!(l.send(&other, "POST", "/api/players/tv-kid-1/play", json!({"item": "30"})).0, 400, "a show has no video");
    assert_eq!(l.send(&other, "POST", "/api/players/nobody/play", json!({"item": "10"})).0, 404);
    l.app.db.lock().unwrap().users[2].allowed_sections = None;
    assert_eq!(l.send(&other, "POST", "/api/players/tv-kid-1/play", json!({"item": "20"})).0, 403, "the kid may not see it");
    assert_eq!(l.send(&other, "POST", "/api/players/tv-kid-1/play", json!({"item": "10", "offset": 60000})).1["player"], "Wohnzimmer");
    let (_, v) = l.kid("GET", "/api/players/wait?id=tv-kid-1&wait=0", Value::Null);
    assert_eq!(v["orders"], json!([{"action": "play", "item": 10, "by": "mama", "title": "Heat", "offset": 60000}]));
    // What it plays, seen by the remote control; pause and seek move it at once.
    assert_eq!(l.send(&other, "POST", "/api/players/state?id=tv-kid-1", json!({"state": {"title": "Heat"}})).0, 403, "only the player itself");
    let r = l.kid("POST", "/api/players/state?id=tv-kid-1", json!({"state": {"item": 10, "title": "Heat", "position": 60000, "duration": 6000000, "paused": false}})).1;
    assert_eq!(r["watched"], false);
    let st = l.send(&other, "GET", "/api/players/tv-kid-1", Value::Null).1;
    assert!(st["online"] == true && st["state"]["position"].as_u64().unwrap() >= 60000, "{st}");
    assert_eq!(l.kid("POST", "/api/players/state?id=tv-kid-1", json!({"state": null})).1["watched"], true, "a remote is looking");
    l.kid("POST", "/api/players/state?id=tv-kid-1", json!({"state": {"item": 10, "position": 60000, "duration": 6000000, "paused": false}}));
    assert_eq!(l.send(&other, "POST", "/api/players/tv-kid-1/command", json!({"action": "explode"})).0, 400);
    assert_eq!(l.send(&other, "POST", "/api/players/tv-kid-1/command", json!({"action": "seek"})).0, 400, "seek needs a value");
    l.send(&other, "POST", "/api/players/tv-kid-1/command", json!({"action": "pause"}));
    l.send(&other, "POST", "/api/players/tv-kid-1/command", json!({"action": "seek", "value": 120000}));
    l.send(&other, "POST", "/api/players/tv-kid-1/command", json!({"action": "skip", "value": -500000}));
    let st = l.send(&other, "GET", "/api/players/tv-kid-1", Value::Null).1;
    assert_eq!((st["state"]["paused"].as_bool(), st["state"]["position"].as_u64()), (Some(true), Some(0)), "{st}");
    let orders = l.kid("GET", "/api/players/wait?id=tv-kid-1&wait=0", Value::Null).1["orders"].as_array().unwrap().iter().map(|o| o["action"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(orders, vec!["pause", "seek", "skip"]);
    assert_eq!(l.admin("GET", "/api/players/tv-kid-1", Value::Null).0, 403);
    assert_eq!(l.admin("POST", "/api/players/tv-kid-1/command", json!({"action": "stop"})).0, 403);
}

// ---- playing: progress, sessions, the file itself

#[test]
fn progress_keeps_the_place_and_counts_a_viewing_once_past_the_end() {
    let l = library("play-progress");
    give_file(&l, 10); // 100 minutes
    let tl = |time: u64, state: &str| l.kid("POST", &format!("/:/timeline?ratingKey=10&time={time}&state={state}"), Value::Null);
    assert_eq!(l.kid("POST", "/:/timeline?time=5", Value::Null).0, 400);
    assert_eq!(l.kid("POST", "/:/timeline?ratingKey=20&time=5", Value::Null).0, 403);
    // Under a minute: no place to come back to.
    tl(30_000, "playing");
    assert_eq!(l.app.db.lock().unwrap().view(2, 10).view_offset_ms, 0);
    tl(1_800_000, "paused");
    assert_eq!(l.app.db.lock().unwrap().view(2, 10).view_offset_ms, 1_800_000);
    // The running play is listed for the profile and for the admin, not for someone else.
    let s = l.kid("GET", "/status/sessions", Value::Null).1;
    assert_eq!((s["MediaContainer"]["size"].as_u64(), s["MediaContainer"]["Metadata"][0]["state"].as_str()), (Some(1), Some("paused")), "{s}");
    assert_eq!(l.admin("GET", "/status/sessions", Value::Null).1["MediaContainer"]["size"], 1);
    // Past 90 %: watched once, the place cleared; again past it, still one viewing.
    let (_, r) = tl(5_500_000, "playing");
    assert_eq!(r["watched"], true);
    tl(5_900_000, "playing");
    let v = l.app.db.lock().unwrap().view(2, 10);
    assert_eq!((v.view_count, v.view_offset_ms), (1, 0));
    assert_eq!(l.app.db.lock().unwrap().history.iter().filter(|e| e.item_id == 10).count(), 1);
    // Stopped: no longer listed.
    tl(5_900_000, "stopped");
    assert_eq!(l.kid("GET", "/status/sessions", Value::Null).1["MediaContainer"]["size"], 0);
    // Seen again from the start: no longer finished, a place again.
    tl(600_000, "playing");
    let v = l.app.db.lock().unwrap().view(2, 10);
    assert_eq!((v.view_count, v.view_offset_ms, v.finished), (1, 600_000, false));
}

#[test]
fn the_file_itself_whole_or_in_pieces_only_inside_the_library() {
    let l = library("play-file");
    let media = l.root.join("media");
    std::fs::create_dir_all(&media).unwrap();
    std::fs::write(media.join("Heat.mkv"), "0123456789").unwrap();
    std::fs::write(l.root.join("Alien.mkv"), "x").unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        db.sections[0].paths = vec![media.to_string_lossy().to_string()];
        db.items.get_mut(&10).unwrap().file = Some(db::MediaFile { path: media.join("Heat.mkv").to_string_lossy().to_string(), container: "matroska".into(), ..Default::default() });
        db.items.get_mut(&11).unwrap().file = Some(db::MediaFile { path: l.root.join("Alien.mkv").to_string_lossy().to_string(), container: "matroska".into(), ..Default::default() });
    }
    let get = |path: &str, range: &str| ask(&l.app, &format!("GET {path} HTTP/1.1\r\nHost: x\r\nX-Token: {}\r\n{range}Connection: close\r\n\r\n", l.kid));
    let whole = get("/library/parts/10/file", "");
    assert!(whole.starts_with("HTTP/1.1 200") && whole.ends_with("0123456789"), "{whole}");
    let piece = get("/library/parts/10/file", "Range: bytes=2-4\r\n");
    assert!(piece.starts_with("HTTP/1.1 206") && piece.contains("bytes 2-4/10") && piece.ends_with("234"), "{piece}");
    assert!(get("/library/parts/10/file", "Range: bytes=-3\r\n").ends_with("789"));
    assert!(get("/library/parts/10/file", "Range: bytes=7-\r\n").ends_with("789"));
    for bad in ["bytes=20-30", "bytes=5-2", "bytes=-0", "lines=1-2"] {
        assert!(get("/library/parts/10/file", &format!("Range: {bad}\r\n")).starts_with("HTTP/1.1 416"), "{bad}");
    }
    assert!(get("/library/parts/11/file", "").starts_with("HTTP/1.1 403"), "a file outside the library's folders");
    assert!(get("/library/parts/30/file", "").starts_with("HTTP/1.1 400"), "a show has no file");
    assert!(get("/library/parts/10/file?part=3", "").starts_with("HTTP/1.1 404"));
    // Saved under its name only by someone who may download.
    assert!(get("/library/parts/10/file?download=1", "").to_ascii_lowercase().contains("content-disposition: attachment"));
    l.app.db.lock().unwrap().users[1].allow_download = Some(false);
    assert!(get("/library/parts/10/file?download=1", "").starts_with("HTTP/1.1 403"));
}

// ---- pre-roll and theme music

#[test]
fn pre_roll_videos_from_the_list_that_exist_in_the_mode_set() {
    let l = library("preroll");
    assert_eq!(l.kid("GET", "/api/preroll", Value::Null).1, json!({"url": null, "urls": []}));
    let (a, b) = (l.root.join("a.mp4"), l.root.join("b.mkv"));
    std::fs::write(&a, "AAA").unwrap();
    std::fs::write(&b, "BBB").unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        db.settings.preroll_paths = format!("\"{}\"; {}\n{}", a.display(), l.root.join("weg.mp4").display(), b.display());
        db.settings.preroll_mode = "all".into();
    }
    let (_, v) = l.kid("GET", "/api/preroll", Value::Null);
    assert_eq!(v["count"], 2, "the one that is not there is left out: {v}");
    let urls: Vec<&str> = v["urls"].as_array().unwrap().iter().map(|u| u.as_str().unwrap()).collect();
    assert!(urls[0].starts_with("/api/preroll/0/file?ticket=") && urls[1].starts_with("/api/preroll/1/file?ticket="), "{urls:?}");
    // The address works on its own, with its ticket.
    let got = ask(&l.app, &format!("GET {} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", urls[1]));
    assert!(got.starts_with("HTTP/1.1 200") && got.ends_with("BBB"), "{got}");
    l.app.db.lock().unwrap().settings.preroll_mode = "first".into();
    assert_eq!(l.kid("GET", "/api/preroll", Value::Null).1["urls"].as_array().unwrap().len(), 1);
    assert_eq!(l.kid("GET", "/api/preroll/5/file", Value::Null).0, 404);
}

#[test]
fn theme_music_next_to_a_movie_or_above_a_shows_season_folder() {
    let l = library("theme");
    let media = l.root.join("media");
    let (movie, season) = (media.join("Heat (1995)"), media.join("Lost").join("Season 1"));
    std::fs::create_dir_all(&movie).unwrap();
    std::fs::create_dir_all(&season).unwrap();
    std::fs::write(movie.join("Heat.mkv"), "v").unwrap();
    std::fs::write(movie.join("theme-1.mp3"), "MOVIE").unwrap();
    std::fs::write(movie.join("theme-notes.mp3"), "no").unwrap();
    std::fs::write(season.join("Pilot.mkv"), "v").unwrap();
    std::fs::write(media.join("Lost").join("Theme.FLAC"), "SHOW").unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        db.sections[0].paths = vec![media.to_string_lossy().to_string()];
        db.items.get_mut(&10).unwrap().file = Some(db::MediaFile { path: movie.join("Heat.mkv").to_string_lossy().to_string(), ..Default::default() });
        db.items.get_mut(&32).unwrap().file = Some(db::MediaFile { path: season.join("Pilot.mkv").to_string_lossy().to_string(), ..Default::default() });
    }
    let movie_theme = raw_get(&l, &l.kid, "/library/metadata/10/theme");
    assert!(movie_theme.starts_with("HTTP/1.1 200") && movie_theme.to_ascii_lowercase().contains("audio/mpeg") && movie_theme.ends_with("MOVIE"), "{movie_theme}");
    let show_theme = raw_get(&l, &l.kid, "/library/metadata/30/theme");
    assert!(show_theme.to_ascii_lowercase().contains("audio/flac") && show_theme.ends_with("SHOW"), "{show_theme}");
    assert_eq!(l.kid("GET", "/library/metadata/32/theme", Value::Null).0, 404, "an episode has none of its own");
    assert_eq!(l.kid("GET", "/library/metadata/12/theme", Value::Null).0, 404);
    assert_eq!(l.kid("GET", "/library/metadata/20/theme", Value::Null).0, 404);
}

// ---- signing in: setup, password, profiles, invites, linking a device, a new password

/// A user who signs in with a password (a name of its own: wrong sign-ins are counted per name for the whole run).
fn add_user(l: &Lib, id: u64, name: &str, password: &str) {
    let (h, s) = crate::accounts::auth::hash_password(password);
    let mut db = l.app.db.lock().unwrap();
    db.users.push(serde_json::from_value(json!({"id": id, "username": name, "password_hash": h, "salt": s, "admin": false, "created_at": 0, "email": format!("{name}@example.com")})).unwrap());
}

#[test]
fn the_first_admin_is_made_once() {
    let (app, root) = crate::server::tests::test_app("setup");
    app.db.lock().unwrap().users.clear();
    let l = Lib { app, root, admin: String::new(), kid: String::new() };
    assert_eq!(l.send("", "POST", "/api/setup", json!({"username": "a", "password": "geheim1"})).0, 400);
    assert_eq!(l.send("", "POST", "/api/setup", json!({"username": "chef", "password": "kurz"})).0, 400);
    let (s, v) = l.send("", "POST", "/api/setup", json!({"username": "chef", "password": "geheim1", "server_name": "Kino"}));
    assert_eq!((s, v["user"]["admin"].as_bool()), (201, Some(true)), "{v}");
    assert_eq!(l.send(v["token"].as_str().unwrap(), "GET", "/api/me", Value::Null).1["username"], "chef");
    assert_eq!(l.app.db.lock().unwrap().settings.server_name, "Kino");
    assert_eq!(l.send("", "POST", "/api/setup", json!({"username": "boese", "password": "geheim1"})).0, 409);
}

#[test]
fn signing_in_with_a_password_and_a_code_that_works_once_and_locked_after_five_wrong_ones() {
    let l = library("login");
    add_user(&l, 5, "login-anna", "geheim1");
    let (s, v) = l.send("", "POST", "/api/login", json!({"username": " LOGIN-ANNA ", "password": "geheim1", "device": "Laptop"}));
    assert_eq!(s, 200, "{v}");
    assert_eq!(l.send(v["token"].as_str().unwrap(), "GET", "/api/me", Value::Null).1["username"], "login-anna");
    // Two-step sign-in: without the code it asks for one; a code works only once.
    let secret = crate::accounts::totp::new_secret();
    l.app.db.lock().unwrap().users.iter_mut().find(|u| u.id == 5).unwrap().totp_secret = secret.clone();
    let (s, v) = l.send("", "POST", "/api/login", json!({"username": "login-anna", "password": "geheim1"}));
    assert_eq!((s, v["needs_code"].as_bool()), (401, Some(true)));
    let code = crate::accounts::totp::code_now(&secret, now());
    assert_eq!(l.send("", "POST", "/api/login", json!({"username": "login-anna", "password": "geheim1", "code": code})).0, 200);
    let (s, v) = l.send("", "POST", "/api/login", json!({"username": "login-anna", "password": "geheim1", "code": code}));
    assert_eq!((s, v["error"].as_str()), (401, Some("That code was already used; wait for the next one")));
    // Five wrong passwords lock the name (the right one is refused too), not another name.
    add_user(&l, 6, "login-ben", "geheim1");
    for _ in 0..4 { assert_eq!(l.send("", "POST", "/api/login", json!({"username": "login-ben", "password": "falsch"})).0, 401); }
    let (s, _) = l.send("", "POST", "/api/login", json!({"username": "login-ben", "password": "falsch"}));
    assert_eq!(s, 401);
    let (s, v) = l.send("", "POST", "/api/login", json!({"username": "login-ben", "password": "geheim1"}));
    assert_eq!(s, 429, "{v}");
    assert!(v["error"].as_str().unwrap().contains("5 minute"), "{v}");
}

#[test]
fn profiles_on_the_sign_in_screen_an_admin_only_with_a_pin() {
    let l = library("profiles");
    let listed = || l.send("", "GET", "/api/home", Value::Null).1["profiles"].as_array().unwrap().iter().map(|p| p["id"].as_u64().unwrap()).collect::<Vec<_>>();
    l.app.db.lock().unwrap().users[0].home = true;
    assert_eq!(listed(), vec![2], "an admin without a PIN is not on the screen");
    assert_eq!(l.send("", "POST", "/api/home/1/login", Value::Null).0, 404);
    let (s, v) = l.send("", "POST", "/api/home/2/login", Value::Null);
    assert_eq!((s, v["user"]["username"].as_str()), (200, Some("kid")));
    // With a PIN: only with it; five wrong ones lock the profile.
    crate::api::handlers::set_pin(&mut l.app.db.lock().unwrap().users[0], "4711").unwrap();
    assert_eq!(listed(), vec![1, 2]);
    assert_eq!(crate::api::handlers::set_pin(&mut l.app.db.lock().unwrap().users[1], "12a4"), Err("A PIN is 4 to 8 digits"));
    assert_eq!(l.send("", "POST", "/api/home/1/login", json!({"pin": "4711"})).0, 200);
    for _ in 0..5 { assert_eq!(l.send("", "POST", "/api/home/1/login", json!({"pin": "0000"})).0, 401); }
    assert_eq!(l.send("", "POST", "/api/home/1/login", json!({"pin": "4711"})).0, 429);
    // Switched off: nobody on the screen.
    l.app.db.lock().unwrap().settings.home_profiles = false;
    assert!(listed().is_empty());
    assert_eq!(l.send("", "POST", "/api/home/2/login", Value::Null).0, 403);
}

#[test]
fn an_invite_makes_an_account_once_while_it_holds() {
    let l = library("invite");
    {
        let mut db = l.app.db.lock().unwrap();
        for (code, expires) in [("gut", now() + 3600), ("alt", now() - 1)] {
            db.invites.push(db::Invite { code: code.into(), email: "neu@example.com".into(), note: "Komm!".into(), created_by: 1, created_at: 0, expires_at: expires, allowed_sections: Some(vec![1]), admin: false, used_by: None, used_at: None });
        }
    }
    let (s, v) = l.send("", "GET", "/api/invites/gut", Value::Null);
    assert_eq!((s, v["note"].as_str(), v["invited_by"].as_str()), (200, Some("Komm!"), Some("admin")));
    assert_eq!(l.send("", "GET", "/api/invites/alt", Value::Null).0, 410);
    assert_eq!(l.send("", "GET", "/api/invites/nichts", Value::Null).0, 404);
    let accept = |code: &str, name: &str, more: Value| { let mut b = json!({"username": name, "password": "geheim1"}); for (k, v) in more.as_object().unwrap() { b[k] = v.clone(); } l.send("", "POST", &format!("/api/invites/{code}/accept"), b) };
    assert_eq!(accept("alt", "neu", json!({})).0, 410);
    assert_eq!(accept("gut", "Kid", json!({})).0, 409, "a name that is taken");
    assert_eq!(accept("gut", "neu", json!({"email": "keine mail"})).0, 400);
    let (s, v) = accept("gut", "neu", json!({}));
    assert_eq!(s, 201, "{v}");
    assert_eq!((v["user"]["email"].as_str(), v["user"]["allowed_sections"].clone()), (Some("neu@example.com"), json!([1])));
    assert_eq!(accept("gut", "noch-einer", json!({})).0, 410, "used already");
    assert_eq!(l.send("", "GET", "/api/invites/gut", Value::Null).0, 410);
}

#[test]
fn without_an_invite_nobody_learns_which_names_are_taken() {
    let l = library("invite-names");
    let (s, _) = l.send("", "POST", "/api/invites/erfunden/accept", json!({"username": "admin", "password": "geheim1"}));
    assert_eq!(s, 404, "the answer tells that \"admin\" exists");
}

#[test]
fn a_tv_is_signed_in_with_a_code_typed_on_another_device() {
    let l = library("link");
    let (s, v) = l.send("", "POST", "/api/link", json!({"device": "Fire TV", "link": "https://kino.example/#/x"}));
    assert_eq!(s, 200);
    let (id, code) = (v["id"].as_str().unwrap().to_string(), v["code"].as_str().unwrap().to_string());
    assert_eq!(code.len(), 4);
    assert!(v["qr"].as_str().unwrap().contains("<svg"));
    assert_eq!(l.send("", "GET", &format!("/api/link/{id}"), Value::Null).1["status"], "pending");
    assert_eq!(l.kid("POST", "/api/link/confirm", json!({"code": "ZZZZ0"})).0, 404);
    // Typed in small letters with a dash: still the code.
    let typed = format!("{}-{}", &code[..2], &code[2..]).to_lowercase();
    assert_eq!(l.kid("POST", "/api/link/confirm", json!({"code": typed})).1["device"], "Fire TV");
    let (s, v) = l.send("", "GET", &format!("/api/link/{id}"), Value::Null);
    assert_eq!((s, v["user"]["username"].as_str()), (200, Some("kid")));
    assert_eq!(l.send(v["token"].as_str().unwrap(), "GET", "/api/me", Value::Null).1["username"], "kid");
    assert_eq!(l.send("", "GET", &format!("/api/link/{id}"), Value::Null).0, 410, "the token is handed over once");
}

#[test]
fn a_new_password_with_the_link_from_the_mail_works_once_and_signs_out_everywhere() {
    let l = library("reset");
    add_user(&l, 5, "reset-anna", "altes-pw");
    let old_token = crate::api::handlers::new_token(&mut l.app.db.lock().unwrap(), 5, "phone");
    assert_eq!(l.send("", "POST", "/api/password/forgot", json!({"name": "reset-anna"})).0, 503, "no mail set up");
    let code = { let db = l.app.db.lock().unwrap(); let u = db.user(5).unwrap(); crate::accounts::auth::reset_code(&db.ticket_key, 5, &u.password_hash, now()) };
    assert_eq!(l.send("", "GET", &format!("/api/password/reset/{code}"), Value::Null).1["username"], "reset-anna");
    assert_eq!(l.send("", "POST", &format!("/api/password/reset/{code}"), json!({"password": "kurz"})).0, 400);
    assert_eq!(l.send("", "POST", &format!("/api/password/reset/{code}"), json!({"password": "neues-pw"})).0, 200);
    assert_eq!(l.send(&old_token, "GET", "/api/me", Value::Null).0, 401, "still signed in");
    assert_eq!(l.send("", "POST", &format!("/api/password/reset/{code}"), json!({"password": "drittes-pw"})).0, 410, "the link worked twice");
    assert_eq!(l.send("", "GET", &format!("/api/password/reset/{code}"), Value::Null).0, 410);
    assert_eq!(l.send("", "POST", "/api/login", json!({"username": "reset-anna", "password": "neues-pw"})).0, 200);
}

// ---- what plugins bring in

fn with_ids(l: &Lib) {
    let mut db = l.app.db.lock().unwrap();
    db.items.get_mut(&10).unwrap().extra.insert("ids".into(), json!({"imdb": "tt0113277", "tmdb": 949}));
    db.items.get_mut(&20).unwrap().extra.insert("ids".into(), json!({"imdb": "tt9999999"}));
    db.items.get_mut(&30).unwrap().extra.insert("ids".into(), json!({"tvdb": "73739"}));
}

#[test]
fn a_plugin_marks_watched_by_any_id_only_what_the_person_may_see_and_has_not_seen() {
    let l = library("plg-watched");
    with_ids(&l);
    let kid = l.app.db.lock().unwrap().user(2).unwrap().clone();
    l.app.db.lock().unwrap().view_mut(2, 33).view_count = 2;
    let list = vec![
        json!({"type": "movie", "ids": {"imdb": "TT0113277"}, "watched_at": 1_000_000, "plays": 3}),
        json!({"type": "movie", "ids": {"imdb": "tt9999999"}}),
        json!({"type": "episode", "show": {"ids": {"tvdb": 73739}}, "season": 1, "episode": 2}),
        json!({"type": "show", "ids": {"tvdb": "73739"}, "watched_at": now() + 99_999}),
        json!({"id": 12}),
        json!({"id": 20}),
        json!({"type": "movie", "ids": {"tmdb": 0}}),
    ];
    let (found, marked) = crate::api::handlers::mark_watched_from_plugin(&l.app, &kid, &list);
    assert_eq!((found, marked), (4, 3), "Heat, the episode, the show (Pilot only: Tabula Rasa was seen), Up");
    let db = l.app.db.lock().unwrap();
    let heat = db.view(2, 10);
    assert_eq!((heat.view_count, heat.last_viewed_at), (3, 1_000_000));
    assert_eq!(db.view(2, 33).view_count, 2, "seen before: left as it was");
    assert!(db.view(2, 32).view_count == 1 && db.view(2, 32).last_viewed_at <= now(), "a time in the future is now");
    assert_eq!(db.view(2, 20).view_count, 0, "what the profile may not see");
}

#[test]
fn a_plugins_collections_hold_exactly_what_it_lists_and_ones_given_by_hand_stay() {
    let l = library("plg-coll");
    l.app.db.lock().unwrap().items.get_mut(&11).unwrap().extra.insert("collections".into(), json!(["Top"]));
    let set = |v: Value| crate::api::handlers::set_plugin_collections(&l.app, &v);
    assert_eq!(set(json!({"nothing": 1})), None);
    assert_eq!(set(json!({"collections": {"Top": [10, 11], " ": [12]}})), Some((1, 0)), "11 has it by hand already");
    assert_eq!(set(json!({"collections": {"Top": [12]}})), Some((1, 1)), "10 off, 12 on; 11 stays");
    let db = l.app.db.lock().unwrap();
    let coll = |id: u64| db.items[&id].extra.get("collections").cloned().unwrap_or(json!([]));
    assert_eq!((coll(10), coll(11), coll(12)), (json!([]), json!(["Top"]), json!(["Top"])));
    assert!(db.items[&11].extra.get("auto_collections").is_none());
}

#[test]
fn a_plugins_import_rates_lists_and_makes_a_playlist_for_whoever_pressed_it() {
    let l = library("plg-import");
    let kid = l.app.db.lock().unwrap().user(2).unwrap().clone();
    l.app.db.lock().unwrap().view_mut(2, 11).rating = Some(4.0);
    let mut v = json!({"set_ratings": [{"id": 10, "rating": 8}, {"id": 11, "rating": 9}, {"id": 12, "rating": 11}, {"id": 20, "rating": 5}],
        "add_to_watchlist": [12, 20], "save_playlist": {"title": " Letterboxd ", "ids": [10, 30, 20]}, "message": "ok"});
    let done = crate::api::handlers::apply_plugin_user_changes(&l.app, &kid, &mut v).unwrap();
    assert!(done.contains("1 rated") && done.contains("1 on the watchlist"), "{done}");
    assert_eq!((v["rated"].as_u64(), v["watchlisted"].as_u64(), v["playlist_items"].as_u64(), v["message"].as_str()), (Some(1), Some(1), Some(3), Some("ok")));
    let first = v["playlist_id"].as_u64().unwrap();
    {
        let db = l.app.db.lock().unwrap();
        assert_eq!((db.view(2, 10).rating, db.view(2, 11).rating), (Some(8.0), Some(4.0)), "a rating given before stays");
        assert!(db.view(2, 12).watchlist_at > 0 && db.view(2, 20).watchlist_at == 0);
        assert_eq!(db.playlists.iter().find(|p| p.id == first).unwrap().items, vec![10, 32, 33]);
    }
    // Again: the same playlist filled anew, not a second one.
    let mut v = json!({"save_playlist": {"title": "Letterboxd", "ids": [12]}});
    crate::api::handlers::apply_plugin_user_changes(&l.app, &kid, &mut v);
    assert_eq!(v["playlist_id"].as_u64(), Some(first));
    assert_eq!(l.app.db.lock().unwrap().playlists.iter().filter(|p| p.title == "Letterboxd").count(), 1);
    assert_eq!(crate::api::handlers::apply_plugin_user_changes(&l.app, &kid, &mut json!({"message": "x"})), None);
}

#[test]
fn the_watchlist_feed_is_switched_on_read_without_signing_in_and_a_new_address_ends_the_old_one() {
    let l = library("rss");
    l.app.db.lock().unwrap().items.get_mut(&10).unwrap().summary = "Cops & <robbers>".into();
    assert_eq!(l.send(&l.kid, "GET", "/api/rss", Value::Null).1, json!({"enabled": false, "url": ""}));
    for id in [10, 11] {
        assert_eq!(l.send(&l.kid, "PUT", &format!("/api/items/{id}/watchlist"), json!({})).0, 200);
    }
    let (status, on) = l.send(&l.kid, "POST", "/api/rss", json!({"enabled": true}));
    let url = on["url"].as_str().unwrap_or("").to_string();
    assert!(status == 200 && on["enabled"] == true && url.contains("/rss/watchlist/") && url.ends_with(".xml"), "{on}");
    let path = url[url.find("/rss/").unwrap()..].to_string();
    // Switching on again keeps the address.
    assert_eq!(l.send(&l.kid, "POST", "/api/rss", json!({"enabled": true})).1["url"], json!(url));
    let feed = raw_get(&l, "", &path);
    assert!(feed.starts_with("HTTP/1.1 200") && feed.to_ascii_lowercase().contains("content-type: application/rss+xml"), "{}", feed.lines().next().unwrap_or(""));
    assert!(feed.contains("watchlist of kid</title>"), "{feed}");
    // Newest first, with the year, the summary made safe for XML and a date.
    let (alien, heat) = (feed.find("<title>Alien (1979)</title>"), feed.find("<title>Heat (1995)</title>"));
    assert!(alien.is_some() && heat.is_some() && alien < heat, "{feed}");
    assert!(feed.contains("<description>Cops &amp; &lt;robbers&gt;</description>"), "{feed}");
    assert!(feed.contains("/#/item/10</link>") && feed.contains("+0000</pubDate>"), "{feed}");
    // What the person may no longer see leaves the feed.
    l.app.db.lock().unwrap().users[1].allowed_sections = Some(vec![2]);
    let narrowed = raw_get(&l, "", &path);
    assert!(narrowed.starts_with("HTTP/1.1 200") && !narrowed.contains("<item>"), "{narrowed}");
    // Another person's feed is their own; a new address ends the old one; switched off, none.
    let other = l.send(&l.admin, "POST", "/api/rss", json!({"enabled": true})).1["url"].as_str().unwrap_or("").to_string();
    assert!(!other.is_empty() && other != url);
    let new = l.send(&l.kid, "POST", "/api/rss", json!({"regenerate": true})).1["url"].as_str().unwrap_or("").to_string();
    assert!(!new.is_empty() && new != url);
    assert!(raw_get(&l, "", &path).starts_with("HTTP/1.1 404"));
    let new_path = new[new.find("/rss/").unwrap()..].to_string();
    assert!(raw_get(&l, "", &new_path).starts_with("HTTP/1.1 200"));
    assert_eq!(l.send(&l.kid, "POST", "/api/rss", json!({"enabled": false})).1, json!({"enabled": false, "url": ""}));
    assert!(raw_get(&l, "", &new_path).starts_with("HTTP/1.1 404"));
    // A new address for a feed that is off does not switch it on; no key is no feed.
    assert_eq!(l.send(&l.kid, "POST", "/api/rss", json!({"regenerate": true})).1["enabled"], false);
    assert!(raw_get(&l, "", "/rss/watchlist/.xml").starts_with("HTTP/1.1 404"));
    let _ = std::fs::remove_dir_all(&l.root);
}

// ---- The home rows and search (hubs.rs)

/// The ids in a list answer, in order.
fn keys_of(v: &Value) -> Vec<u64> {
    v["MediaContainer"]["Metadata"].as_array().map(|a| a.iter().filter_map(|m| m["ratingKey"].as_str()?.parse().ok()).collect()).unwrap_or_default()
}

#[test]
fn search_finds_titles_original_titles_genres_years_and_episodes_by_their_code_only_where_one_may_look() {
    let l = library("hub-search");
    {
        let mut db = l.app.db.lock().unwrap();
        db.items.get_mut(&10).unwrap().genres = vec!["Crime".into()];
        db.items.get_mut(&12).unwrap().extra.insert("original_title".into(), json!("Oben"));
    }
    let find = |tok: &str, q: &str| keys_of(&l.send(tok, "GET", &format!("/hubs/search?query={}", enc(q)), Value::Null).1);
    assert_eq!(find(&l.kid, "heat"), [10]);
    assert_eq!(find(&l.kid, "HEA"), [10], "the start of a title in any case");
    assert_eq!(find(&l.kid, "oben"), [12], "by the original title");
    assert_eq!(find(&l.kid, "crime"), [10], "by genre");
    assert_eq!(find(&l.kid, "1979"), [11], "by year");
    assert_eq!(find(&l.kid, "alien 1979"), [11], "a title and its year");
    assert!(find(&l.kid, "alien 1980").is_empty(), "a title with another year");
    assert_eq!(find(&l.kid, "lost s01e02"), [33], "an episode by its show and number");
    assert_eq!(find(&l.kid, "lost 1x1"), [32]);
    assert!(find(&l.kid, "geheim").is_empty(), "a library the person may not see");
    assert_eq!(find(&l.admin, "geheim"), [20]);
    assert!(find(&l.kid, "   ").is_empty());
    assert!(find(&l.kid, "season").is_empty(), "seasons are not search hits");
    // The older addresses answer the same; at most `limit`.
    assert_eq!(keys_of(&l.send(&l.kid, "GET", "/search?q=Tabula", Value::Null).1), [33]);
    assert_eq!(keys_of(&l.send(&l.kid, "GET", "/library/search?query=a&limit=1", Value::Null).1).len(), 1);
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn recently_added_continue_watching_and_up_next_follow_what_the_person_did() {
    let l = library("hub-rows");
    let get = |tok: &str, p: &str| keys_of(&l.send(tok, "GET", p, Value::Null).1);
    // Newest first (added_at is the id here), only what the person may see, of a type, at most `limit`.
    assert_eq!(get(&l.kid, "/library/recentlyAdded?type=movie"), [12, 11, 10]);
    assert_eq!(get(&l.admin, "/hubs/home/recentlyAdded?type=movie&limit=2"), [20, 12]);
    assert_eq!(get(&l.kid, "/library/recentlyAdded?type=episode"), [33, 32]);
    {
        let t = crate::data::db::now();
        let mut db = l.app.db.lock().unwrap();
        // Begun two minutes in: continue. Under a minute is a look in, not begun.
        let v = db.view_mut(2, 11);
        (v.view_offset_ms, v.last_viewed_at) = (120_000, t);
        let v = db.view_mut(2, 12);
        (v.view_offset_ms, v.last_viewed_at) = (30_000, t);
        // The pilot watched: the next episode is up.
        let v = db.view_mut(2, 32);
        (v.view_count, v.last_viewed_at) = (1, t - 60);
        // Begun long ago: no longer.
        let v = db.view_mut(2, 10);
        (v.view_offset_ms, v.last_viewed_at) = (120_000, 1000);
    }
    let cw = get(&l.kid, "/hubs/continueWatching");
    assert!(cw.contains(&11) && cw.contains(&33) && !cw.contains(&12) && !cw.contains(&10), "{cw:?}");
    assert_eq!(get(&l.kid, "/library/onDeck"), [33]);
    assert!(get(&l.admin, "/hubs/home/onDeck").is_empty(), "another person's up next");
    // The home page: only rows with something in them.
    let (s, home) = l.send(&l.kid, "GET", "/hubs", Value::Null);
    let hubs = home["MediaContainer"]["Hub"].as_array().cloned().unwrap_or_default();
    let ids: Vec<&str> = hubs.iter().filter_map(|h| h["hubIdentifier"].as_str()).collect();
    assert_eq!(s, 200);
    assert!(ids.contains(&"continueWatching") && ids.contains(&"recentlyAddedMovies") && ids.contains(&"recentlyAddedEpisodes"), "{ids:?}");
    assert!(!ids.contains(&"watchlist") && !ids.contains(&"recentlyAddedAlbums"), "an empty row: {ids:?}");
    assert!(hubs.iter().all(|h| h["size"].as_u64().unwrap_or(0) > 0));
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn a_librarys_rows_only_for_who_may_see_it() {
    let l = library("hub-section");
    assert_eq!(l.send(&l.kid, "GET", "/hubs/sections/2", Value::Null).0, 403);
    assert_eq!(l.send(&l.kid, "GET", "/hubs/sections/99", Value::Null).0, 404);
    assert_eq!(l.send(&l.kid, "GET", "/hubs/sections/x", Value::Null).0, 404);
    let (s, v) = l.send(&l.admin, "GET", "/hubs/sections/2?count=1", Value::Null);
    assert_eq!((s, v["MediaContainer"]["librarySectionID"].as_u64()), (200, Some(2)));
    for h in v["MediaContainer"]["Hub"].as_array().cloned().unwrap_or_default() {
        assert!(h["Metadata"].as_array().is_some_and(|m| m.len() <= 1), "more than count: {h}");
        assert!(h["Metadata"].as_array().unwrap().iter().all(|m| m["ratingKey"] == "20"), "{h}");
    }
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn a_persons_details_come_from_the_cache_with_what_of_their_work_one_may_watch_here() {
    let l = library("people-details");
    let people = l.app.data_dir.join("metadata").join("people");
    std::fs::create_dir_all(&people).unwrap();
    std::fs::write(people.join("tmdb-1158.json"), json!({"name": "Al Pacino", "credits": [
        {"type": "movie", "tmdb_id": 949, "title": "Heat (Original)", "year": 1995},
        {"type": "movie", "title": "Alien", "year": 1979},
        {"type": "movie", "title": "Up", "year": 1990},
        {"type": "show", "title": "Heat", "year": 1995},
        {"type": "movie", "title": "Geheim", "year": 2000},
    ]}).to_string()).unwrap();
    {
        let mut db = l.app.db.lock().unwrap();
        db.settings.meta_person_details = true;
        let heat = db.items.get_mut(&10).unwrap();
        heat.extra.insert("metadata_source".into(), json!("tmdb"));
        heat.extra.insert("metadata_id".into(), json!("949"));
    }
    let (s, v) = l.send(&l.kid, "GET", "/library/people/tmdb-1158/details", Value::Null);
    assert_eq!((s, v["name"].as_str()), (200, Some("Al Pacino")), "{v}");
    let hits: Vec<Value> = v["credits"].as_array().unwrap().iter().map(|c| c["item"]["ratingKey"].clone()).collect();
    // By TMDB id; by title and year; not another year, not a movie as a show, not a library one may not see.
    assert_eq!(hits, [json!("10"), json!("11"), Value::Null, Value::Null, Value::Null]);
    assert_eq!(l.send(&l.admin, "GET", "/library/people/tmdb-1158/details", Value::Null).1["credits"][4]["item"]["ratingKey"], "20");
    // Switched off, or a key that is no person's: nothing is looked up.
    assert_eq!(l.send(&l.kid, "GET", "/library/people/x.y/details", Value::Null).0, 404);
    assert_eq!(l.send(&l.kid, "GET", &format!("/library/people/{}/details", "a".repeat(41)), Value::Null).0, 404);
    l.app.db.lock().unwrap().settings.meta_person_details = false;
    assert_eq!(l.send(&l.kid, "GET", "/library/people/tmdb-1158/details", Value::Null).0, 403);
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn a_persons_photo_only_when_it_is_a_picture() {
    let l = library("people-photo");
    let people = l.app.data_dir.join("metadata").join("people");
    std::fs::create_dir_all(&people).unwrap();
    std::fs::write(people.join("tmdb-1.jpg"), [0x89u8, b'P', b'N', b'G', 13, 10, 26, 10, b'0', b'0']).unwrap();
    std::fs::write(people.join("tmdb-2.jpg"), b"<html>not found</html>").unwrap();
    let got = raw_get(&l, &l.kid, "/library/people/tmdb-1/thumb");
    assert!(got.starts_with("HTTP/1.1 200") && got.to_ascii_lowercase().contains("content-type: image/png"), "{}", got.lines().next().unwrap_or(""));
    assert!(raw_get(&l, &l.kid, "/library/people/tmdb-2/thumb").starts_with("HTTP/1.1 404"), "a page saved as a photo");
    assert!(raw_get(&l, &l.kid, "/library/people/tmdb-3/thumb").starts_with("HTTP/1.1 404"));
    // The person's page says whether there is a photo.
    let (_, p1) = l.send(&l.kid, "GET", "/library/people/tmdb-1", Value::Null);
    let (_, p2) = l.send(&l.kid, "GET", "/library/people/tmdb-2", Value::Null);
    assert_eq!((p1["thumb"].as_str(), p2["thumb"].clone()), (Some("/library/people/tmdb-1/thumb"), Value::Null));
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn details_for_a_whole_library_are_fetched_again_only_by_an_admin() {
    let l = library("refresh-metadata");
    assert_eq!(l.send(&l.kid, "POST", "/library/sections/1/refreshMetadata", Value::Null).0, 403);
    assert_eq!(l.send(&l.admin, "POST", "/library/sections/x/refreshMetadata", Value::Null).0, 404);
    let (s, v) = l.send(&l.admin, "POST", "/library/sections/1/refreshMetadata", Value::Null);
    let mut queued: Vec<(u64, bool)> = l.app.meta_queue.lock().unwrap().iter().copied().collect();
    queued.sort();
    // The movies and the show, not its seasons and episodes, each fetched anew.
    assert_eq!((s, v["queued"].as_u64()), (200, Some(4)));
    assert_eq!(queued, [(10, true), (11, true), (12, true), (30, true)]);
    let _ = std::fs::remove_dir_all(&l.root);
}

#[test]
fn looking_up_a_match_choosing_one_and_going_back_only_by_an_admin() {
    use crate::library::metadata::fake_internet;
    let l = library("route-matches");
    let net = fake_internet::serve(|path| {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "api.tvmaze.com/search/shows" if q.contains("Lost") => fake_internet::json(json!([{"show": {"id": 123, "name": "Lost", "premiered": "2004-09-22"}}])),
            "api.tvmaze.com/search/shows" => fake_internet::json(json!([])),
            "query.wikidata.org/sparql" => fake_internet::json(json!({"results": {"bindings": []}})),
            _ => Some((500, "text/plain", b"down".to_vec())),
        }
    });
    assert_eq!(l.kid("GET", "/library/metadata/30/matches", Value::Null).0, 403);
    assert_eq!(l.admin("GET", "/library/metadata/999/matches", Value::Null).0, 404);
    assert_eq!(l.admin("GET", "/library/metadata/31/matches", Value::Null), (400, json!({"status": 400, "error": "Details are looked up for movies and shows"})));
    // The show's own title and year; a title typed as a file name read as the scanner does, an empty year as none.
    let (s, v) = l.admin("GET", "/library/metadata/30/matches", Value::Null);
    assert_eq!((s, &v["title"], &v["year"], v["matches"][0]["id"].as_str()), (200, &json!("Lost"), &json!(2004), Some("123")), "{v}");
    let (_, v) = l.admin("GET", "/library/metadata/30/matches?title=Lost.2004.German.1080p&year=", Value::Null);
    assert_eq!((&v["title"], &v["year"]), (&json!("Lost"), &json!(2004)));
    let (_, v) = l.admin("GET", "/library/metadata/30/matches?title=Lost&year=", Value::Null);
    assert_eq!((&v["title"], &v["year"]), (&json!("Lost"), &Value::Null));
    assert!(net.asked.lock().unwrap().iter().any(|a| a.starts_with("api.tvmaze.com/search/shows?q=Lost")));
    // Choosing: both needed; a source not there, TVmaze down said as such.
    assert_eq!(l.admin("PUT", "/library/metadata/30/match", json!({"source": "tvmaze"})), (400, json!({"status": 400, "error": "Send {source, id} from /matches"})));
    assert_eq!(l.admin("PUT", "/library/metadata/30/match", json!({"source": "nowhere", "id": 5})), (502, json!({"status": 502, "error": "unknown source nowhere"})));
    let (s, v) = l.admin("POST", "/library/metadata/30/match?source=tvmaze&id=123", Value::Null);
    assert_eq!(s, 502, "{v}");
    assert_eq!(l.kid("PUT", "/library/metadata/30/match", json!({"source": "tvmaze", "id": "123"})).0, 403);
    // Details again for an episode: its show is looked up.
    let (s, v) = l.admin("POST", "/library/metadata/32/refresh", Value::Null);
    assert_eq!(s, 502, "{v}");
    assert_eq!(l.admin("POST", "/library/metadata/999/refresh", Value::Null).0, 404);
    assert_eq!(l.kid("POST", "/library/metadata/32/refresh", Value::Null).0, 403);
    // Going back to the file names.
    let (s, v) = l.admin("DELETE", "/library/metadata/10/match", Value::Null);
    assert_eq!((s, &v["ok"], &v["item"]["title"]), (200, &json!(true), &json!("Heat")), "{v}");
    assert_eq!(l.kid("POST", "/library/metadata/10/unmatch", Value::Null).0, 403);
    assert_eq!(l.admin("PUT", "/library/metadata/x/unmatch", Value::Null).0, 404);
}

#[test]
fn the_analysis_of_a_title_or_library_and_its_optimized_copies_only_by_an_admin() {
    let l = library("route-analysis");
    for p in ["/library/metadata/10/deepanalyze", "/library/metadata/10/analyze", "/library/metadata/10/optimize", "/library/sections/1/deepanalyze", "/library/sections/1/analyze",
        "/library/sections/1/emptyTrash", "/library/sections/1/refreshMetadata", "/library/sections/1/intros", "/library/metadata/30/intros", "/library/sections/1/credits"] {
        assert_eq!(l.kid("POST", p, Value::Null).0, 403, "{p}");
        assert_eq!(l.admin("POST", &p.replace("/10/", "/x/").replace("/1/", "/x/").replace("/30/", "/x/"), Value::Null).0, 404, "{p}");
    }
    assert_eq!(l.kid("DELETE", "/library/metadata/10/optimize", Value::Null).0, 403);
    // Nothing with a file here: nothing to do, or said why.
    let got: Vec<(u16, Value)> = ["/library/metadata/10/deepanalyze", "/library/metadata/10/analyze", "/library/metadata/10/optimize", "/library/sections/1/deepanalyze", "/library/sections/1/analyze",
        "/library/sections/1/emptyTrash", "/library/sections/1/intros", "/library/metadata/30/intros"].iter().map(|p| l.admin("POST", p, Value::Null)).collect();
    for ((s, v), p) in got.iter().zip(["deep", "analyze", "optimize", "deep sec", "analyze sec", "trash", "intros sec", "intros show"]) {
        assert!(*s == 200 || (*s == 409 && v["error"].as_str().is_some_and(|e| !e.is_empty())), "{p}: {s} {v}");
    }
    assert_eq!(got[5], (200, json!({"ok": true, "removed": 0})));
    assert_eq!(l.admin("DELETE", "/library/metadata/10/optimize", Value::Null), (200, json!({"ok": true, "removed": 0})));
}

#[test]
fn a_librarys_language_and_switches_and_a_scan_of_a_folder_waited_for() {
    let l = library("route-section-more");
    let movies = l.root.join("filme");
    std::fs::create_dir_all(movies.join("Heat (1995)")).unwrap();
    std::fs::write(movies.join("Heat (1995)").join("Heat (1995).mkv"), b"x").unwrap();
    l.app.db.lock().unwrap().sections[0].paths = vec![movies.to_string_lossy().into()];
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"language": "xx"})), (400, json!({"status": 400, "error": "Unknown language"})));
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"scan_interval_minutes": "often"})).0, 400);
    // Only a switch: no scan; another language: the details downloaded again in it.
    assert_eq!(l.admin("PUT", "/library/sections/1", json!({"intro_detection": false, "scan_interval_minutes": 0})), (200, json!({"ok": true, "id": 1})));
    let (s, v) = l.admin("PUT", "/library/sections/1", json!({"language": "DE"}));
    assert_eq!((s, &v["id"]), (200, &json!(1)));
    assert!(v["refetching"].is_u64(), "{v}");
    {
        let db = l.app.db.lock().unwrap();
        let s = &db.sections[0];
        assert_eq!((s.language.as_str(), s.intro_detection, s.scan_interval_minutes), ("de", false, Some(0)));
    }
    // One folder: inside the library's and there; waited for, it says what it found.
    let enc = |p: &Path| enc(&p.to_string_lossy());
    assert_eq!(l.admin("POST", &format!("/library/sections/1/refresh?path={}", enc(&l.root)), Value::Null), (400, json!({"status": 400, "error": "That folder is not inside the library's folders"})));
    assert_eq!(l.admin("POST", &format!("/library/sections/1/refresh?path={}", enc(&movies.join("Nope"))), Value::Null), (400, json!({"status": 400, "error": "Folder not found"})));
    let (s, v) = l.admin("POST", &format!("/library/sections/1/refresh?wait=1&path={}", enc(&movies.join("Heat (1995)"))), Value::Null);
    assert_eq!((s, &v["files"], &v["added"]), (200, &json!(1), &json!(1)), "{v}");
}

#[test]
fn a_persons_details_kept_for_a_while_with_what_of_theirs_is_in_the_library() {
    let l = library("route-person");
    let _net = crate::library::metadata::fake_internet::serve(|_| Some((500, "text/plain", b"down".to_vec())));
    // Switched off; no TMDB key and nothing kept.
    l.app.db.lock().unwrap().settings.meta_person_details = false;
    assert_eq!(l.admin("GET", "/library/people/tmdb-1158/details", Value::Null).0, 403);
    l.app.db.lock().unwrap().settings.meta_person_details = true;
    assert_eq!(l.admin("GET", "/library/people/bad.key/details", Value::Null).0, 404);
    let (s, v) = l.admin("GET", "/library/people/tmdb-1158/details", Value::Null);
    assert_eq!(s, 502, "{v}");
    // Kept from before (also when TMDB cannot be asked): the films one may see are linked, by TMDB id or title and year.
    {
        let mut db = l.app.db.lock().unwrap();
        let x = &mut db.items.get_mut(&11).unwrap().extra;
        x.insert("metadata_source".into(), json!("tmdb"));
        x.insert("metadata_id".into(), json!("348"));
    }
    let cache = l.app.data_dir.join("metadata").join("people");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("tmdb-1158.json"), json!({"name": "Al Pacino", "credits": [
        {"type": "movie", "tmdb_id": 348, "title": "Alien (anders)"}, {"type": "movie", "tmdb_id": 9, "title": "HEAT", "year": 1995},
        {"type": "movie", "tmdb_id": 8, "title": "Geheim", "year": 2000}, {"type": "show", "tmdb_id": 7, "title": "Heat"}]}).to_string()).unwrap();
    let linked = |v: &Value| v["credits"].as_array().unwrap().iter().map(|c| c["item"]["id"].as_u64()).collect::<Vec<_>>();
    let (s, v) = l.admin("GET", "/library/people/tmdb-1158/details", Value::Null);
    assert_eq!((s, &v["name"]), (200, &json!("Al Pacino")));
    assert_eq!(linked(&v), [Some(11), Some(10), Some(20), None]);
    assert_eq!(linked(&l.kid("GET", "/library/people/tmdb-1158/details", Value::Null).1), [Some(11), Some(10), None, None], "not from a library one may not see");
    let (s, v) = l.admin("GET", "/library/people/tmdb-1158/details?refresh=1", Value::Null);
    assert_eq!((s, &v["name"]), (200, &json!("Al Pacino")), "TMDB not to be asked: the kept ones");
}

#[test]
fn the_bell_tells_who_watches_a_show_about_its_new_episodes_and_a_plugin_can_tell_someone() {
    let l = library("notices");
    {
        let mut db = l.app.db.lock().unwrap();
        // The kid watched the pilot; the admin has nothing to do with Lost.
        db.view_mut(2, 32).view_count = 1;
        let mut e: Item = serde_json::from_value(json!({"id": 34, "section_id": 1, "kind": "episode", "title": "Walkabout", "added_at": 34, "updated_at": 0})).unwrap();
        (e.parent_id, e.index) = (Some(31), Some(4));
        db.items.insert(34, e.clone());
        (e.id, e.index, e.title) = (35, Some(5), "White Rabbit".into());
        db.items.insert(35, e);
    }
    crate::api::notices::on_added(&l.app, &[34]);
    let (s, v) = l.kid("GET", "/api/notifications", Value::Null);
    assert_eq!((s, &v["unread"]), (200, &json!(1)), "{v}");
    let n = &v["notifications"][0];
    assert_eq!((&n["kind"], &n["count"], &n["detail"], &n["latest"], &n["item"]["title"]), (&json!("episode"), &json!(1), &json!("S1E4 · Walkabout"), &json!("34"), &json!("Lost")));
    assert_eq!(l.admin("GET", "/api/notifications", Value::Null).1["unread"], 0);
    // The next one the same day: one notification, "2 new episodes".
    crate::api::notices::on_added(&l.app, &[35]);
    let v = l.kid("GET", "/api/notifications", Value::Null).1;
    assert_eq!((&v["unread"], &v["notifications"][0]["count"], &v["notifications"][0]["detail"]), (&json!(1), &json!(2), &json!("")));
    // A plugin tells the admin a wish arrived.
    crate::api::notices::from_plugin(&l.app, &json!({"notify": [{"users": ["admin"], "kind": "wish", "id": 10}]}));
    let v = l.admin("GET", "/api/notifications", Value::Null).1;
    assert_eq!((&v["notifications"][0]["kind"], &v["notifications"][0]["item"]["title"]), (&json!("wish"), &json!("Heat")), "{v}");
    // Read, then cleared.
    let id = l.kid("GET", "/api/notifications", Value::Null).1["notifications"][0]["id"].clone();
    assert_eq!(l.kid("POST", "/api/notifications/read", json!({"id": id})).0, 200);
    assert_eq!(l.kid("GET", "/api/notifications", Value::Null).1["unread"], 0);
    assert_eq!(l.kid("DELETE", "/api/notifications", Value::Null).0, 200);
    assert_eq!(l.kid("GET", "/api/notifications", Value::Null).1["notifications"], json!([]));
    assert_eq!(l.admin("GET", "/api/notifications", Value::Null).1["notifications"].as_array().map(|a| a.len()), Some(1), "only the kid's went");
    // Switched off: nothing new, and the bell is empty.
    l.app.db.lock().unwrap().settings.notifications = false;
    assert_eq!(l.admin("GET", "/api/notifications", Value::Null).1["notifications"], json!([]));
    assert_eq!(l.kid("GET", "/api/me", Value::Null).1["notifications"], false);
}

#[test]
fn a_movie_night_takes_guests_without_an_account_and_matches_the_first_movie_everyone_likes() {
    let l = library("night");
    {
        let mut db = l.app.db.lock().unwrap();
        for id in [10, 11, 12, 20] {
            db.items.get_mut(&id).unwrap().file = Some(db::MediaFile { path: format!("/m/{id}.mkv"), ..Default::default() });
        }
        db.view_mut(2, 12).view_count = 1; // the kid saw Up
        let heat = db.items.get_mut(&10).unwrap();
        heat.summary = "x".repeat(900);
        heat.extra.insert("directors".into(), json!(["Michael Mann"]));
        heat.extra.insert("cast".into(), json!([{"name": "Al Pacino", "role": "Vincent Hanna", "key": "secret"}, {"name": "Robert De Niro"}]));
        for (id, g) in [(10, "Crime"), (11, "Science Fiction"), (30, "Drama")] { db.items.get_mut(&id).unwrap().genres = vec![g.into()]; }
        for id in [32, 33] {
            let e = db.items.get_mut(&id).unwrap();
            e.file = Some(db::MediaFile { path: format!("/s/{id}.mkv"), ..Default::default() });
            e.duration_ms = 2_400_000;
        }
    }
    // What a new night can be chosen from: the genres there are.
    let (s, v) = l.kid("GET", "/api/night?kind=both", Value::Null);
    assert_eq!((s, v["count"].as_u64()), (200, Some(3)), "{v}");
    let mut genres: Vec<&str> = v["genres"].as_array().unwrap().iter().map(|g| g["name"].as_str().unwrap()).collect();
    genres.sort();
    assert_eq!(genres, ["Crime", "Drama", "Science Fiction"]);
    assert_eq!(l.kid("GET", "/api/night?kind=show", Value::Null).1["count"].as_u64(), Some(1));
    // Shows too: Lost with its length per episode; started, it is no longer unwatched.
    let (s, v) = l.kid("POST", "/api/night", json!({"kind": "both", "max_minutes": 45, "genre": "drama"}));
    assert_eq!(s, 400, "one alone is not enough: {v}");
    let (s, v) = l.kid("POST", "/api/night", json!({"kind": "both", "genre": ""}));
    assert_eq!(s, 200, "{v}");
    let lost = v["films"].as_array().unwrap().iter().find(|f| f["title"] == "Lost").cloned().unwrap_or_default();
    assert_eq!((lost["type"].as_str(), lost["episodes"].as_u64(), lost["duration"].as_u64()), (Some("show"), Some(2), Some(2_400_000)), "{v}");
    l.app.db.lock().unwrap().view_mut(2, 32).view_count = 1;
    assert_eq!(l.kid("GET", "/api/night?kind=show", Value::Null).1["count"].as_u64(), Some(0));
    assert_eq!(l.kid("GET", "/api/night?kind=show&unwatched=0", Value::Null).1["count"].as_u64(), Some(1));
    // Children on the couch: only what is rated for their age, nothing without a rating.
    for (id, r) in [(10, "FSK 16"), (11, "FSK 12"), (12, "PG")] { l.app.db.lock().unwrap().items.get_mut(&id).unwrap().content_rating = r.into(); }
    let count = |q: &str| l.kid("GET", &format!("/api/night?kind=both&unwatched=0{q}"), Value::Null).1["count"].as_u64().unwrap();
    assert_eq!((count(""), count("&max_age=16"), count("&max_age=12"), count("&max_age=6")), (4, 3, 2, 0));
    // Released in these years; a title without a year is in none.
    assert_eq!((count("&year_from=1800&year_to=1801"), count("&year_from=&year_to=")), (0, count("")));
    let (_, v) = l.kid("POST", "/api/night", json!({"kind": "both", "unwatched": false, "max_age": 12}));
    assert!(v["films"].as_array().is_some_and(|f| f.len() == 2 && f.iter().all(|f| f["title"] != "Heat" && f["title"] != "Lost")), "{v}");
    // The host's own age limit holds as well, whatever is asked for.
    l.app.db.lock().unwrap().users.iter_mut().find(|u| u.id == 2).unwrap().max_age = Some(12);
    assert_eq!(count("&max_age=16"), 2);
    l.app.db.lock().unwrap().users.iter_mut().find(|u| u.id == 2).unwrap().max_age = None;
    // The kid starts it: their unwatched movies they may see (not Up, not Geheim).
    let (s, v) = l.kid("POST", "/api/night", json!({}));
    assert_eq!(s, 200, "{v}");
    let mut films: Vec<&str> = v["films"].as_array().unwrap().iter().map(|f| f["title"].as_str().unwrap()).collect();
    films.sort();
    assert_eq!(films, ["Alien", "Heat"]);
    // To unfold on the card: the whole plot, who made it and who is in it.
    let heat = v["films"].as_array().unwrap().iter().find(|f| f["title"] == "Heat").unwrap();
    assert_eq!(heat["summary"].as_str().unwrap().len(), 900);
    assert_eq!(heat["directors"], json!(["Michael Mann"]));
    assert_eq!(heat["cast"], json!([{"name": "Al Pacino", "role": "Vincent Hanna"}, {"name": "Robert De Niro", "role": ""}]));
    let code = v["code"].as_str().unwrap().to_string();
    let host_key = v["key"].as_str().unwrap().to_string();
    assert!(v["link"].as_str().unwrap().ends_with(&format!("/#/night/{code}")) && v["qr"].as_str().unwrap().contains("<svg"), "{v}");
    assert_eq!(l.kid("POST", "/api/night", json!({"genre": "Western"})).0, 400, "not enough movies");
    // A guest joins with a name only, no sign-in.
    let (s, v) = l.send("", "POST", &format!("/api/night/{code}/join"), json!({"name": "Oma"}));
    assert_eq!(s, 200, "{v}");
    let guest = v["key"].as_str().unwrap().to_string();
    assert_eq!(v["people"].as_array().map(|p| p.len()), Some(2));
    assert_eq!(l.send("", "POST", &format!("/api/night/{code}/join"), json!({"name": " "})).0, 400);
    // The posters of the night's movies only.
    assert_eq!(l.send("", "GET", &format!("/api/night/{code}/poster/20"), Value::Null).0, 404);
    // Votes: a thumb for Alien from both is a match.
    let vote = |key: &str, id: u64, like: bool| l.send("", "POST", &format!("/api/night/{code}/vote"), json!({"key": key, "id": id, "like": like}));
    assert_eq!(vote("wrong", 11, true).0, 403);
    assert_eq!(vote(&guest, 20, true).0, 404, "not one of the night's");
    assert!(vote(&guest, 11, true).1["matched"].is_null());
    assert!(vote(&host_key, 10, false).1["matched"].is_null());
    // A thumb taken back (the back button).
    let (_, v) = l.send("", "POST", &format!("/api/night/{code}/vote"), json!({"key": host_key, "id": 10, "undo": true}));
    assert!(v["me"]["votes"]["10"].is_null(), "{v}");
    assert!(vote(&host_key, 10, false).1["matched"].is_null());
    let (_, v) = vote(&host_key, 11, true);
    assert_eq!((v["matched"]["title"].as_str(), v["me"]["votes"]["11"].as_bool()), (Some("Alien"), Some(true)), "{v}");
    let (_, v) = l.send("", "GET", &format!("/api/night/{code}?key={guest}"), Value::Null);
    assert_eq!((v["matched"]["title"].as_str(), v["me"]["name"].as_str()), (Some("Alien"), Some("Oma")));
    // Ended by its host (not by someone else).
    assert_eq!(l.send("", "DELETE", &format!("/api/night/{code}"), Value::Null).0, 401);
    assert_eq!(l.kid("DELETE", &format!("/api/night/{code}"), Value::Null).0, 200);
    assert_eq!(l.send("", "GET", &format!("/api/night/{code}"), Value::Null).0, 404);
    // Switched off.
    l.app.db.lock().unwrap().settings.movie_night = false;
    assert_eq!(l.kid("POST", "/api/night", json!({})).0, 404);
}

#[test]
fn a_guest_link_plays_one_title_without_an_account_so_long_and_so_often_as_allowed() {
    let l = library("share");
    {
        let mut db = l.app.db.lock().unwrap();
        db.sections[0].paths = vec![l.root.to_string_lossy().to_string()];
        for id in [10, 32] {
            let path = l.root.join(format!("{id}.mp4"));
            std::fs::write(&path, b"0123456789").unwrap();
            db.items.get_mut(&id).unwrap().file = Some(db::MediaFile { path: path.to_string_lossy().to_string(), container: "mp4".into(), streams: vec![
                serde_json::from_value(json!({"kind": "video", "index": 0, "codec": "h264", "width": 1280, "height": 720, "bit_depth": 8})).unwrap(),
                serde_json::from_value(json!({"kind": "audio", "index": 1, "codec": "aac", "channels": 2, "language": "ger"})).unwrap()], ..Default::default() });
        }
    }
    // Admins only, and only what has a video.
    assert_eq!(l.kid("POST", "/api/shares", json!({"item": 10})).0, 403);
    assert_eq!(l.kid("GET", "/api/shares", Value::Null).0, 403);
    assert_eq!(l.admin("POST", "/api/shares", json!({"item": 30})).0, 400, "a show");
    let (s, v) = l.admin("POST", "/api/shares", json!({"item": 10, "days": 2, "plays": 1, "note": "Oma"}));
    assert_eq!((s, v["maxPlays"].as_u64(), v["note"].as_str()), (200, Some(1), Some("Oma")), "{v}");
    let code = v["code"].as_str().unwrap().to_string();
    assert!(code.len() == 32 && v["link"].as_str().unwrap().ends_with(&format!("/#/watch/{code}")));
    // The guest sees what it is, without tracks, the note or a file's path; looking does not count.
    let at = format!("/api/share/{code}");
    let (s, v) = l.send("", "GET", &at, Value::Null);
    assert_eq!((s, v["title"].as_str(), v["playsLeft"].as_u64(), v["playing"].as_bool()), (200, Some("Heat"), Some(1), Some(false)), "{v}");
    assert!(v.get("audio").is_none() && !v.to_string().contains("Oma") && !v.to_string().contains(".mp4"), "{v}");
    assert_eq!(l.send("", "GET", "/api/share/00000000000000000000000000000000", Value::Null).0, 404);
    // Nothing plays without a viewing's key.
    assert_eq!(l.send("", "GET", &format!("{at}/wrong/stream/file"), Value::Null).0, 404);
    let (s, v) = l.send("", "POST", &format!("{at}/start"), json!({}));
    assert_eq!((s, v["playsLeft"].as_u64(), v["audio"][0]["language"].as_str()), (200, Some(0), Some("ger")), "{v}");
    assert!(!v.to_string().contains(".mp4"), "{v}");
    let key = v["key"].as_str().unwrap().to_string();
    assert_eq!(l.send("", "GET", &format!("{at}/{key}/stream/decision"), Value::Null).1["method"], "direct");
    assert_eq!(l.send("", "GET", &format!("{at}/{key}/stream/file"), Value::Null).0, 200);
    // No download through it, no other title, and the key opens nothing else of the server.
    let raw = ask(&l.app, &format!("GET {at}/{key}/stream/file?download=1&optimized=1 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"));
    assert!(raw.starts_with("HTTP/1.1 200") && !raw.to_lowercase().contains("content-disposition"), "{raw}");
    assert_eq!(l.send(&key, "GET", "/library/metadata/10", Value::Null).0, 401);
    assert_eq!(l.send("", "GET", &format!("/library/parts/10/file?ticket={key}"), Value::Null).0, 401);
    // The same viewing goes on without counting; a new one is refused: started as often as allowed.
    assert_eq!(l.send("", "POST", &format!("{at}/start"), json!({"key": key})).1["key"].as_str(), Some(key.as_str()));
    assert_eq!(l.send("", "GET", &format!("{at}?key={key}"), Value::Null).0, 200);
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 404);
    assert_eq!(l.send("", "POST", &format!("{at}/start"), json!({})).0, 404);
    let (_, v) = l.admin("GET", "/api/shares", Value::Null);
    assert_eq!((v["shares"][0]["plays"].as_u64(), v["shares"][0]["active"].as_bool()), (Some(1), Some(false)), "{v}");
    // Nobody's watch state changed.
    assert_eq!(l.app.db.lock().unwrap().view(1, 10).view_count, 0);
    // Ended by the admin, also for whoever is watching.
    assert_eq!(l.kid("DELETE", &format!("/api/shares/{code}"), Value::Null).0, 403);
    assert_eq!(l.admin("DELETE", &format!("/api/shares/{code}"), Value::Null).0, 200);
    assert_eq!(l.send("", "GET", &format!("{at}/{key}/stream/file"), Value::Null).0, 404);
    // An episode, as often as they like, until its day.
    let (_, v) = l.admin("POST", "/api/shares", json!({"item": "32", "plays": 0}));
    let at = format!("/api/share/{}", v["code"].as_str().unwrap());
    let (_, v) = l.send("", "GET", &at, Value::Null);
    assert_eq!((v["title"].as_str(), v["season"].as_u64(), v["episodeTitle"].as_str(), v["playsLeft"].is_null()), (Some("Lost"), Some(1), Some("Pilot"), true), "{v}");
    for _ in 0..3 { assert_eq!(l.send("", "POST", &format!("{at}/start"), json!({})).0, 200); }
    // Switched off: no link works; on again they do, until they end.
    l.app.db.lock().unwrap().settings.guest_links = false;
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 404);
    l.app.db.lock().unwrap().settings.guest_links = true;
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 200);
    l.app.db.lock().unwrap().shares[0].expires_at = 1;
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 404);
    // Its admin is one no more: nor does the link.
    l.app.db.lock().unwrap().shares[0].expires_at = u64::MAX;
    l.app.db.lock().unwrap().users[0].admin = false;
    assert_eq!(l.send("", "GET", &at, Value::Null).0, 404);
}

#[test]
fn kids_mode_gives_a_profile_a_simpler_home_and_keeps_it_from_settings_downloads_and_deleting() {
    let l = library("kids");
    {
        let mut db = l.app.db.lock().unwrap();
        db.users[1].allow_delete = true;
        db.settings.allow_media_deletion = true;
    }
    assert_eq!(l.kid("PATCH", "/api/users/2", json!({"kids": true})).0, 403, "only an admin sets it");
    let (s, v) = l.admin("PATCH", "/api/users/2", json!({"kids": true}));
    assert_eq!((s, &v["kids"]), (200, &json!(true)));
    let me = l.kid("GET", "/api/me", Value::Null).1;
    assert_eq!((&me["kids"], &me["can_download"], &me["can_delete"]), (&json!(true), &json!(false), &json!(false)));
    assert_eq!(l.kid("POST", "/api/me/password", json!({"old": "x", "new": "yyyyyyyy"})).0, 403);
    assert_eq!(l.kid("POST", "/api/me/prefs", json!({"key": "lang", "value": "de"})).0, 200, "its own language it may choose");
    let hubs = l.kid("GET", "/hubs", Value::Null).1;
    let ids: Vec<&str> = hubs["MediaContainer"]["Hub"].as_array().unwrap().iter().filter_map(|h| h["hubIdentifier"].as_str()).collect();
    assert!(ids.iter().all(|i| ["continueWatching", "watchlist", "recentlyAddedMovies", "recentlyAddedEpisodes"].contains(i)) && !ids.is_empty(), "{ids:?}");
    // Switched off by the owner: the profile is as before.
    l.app.db.lock().unwrap().settings.kids_mode = false;
    let me = l.kid("GET", "/api/me", Value::Null).1;
    assert_eq!((&me["kids"], &me["can_delete"]), (&json!(false), &json!(true)));
}

#[test]
fn a_profile_picture_is_an_emoji_or_a_picture_set_by_the_person_or_an_admin() {
    let l = library("avatar");
    let (s, v) = l.kid("PUT", "/api/me/avatar", json!({"emoji": "🦊"}));
    assert_eq!((s, &v["avatar"], &v["avatar_url"]), (200, &json!("🦊"), &Value::Null), "{v}");
    assert_eq!(l.kid("PUT", "/api/me/avatar", json!({"emoji": "abc"})).0, 400);
    assert_eq!(l.kid("PUT", "/api/users/2/avatar", json!({"emoji": "🐻"})).0, 403, "someone else's only an admin");
    // A picture (a tiny PNG) wins over the emoji.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
    let (s, v) = l.admin("PUT", "/api/users/2/avatar", json!({"data": format!("data:image/png;base64,{png}")}));
    assert_eq!(s, 200, "{v}");
    let url = v["avatar_url"].as_str().unwrap().to_string();
    assert!(url.starts_with("/api/avatar/2?v="));
    assert_eq!(l.admin("PUT", "/api/users/2/avatar", json!({"data": "aGFsbG8="})).0, 415, "not a picture");
    assert_eq!(l.kid("GET", "/api/me", Value::Null).1["avatar_url"], json!(url));
    assert_eq!(l.kid("GET", &url, Value::Null).0, 200);
    l.app.db.lock().unwrap().users[1].home = true;
    assert_eq!(l.send("", "GET", &url, Value::Null).0, 200, "a home profile's for the sign-in screen (here in the local network)");
    l.app.db.lock().unwrap().users[1].home = false;
    assert_eq!(l.send("", "GET", &url, Value::Null).0, 404, "without a sign-in only a home profile's");
    // Kids mode: set by the admin only.
    l.admin("PATCH", "/api/users/2", json!({"kids": true}));
    assert_eq!(l.kid("PUT", "/api/me/avatar", json!({"remove": true})).0, 403);
    let (_, v) = l.admin("PUT", "/api/users/2/avatar", json!({"remove": true}));
    assert_eq!((&v["avatar"], &v["avatar_url"]), (&json!(""), &Value::Null));
}
