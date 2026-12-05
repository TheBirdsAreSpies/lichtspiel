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
