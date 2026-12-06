//! Tests of the MCP server (POST /mcp, src/api/mcp.rs) against the small library of [`library`]: the
//! JSON-RPC around it, each tool with the caller's rights, and the open API call's limits.

use super::route_tests::{library, Lib};
use super::*;

/// One MCP message as `tok`: the status and the JSON-RPC answer (null for none).
fn mcp(l: &Lib, tok: &str, msg: Value) -> (u16, Value) { l.send(tok, "POST", "/mcp", msg) }

/// A tool's answer: (is it an error, its text read as JSON, else as a string).
fn tool(l: &Lib, tok: &str, name: &str, args: Value) -> (bool, Value) {
    let (_, v) = mcp(l, tok, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}}));
    let text = v["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("no text: {v}")).to_string();
    (v["result"]["isError"] == true, serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

fn item_ids(v: &Value) -> Vec<u64> { v["items"].as_array().map(|a| a.iter().filter_map(|x| x["id"].as_u64()).collect()).unwrap_or_default() }

#[test]
fn json_rpc_one_message_or_a_batch() {
    let l = library("mcp-rpc");
    let (s, v) = mcp(&l, &l.admin, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}}));
    assert_eq!(s, 200);
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18", "an unknown version gets the newest");
    assert_eq!(v["result"]["serverInfo"]["name"], "lichtspiel");
    assert_eq!(mcp(&l, &l.admin, json!({"jsonrpc": "2.0", "id": "a", "method": "ping"})).1, json!({"jsonrpc": "2.0", "id": "a", "result": {}}));
    for (m, key) in [("resources/list", "resources"), ("resources/templates/list", "resourceTemplates"), ("prompts/list", "prompts")] {
        assert_eq!(mcp(&l, &l.admin, json!({"jsonrpc": "2.0", "id": 2, "method": m})).1["result"][key], json!([]));
    }
    assert_eq!(mcp(&l, &l.admin, json!({"jsonrpc": "2.0", "id": 3, "method": "sing"})).1["error"]["code"], -32601);
    // A batch: one answer per question, none for the notification.
    let (s, v) = mcp(&l, &l.admin, json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}, {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"}]));
    assert_eq!(s, 200);
    assert_eq!(v.as_array().map(|a| a.len()), Some(2));
    assert_eq!(v[1]["result"]["tools"].as_array().map(|a| a.len()), Some(20));
    assert_eq!(mcp(&l, &l.admin, json!([{"jsonrpc": "2.0", "method": "notifications/initialized"}])).0, 202);
    let (s, v) = mcp(&l, &l.admin, json!([]));
    assert_eq!((s, v["error"]["code"].as_i64()), (400, Some(-32700)));
    assert_eq!(mcp(&l, &l.admin, json!("hello")).0, 400);
    assert_eq!(l.admin("GET", "/mcp", Value::Null).0, 405);
}

