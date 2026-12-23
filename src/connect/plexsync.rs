//! Keeps watched state, resume points and ratings in step with a running
//! Plex Media Server (both ways, or one way only: the master side wins), through Plex's own HTTP API.
//!
//! Each Plex account (its X-Plex-Token) belongs to one person here. Movies and
//! episodes are matched by their file path (folder paths can be translated,
//! like for the import). Every run remembers what both sides agreed on; on the
//! next run a field that changed on one side only goes to the other side, and
//! when both changed, the side watched more recently wins. On the very first
//! run nothing is lost: watched on either side stays watched, a rating set on
//! either side is kept, and the newer resume point wins.
//!
//! The settings live in data/plex-sync.json, what was agreed in
//! data/plex-sync-state.json and the last run's report in
//! data/cache/plex-sync-last.json.

use crate::data::db::{now, ItemKind, Playlist, PlaylistKind};
use crate::data::migrate::{map_path, path_key};
use crate::server::App;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CONFIG: &str = "plex-sync.json";
const STATE: &str = "plex-sync-state.json";
const IDENT: &str = "com.plexapp.plugins.library";
/// Resume points this close together count as the same.
const OFFSET_SLACK_MS: u64 = 5000;
/// Items asked from Plex per request.
const PAGE: usize = 1000;

static RUNNING: AtomicBool = AtomicBool::new(false);
/// Restores going on. A sync and a restore never overlap: the sync's state names item numbers of
/// the library it read, and writing it after a restore would tie them to the restored one.
static RESTORING: AtomicUsize = AtomicUsize::new(0);

/// Kept by a restore while it runs; no sync starts meanwhile.
pub struct RestoreGuard(());
impl Drop for RestoreGuard {
    fn drop(&mut self) { RESTORING.fetch_sub(1, Ordering::SeqCst); }
}

