//! The Android app at a short address of the server (`/app.apk`), so a phone or a Fire TV (with
//! Downloader) installs it without a GitHub link. The server fetches the APK of the newest GitHub
//! release itself and keeps it in `<data>/app/`; it looks again at most every few hours, and when
//! GitHub cannot be reached it keeps handing out the one it has. An APK put into that folder by hand
//! (`lichtspiel-X.Y.Z-android.apk`) works too. `LICHTSPIEL_APP_REPO` names another repository
//! (`owner/name`), `off` stops the fetching.

use crate::data::db::now;
use crate::server::App;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const REPO: &str = "TheBirdsAreSpies/lichtspiel";
/// How often GitHub is asked for a newer release (seconds).
const CHECK_EVERY: u64 = 6 * 3600;
/// After a failed look, the next try waits this long.
const RETRY_AFTER: u64 = 15 * 60;
/// Asked by hand ("Check for updates"), GitHub is asked again after this long already.
const LOOK_AFTER: u64 = 60;
/// Larger than any app could be: a bigger answer is not an APK.
const MAX_BYTES: u64 = 400 << 20;

#[derive(Default)]
struct State {
    /// When GitHub was last asked (0: not yet).
    checked_at: u64,
    /// What it said: the version of the newest release and its APK.
    latest: Option<Release>,
    /// Why the last look or download failed.
    error: Option<String>,
    /// A look or download is running.
    busy: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: String,
    url: String,
    size: u64,
}

static STATE: Mutex<State> = Mutex::new(State { checked_at: 0, latest: None, error: None, busy: false });
/// One look or download at a time.
static FETCH: Mutex<()> = Mutex::new(());

fn repo() -> Option<String> {
    let r = std::env::var("LICHTSPIEL_APP_REPO").unwrap_or_default();
    let r = r.trim();
    if r.eq_ignore_ascii_case("off") { return None; }
    if r.is_empty() { return Some(REPO.into()); }
    Some(r.trim_matches('/').to_string())
}

fn dir(app: &App) -> PathBuf {
    app.data_dir.join("app")
}

/// `lichtspiel-0.4.1-android.apk` → `0.4.1`.
fn version_of(name: &str) -> Option<&str> {
    let v = name.strip_prefix("lichtspiel-")?.strip_suffix("-android.apk")?;
    (!v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).then_some(v)
}

/// Orders versions by their numbers: 0.10.0 after 0.9.2, 0.4.0 after 0.4.0-rc.1.
fn version_key(v: &str) -> (Vec<u64>, bool) {
    let (base, pre) = match v.split_once('-') { Some((b, _)) => (b, true), None => (v, false) };
    (base.split('.').map(|n| n.parse().unwrap_or(0)).collect(), !pre)
}

/// The newest APK in the folder.
fn cached(dir: &Path) -> Option<(PathBuf, String)> {
    let mut best: Option<(PathBuf, String)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(v) = version_of(&name) else { continue };
        if best.as_ref().is_none_or(|(_, b)| version_key(v) > version_key(b)) {
            best = Some((e.path(), v.to_string()));
        }
    }
    best
}

fn agent(read: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(read)
        .user_agent(&format!("Lichtspiel/{}", crate::server::VERSION))
        .build()
}