#[test]
fn tools_browse_and_change_with_the_callers_rights() {
    let l = library("mcp-tools");
    // Libraries and browsing: the profile sees only "Filme".
    let (_, libs) = tool(&l, &l.kid, "list_libraries", json!({}));
    assert_eq!(libs.as_array().unwrap().iter().map(|x| x["title"].clone()).collect::<Vec<_>>(), vec![json!("Filme")]);
    let (err, page) = tool(&l, &l.admin, "browse_library", json!({"library_id": "1", "type": "movie", "sort": "titleSort", "limit": 2}));
    assert!(!err, "{page}");
    assert_eq!(item_ids(&page), vec![11, 10]);
    assert_eq!(page["total"], 3);
    let (_, later) = tool(&l, &l.admin, "browse_library", json!({"library_id": 1, "type": "movie", "sort": "titleSort", "limit": 2, "offset": 2}));
    assert_eq!((item_ids(&later), later["offset"].clone()), (vec![12], json!(2)));
    let (_, from) = tool(&l, &l.admin, "browse_library", json!({"library_id": 1, "type": "movie", "filters": {"year>=": 1990}}));
    let mut got = item_ids(&from);
    got.sort();
    assert_eq!(got, vec![10, 12], "{from}");
    assert_eq!(tool(&l, &l.admin, "browse_library", json!({})), (true, json!("library_id is needed (a number)")));
    // A title, its children, one it may not see.
    let (_, heat) = tool(&l, &l.admin, "get_item", json!({"id": 10}));
    assert_eq!((heat["title"].clone(), heat["year"].clone()), (json!("Heat"), json!(1995)));
    assert!(tool(&l, &l.kid, "get_item", json!({"id": 20})).0);
    assert_eq!(item_ids(&tool(&l, &l.admin, "get_children", json!({"id": 30, "all_episodes": true})).1), vec![32, 33]);
    assert_eq!(item_ids(&tool(&l, &l.admin, "get_children", json!({"id": 30})).1), vec![31]);
    let (err, msg) = tool(&l, &l.admin, "home_row", json!({"row": "favourites"}));
    assert!(err && msg.as_str().unwrap().starts_with("Unknown row"), "{msg}");
    let (err, row) = tool(&l, &l.admin, "home_row", json!({"row": "recently_added", "limit": 1}));
    assert!(!err && item_ids(&row).len() <= 1, "{row}");
    // Watched, rated, on the watchlist: for the caller only.
    assert_eq!(tool(&l, &l.kid, "set_watched", json!({"ids": ["10", 11]})).1, json!({"ok": true, "ids": [10, 11], "watched": true}));
    let (kid_seen, admin_seen) = { let db = l.app.db.lock().unwrap(); (db.view(2, 11).view_count, db.view(1, 11).view_count) };
    assert!(kid_seen > 0 && admin_seen == 0);
    assert!(tool(&l, &l.kid, "set_watched", json!({"ids": []})).0);
    assert!(!tool(&l, &l.kid, "rate", json!({"id": 10, "rating": 14})).0);
    let rated = l.app.db.lock().unwrap().view(2, 10).rating;
    assert_eq!(rated, Some(10.0), "a rating above 10 is 10");
    assert!(tool(&l, &l.kid, "rate", json!({"id": 10})).0);
    assert!(!tool(&l, &l.kid, "set_watchlist", json!({"ids": 12})).0);
    assert_eq!(item_ids(&tool(&l, &l.kid, "get_watchlist", json!({})).1), vec![12]);
    assert!(item_ids(&tool(&l, &l.admin, "get_watchlist", json!({})).1).is_empty());
    // Playlists: made, filled, emptied, listed.
    assert_eq!(tool(&l, &l.kid, "create_playlist", json!({"title": " "})), (true, json!("title is needed")));
    let (_, made) = tool(&l, &l.kid, "create_playlist", json!({"title": "Abend", "ids": [10, 20]}));
    let pl = made["id"].as_u64().unwrap_or_else(|| panic!("{made}"));
    assert!(!tool(&l, &l.kid, "add_to_playlist", json!({"id": pl, "ids": [11, 12]})).0);
    assert!(!tool(&l, &l.kid, "remove_from_playlist", json!({"id": pl, "ids": [10]})).0);
    assert_eq!(item_ids(&tool(&l, &l.kid, "get_playlist", json!({"id": pl})).1), vec![11, 12], "what the profile may not see is not in it");
    assert!(tool(&l, &l.kid, "add_to_playlist", json!({"id": pl})).0);
    let (err, smart) = tool(&l, &l.kid, "create_playlist", json!({"title": "Alt", "rules": [{"field": "year", "op": "<", "value": 2000}], "sort": "year", "limit": 5}));
    assert!(!err && smart["smart"] == true, "{smart}");
    let (_, lists) = tool(&l, &l.kid, "list_playlists", json!({}));
    let titles: Vec<&str> = lists.as_array().unwrap().iter().filter_map(|x| x["title"].as_str()).collect();
    assert!(titles.contains(&"Abend") && titles.contains(&"Alt"), "{titles:?}");
    // Admin only for a profile; the rest open to all.
    assert!(tool(&l, &l.kid, "scan_library", json!({"library_id": 1})).0);
    assert!(tool(&l, &l.admin, "scan_library", json!({})).0);
    assert!(!tool(&l, &l.kid, "get_filter_fields", json!({})).0);
    assert!(!tool(&l, &l.kid, "now_playing", json!({})).0);
    assert!(!tool(&l, &l.admin, "get_related", json!({"id": 10})).0);
}

#[test]
fn the_open_call_reaches_the_api_but_not_videos_files_or_itself() {
    let l = library("mcp-api");
    let (err, v) = tool(&l, &l.admin, "api_request", json!({"path": "library/metadata/10?includeExtras=0", "query": {"x": 1}}));
    assert!(!err, "{v}");
    assert_eq!((v["status"].clone(), v["answer"]["MediaContainer"]["Metadata"][0]["title"].clone()), (json!(200), json!("Heat")));
    assert_eq!(tool(&l, &l.admin, "api_request", json!({"method": "TRACE", "path": "/api/me"})).1, json!("method: GET, POST, PUT, PATCH or DELETE"));
    let (err, v) = tool(&l, &l.admin, "api_request", json!({"path": "/nowhere"}));
    assert!(err && v.as_str().unwrap().starts_with("404"), "{v}");
    // A POST takes its body along.
    let (err, v) = tool(&l, &l.kid, "api_request", json!({"method": "post", "path": "/api/watchlist", "body": {"ids": [11], "watchlist": true}}));
    assert!(!err, "{v}");
    assert_eq!(item_ids(&tool(&l, &l.kid, "get_watchlist", json!({})).1), vec![11]);
    for path in ["/mcp", "/video/transcode/10/stream.mp4", "/library/parts/10/file", "/library/metadata/10/thumb", "/web/index.html",
                 // Doubled slashes reach the same routes, so they are kept out as well.
                 "//mcp", "//library/parts/10/frame", "/library//parts/10/subtitles/0", "//video/transcode/hls/x/seg0.ts"] {
        let (err, v) = tool(&l, &l.admin, "api_request", json!({"method": "POST", "path": path, "body": {"jsonrpc": "2.0", "id": 9, "method": "ping"}}));
        assert!(err && v.as_str().is_some_and(|s| s.contains("not available here")), "{path}: {v}");
    }
}