/// Marks a restore as running, or refuses while a sync runs. (Each side sets its own flag first and
/// then looks at the other's, so a sync and a restore starting together can't both go ahead.)
pub fn hold_for_restore() -> Result<RestoreGuard, String> {
    RESTORING.fetch_add(1, Ordering::SeqCst);
    let guard = RestoreGuard(());
    if RUNNING.load(Ordering::SeqCst) { return Err("A sync with Plex is running; restore once it is done".into()); }
    Ok(guard)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Account {
    pub id: String,
    pub token: String,
    pub user_id: u64,
    /// The Plex account's name, as plex.tv tells it (only shown).
    #[serde(default)]
    pub plex_name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PathRule {
    pub from: String,
    pub to: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    /// e.g. http://192.168.1.10:32400
    #[serde(default)]
    pub url: String,
    #[serde(default = "interval")]
    pub interval_minutes: u64,
    #[serde(default = "yes")]
    pub watched: bool,
    #[serde(default = "yes")]
    pub resume: bool,
    #[serde(default = "yes")]
    pub ratings: bool,
    /// Takes over the intro and credits markers Plex found, where this server has none (never the other way).
    #[serde(default = "yes")]
    pub markers: bool,
    /// Takes over which online entry (IMDb/TMDB/TVDB) Plex matched a movie or show with, where this server has no match of its own.
    #[serde(default = "yes")]
    pub matches: bool,
    /// Copies each person's normal Plex video playlists here (Plex is their master; not with "to_plex").
    #[serde(default = "yes")]
    pub playlists: bool,
    /// Keeps each person's watchlist in step with the one of their Plex account (it is kept at Plex online, not on the Plex server).
    #[serde(default = "yes")]
    pub watchlist: bool,
    /// "both", "from_plex" (Plex is the master: this server copies it) or "to_plex" (this server is the master).
    #[serde(default = "both")]
    pub direction: String,
    /// Plex's folder → the same folder here.
    #[serde(default)]
    pub path_map: Vec<PathRule>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// A random id Plex sees as the client's.
    #[serde(default)]
    pub client_id: String,
}

fn interval() -> u64 {
    15
}
fn yes() -> bool {
    true
}
fn both() -> String {
    "both".into()
}

impl Default for Config {
    fn default() -> Self {
        Config { enabled: false, url: String::new(), interval_minutes: interval(), watched: true, resume: true, ratings: true, markers: true, matches: true, playlists: true, watchlist: true, direction: both(), path_map: vec![], accounts: vec![], client_id: String::new() }
    }
}

/// What both sides agreed on for one person and one item.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Snap {
    #[serde(default)]
    w: bool,
    #[serde(default)]
    o: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r: Option<f32>,
    /// When Plex was last asked for this item's intro and credits markers (0 = never).
    #[serde(default, skip_serializing_if = "is_zero")]
    m: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    /// The server the state belongs to; another address starts over.
    #[serde(default)]
    url: String,
    /// "user id:item id"
    #[serde(default)]
    items: BTreeMap<String, Snap>,
    /// "user id:Plex playlist key" → the playlist here kept in step with it.
    #[serde(default)]
    playlists: BTreeMap<String, u64>,
    /// user id → what was on both watchlists after the last sync.
    #[serde(default)]
    watchlists: BTreeMap<u64, Listed>,
    /// Plex's online key of a title → its external ids, for titles the Plex server does not have (asked once).
    #[serde(default)]
    online_ids: BTreeMap<String, Vec<String>>,
}

#[derive(Serialize, Deserialize, Default)]
struct Listed {
    /// The Plex account it was agreed with (its token's last letters); another one starts over.
    #[serde(default)]
    account: String,
    /// Item here → Plex's online key.
    #[serde(default)]
    items: BTreeMap<u64, String>,
}

fn config_path(app: &App) -> PathBuf {
    app.data_dir.join(CONFIG)
}
fn state_path(app: &App) -> PathBuf {
    app.data_dir.join(STATE)
}
fn last_path(app: &App) -> PathBuf {
    app.data_dir.join("cache").join("plex-sync-last.json")
}

pub fn load(app: &App) -> Config {
    let mut c: Config = std::fs::read(config_path(app)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if c.client_id.is_empty() {
        c.client_id = format!("lichtspiel-{}", crate::data::db::random_hex(8));
    }
    c
}

fn write_json<T: Serialize>(path: &PathBuf, v: &T) -> Result<(), String> {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn base(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.starts_with("http://") || u.starts_with("https://") { u.to_string() } else { format!("http://{u}") }
}

fn hint(token: &str) -> String {
    let n = token.chars().count();
    if n <= 4 { "…".into() } else { format!("…{}", token.chars().skip(n - 4).collect::<String>()) }
}

/// The settings as the web app sees them (tokens only as their last letters).
pub fn public(app: &App) -> Value {
    let c = load(app);
    let db = app.db.lock().unwrap();
    let last = std::fs::read(last_path(app)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    json!({
        "enabled": c.enabled, "url": c.url, "interval_minutes": c.interval_minutes,
        "watched": c.watched, "resume": c.resume, "ratings": c.ratings, "markers": c.markers, "matches": c.matches, "playlists": c.playlists, "watchlist": c.watchlist, "direction": c.direction,
        "path_map": c.path_map,
        "accounts": c.accounts.iter().map(|a| json!({"id": a.id, "token_hint": hint(&a.token), "user_id": a.user_id, "plex_name": a.plex_name,
            "username": db.user(a.user_id).map(|u| u.username.clone())})).collect::<Vec<_>>(),
        "running": RUNNING.load(Ordering::SeqCst),
        "last": last,
    })
}

/// Saves new settings: {enabled, url, interval_minutes, watched, resume, ratings, markers, matches, playlists, watchlist, direction,
/// path_map: [{from, to}], accounts: [{id?, token?, user_id}]} (a known id
/// without a token keeps its token).
pub fn update(app: &App, body: &Value) -> Result<Value, String> {
    let mut c = load(app);
    if let Some(v) = body.get("enabled").and_then(Value::as_bool) { c.enabled = v; }
    if let Some(v) = body.get("url").and_then(Value::as_str) { c.url = v.trim().to_string(); }
    if let Some(v) = body.get("interval_minutes").and_then(Value::as_u64) { c.interval_minutes = v.clamp(1, 24 * 60); }
    for (k, f) in [("watched", &mut c.watched), ("resume", &mut c.resume), ("ratings", &mut c.ratings), ("markers", &mut c.markers), ("matches", &mut c.matches), ("playlists", &mut c.playlists), ("watchlist", &mut c.watchlist)] {
        if let Some(v) = body.get(k).and_then(Value::as_bool) { *f = v; }
    }
    if let Some(v) = body.get("direction").and_then(Value::as_str) {
        if !["both", "from_plex", "to_plex"].contains(&v) { return Err("Direction must be both, from_plex or to_plex".into()); }
        c.direction = v.into();
    }
    if let Some(list) = body.get("path_map").and_then(Value::as_array) {
        c.path_map = list.iter().map(|r| PathRule { from: r["from"].as_str().unwrap_or("").trim().into(), to: r["to"].as_str().unwrap_or("").trim().into() })
            .filter(|r| !r.from.is_empty() && !r.to.is_empty()).collect();
    }
    if let Some(list) = body.get("accounts").and_then(Value::as_array) {
        let users: Vec<u64> = app.db.lock().unwrap().users.iter().map(|u| u.id).collect();
        let mut out: Vec<Account> = vec![];
        for a in list {
            let user_id = a["user_id"].as_u64().ok_or("Pick a person for every Plex account")?;
            if !users.contains(&user_id) { return Err("That person does not exist".into()); }
            if out.iter().any(|x| x.user_id == user_id) { return Err("Each person can have only one Plex account".into()); }
            let old = a["id"].as_str().and_then(|id| c.accounts.iter().find(|x| x.id == id));
            let token = a["token"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from).or(old.map(|o| o.token.clone()))
                .ok_or("Enter the Plex token for every new account")?;
            let plex_name = if old.is_some_and(|o| o.token == token) { old.unwrap().plex_name.clone() } else { plex_account_name(&c.client_id, &token).unwrap_or_default() };
            out.push(Account { id: old.map(|o| o.id.clone()).unwrap_or_else(|| crate::data::db::random_hex(6)), token, user_id, plex_name });
        }
        c.accounts = out;
    }
    if c.enabled && c.url.is_empty() { return Err("Enter the Plex server's address".into()); }
    write_json(&config_path(app), &c)?;
    Ok(public(app))
}

// ------------------------------------------------------------------ Plex API

fn agent() -> ureq::Agent {
    // Only the Plex address set by the admin (or plex.tv) is asked: a redirect could take the Plex token elsewhere.
    ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).redirects(0).build()
}

fn plex_err(url: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401, _) => "Plex did not accept the token (HTTP 401)".into(),
        ureq::Error::Status(code, _) => format!("Plex answered HTTP {code} for {}", url.split('?').next().unwrap_or(url)),
        ureq::Error::Transport(t) => format!("Plex is not reachable: {t}"),
    }
}

fn request(method: &str, url: &str, client: &str, token: &str) -> Result<Value, String> {
    // In tests the stand-in for the internet (metadata::fake_internet) answers for Plex and plex.tv.
    let r = agent().request(method, &crate::library::metadata::address(url))
        .set("X-Plex-Token", token)
        .set("X-Plex-Client-Identifier", client)
        .set("X-Plex-Product", crate::server::APP_NAME)
        .set("Accept", "application/json")
        .call()
        .map_err(|e| plex_err(url, e))?;
    let text = r.into_string().map_err(|e| e.to_string())?;
    if text.trim().is_empty() { return Ok(Value::Null); }
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn plex_account_name(client: &str, token: &str) -> Option<String> {
    let v = request("GET", "https://plex.tv/api/v2/user", client, token).ok()?;
    v["username"].as_str().or(v["title"].as_str()).map(String::from).filter(|s| !s.is_empty())
}

struct PlexItem {
    rk: String,
    /// The episode's number.
    index: Option<u32>,
    files: Vec<String>,
    count: u32,
    offset: u64,
    last: u64,
    rating: Option<f32>,
    /// When it was rated there (Plex's lastRatedAt; 0 when it does not say).
    rated: u64,
    /// Plex's own guid and its external ids ("imdb://tt0133093", "tmdb://603", ...), for a movie; an episode's show.
    guid: String,
    ids: Vec<String>,
    show_rk: Option<String>,
}

/// An item's markers as Plex tells them: (intro (start, end) ms, credits start ms).
fn plex_markers(url: &str, client: &str, token: &str, rk: &str) -> Result<(Option<(u64, u64)>, Option<u64>), String> {
    let v = request("GET", &format!("{url}/library/metadata/{rk}?includeMarkers=1"), client, token)?;
    let (mut intro, mut credits) = (None, None);
    for m in v["MediaContainer"]["Metadata"][0]["Marker"].as_array().into_iter().flatten() {
        let (Some(s), Some(e)) = (num(&m["startTimeOffset"]), num(&m["endTimeOffset"])) else { continue };
        let (s, e) = (s.max(0.0) as u64, e.max(0.0) as u64);
        match m["type"].as_str() {
            Some("intro") if e > s && intro.is_none() => intro = Some((s, e)),
            Some("credits") if credits.is_none() => credits = Some(s),
            _ => {}
        }
    }
    Ok((intro, credits))
}

struct PlexSection {
    key: String,
    kind: String,
    title: String,
    paths: Vec<String>,
}

fn sections(url: &str, client: &str, token: &str) -> Result<Vec<PlexSection>, String> {
    let v = request("GET", &format!("{url}/library/sections"), client, token)?;
    Ok(v["MediaContainer"]["Directory"].as_array().cloned().unwrap_or_default().iter().map(|d| PlexSection {
        key: d["key"].as_str().map(String::from).unwrap_or_else(|| d["key"].to_string()),
        kind: d["type"].as_str().unwrap_or("").into(),
        title: d["title"].as_str().unwrap_or("").into(),
        paths: d["Location"].as_array().map(|l| l.iter().filter_map(|x| x["path"].as_str().map(String::from)).collect()).unwrap_or_default(),
    }).collect())
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn guid_ids(m: &Value) -> Vec<String> {
    m["Guid"].as_array().into_iter().flatten().filter_map(|g| g["id"].as_str().map(String::from)).collect()
}

/// The movies, or episodes of a show library. For a show library the shows' external ids are
/// collected into `shows` too (by Plex's key).
fn items(url: &str, client: &str, token: &str, s: &PlexSection, shows: &mut HashMap<String, (String, Vec<String>)>) -> Result<Vec<PlexItem>, String> {
    let kind = match s.kind.as_str() { "movie" => 1, "show" => 4, _ => return Ok(vec![]) };
    if kind == 4 {
        let mut start = 0;
        loop {
            let v = request("GET", &format!("{url}/library/sections/{}/all?type=2&includeGuids=1&X-Plex-Container-Start={start}&X-Plex-Container-Size={PAGE}", s.key), client, token)?;
            let mc = &v["MediaContainer"];
            let list = mc["Metadata"].as_array().cloned().unwrap_or_default();
            let n = list.len();
            for m in list {
                let rk = m["ratingKey"].as_str().map(String::from).unwrap_or_else(|| m["ratingKey"].to_string());
                shows.insert(rk, (m["guid"].as_str().unwrap_or("").to_string(), guid_ids(&m)));
            }
            let total = num(&mc["totalSize"]).map(|t| t as usize).unwrap_or(0);
            start += n;
            if n == 0 || n < PAGE || start >= total { break; }
        }
    }
    let mut out = vec![];
    let mut start = 0;
    loop {
        let v = request("GET", &format!("{url}/library/sections/{}/all?type={kind}&includeGuids=1&X-Plex-Container-Start={start}&X-Plex-Container-Size={PAGE}", s.key), client, token)?;
        let mc = &v["MediaContainer"];
        let list = mc["Metadata"].as_array().cloned().unwrap_or_default();
        let n = list.len();
        for m in list {
            let rk = m["ratingKey"].as_str().map(String::from).unwrap_or_else(|| m["ratingKey"].to_string());
            let files = m["Media"].as_array().into_iter().flatten()
                .flat_map(|md| md["Part"].as_array().cloned().unwrap_or_default())
                .filter_map(|p| p["file"].as_str().map(String::from))
                // Plex's own copies (sync, optimized versions) are no files of the library.
                .filter(|f| !crate::data::migrate::plex_own_copy(f)).collect();
            out.push(PlexItem {
                rk,
                index: num(&m["index"]).map(|n| n as u32).filter(|_| kind == 4),
                files,
                count: num(&m["viewCount"]).unwrap_or(0.0) as u32,
                offset: num(&m["viewOffset"]).unwrap_or(0.0) as u64,
                last: num(&m["lastViewedAt"]).unwrap_or(0.0) as u64,
                rating: num(&m["userRating"]).map(|r| r as f32).filter(|r| *r > 0.0),
                rated: num(&m["lastRatedAt"]).unwrap_or(0.0) as u64,
                guid: m["guid"].as_str().unwrap_or("").to_string(),
                ids: guid_ids(&m),
                show_rk: m["grandparentRatingKey"].as_str().map(String::from).or_else(|| num(&m["grandparentRatingKey"]).map(|n| (n as u64).to_string())),
            });
        }
        let total = num(&mc["totalSize"]).map(|t| t as usize).unwrap_or(0);
        start += n;
        if n == 0 || n < PAGE || start >= total { break; }
    }
    Ok(out)
}

/// Checks the address and a token: the server's name and its movie and show
/// libraries, each folder with the folder here it seems to be.
pub fn test(app: &App, body: &Value) -> Result<Value, String> {
    let c = load(app);
    let url = base(body["url"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&c.url));
    if url == "http://" { return Err("Enter the Plex server's address".into()); }
    let token = body["token"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from)
        .or_else(|| body["account_id"].as_str().and_then(|id| c.accounts.iter().find(|a| a.id == id)).map(|a| a.token.clone()))
        .or_else(|| c.accounts.first().map(|a| a.token.clone()))
        .ok_or("Enter a Plex token")?;
    let root = request("GET", &format!("{url}/"), &c.client_id, &token)?;
    let secs = sections(&url, &c.client_id, &token)?;
    let maps: Vec<(String, String)> = c.path_map.iter().map(|r| (r.from.clone(), r.to.clone())).collect();
    let ours: Vec<String> = app.db.lock().unwrap().sections.iter().flat_map(|s| s.paths.clone()).collect();
    Ok(json!({
        "server": root["MediaContainer"]["friendlyName"].as_str().unwrap_or(""),
        "version": root["MediaContainer"]["version"].as_str().unwrap_or(""),
        "plex_name": plex_account_name(&c.client_id, &token),
        "libraries": secs.iter().filter(|s| s.kind == "movie" || s.kind == "show").map(|s| json!({
            "title": s.title, "type": s.kind,
            "folders": s.paths.iter().map(|p| {
                let mapped = map_path(p, &maps);
                let known = ours.iter().any(|o| { let (a, b) = (path_key(o), path_key(&mapped)); a == b || b.starts_with(&format!("{a}/")) || a.starts_with(&format!("{b}/")) });
                json!({"plex": p, "here": mapped, "in_a_library": known, "suggested": if known { String::new() } else { crate::data::migrate::suggest(p, &ours) }})
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

// ------------------------------------------------------------------ sync

enum Push {
    Scrobble,
    Unscrobble,
    Progress(u64),
    Rate(Option<f32>),
}

#[derive(Default)]
struct Counts {
    watched: usize,
    unwatched: usize,
    resume: usize,
    ratings: usize,
}

impl Counts {
    fn json(&self) -> Value {
        json!({"watched": self.watched, "unwatched": self.unwatched, "resume": self.resume, "ratings": self.ratings})
    }
}

fn same_offset(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= OFFSET_SLACK_MS
}

/// Picks one side's value: changed on one side → that side; on both → the
/// newer one; nothing agreed yet → `first`.
fn pick<T: Clone>(agreed: Option<T>, here: T, plex: T, plex_newer: bool, eq: impl Fn(&T, &T) -> bool, first: impl FnOnce(T, T) -> T) -> T {
    match agreed {
        None => first(here, plex),
        Some(s) => {
            let here_changed = !eq(&here, &s);
            let plex_changed = !eq(&plex, &s);
            match (here_changed, plex_changed) {
                (false, true) => plex,
                (true, false) => here,
                (true, true) if plex_newer => plex,
                _ => here,
            }
        }
    }
}

/// One-way sync: the master side's value always wins ("from_plex": Plex, "to_plex": here).
fn directed<T>(dir: &str, picked: T, here: T, plex: T) -> T {
    match dir {
        "from_plex" => plex,
        "to_plex" => here,
        _ => picked,
    }
}

/// Starts a run on a background thread unless one or a restore is running.
pub fn start_now(app: &Arc<App>) -> Result<(), &'static str> {
    if RUNNING.swap(true, Ordering::SeqCst) { return Err("A sync with Plex is already running"); }
    if RESTORING.load(Ordering::SeqCst) > 0 {
        RUNNING.store(false, Ordering::SeqCst);
        return Err("A backup is being restored; try again in a moment");
    }
    let a = app.clone();
    std::thread::spawn(move || {
        let r = run(&a);
        RUNNING.store(false, Ordering::SeqCst);
        if let Err(e) = &r { elog!("Plex sync: {e}"); }
    });
    Ok(())
}

/// Runs every few minutes when switched on.
pub fn start(app: &Arc<App>) {
    let a = app.clone();
    std::thread::spawn(move || {
        let mut last: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_secs(30));
            let c = load(&a);
            if !c.enabled || c.url.is_empty() || c.accounts.is_empty() { continue; }
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(c.interval_minutes.max(1) * 60)) { continue; }
            last = Some(Instant::now());
            let _ = start_now(&a);
        }
    });
}

fn run(app: &Arc<App>) -> Result<Value, String> {
    let c = load(app);
    let started = now();
    let shown = {
        let mut job = app.job.lock().unwrap();
        if job.is_none() {
            *job = Some(("Syncing with Plex".into(), 0, c.accounts.len().max(1)));
            app.job_cancel.store(false, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    };
    let r = run_inner(app, &c);
    if shown {
        *app.job.lock().unwrap() = None;
        app.job_cancel.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    let report = match &r {
        Ok(accounts) => json!({"at": started, "finished_at": now(), "ok": accounts.iter().all(|a| a["error"].is_null()), "accounts": accounts}),
        Err(e) => json!({"at": started, "finished_at": now(), "ok": false, "error": e, "accounts": []}),
    };
    let _ = write_json(&last_path(app), &report);
    r.map(|_| report)
}

/// Shows how far the sync is in the activity bar (only when the sync is the job shown there).
fn progress(app: &App, step: &str, done: usize, total: usize) {
    if let Some(j) = app.job.lock().unwrap().as_mut().filter(|j| j.0.starts_with("Syncing with Plex")) {
        *j = (step.into(), done, total.max(1));
    }
}

fn run_inner(app: &Arc<App>, c: &Config) -> Result<Vec<Value>, String> {
    if c.url.is_empty() { return Err("No Plex server address set".into()); }
    if c.accounts.is_empty() { return Err("No Plex account added".into()); }
    let url = base(&c.url);
    let mut state: State = std::fs::read(state_path(app)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if state.url != url {
        state = State { url: url.clone(), ..Default::default() };
    }
    let maps: Vec<(String, String)> = c.path_map.iter().map(|r| (r.from.clone(), r.to.clone())).collect();
    // Files here → movie or episode.
    let by_path: HashMap<String, u64> = {
        let db = app.db.lock().unwrap();
        db.items.values().filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Episode) && !i.is_extra())
            .flat_map(|i| i.all_files().into_iter().map(move |f| (crate::data::migrate::file_key(i, &f.path), i.id))).collect()
    };
    let mut reports = vec![];
    for acc in &c.accounts {
        let mut rep = json!({"user_id": acc.user_id, "plex_name": acc.plex_name});
        match sync_account(app, c, &url, acc, &maps, &by_path, &mut state) {
            Ok(v) => { if let Value::Object(m) = v { for (k, x) in m { rep[k] = x; } } }
            Err(e) => rep["error"] = json!(e),
        }
        reports.push(rep);
        if app.job_cancelled() { break; }
    }
    write_json(&state_path(app), &state)?;
    Ok(reports)
}

fn sync_account(app: &Arc<App>, c: &Config, url: &str, acc: &Account, maps: &[(String, String)], by_path: &HashMap<String, u64>, state: &mut State) -> Result<Value, String> {
    let u = acc.user_id;
    if app.db.lock().unwrap().user(u).is_none() { return Err("The person for this Plex account no longer exists".into()); }
    let mut plex: Vec<PlexItem> = vec![];
    let mut shows: HashMap<String, (String, Vec<String>)> = HashMap::new();
    let libs = sections(url, &c.client_id, &acc.token)?;
    for (n, s) in libs.iter().enumerate() {
        progress(app, "Syncing with Plex: reading the libraries", n, libs.len());
        plex.extend(items(url, &c.client_id, &acc.token, s, &mut shows)?);
        if app.job_cancelled() { return Err("Cancelled".into()); }
    }
    let mut matched: Vec<(PlexItem, u64)> = vec![];
    let mut missing: Vec<String> = vec![];
    for p in plex {
        let find = |f: &String| {
            let k = path_key(&map_path(f, maps));
            by_path.get(&k).or_else(|| by_path.get(&crate::data::migrate::episode_key(&k, p.index))).copied()
        };
        match p.files.iter().find_map(find) {
            Some(id) => matched.push((p, id)),
            None => missing.push(p.files.first().cloned().unwrap_or_default()),
        }
    }
    let plex_items = matched.len() + missing.len();
    let (mut here, mut there) = (Counts::default(), Counts::default());
    let mut pushes: Vec<(String, String, Push)> = vec![];
    // Two Plex items can point at the same file here (a movie in two Plex libraries); the first counts.
    let mut done: std::collections::HashSet<u64> = Default::default();
    {
        let mut db = app.db.lock().unwrap();
        for (p, id) in &matched {
            if !done.insert(*id) { continue; }
            let key = format!("{u}:{id}");
            let lv = db.view(u, *id);
            let agreed = state.items.get(&key).cloned();
            let plex_newer = p.last > lv.last_viewed_at;
            let mut res = agreed.clone().unwrap_or_default();
            let mut scrobbled = false;
            // Finished in Plex (watched there, not here, no new resume point there): the resume point
            // here is from before, like Plex clears its own when something is marked watched.
            let mut finished_in_plex = false;
            if c.watched {
                let w = pick(agreed.as_ref().map(|s| s.w), lv.view_count > 0, p.count > 0, plex_newer, |a, b| a == b, |a, b| a || b);
                let w = directed(&c.direction, w, lv.view_count > 0, p.count > 0);
                res.w = w;
                if w != (lv.view_count > 0) {
                    let v = db.view_mut(u, *id);
                    if w {
                        v.view_count = p.count.max(1);
                        v.last_viewed_at = v.last_viewed_at.max(p.last);
                        v.finished = false;
                        if p.count > 0 && p.offset == 0 {
                            finished_in_plex = true;
                            v.view_offset_ms = 0; // counted below, with the resume points
                        }
                        // Watched in Plex at a known time: a viewing like one here (Wrapped counts it).
                        // Without a time it is only marked, like ticking it off by hand.
                        let at = if p.last > 0 { p.last } else { now() };
                        db.record_play_at(u, *id, p.last == 0, at);
                        here.watched += 1;
                    } else {
                        v.view_count = 0;
                        v.finished = false;
                        here.unwatched += 1;
                    }
                }
                if w != (p.count > 0) {
                    pushes.push((key.clone(), p.rk.clone(), if w { Push::Scrobble } else { Push::Unscrobble }));
                    scrobbled = w;
                    if w { there.watched += 1 } else { there.unwatched += 1 }
                }
            }
            if c.resume {
                let o = pick(agreed.as_ref().map(|s| s.o), lv.view_offset_ms, p.offset, plex_newer, |a, b| same_offset(*a, *b), |a, b| if plex_newer { b } else { a });
                let o = directed(&c.direction, o, lv.view_offset_ms, p.offset);
                let o = if finished_in_plex { 0 } else { o };
                res.o = o;
                if !same_offset(o, lv.view_offset_ms) {
                    let v = db.view_mut(u, *id);
                    v.view_offset_ms = o;
                    v.last_viewed_at = v.last_viewed_at.max(p.last);
                    here.resume += 1;
                }
                // Plex clears the resume point itself when something is marked watched.
                if !same_offset(o, p.offset) && !(scrobbled && o == 0) {
                    pushes.push((key.clone(), p.rk.clone(), Push::Progress(o)));
                    there.resume += 1;
                }
            }
            if c.ratings {
                let eq = |a: &Option<f32>, b: &Option<f32>| match (a, b) { (Some(x), Some(y)) => (x - y).abs() < 0.05, (None, None) => true, _ => false };
                let r = pick(agreed.as_ref().map(|s| s.r), lv.rating, p.rating, plex_newer, eq, |a, b| a.or(b));
                let r = directed(&c.direction, r, lv.rating, p.rating);
                res.r = r;
                if !eq(&r, &lv.rating) {
                    // When: Plex's time for its own rating, else now; none when it was taken away.
                    let at = if r.is_none() { 0 } else if eq(&r, &p.rating) && p.rated > 0 { p.rated } else { now() };
                    let v = db.view_mut(u, *id);
                    (v.rating, v.rated_at) = (r, at);
                    here.ratings += 1;
                }
                if !eq(&r, &p.rating) {
                    pushes.push((key.clone(), p.rk.clone(), Push::Rate(r)));
                    there.ratings += 1;
                }
            }
            state.items.insert(key, res);
        }
    }
    app.save();
    // Which online entry Plex matched a movie or show with: kept as the match here, and the details
    // (title, poster, plot) are fetched for exactly that entry. Titles that already have a match
    // here keep it until their details are refreshed (then Plex's entry wins).
    let mut matches_taken = 0;
    if c.matches && c.direction != "to_plex" {
        let mut queue: Vec<u64> = vec![];
        {
            let mut db = app.db.lock().unwrap();
            let mut seen: std::collections::HashSet<u64> = Default::default();
            for (p, id) in &matched {
                if !seen.insert(*id) { continue; }
                let Some(it) = db.items.get(id) else { continue };
                let (target, guid, ids) = match it.kind {
                    ItemKind::Movie => (*id, p.guid.clone(), p.ids.clone()),
                    ItemKind::Episode => {
                        let Some(top) = crate::server::App::top_level(&db, *id) else { continue };
                        let Some((g, i)) = p.show_rk.as_ref().and_then(|k| shows.get(k)) else { continue };
                        (top, g.clone(), i.clone())
                    }
                    _ => continue,
                };
                let Some((src, eid)) = crate::data::migrate::plex_external_id(&guid, &ids) else { continue };
                let Some(t) = db.items.get_mut(&target) else { continue };
                if t.extra.contains_key("plex_id") || t.extra.get("unmatched_by_hand").and_then(Value::as_bool) == Some(true) { continue; }
                let unmatched = !t.extra.contains_key("metadata_source");
                t.extra.insert("plex_id".into(), json!({"source": src, "id": eid}));
                matches_taken += 1;
                if unmatched { queue.push(target); }
            }
        }
        if matches_taken > 0 {
            app.save();
            app.queue_online_details(&queue, false);
        }
    }
    // Intro and credits markers Plex found, where this server has none. Plex is asked once per item
    // and week; an item with a marker is not asked again.
    let mut markers_taken = 0;
    if c.markers && c.direction != "to_plex" {
        let week = 7 * 86400;
        let mut seen: std::collections::HashSet<u64> = Default::default();
        let todo: Vec<(String, u64, String)> = {
            let db = app.db.lock().unwrap();
            matched.iter().filter(|(_, id)| seen.insert(*id)).filter_map(|(p, id)| {
                let it = db.items.get(id)?;
                let f = it.file.as_ref()?;
                let need_credits = it.parts.is_empty() && !it.extra.contains_key("credits_ms") && f.credits_ms.is_empty();
                let need_intro = it.kind == ItemKind::Episode && !it.extra.contains_key("intro_ms") && f.intro_ms.is_empty();
                let key = format!("{u}:{id}");
                let asked = state.items.get(&key).map(|s| s.m).unwrap_or(0);
                ((need_credits || need_intro) && now().saturating_sub(asked) >= week).then(|| (p.rk.clone(), *id, key))
            }).collect()
        };
        let total = todo.len();
        for (n, (rk, id, key)) in todo.into_iter().enumerate() {
            if app.job_cancelled() { break; }
            if n % 10 == 0 { progress(app, "Syncing with Plex: taking intro and credits markers", n, total); }
            let Ok((intro, credits)) = plex_markers(url, &c.client_id, &acc.token, &rk) else { continue };
            if let Some(it) = app.db.lock().unwrap().items.get_mut(&id) {
                let is_episode = it.kind == ItemKind::Episode;
                let whole = it.parts.is_empty() && !it.extra.contains_key("credits_ms");
                let intro_free = is_episode && !it.extra.contains_key("intro_ms");
                if let Some(f) = it.file.as_mut() {
                    if let Some(c0) = credits.filter(|_| whole && f.credits_ms.is_empty()) {
                        f.credits_ms = vec![c0];
                        f.credits_source = "plex".into();
                        f.credits_checked = crate::data::db::CREDITS_DETECTOR_VERSION;
                        f.credits_errors = 0;
                        markers_taken += 1;
                    }
                    if let Some((s, e)) = intro.filter(|_| intro_free && f.intro_ms.is_empty()) {
                        f.intro_ms = vec![s, e];
                        f.intro_checked = crate::library::intro::DETECTOR_VERSION;
                        f.intro_errors = 0;
                        markers_taken += 1;
                    }
                }
            }
            state.items.entry(key).or_default().m = now();
        }
        if markers_taken > 0 { app.save(); }
    }
    // The person's playlists, from Plex (a failure there does not stop the rest).
    let playlists = if c.playlists && c.direction != "to_plex" {
        progress(app, "Syncing with Plex: playlists", 0, 1);
        let by_rk: HashMap<String, u64> = matched.iter().map(|(p, id)| (p.rk.clone(), *id)).collect();
        sync_playlists(app, url, c, acc, &by_rk, state).unwrap_or_else(|e| json!({"error": e}))
    } else {
        Value::Null
    };
    // The watchlist, with the one of the Plex account (a failure there does not stop the rest).
    let watchlist = if c.watchlist {
        progress(app, "Syncing with Plex: watchlist", 0, 1);
        let mut online: HashMap<String, u64> = HashMap::new();
        {
            let db = app.db.lock().unwrap();
            for (p, id) in &matched {
                let (guid, target) = match db.items.get(id).map(|i| i.kind) {
                    Some(ItemKind::Movie) => (Some(p.guid.as_str()), Some(*id)),
                    Some(ItemKind::Episode) => (p.show_rk.as_ref().and_then(|k| shows.get(k)).map(|s| s.0.as_str()), crate::server::App::top_level(&db, *id)),
                    _ => continue,
                };
                if let (Some(k), Some(t)) = (guid.and_then(online_key), target) { online.entry(k).or_insert(t); }
            }
        }
        sync_watchlist(app, c, acc, online, state).unwrap_or_else(|e| json!({"error": e}))
    } else {
        Value::Null
    };
    // Then tell Plex. What could not be sent is agreed again next time.
    let mut errors: Vec<String> = vec![];
    let total = pushes.len();
    let mut pushes = pushes.into_iter().enumerate();
    while let Some((n, (key, rk, push))) = pushes.next() {
        if n % 10 == 0 { progress(app, "Syncing with Plex: sending the changes to Plex", n, total); }
        // Cancelled: what was not sent yet is agreed again next time.
        if app.job_cancelled() {
            state.items.remove(&key);
            for (_, (k, ..)) in pushes { state.items.remove(&k); }
            errors.push("Cancelled".into());
            break;
        }
        let q = format!("key={rk}&identifier={IDENT}");
        let r = match push {
            Push::Scrobble => request("GET", &format!("{url}/:/scrobble?{q}"), &c.client_id, &acc.token),
            Push::Unscrobble => request("GET", &format!("{url}/:/unscrobble?{q}"), &c.client_id, &acc.token),
            Push::Progress(ms) => request("GET", &format!("{url}/:/progress?{q}&time={ms}&state=stopped"), &c.client_id, &acc.token),
            Push::Rate(r) => request("PUT", &format!("{url}/:/rate?{q}&rating={}", r.map(|x| format!("{x}")).unwrap_or_else(|| "-1".into())), &c.client_id, &acc.token),
        };
        if let Err(e) = r {
            state.items.remove(&key);
            if errors.len() < 5 { errors.push(e); }
        }
    }
    Ok(json!({
        "plex_items": plex_items, "matched": matched.len(), "not_found": missing.len(),
        "not_found_examples": missing.iter().take(8).collect::<Vec<_>>(),
        "to_here": here.json(), "to_plex": there.json(), "markers": markers_taken, "matches": matches_taken, "playlists": playlists, "watchlist": watchlist,
        "error": if errors.is_empty() { Value::Null } else { json!(format!("Not everything reached Plex: {}", errors.join("; "))) },
    }))
}

/// Where Plex keeps the watchlists: with the account, online.
const DISCOVER: &str = "https://discover.provider.plex.tv";
/// Titles whose ids are asked from Plex online per run (each once).
const LOOKUPS: usize = 100;

/// Plex's online key of a movie or show ("plex://movie/5d77…" → "5d77…").
fn online_key(guid: &str) -> Option<String> {
    let k = guid.strip_prefix("plex://movie/").or_else(|| guid.strip_prefix("plex://show/"))?;
    (!k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric())).then(|| k.to_string())
}

/// The titles on the account's watchlist, newest first: (Plex's online key, is it a show, since when or 0).
/// An answer that is not a whole list is an error: what is missing would count as taken off.
fn plex_watchlist(client: &str, token: &str) -> Result<Vec<(String, bool, u64)>, String> {
    let mut out = vec![];
    let mut start = 0;
    loop {
        let v = request("GET", &format!("{DISCOVER}/library/sections/watchlist/all?sort=watchlistedAt:desc&X-Plex-Container-Start={start}&X-Plex-Container-Size=100"), client, token)?;
        let mc = &v["MediaContainer"];
        let list = mc["Metadata"].as_array().cloned().unwrap_or_default();
        let total = num(&mc["totalSize"]).or_else(|| num(&mc["size"])).ok_or("Plex did not answer with a watchlist")? as usize;
        start += list.len();
        for m in &list {
            let key = m["guid"].as_str().and_then(online_key).or_else(|| m["ratingKey"].as_str().map(String::from));
            if let Some(k) = key { out.push((k, m["type"] == "show", num(&m["watchlistedAt"]).unwrap_or(0.0) as u64)); }
        }
        if start >= total { return Ok(out); }
        if list.is_empty() { return Err("Plex did not send the whole watchlist".into()); }
    }
}

/// Keeps the person's watchlist (movies and shows) in step with their Plex account's: what was put on or taken
/// off on one side since the last sync is on the other side too; the first time both lists are put together.
/// Titles that are not in the library stay on the Plex list as they are.
/// `online`: Plex's online keys → the item here, as far as the Plex server told them.
fn sync_watchlist(app: &App, c: &Config, acc: &Account, mut online: HashMap<String, u64>, state: &mut State) -> Result<Value, String> {
    let started = now();
    let plex = plex_watchlist(&c.client_id, &acc.token)?;
    let u = acc.user_id;
    let mut agreed = state.watchlists.remove(&u).filter(|l| l.account == hint(&acc.token)).map(|l| l.items).unwrap_or_default();
    for (id, k) in &agreed { online.entry(k.clone()).or_insert(*id); }
    // On the Plex list, but not on the Plex server: found here by its IMDb, TMDB or TheTVDB id.
    let mut asked = 0;
    for (k, ..) in &plex {
        if online.contains_key(k) || state.online_ids.contains_key(k) || asked >= LOOKUPS || app.job_cancelled() { continue; }
        asked += 1;
        let Ok(v) = request("GET", &format!("{DISCOVER}/library/metadata/{k}"), &c.client_id, &acc.token) else { continue };
        let ids = guid_ids(&v["MediaContainer"]["Metadata"][0]);
        if !ids.is_empty() { state.online_ids.insert(k.clone(), ids); }
    }
    let (mut added, mut removed, mut sends) = (0, 0, vec![]);
    let mut elsewhere = 0;
    {
        let mut db = app.db.lock().unwrap();
        let Some(user) = db.user(u).cloned() else { return Err("The person for this Plex account no longer exists".into()) };
        let mut by_id: HashMap<(bool, String), u64> = HashMap::new();
        for it in db.items.values().filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Show) && !i.hidden()) {
            for (src, v) in it.extra.get("ids").and_then(Value::as_object).into_iter().flatten() {
                let v = v.as_str().map(String::from).unwrap_or_else(|| v.to_string());
                by_id.entry((it.kind == ItemKind::Show, format!("{src}://{v}"))).or_insert(it.id);
            }
        }
        let mut there: HashMap<u64, u64> = HashMap::new();
        let mut key_of: HashMap<u64, String> = online.iter().map(|(k, id)| (*id, k.clone())).collect();
        for (n, (k, show, at)) in plex.iter().enumerate() {
            let id = online.get(k).copied().or_else(|| state.online_ids.get(k)?.iter().find_map(|i| by_id.get(&(*show, i.clone())).copied()));
            match id {
                Some(id) => {
                    // Without a time from Plex: now, in Plex's order.
                    there.entry(id).or_insert(if *at > 0 { *at } else { started.saturating_sub(n as u64) });
                    key_of.insert(id, k.clone());
                }
                None => elsewhere += 1,
            }
        }
        for (id, k) in key_of {
            if !db.items.get(&id).is_some_and(|i| !i.hidden() && db.can_see_item(&user, i)) { agreed.remove(&id); continue; }
            let (h, p) = (db.view(u, id).watchlist_at > 0, there.contains_key(&id));
            // The two differ: the side that is no longer as agreed has changed.
            let on = directed(&c.direction, if h == p { h } else { !agreed.contains_key(&id) }, h, p);
            if on != h {
                db.view_mut(u, id).watchlist_at = if on { there.get(&id).copied().unwrap_or(started) } else { 0 };
                if on { added += 1 } else { removed += 1 }
            }
            if on != p {
                sends.push((id, k, on));
            } else if on {
                agreed.insert(id, k);
            } else {
                agreed.remove(&id);
            }
        }
    }
    if added + removed > 0 { app.save(); }
    let (mut sent, mut taken_off, mut error) = (0, 0, None);
    for (id, k, on) in sends {
        // What could not be sent stays as it was agreed before, so it is sent next time.
        if app.job_cancelled() { break; }
        let what = if on { "addToWatchlist" } else { "removeFromWatchlist" };
        match request("PUT", &format!("{DISCOVER}/actions/{what}?ratingKey={k}"), &c.client_id, &acc.token) {
            Ok(_) if on => { agreed.insert(id, k); sent += 1; }
            Ok(_) => { agreed.remove(&id); taken_off += 1; }
            Err(e) => error = Some(e),
        }
    }
    state.watchlists.insert(u, Listed { account: hint(&acc.token), items: agreed });
    Ok(json!({"added": added, "removed": removed, "plex_added": sent, "plex_removed": taken_off, "elsewhere": elsewhere, "error": error}))
}

/// A Plex key as text (Plex sends it as a string, sometimes as a number).
fn key_str(v: &Value) -> String {
    v.as_str().map(String::from).unwrap_or_else(|| v.to_string())
}

/// The person's normal Plex video playlists, copied here with Plex as their master: created, kept in step
/// (name, summary, the titles and their order) and removed when they are removed in Plex. A list here of the
/// same name (from the import, say) is taken over instead of a second one. Titles not found here are left
/// out; a list with none of them is not created. Smart lists are only counted (their rules are Plex's own).
/// `by_rk`: Plex's movie and episode keys → the item here.
fn sync_playlists(app: &App, url: &str, c: &Config, acc: &Account, by_rk: &HashMap<String, u64>, state: &mut State) -> Result<Value, String> {
    let u = acc.user_id;
    let v = request("GET", &format!("{url}/playlists?playlistType=video"), &c.client_id, &acc.token)?;
    let mut plex: Vec<(String, String, String, Vec<u64>)> = vec![];
    let mut smart = 0;
    for p in v["MediaContainer"]["Metadata"].as_array().into_iter().flatten() {
        if p["smart"].as_bool() == Some(true) || num(&p["smart"]) == Some(1.0) {
            smart += 1;
            continue;
        }
        let rk = key_str(&p["ratingKey"]);
        let mut ids: Vec<u64> = vec![];
        let mut start = 0;
        loop {
            let l = request("GET", &format!("{url}/playlists/{rk}/items?X-Plex-Container-Start={start}&X-Plex-Container-Size={PAGE}"), &c.client_id, &acc.token)?;
            let mc = &l["MediaContainer"];
            let list = mc["Metadata"].as_array().cloned().unwrap_or_default();
            let n = list.len();
            for m in &list {
                if let Some(id) = by_rk.get(&key_str(&m["ratingKey"])) {
                    if !ids.contains(id) { ids.push(*id); }
                }
            }
            let total = num(&mc["totalSize"]).map(|t| t as usize).unwrap_or(0);
            start += n;
            if n == 0 || n < PAGE || start >= total { break; }
        }
        plex.push((rk, p["title"].as_str().unwrap_or("").to_string(), p["summary"].as_str().unwrap_or("").to_string(), ids));
    }
    let (mut made, mut updated, mut removed) = (0, 0, 0);
    let mut db = app.db.lock().unwrap();
    let mut kept: std::collections::HashSet<String> = Default::default();
    for (rk, title, summary, ids) in plex {
        let key = format!("{u}:{rk}");
        kept.insert(key.clone());
        let ours = |x: &Playlist| x.owner_id == u && x.kind == PlaylistKind::Manual;
        let at = state.playlists.get(&key).and_then(|id| db.playlists.iter().position(|x| x.id == *id && ours(x)))
            .or_else(|| db.playlists.iter().position(|x| ours(x) && x.title == title && !state.playlists.values().any(|v| *v == x.id)));
        match at {
            Some(i) => {
                let pl = &mut db.playlists[i];
                if pl.items != ids || pl.title != title || pl.summary != summary {
                    (pl.items, pl.title, pl.summary, pl.updated_at) = (ids, title, summary, now());
                    updated += 1;
                }
                state.playlists.insert(key, pl.id);
            }
            None if ids.is_empty() => {}
            None => {
                let (id, t) = (db.new_id(), now());
                db.playlists.push(Playlist { id, owner_id: u, title, summary, kind: PlaylistKind::Manual, items: ids, query: None, default_key: None, shared: false, pinned: false, created_at: t, updated_at: t });
                state.playlists.insert(key, id);
                made += 1;
            }
        }
    }
    // Removed in Plex: removed here too (only the lists this sync keeps in step).
    let prefix = format!("{u}:");
    let gone: Vec<(String, u64)> = state.playlists.iter().filter(|(k, _)| k.starts_with(&prefix) && !kept.contains(*k)).map(|(k, id)| (k.clone(), *id)).collect();
    for (k, id) in gone {
        state.playlists.remove(&k);
        let before = db.playlists.len();
        db.playlists.retain(|x| !(x.id == id && x.owner_id == u && x.kind == PlaylistKind::Manual));
        removed += before - db.playlists.len();
    }
    drop(db);
    if made + updated + removed > 0 { app.save(); }
    Ok(json!({"created": made, "updated": updated, "removed": removed, "smart_skipped": smart}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_sync_starts_while_a_backup_is_restored() {
        let root = std::env::temp_dir().join(format!("lichtspiel-sync-restore-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = std::sync::Arc::new(crate::server::App::open(&root.join("data")));
        let restore = super::hold_for_restore().unwrap();
        let r = super::start_now(&app);
        drop(restore);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(r, Err("A backup is being restored; try again in a moment"));
    }

    use super::*;

    #[test]
    fn plex_is_asked_but_its_redirects_are_not_followed() {
        let (other, hits) = crate::server::tests::local_web(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        let redirect: &'static [u8] = Box::leak(format!("HTTP/1.1 302 Found\r\nLocation: http://{other}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes().into_boxed_slice());
        let (plex, plex_hits) = crate::server::tests::local_web(redirect);
        let _ = request("GET", &format!("http://{plex}/library/sections"), "client", "token");
        assert_eq!(plex_hits.load(std::sync::atomic::Ordering::SeqCst), 1, "the Plex server on the home network was not asked");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0, "a redirect from Plex sent the Plex token elsewhere");
    }

    #[test]
    fn the_watchlist_goes_both_ways_and_what_was_taken_off_stays_off() {
        use crate::library::metadata::fake_internet;
        let (app, root) = crate::server::tests::test_app("plexsync-watchlist");
        {
            let mut db = app.db.lock().unwrap();
            for (id, title) in [(50u64, "Heat"), (51, "Alien"), (52, "Ran")] {
                db.items.insert(id, serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": title, "sort_title": title, "added_at": 0, "updated_at": 0,
                    "extra": {"ids": {"tmdb": id.to_string()}}})).unwrap());
            }
            db.view_mut(1, 51).watchlist_at = 99;
        }
        // Plex's list: Heat (known by its key), Ran (only by its id), and one that is not here.
        let list = Arc::new(std::sync::Mutex::new(vec!["aa", "cc", "dd"]));
        let l = list.clone();
        let net = fake_internet::serve_calls(move |call| {
            let mut l = l.lock().unwrap();
            let (path, q) = call.path.split_once('?').unwrap_or((&call.path, ""));
            match path.strip_prefix("discover.provider.plex.tv/")? {
                "library/sections/watchlist/all" => fake_internet::json(json!({"MediaContainer": {"totalSize": l.len(),
                    "Metadata": l.iter().map(|k| json!({"ratingKey": k, "guid": format!("plex://movie/{k}"), "type": "movie"})).collect::<Vec<_>>()}})),
                "library/metadata/cc" => fake_internet::json(json!({"MediaContainer": {"Metadata": [{"Guid": [{"id": "tmdb://52"}]}]}})),
                "library/metadata/dd" => fake_internet::json(json!({"MediaContainer": {"Metadata": [{"Guid": [{"id": "tmdb://999"}]}]}})),
                "actions/addToWatchlist" if q == "ratingKey=bb" => { l.push("bb"); fake_internet::json(json!({})) }
                "actions/removeFromWatchlist" if q == "ratingKey=aa" => { l.retain(|k| *k != "aa"); fake_internet::json(json!({})) }
                _ => None,
            }
        });
        let c = Config::default();
        let acc = Account { id: "a".into(), token: "token".into(), user_id: 1, plex_name: String::new() };
        let mut state = State::default();
        let known = || -> HashMap<String, u64> { [("aa".to_string(), 50), ("bb".to_string(), 51)].into() };
        let on = |id: u64| app.db.lock().unwrap().view(1, id).watchlist_at > 0;
        // First the two lists together.
        let r = sync_watchlist(&app, &c, &acc, known(), &mut state).unwrap();
        assert_eq!(r, json!({"added": 2, "removed": 0, "plex_added": 1, "plex_removed": 0, "elsewhere": 1, "error": null}));
        assert!(on(50) && on(51) && on(52));
        // Heat taken off here, Alien in Plex.
        app.db.lock().unwrap().view_mut(1, 50).watchlist_at = 0;
        list.lock().unwrap().retain(|k| *k != "bb");
        let r = sync_watchlist(&app, &c, &acc, known(), &mut state).unwrap();
        assert_eq!(r, json!({"added": 0, "removed": 1, "plex_added": 0, "plex_removed": 1, "elsewhere": 1, "error": null}));
        assert!(!on(50) && !on(51) && on(52));
        assert_eq!(*list.lock().unwrap(), ["cc", "dd"]);
        // Nothing more to do, and the ids are asked only once.
        let r = sync_watchlist(&app, &c, &acc, known(), &mut state).unwrap();
        assert_eq!((&r["added"], &r["removed"], &r["plex_added"], &r["plex_removed"]), (&json!(0), &json!(0), &json!(0), &json!(0)));
        assert_eq!(net.asked.lock().unwrap().iter().filter(|p| p.contains("library/metadata/")).count(), 2);
        // An answer that is no list takes nothing off.
        drop(net);
        let _net = fake_internet::serve(|_| fake_internet::json(json!({})));
        assert!(sync_watchlist(&app, &c, &acc, known(), &mut state).is_err());
        assert!(on(52));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A Plex server with one movie library holding `movie` (its JSON); anything else answers {}.
    fn fake_plex(movie: Value) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || for mut s in l.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
            let body = if path == "/library/sections" {
                json!({"MediaContainer": {"Directory": [{"key": "1", "type": "movie", "title": "Movies"}]}})
            } else if path.starts_with("/library/sections/1/all") {
                json!({"MediaContainer": {"totalSize": 1, "Metadata": [movie.clone()]}})
            } else {
                json!({})
            }.to_string();
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
        });
        format!("http://{addr}")
    }

    #[test]
    fn finished_in_plex_leaves_continue_watching_here() {
        let (app, root) = crate::server::tests::test_app("plexsync-finished");
        {
            let mut db = app.db.lock().unwrap();
            let mut it: crate::data::db::Item = serde_json::from_value(json!({"id": 50, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat",
                "added_at": 0, "updated_at": 0, "duration_ms": 6_000_000})).unwrap();
            it.file = Some(crate::data::db::MediaFile { path: "/m/Heat.mkv".into(), ..Default::default() });
            db.items.insert(50, it);
            // Half watched here, recently.
            let v = db.view_mut(1, 50);
            v.view_offset_ms = 3_000_000;
            v.last_viewed_at = now();
        }
        // Finished in Plex: watched, no resume point, and no time it was watched (marked by hand).
        let url = fake_plex(json!({"ratingKey": "7", "viewCount": 1, "Media": [{"Part": [{"file": "/m/Heat.mkv"}]}]}));
        let c: Config = serde_json::from_value(json!({"url": url, "markers": false, "matches": false, "watchlist": false})).unwrap();
        let acc = Account { id: "a".into(), token: "t".into(), user_id: 1, plex_name: String::new() };
        let by_path: HashMap<String, u64> = [(path_key("/m/Heat.mkv"), 50)].into();
        let mut state = State::default();
        let r = sync_account(&app, &c, &url, &acc, &[], &by_path, &mut state).unwrap();
        let v = app.db.lock().unwrap().view(1, 50);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((v.view_count, v.view_offset_ms), (1, 0), "{r}");
        assert_eq!(r["to_here"]["resume"], json!(1));
        // Nothing goes back to Plex: it already has it so.
        assert_eq!(r["to_plex"]["resume"], json!(0));
    }

    /// A rating that comes over from Plex keeps when it was given there (lastRatedAt), else the time it came.
    #[test]
    fn a_rating_from_plex_keeps_when_it_was_given() {
        for (name, rated, want) in [("plexsync-rated-at", Some(12_345u64), Some(12_345u64)), ("plexsync-rated-now", None, None)] {
            let (app, root) = crate::server::tests::test_app(name);
            {
                let mut db = app.db.lock().unwrap();
                let mut it: crate::data::db::Item = serde_json::from_value(json!({"id": 50, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat",
                    "added_at": 0, "updated_at": 0})).unwrap();
                it.file = Some(crate::data::db::MediaFile { path: "/m/Heat.mkv".into(), ..Default::default() });
                db.items.insert(50, it);
            }
            let mut movie = json!({"ratingKey": "7", "userRating": 8.0, "Media": [{"Part": [{"file": "/m/Heat.mkv"}]}]});
            if let Some(r) = rated { movie["lastRatedAt"] = json!(r); }
            let url = fake_plex(movie);
            let c: Config = serde_json::from_value(json!({"url": url, "markers": false, "matches": false, "watchlist": false})).unwrap();
            let acc = Account { id: "a".into(), token: "t".into(), user_id: 1, plex_name: String::new() };
            let by_path: HashMap<String, u64> = [(path_key("/m/Heat.mkv"), 50)].into();
            let start = now();
            let r = sync_account(&app, &c, &url, &acc, &[], &by_path, &mut State::default()).unwrap();
            let v = app.db.lock().unwrap().view(1, 50);
            let _ = std::fs::remove_dir_all(&root);
            assert_eq!(v.rating, Some(8.0), "{r}");
            match want {
                Some(at) => assert_eq!(v.rated_at, at),
                None => assert!(v.rated_at >= start, "a rating from Plex without a time has none: {}", v.rated_at),
            }
        }
    }

    /// A Plex server answering each path (without its query) from `answers`, which the test can change between runs.
    fn fake_plex_with(answers: std::sync::Arc<std::sync::Mutex<HashMap<String, Value>>>) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || for mut s in l.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("").split('?').next().unwrap_or("").to_string();
            let body = answers.lock().unwrap().get(&path).cloned().unwrap_or(json!({})).to_string();
            let _ = s.write_all(format!("HTTP/1.1 200 OK
Content-Type: application/json
Content-Length: {}
Connection: close

{body}", body.len()).as_bytes());
        });
        format!("http://{addr}")
    }

    #[test]
    fn playlists_come_over_from_plex_and_go_when_removed_there() {
        let (app, root) = crate::server::tests::test_app("plexsync-playlists");
        {
            let mut db = app.db.lock().unwrap();
            for (id, title) in [(50, "Heat"), (51, "Ronin")] {
                let mut it: crate::data::db::Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": title, "sort_title": title, "added_at": 0, "updated_at": 0})).unwrap();
                it.file = Some(crate::data::db::MediaFile { path: format!("/m/{title}.mkv"), ..Default::default() });
                db.items.insert(id, it);
            }
            // From the import earlier: taken over, not doubled.
            db.playlists.push(Playlist { id: 900, owner_id: 1, title: "Krimis".into(), summary: String::new(), kind: PlaylistKind::Manual, items: vec![50], query: None, default_key: None, shared: false, pinned: false, created_at: 0, updated_at: 0 });
        }
        let answers = std::sync::Arc::new(std::sync::Mutex::new(HashMap::from([
            ("/library/sections".to_string(), json!({"MediaContainer": {"Directory": [{"key": "1", "type": "movie", "title": "Movies"}]}})),
            ("/library/sections/1/all".to_string(), json!({"MediaContainer": {"totalSize": 2, "Metadata": [
                {"ratingKey": "7", "Media": [{"Part": [{"file": "/m/Heat.mkv"}]}]},
                {"ratingKey": "8", "Media": [{"Part": [{"file": "/m/Ronin.mkv"}]}]}]}})),
            ("/playlists".to_string(), json!({"MediaContainer": {"Metadata": [
                {"ratingKey": "100", "title": "Abend", "summary": "Für heute", "smart": false},
                {"ratingKey": "101", "title": "Krimis", "smart": false},
                {"ratingKey": "102", "title": "Neu", "smart": true}]}})),
            // Ronin first, then Heat; 99 is not here.
            ("/playlists/100/items".to_string(), json!({"MediaContainer": {"totalSize": 3, "Metadata": [{"ratingKey": "8"}, {"ratingKey": "99"}, {"ratingKey": 7}]}})),
            ("/playlists/101/items".to_string(), json!({"MediaContainer": {"totalSize": 2, "Metadata": [{"ratingKey": "7"}, {"ratingKey": "8"}]}})),
        ])));
        let url = fake_plex_with(answers.clone());
        let c: Config = serde_json::from_value(json!({"url": url, "markers": false, "matches": false, "watched": false, "resume": false, "ratings": false})).unwrap();
        let acc = Account { id: "a".into(), token: "t".into(), user_id: 1, plex_name: String::new() };
        let by_path: HashMap<String, u64> = [(path_key("/m/Heat.mkv"), 50), (path_key("/m/Ronin.mkv"), 51)].into();
        let mut state = State::default();
        let r = sync_account(&app, &c, &url, &acc, &[], &by_path, &mut state).unwrap();
        let lists = |app: &App| app.db.lock().unwrap().playlists.iter().filter(|p| p.owner_id == 1).map(|p| (p.title.clone(), p.summary.clone(), p.items.clone())).collect::<Vec<_>>();
        let first = lists(&app);
        let r1 = r["playlists"].clone();
        // Removed in Plex: removed here too; the other stays.
        answers.lock().unwrap().insert("/playlists".into(), json!({"MediaContainer": {"Metadata": [{"ratingKey": "101", "title": "Krimis", "smart": false}]}}));
        let r = sync_account(&app, &c, &url, &acc, &[], &by_path, &mut state).unwrap();
        let second = lists(&app);
        // Plex as the master only the other way round: nothing is taken.
        let c2: Config = serde_json::from_value(json!({"url": url, "direction": "to_plex", "markers": false, "matches": false})).unwrap();
        let r3 = sync_account(&app, &c2, &url, &acc, &[], &by_path, &mut state).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(first, vec![("Krimis".into(), String::new(), vec![50, 51]), ("Abend".into(), "Für heute".into(), vec![51, 50])], "{r1}");
        assert_eq!(r1, json!({"created": 1, "updated": 1, "removed": 0, "smart_skipped": 1}));
        assert_eq!(second, vec![("Krimis".into(), String::new(), vec![50, 51])]);
        assert_eq!(r["playlists"]["removed"], json!(1));
        assert!(r3["playlists"].is_null());
    }

    #[test]
    fn one_way_follows_the_master() {
        assert!(!directed("from_plex", true, true, false));
        assert!(directed("to_plex", false, true, false));
        assert!(directed("both", true, false, false));
    }

    #[test]
    fn picks_the_side_that_changed() {
        let eq = |a: &bool, b: &bool| a == b;
        // First run: watched anywhere stays watched.
        assert!(pick(None, false, true, false, eq, |a, b| a || b));
        assert!(pick(None, true, false, true, eq, |a, b| a || b));
        // Unwatched on Plex only → unwatched here.
        assert!(!pick(Some(true), true, false, false, eq, |a, b| a || b));
        // Unwatched here only → stays unwatched.
        assert!(!pick(Some(true), false, true, true, eq, |a, b| a || b));
        // Both changed: the newer side.
        assert_eq!(pick(Some(10_000u64), 50_000, 90_000, true, |a, b| same_offset(*a, *b), |a, _| a), 90_000);
        assert_eq!(pick(Some(10_000u64), 50_000, 90_000, false, |a, b| same_offset(*a, *b), |a, _| a), 50_000);
        // A few seconds apart is the same place.
        assert_eq!(pick(Some(10_000u64), 12_000, 10_000, true, |a, b| same_offset(*a, *b), |a, _| a), 12_000);
    }

    // ------------------------------------------------- against a stand-in for Plex (metadata::fake_internet)

    use crate::library::metadata::fake_internet::{self, Answer, Call};

    const PLEX: &str = "http://plex.local:32400";

    /// An item with one file (none for an empty path); `extra` adds fields such as parent_id.
    fn add_item(app: &App, id: u64, kind: &str, title: &str, path: &str, extra: Value) {
        let mut v = json!({"id": id, "section_id": 1, "kind": kind, "title": title, "sort_title": title, "added_at": 0, "updated_at": 0});
        if let (Some(m), Some(e)) = (v.as_object_mut(), extra.as_object()) { m.extend(e.clone()); }
        let mut it: crate::data::db::Item = serde_json::from_value(v).unwrap();
        if !path.is_empty() { it.file = Some(crate::data::db::MediaFile { path: path.into(), ..Default::default() }); }
        app.db.lock().unwrap().items.insert(id, it);
    }

    /// A movie as Plex lists it, in its folder /data/movies.
    fn plex_movie(rk: &str, title: &str, extra: Value) -> Value {
        let mut m = json!({"ratingKey": rk, "Media": [{"Part": [{"file": format!("/data/movies/{title}.mkv")}]}]});
        if let (Some(o), Some(e)) = (m.as_object_mut(), extra.as_object()) { o.extend(e.clone()); }
        m
    }

    fn plex_json(v: Value) -> Option<Answer> { fake_internet::json(v) }
    fn plex_empty() -> Option<Answer> { Some((200, "text/plain", vec![])) }
    fn plex_status(code: u16) -> Option<Answer> { Some((code, "text/plain", b"no".to_vec())) }

    /// What was sent to Plex ("GET scrobble?key=…"), in order.
    fn sent(net: &fake_internet::Internet) -> Vec<String> {
        net.calls.lock().unwrap().iter().filter_map(|c| c.path.strip_prefix("plex.local:32400/:/").map(|p| format!("{} {p}", c.method))).collect()
    }

    fn save_config(app: &App, v: Value) {
        let c: Config = serde_json::from_value(v).unwrap();
        write_json(&config_path(app), &c).unwrap();
    }

    fn read_json(path: &PathBuf) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The settings are saved tidied up; plex.tv is asked for the account's name once per new token, and the
    /// token is only ever shown by its last letters. Wrong settings are refused and the saved ones stay.
    #[test]
    fn settings_are_saved_and_a_token_shown_only_by_its_end() {
        let (app, root) = crate::server::tests::test_app("plexsync-settings");
        let net = fake_internet::serve(|p| match p { "plex.tv/api/v2/user" => plex_json(json!({"title": "Papa"})), _ => None });
        let r = update(&app, &json!({"enabled": true, "url": " http://plex.local:32400 ", "interval_minutes": 0, "ratings": false, "direction": "from_plex",
            "path_map": [{"from": " /data/movies ", "to": "/volume1/Filme"}, {"from": "", "to": "/x"}],
            "accounts": [{"token": " abcdefgh ", "user_id": 1}]})).unwrap();
        let id = r["accounts"][0]["id"].as_str().unwrap().to_string();
        // A known account without a token keeps its token and name; a new one is asked about.
        let r2 = update(&app, &json!({"interval_minutes": 5000, "accounts": [{"id": id, "user_id": 1}, {"token": "xy", "user_id": 2}]})).unwrap();
        let asked = net.asked.lock().unwrap().len();
        let refused = [
            json!({"direction": "sideways"}),
            json!({"accounts": [{"token": "t"}]}),
            json!({"accounts": [{"token": "t", "user_id": 99}]}),
            json!({"accounts": [{"token": "t", "user_id": 1}, {"token": "u", "user_id": 1}]}),
            json!({"accounts": [{"user_id": 1}]}),
            json!({"url": ""}),
        ].map(|b| update(&app, &b).unwrap_err());
        let kept = load(&app);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!([&r["enabled"], &r["url"], &r["interval_minutes"], &r["watched"], &r["ratings"], &r["direction"], &r["running"]],
            [&json!(true), &json!(PLEX), &json!(1), &json!(true), &json!(false), &json!("from_plex"), &json!(false)]);
        assert_eq!(r["path_map"], json!([{"from": "/data/movies", "to": "/volume1/Filme"}]));
        assert_eq!(r["accounts"], json!([{"id": id, "token_hint": "…efgh", "user_id": 1, "plex_name": "Papa", "username": "admin"}]));
        assert!(!r.to_string().contains("abcd") && !r2.to_string().contains("abcd"), "{r2}");
        assert_eq!(r2["interval_minutes"], json!(1440));
        assert_eq!(r2["accounts"], json!([{"id": id, "token_hint": "…efgh", "user_id": 1, "plex_name": "Papa", "username": "admin"},
            {"id": r2["accounts"][1]["id"], "token_hint": "…", "user_id": 2, "plex_name": "Papa", "username": "kid"}]));
        assert_eq!(asked, 2, "plex.tv is asked for each new token only");
        assert_eq!(refused.map(|e| e.to_string()), ["Direction must be both, from_plex or to_plex", "Pick a person for every Plex account", "That person does not exist",
            "Each person can have only one Plex account", "Enter the Plex token for every new account", "Enter the Plex server's address"].map(String::from));
        assert_eq!((kept.direction.as_str(), kept.accounts.len(), kept.accounts[0].token.as_str(), kept.url.as_str()), ("from_plex", 2, "abcdefgh", PLEX));
    }

    /// A check names the Plex server, the account, and the folders of its movie and show libraries with the
    /// folder here each seems to be (translated, and whether a library here holds it). A missing address or
    /// token, a token Plex turns down and an error of Plex are said.
    #[test]
    fn a_check_names_the_server_and_its_folders_here() {
        let (app, root) = crate::server::tests::test_app("plexsync-check");
        app.db.lock().unwrap().sections.push(serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": ["/volume1/Filme"], "created_at": 0})).unwrap());
        let _net = fake_internet::serve(|p| match p {
            "plex.local:32400/" => plex_json(json!({"MediaContainer": {"friendlyName": "Wohnzimmer", "version": "1.41.0"}})),
            "plex.local:32400/library/sections" => plex_json(json!({"MediaContainer": {"Directory": [
                {"key": "1", "type": "movie", "title": "Movies", "Location": [{"path": "/data/movies/Action"}, {"path": "/data/kids"}]},
                {"key": 2, "type": "artist", "title": "Music", "Location": [{"path": "/data/music"}]}]}})),
            "plex.tv/api/v2/user" => plex_json(json!({"username": "papa"})),
            p if p.starts_with("plex.locked/") => plex_status(401),
            p if p.starts_with("plex.broken/") => plex_status(500),
            _ => None,
        });
        save_config(&app, json!({"path_map": [{"from": "/data/movies", "to": "/volume1/Filme"}]}));
        let errors = [json!({}), json!({"url": PLEX}), json!({"url": "plex.locked", "token": "t"}), json!({"url": "http://plex.broken/", "token": "t"})]
            .map(|b| test(&app, &b).unwrap_err());
        // The saved address and the token of the account asked for.
        save_config(&app, json!({"url": PLEX, "path_map": [{"from": "/data/movies", "to": "/volume1/Filme"}],
            "accounts": [{"id": "a", "token": "t", "user_id": 1}, {"id": "b", "token": "u", "user_id": 2}]}));
        let r = test(&app, &json!({"account_id": "b"})).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(errors, ["Enter the Plex server's address", "Enter a Plex token", "Plex did not accept the token (HTTP 401)",
            "Plex answered HTTP 500 for http://plex.broken/"].map(String::from));
        assert_eq!((&r["server"], &r["version"], &r["plex_name"]), (&json!("Wohnzimmer"), &json!("1.41.0"), &json!("papa")));
        let libs = r["libraries"].as_array().unwrap();
        assert_eq!(libs.len(), 1, "only movie and show libraries: {r}");
        assert_eq!((&libs[0]["title"], &libs[0]["type"]), (&json!("Movies"), &json!("movie")));
        let f = &libs[0]["folders"];
        assert_eq!((&f[0]["plex"], &f[0]["here"], &f[0]["in_a_library"], &f[0]["suggested"]),
            (&json!("/data/movies/Action"), &json!("/volume1/Filme/Action"), &json!(true), &json!("")));
        assert_eq!((&f[1]["here"], &f[1]["in_a_library"]), (&json!("/data/kids"), &json!(false)));
    }

    /// A run both ways: what changed here goes to Plex (watched, a resume point, a rating) and what changed in
    /// Plex comes here (watched at its time, counted as a viewing). What Plex did not take is agreed again on
    /// the next run; an item unwatched on one side only is unwatched on the other.
    #[test]
    fn a_run_sends_changes_to_plex_and_takes_its_own() {
        let (app, root) = crate::server::tests::test_app("plexsync-run");
        for (id, title) in [(50, "Heat"), (51, "Ronin"), (52, "Alien"), (53, "Brazil")] {
            add_item(&app, id, "movie", title, &format!("/volume1/Filme/{title}.mkv"), json!({}));
        }
        {
            let mut db = app.db.lock().unwrap();
            let v = db.view_mut(1, 50);
            (v.view_count, v.last_viewed_at) = (1, 1000);
            let v = db.view_mut(1, 51);
            (v.view_offset_ms, v.last_viewed_at) = (600_000, 2000);
            let v = db.view_mut(1, 52);
            (v.rating, v.rated_at) = (Some(7.0), 3000);
        }
        save_config(&app, json!({"url": PLEX, "path_map": [{"from": "/data/movies", "to": "/volume1/Filme"}], "markers": false, "matches": false, "playlists": false,
            "accounts": [{"id": "a", "token": "t", "user_id": 1, "plex_name": "papa"}]}));
        // Plex's movies, and whether it turns a rating down.
        let plex = std::sync::Arc::new(std::sync::Mutex::new((vec![
            plex_movie("7", "Heat", json!({})),
            plex_movie("8", "Ronin", json!({})),
            plex_movie("9", "Alien", json!({})),
            plex_movie("10", "Brazil", json!({"viewCount": 2, "lastViewedAt": 5000})),
            plex_movie("11", "Gone", json!({})),
        ], true)));
        let p = plex.clone();
        let net = fake_internet::serve_calls(move |c: &Call| match c.path.split('?').next().unwrap_or("") {
            "plex.local:32400/library/sections" => plex_json(json!({"MediaContainer": {"Directory": [{"key": "1", "type": "movie", "title": "Movies"}]}})),
            "plex.local:32400/library/sections/1/all" => {
                let l = p.lock().unwrap().0.clone();
                plex_json(json!({"MediaContainer": {"totalSize": l.len(), "Metadata": l}}))
            }
            "plex.local:32400/:/rate" if p.lock().unwrap().1 => plex_status(500),
            x if x.starts_with("plex.local:32400/:/") => plex_empty(),
            _ => None,
        });
        let r1 = run(&app).unwrap();
        let sent1 = sent(&net);
        net.calls.lock().unwrap().clear();
        let (heat, brazil, played) = {
            let db = app.db.lock().unwrap();
            (db.view(1, 50), db.view(1, 53), db.history.iter().filter(|e| e.item_id == 53).map(|e| (e.at, e.manual)).collect::<Vec<_>>())
        };
        let state1 = read_json(&state_path(&app));
        let last = public(&app)["last"].clone();
        let job_after = app.job.lock().unwrap().clone();
        // Since then: Heat unwatched in Plex, Ronin's resume point and Alien's rating taken there, Brazil unwatched here.
        {
            let mut g = plex.lock().unwrap();
            g.0[0] = plex_movie("7", "Heat", json!({"viewCount": 0}));
            g.0[1] = plex_movie("8", "Ronin", json!({"viewOffset": 600_000}));
            g.1 = false;
        }
        app.db.lock().unwrap().view_mut(1, 53).view_count = 0;
        let r2 = run(&app).unwrap();
        let sent2 = sent(&net);
        let heat2 = app.db.lock().unwrap().view(1, 50);
        let state2 = read_json(&state_path(&app));
        let _ = std::fs::remove_dir_all(&root);
        let id = "identifier=com.plexapp.plugins.library";
        assert_eq!(sent1, [format!("GET scrobble?key=7&{id}"), format!("GET progress?key=8&{id}&time=600000&state=stopped"), format!("PUT rate?key=9&{id}&rating=7")]);
        let a = &r1["accounts"][0];
        assert_eq!(r1["ok"], json!(false));
        assert_eq!([&a["user_id"], &a["plex_name"], &a["plex_items"], &a["matched"], &a["not_found"], &a["not_found_examples"]],
            [&json!(1), &json!("papa"), &json!(5), &json!(4), &json!(1), &json!(["/data/movies/Gone.mkv"])]);
        assert_eq!(a["to_here"], json!({"watched": 1, "unwatched": 0, "resume": 0, "ratings": 0}));
        assert_eq!(a["to_plex"], json!({"watched": 1, "unwatched": 0, "resume": 1, "ratings": 1}));
        assert_eq!(a["error"], json!("Not everything reached Plex: Plex answered HTTP 500 for http://plex.local:32400/:/rate"));
        assert_eq!(heat.view_count, 1);
        assert_eq!((brazil.view_count, brazil.last_viewed_at, brazil.view_offset_ms), (2, 5000, 0));
        assert_eq!(played, [(5000, false)], "watched in Plex at a known time is a viewing");
        assert_eq!(state1["url"], json!(PLEX));
        assert_eq!(state1["items"].as_object().unwrap().keys().collect::<Vec<_>>(), ["1:50", "1:51", "1:53"], "the rating Plex turned down is not agreed");
        assert_eq!(last, r1, "the report is kept for the settings page");
        assert_eq!(job_after, None);
        assert_eq!(sent2, [format!("PUT rate?key=9&{id}&rating=7"), format!("GET unscrobble?key=10&{id}")]);
        assert_eq!((&r2["ok"], &r2["accounts"][0]["error"]), (&json!(true), &Value::Null));
        assert_eq!(r2["accounts"][0]["to_here"], json!({"watched": 0, "unwatched": 1, "resume": 0, "ratings": 0}));
        assert_eq!(r2["accounts"][0]["to_plex"], json!({"watched": 0, "unwatched": 1, "resume": 0, "ratings": 1}));
        assert_eq!(heat2.view_count, 0);
        assert_eq!(state2["items"].as_object().unwrap().len(), 4);
    }

    /// One way only: the master side's watched state wins, and with this server as the master nothing
    /// (markers, matches, playlists) is taken from Plex.
    #[test]
    fn one_way_the_master_side_wins() {
        for dir in ["from_plex", "to_plex"] {
            let (app, root) = crate::server::tests::test_app(&format!("plexsync-{dir}"));
            add_item(&app, 50, "movie", "Heat", "/data/movies/Heat.mkv", json!({}));
            add_item(&app, 51, "movie", "Ronin", "/data/movies/Ronin.mkv", json!({}));
            app.db.lock().unwrap().view_mut(1, 50).view_count = 1;
            let net = fake_internet::serve(|p| match p.split('?').next().unwrap_or("") {
                "plex.local:32400/library/sections" => plex_json(json!({"MediaContainer": {"Directory": [{"key": "1", "type": "movie", "title": "Movies"}]}})),
                "plex.local:32400/library/sections/1/all" => plex_json(json!({"MediaContainer": {"totalSize": 2, "Metadata": [
                    plex_movie("7", "Heat", json!({})), plex_movie("8", "Ronin", json!({"viewCount": 1}))]}})),
                x if x.starts_with("plex.local:32400/:/") => plex_empty(),
                _ => None,
            });
            let c: Config = serde_json::from_value(json!({"url": PLEX, "direction": dir})).unwrap();
            let acc = Account { id: "a".into(), token: "t".into(), user_id: 1, plex_name: String::new() };
            let by_path: HashMap<String, u64> = [(path_key("/data/movies/Heat.mkv"), 50), (path_key("/data/movies/Ronin.mkv"), 51)].into();
            let r = sync_account(&app, &c, PLEX, &acc, &[], &by_path, &mut State::default()).unwrap();
            let watched = { let db = app.db.lock().unwrap(); (db.view(1, 50).view_count, db.view(1, 51).view_count) };
            let (sent, asked) = (sent(&net), net.asked.lock().unwrap().clone());
            let _ = std::fs::remove_dir_all(&root);
            let id = "identifier=com.plexapp.plugins.library";
            if dir == "from_plex" {
                assert_eq!(watched, (0, 1));
                assert!(sent.is_empty(), "{sent:?}");
                // The rest is asked for too; a Plex without playlists is said, the sync goes on.
                assert!(asked.iter().any(|a| a.starts_with("plex.local:32400/library/metadata/7")), "{asked:?}");
                assert!(r["playlists"]["error"].is_string(), "{r}");
            } else {
                assert_eq!(watched, (1, 0));
                assert_eq!(sent, [format!("GET scrobble?key=7&{id}"), format!("GET unscrobble?key=8&{id}")]);
                assert!(!asked.iter().any(|a| a.contains("/library/metadata/") || a.contains("/playlists")), "{asked:?}");
                assert!(r["playlists"].is_null());
            }
        }
    }

    /// A show library: episodes are found by their files, the show takes the online entry Plex matched it with
    /// (and is queued for its details), and episodes take Plex's intro and credits markers. Plex is asked for an
    /// item's markers once a week, and not again once it has them.
    #[test]
    fn a_show_takes_plex_match_and_its_episodes_their_markers_once() {
        let (app, root) = crate::server::tests::test_app("plexsync-show");
        add_item(&app, 60, "show", "Dark", "", json!({}));
        add_item(&app, 61, "episode", "Secrets", "/tv/Dark/S01E01.mkv", json!({"parent_id": 60, "index": 1}));
        add_item(&app, 62, "episode", "Lies", "/tv/Dark/S01E02.mkv", json!({"parent_id": 60, "index": 2}));
        app.db.lock().unwrap().settings.metadata_enabled = true;
        save_config(&app, json!({"url": PLEX, "playlists": false, "accounts": [{"id": "a", "token": "t", "user_id": 1}]}));
        let net = fake_internet::serve(|p| {
            let (path, query) = p.split_once('?').unwrap_or((p, ""));
            match path {
                "plex.local:32400/library/sections" => plex_json(json!({"MediaContainer": {"Directory": [{"key": "2", "type": "show", "title": "Serien"}]}})),
                "plex.local:32400/library/sections/2/all" if query.starts_with("type=2&") => plex_json(json!({"MediaContainer": {"totalSize": 1, "Metadata": [
                    {"ratingKey": 300, "guid": "plex://show/5d9c", "Guid": [{"id": "imdb://tt5753856"}, {"id": "tmdb://70523"}]}]}})),
                "plex.local:32400/library/sections/2/all" => plex_json(json!({"MediaContainer": {"totalSize": 2, "Metadata": [
                    {"ratingKey": "301", "index": 1, "grandparentRatingKey": "300", "Media": [{"Part": [{"file": "/tv/Dark/S01E01.mkv"}]}]},
                    {"ratingKey": "302", "index": 2, "grandparentRatingKey": 300, "Media": [{"Part": [{"file": "/tv/Dark/S01E02.mkv"}]}]}]}})),
                "plex.local:32400/library/metadata/301" => plex_json(json!({"MediaContainer": {"Metadata": [{"Marker": [
                    {"type": "credits"},
                    {"type": "intro", "startTimeOffset": 30_000, "endTimeOffset": "90000"},
                    {"type": "credits", "startTimeOffset": 2_500_000, "endTimeOffset": 2_600_000},
                    {"type": "intro", "startTimeOffset": 1, "endTimeOffset": 2}]}]}})),
                "plex.local:32400/library/metadata/302" => plex_json(json!({"MediaContainer": {"Metadata": [{}]}})),
                _ => None,
            }
        });
        let r1 = run(&app).unwrap();
        let asked1 = net.asked.lock().unwrap().iter().filter(|a| a.contains("/library/metadata/")).count();
        net.asked.lock().unwrap().clear();
        let r2 = run(&app).unwrap();
        let asked2: Vec<String> = net.asked.lock().unwrap().iter().filter(|a| a.contains("/library/metadata/")).cloned().collect();
        let db = app.db.lock().unwrap();
        let (e1, e2) = (db.items[&61].file.clone().unwrap(), db.items[&62].file.clone().unwrap());
        let plex_id = db.items[&60].extra.get("plex_id").cloned();
        let queued: Vec<u64> = app.meta_queue.lock().unwrap().iter().map(|q| q.0).collect();
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
        let a = &r1["accounts"][0];
        assert_eq!((&a["matched"], &a["matches"], &a["markers"]), (&json!(2), &json!(1), &json!(2)), "{r1}");
        assert_eq!(plex_id, Some(json!({"source": "tmdb", "id": "70523"})));
        assert_eq!(queued, [60]);
        assert_eq!((e1.intro_ms, e1.credits_ms, e1.credits_source.as_str()), (vec![30_000, 90_000], vec![2_500_000], "plex"));
        assert_eq!(e1.intro_checked, crate::library::intro::DETECTOR_VERSION);
        assert!(e2.intro_ms.is_empty() && e2.credits_ms.is_empty());
        assert_eq!(asked1, 2);
        assert_eq!((&r2["accounts"][0]["matches"], &r2["accounts"][0]["markers"]), (&json!(0), &json!(0)));
        assert!(asked2.is_empty(), "asked again within the week: {asked2:?}");
    }

    /// A run without an address, without an account, or for a person who is gone says so (and keeps that as
    /// the last report); what was agreed with another Plex server is dropped.
    #[test]
    fn a_run_without_address_account_or_person_says_so() {
        let (app, root) = crate::server::tests::test_app("plexsync-run-errors");
        let _net = fake_internet::serve(|_| None);
        let e1 = run(&app).unwrap_err();
        let last1 = public(&app)["last"].clone();
        save_config(&app, json!({"url": PLEX}));
        let e2 = run(&app).unwrap_err();
        save_config(&app, json!({"url": PLEX, "accounts": [{"id": "a", "token": "t", "user_id": 9, "plex_name": "gone"}]}));
        write_json(&state_path(&app), &json!({"url": "http://old:32400", "items": {"1:5": {"w": true}}})).unwrap();
        let r = run(&app).unwrap();
        let state = read_json(&state_path(&app));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(e1, "No Plex server address set");
        assert_eq!((&last1["ok"], &last1["error"], &last1["accounts"]), (&json!(false), &json!("No Plex server address set"), &json!([])));
        assert_eq!(e2, "No Plex account added");
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["accounts"], json!([{"user_id": 9, "plex_name": "gone", "error": "The person for this Plex account no longer exists"}]));
        assert_eq!(state, json!({"url": PLEX, "items": {}, "playlists": {}, "watchlists": {}, "online_ids": {}}));
    }
}