/// The newest release's APK, from what GitHub answers for `releases/latest`.
fn parse_release(v: &Value) -> Option<Release> {
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let asset = v["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("-android.apk")))?;
    Some(Release { version, url: asset["browser_download_url"].as_str()?.to_string(), size: asset["size"].as_u64().unwrap_or(0) })
}

fn look_up(repo: &str) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = agent(Duration::from_secs(30)).get(&url).set("Accept", "application/vnd.github+json").call().map_err(|e| match e {
        ureq::Error::Status(404, _) => format!("{repo} has no release on GitHub"),
        ureq::Error::Status(code, _) => format!("GitHub answered HTTP {code}"),
        ureq::Error::Transport(t) => format!("GitHub is not reachable: {}", t.kind()),
    })?;
    let text = resp.into_string().map_err(|e| format!("GitHub sent something unreadable: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("GitHub sent something unreadable: {e}"))?;
    parse_release(&v).ok_or_else(|| format!("the newest release of {repo} has no Android app"))
}

fn download(rel: &Release, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("lichtspiel-{}-android.apk", rel.version));
    let part = dir.join(".download.part");
    let resp = agent(Duration::from_secs(120)).get(&rel.url).call().map_err(|e| format!("downloading the app failed: {e}"))?;
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let n = std::io::copy(&mut std::io::Read::take(resp.into_reader(), MAX_BYTES + 1), &mut out);
    drop(out);
    let ok = match n {
        Ok(n) if n > MAX_BYTES => Err("the download is far too big for an app".to_string()),
        Ok(n) if rel.size > 0 && n != rel.size => Err(format!("the download stopped after {n} of {} bytes", rel.size)),
        Ok(_) if starts_as_zip(&part) => Ok(()),
        Ok(_) => Err("the download is not an APK".to_string()),
        Err(e) => Err(format!("downloading the app failed: {e}")),
    };
    if let Err(e) = ok {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
    // The older ones are not needed any more.
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if version_of(&name).is_some() && e.path() != target {
            let _ = std::fs::remove_file(e.path());
        }
    }
    Ok(target)
}

/// An APK is a zip file.
fn starts_as_zip(path: &Path) -> bool {
    let mut head = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok() && &head == b"PK\x03\x04"
}

/// No APK kept yet: the next look is due at once, unless the last one just failed.
fn due_now() {
    let mut s = STATE.lock().unwrap();
    if !s.busy && s.error.is_none() { s.checked_at = 0; }
}

/// Time to ask GitHub again.
fn due(s: &State) -> bool {
    let wait = if s.error.is_some() { RETRY_AFTER } else { CHECK_EVERY };
    s.checked_at == 0 || now().saturating_sub(s.checked_at) >= wait
}

/// Asks GitHub when it is time and fetches a newer APK. Waits for a look already running.
fn refresh(app: &App) {
    let _one = FETCH.lock().unwrap_or_else(|e| e.into_inner());
    let Some(repo) = repo() else {
        STATE.lock().unwrap().busy = false;
        return;
    };
    {
        let mut s = STATE.lock().unwrap();
        if !due(&s) {
            s.busy = false;
            return;
        }
    }
    STATE.lock().unwrap().busy = true;
    let dir = dir(app);
    let result = look_up(&repo).and_then(|rel| {
        let have = cached(&dir);
        if have.as_ref().is_none_or(|(_, v)| version_key(v) < version_key(&rel.version)) {
            download(&rel, &dir)?;
            elog!("app: fetched the Android app {} from GitHub", rel.version);
        }
        Ok(rel)
    });
    let mut s = STATE.lock().unwrap();
    s.busy = false;
    s.checked_at = now();
    match result {
        Ok(rel) => { s.latest = Some(rel); s.error = None; }
        Err(e) => {
            if s.error.as_deref() != Some(&e) { elog!("app: {e}"); }
            s.error = Some(e);
        }
    }
}

/// Marks a look as running when one is due and none runs yet; true: start it.
fn start(s: &mut State) -> bool {
    if s.busy || !due(s) { return false; }
    s.busy = true;
    true
}

/// "Check for updates" by hand: the next look is due when the last one is more than a minute old.
fn asked_by_hand(s: &mut State) {
    if !s.busy && now().saturating_sub(s.checked_at) >= LOOK_AFTER { s.checked_at = 0; }
}

/// Looks for a newer APK in the background, when it is time. Marked busy before it starts, so the answer that
/// started it already says "fetching": the app then waits for it instead of hearing of the APK kept (an older
/// one) and saying it is up to date, the newer one offered only when asked again.
fn refresh_later(app: &Arc<App>) {
    if repo().is_none() || !start(&mut STATE.lock().unwrap()) { return; }
    let app = app.clone();
    std::thread::spawn(move || refresh(&app));
}

/// The APK to hand out: the one kept, or (the first time) fetched now. A newer one is looked
/// for in the background.
pub fn apk(app: &Arc<App>) -> Result<(PathBuf, String), String> {
    if let Some(have) = cached(&dir(app)) {
        refresh_later(app);
        return Ok(have);
    }
    if repo().is_none() {
        return Err("No app here: put lichtspiel-X.Y.Z-android.apk into the server's app folder".into());
    }
    due_now();
    refresh(app);
    cached(&dir(app)).ok_or_else(|| STATE.lock().unwrap().error.clone().unwrap_or_else(|| "The app is not available".into()))
}

/// What `/api/app` says: the version kept (if any), the newest on GitHub, and why fetching failed.
/// Starts a look in the background, so the APK is usually there by the time someone downloads it; with
/// [look] (asked by hand) one also when the last look is more than a minute old.
pub fn info(app: &Arc<App>, look: bool) -> Value {
    let have = cached(&dir(app));
    if have.is_none() { due_now(); }
    if look { asked_by_hand(&mut STATE.lock().unwrap()); }
    refresh_later(app);
    let s = STATE.lock().unwrap();
    json!({
        "ready": have.is_some(),
        "version": have.as_ref().map(|h| h.1.clone()),
        "size": have.as_ref().and_then(|h| std::fs::metadata(&h.0).ok()).map(|m| m.len()),
        "latest": s.latest.as_ref().map(|r| r.version.clone()),
        "fetching": s.busy,
        "error": s.error,
        "repo": repo(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_from_names_and_their_order() {
        assert_eq!(version_of("lichtspiel-0.4.1-android.apk"), Some("0.4.1"));
        assert_eq!(version_of("lichtspiel-0.5.0-rc.1-android.apk"), Some("0.5.0-rc.1"));
        assert_eq!(version_of("lichtspiel-0.4.1-windows.zip"), None);
        assert_eq!(version_of("lichtspiel--android.apk"), None);
        assert_eq!(version_of("lichtspiel-../x-android.apk"), None);
        assert!(version_key("0.10.0") > version_key("0.9.2"));
        assert!(version_key("0.4.0") > version_key("0.4.0-rc.1"));
        assert!(version_key("0.4.1") > version_key("0.4.0"));
    }

    #[test]
    fn the_newest_kept_apk_wins() {
        let d = std::env::temp_dir().join(format!("lichtspiel-app-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["lichtspiel-0.9.0-android.apk", "lichtspiel-0.10.0-android.apk", "lichtspiel-1.0.0-ios-unsigned.ipa", ".download.part"] {
            std::fs::write(d.join(n), b"PK\x03\x04").unwrap();
        }
        assert_eq!(cached(&d).map(|c| c.1), Some("0.10.0".to_string()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reads_githubs_answer() {
        let v = json!({"tag_name": "v0.4.1", "assets": [
            {"name": "lichtspiel-0.4.1-windows.zip", "browser_download_url": "https://x/w.zip", "size": 9},
            {"name": "lichtspiel-0.4.1-android.apk", "browser_download_url": "https://x/a.apk", "size": 1234}]});
        assert_eq!(parse_release(&v), Some(Release { version: "0.4.1".into(), url: "https://x/a.apk".into(), size: 1234 }));
        assert_eq!(parse_release(&json!({"tag_name": "v0.4.1", "assets": []})), None);
    }

    /// "Check for updates" offered the newer app only when asked a second time: the look has to be marked as
    /// running before the answer goes out ("fetching"), and asked by hand GitHub waited up to six hours.
    #[test]
    fn a_look_is_marked_before_it_starts_and_one_asked_by_hand_comes_sooner() {
        let mut s = State::default();
        // Never looked: due, marked running, and no second one beside it.
        assert!(start(&mut s));
        assert!(s.busy);
        assert!(!start(&mut s));
        // Asked by hand while it runs: nothing changes.
        asked_by_hand(&mut s);
        assert!(!start(&mut s));

        // Done a moment ago: not due, by hand neither (at most once a minute).
        s.busy = false;
        s.checked_at = now();
        assert!(!start(&mut s));
        asked_by_hand(&mut s);
        assert!(!start(&mut s));
        // An hour ago: not due by itself (every six hours) …
        s.checked_at = now() - 3600;
        assert!(!start(&mut s));
        // … but by hand.
        asked_by_hand(&mut s);
        assert!(start(&mut s));

        // After a failure the next try comes after a quarter of an hour.
        let mut s = State { checked_at: now() - 16 * 60, error: Some("GitHub is not reachable".into()), ..State::default() };
        assert!(due(&s));
        s.error = None;
        assert!(!due(&s));
        s.checked_at = now() - CHECK_EVERY;
        assert!(due(&s));
    }
}
