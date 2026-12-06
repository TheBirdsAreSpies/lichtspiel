//! The server's own messages: printed, kept in memory (the last 500) and appended to `server.log`
//! in the data folder, so the web app can show them and they survive a restart.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LINES: Mutex<VecDeque<(u64, String)>> = Mutex::new(VecDeque::new());
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);
const KEEP: usize = 500;
/// When the file grows past this it becomes `server.log.1` (the one before is dropped).
const MAX_BYTES: u64 = 1_000_000;

/// Start writing to `<dir>/server.log` and load the last lines of the previous run.
pub fn init(dir: &std::path::Path) {
    let path = dir.join("server.log");
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(mut l) = LINES.lock() {
            for line in text.lines() {
                if let Some((t, msg)) = line.split_once('\t') {
                    // A line two messages wrote into each other (before the line was written in one go) has a
                    // time far in the future; it is left out, the app could not show it.
                    if let Ok(t) = t.parse::<u64>().map_err(|_| ()).and_then(|t| if plausible(t) { Ok(t) } else { Err(()) }) {
                        if l.len() >= KEEP { l.pop_front(); }
                        l.push_back((t, msg.to_string()));
                    }
                }
            }
        }
    }
    if let Ok(mut f) = FILE.lock() { *f = Some(path); }
}

/// A time a log line can have: after 2000 and not more than a day ahead.
fn plausible(t: u64) -> bool {
    (946_684_800..=crate::data::db::now() + 86_400).contains(&t)
}

/// Several threads log at once: one at a time, and each line goes out in one write. `writeln!` on a file
/// writes the time, the tab and the text separately, so two messages could end up in one line with both
/// times run together ("1764500000" + "1764500001").
static WRITING: Mutex<()> = Mutex::new(());

fn append(path: &std::path::Path, t: u64, msg: &str) {
    let _one = WRITING.lock();
    if std::fs::metadata(path).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(path, path.with_extension("log.1"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(format!("{t}\t{}\n", msg.replace(['\r', '\n'], " | ")).as_bytes());
    }
}

/// Print a message on the console and remember it for Settings → Manage → Server log.
pub fn add(msg: String) {
    eprintln!("{msg}");
    let t = crate::data::db::now();
    if let Ok(mut l) = LINES.lock() {
        if l.len() >= KEEP { l.pop_front(); }
        l.push_back((t, msg.clone()));
    }
    let path = FILE.lock().ok().and_then(|f| f.clone());
    if let Some(p) = path { append(&p, t, &msg); }
}

/// The remembered messages, oldest first, as (unix seconds, text).
pub fn lines() -> Vec<(u64, String)> {
    LINES.lock().map(|l| l.iter().cloned().collect()).unwrap_or_default()
}

/// The whole log file (the older part first) as readable text: one line per message with the UTC time.
pub fn export_text() -> String {
    let Some(path) = FILE.lock().ok().and_then(|f| f.clone()) else { return String::new() };
    let mut out = String::new();
    for p in [path.with_extension("log.1"), path] {
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        for line in text.lines() {
            let Some((t, msg)) = line.split_once('\t') else { continue };
            let Ok(t) = t.parse::<u64>() else { continue };
            if !plausible(t) { continue; }
            let t = t as i64;
            let (y, m, d) = crate::connect::rss::civil(t.div_euclid(86400));
            let s = t.rem_euclid(86400);
            out.push_str(&format!("{y}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC  {msg}
", s / 3600, s % 3600 / 60, s % 60));
        }
    }
    out
}

macro_rules! elog { ($($a:tt)*) => { crate::admin::log::add(format!($($a)*)) }; }

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_the_latest_lines() {
        for i in 0..(super::KEEP + 20) { super::add(format!("line {i}")); }
        let l = super::lines();
        assert!(l.len() <= super::KEEP);
        assert_eq!(l.last().unwrap().1, format!("line {}", super::KEEP + 19));
    }

    #[test]
    fn file_line_is_one_line() {
        let p = std::env::temp_dir().join(format!("lichtspiel-log-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&p);
        super::append(&p, 5, "a\nb");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "5\ta | b\n");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn a_full_file_becomes_the_older_one() {
        let p = std::env::temp_dir().join(format!("lichtspiel-log-full-{}.log", std::process::id()));
        let old = p.with_extension("log.1");
        let _ = std::fs::remove_file(&old);
        std::fs::write(&p, vec![b'x'; super::MAX_BYTES as usize + 1]).unwrap();
        super::append(&p, 7, "new");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "7\tnew\n");
        assert_eq!(std::fs::metadata(&old).unwrap().len(), super::MAX_BYTES + 1);
        // Below the size it is only added to.
        super::append(&p, 8, "more\r\n");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "7\tnew\n8\tmore |  | \n");
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&old);
    }

    #[test]
    fn the_last_run_is_read_back_and_the_file_exported_as_readable_text() {
        let dir = std::env::temp_dir().join(format!("lichtspiel-log-init-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The older file, then the current one with lines that are no message or have no time a message can have.
        std::fs::write(dir.join("server.log.1"), "1764500000\tolder\n").unwrap();
        std::fs::write(dir.join("server.log"), "1764500060\tnewer\nno tab\nx\tno time\n17645000001764500001\ttwo run together\n").unwrap();
        super::init(&dir);
        super::add("added now".into());
        let text = super::export_text();
        // Other tests log too: from now on not into this file.
        *super::FILE.lock().unwrap() = None;
        let lines = super::lines();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(lines.contains(&(1_764_500_060, "newer".into())), "the last run's lines are shown again");
        assert!(!lines.iter().any(|l| l.1 == "two run together" || l.1 == "no time"));
        let (older, newer) = (text.find("2025-11-30 10:53:20 UTC  older\n"), text.find("2025-11-30 10:54:20 UTC  newer\n"));
        assert!(older.is_some() && older < newer, "{text}");
        assert!(text.contains(" UTC  added now\n") && !text.contains("two run together") && !text.contains("no time"), "{text}");
        assert_eq!(super::export_text(), "", "without a file there is nothing to save");
    }

    #[test]
    fn only_times_after_2000_and_not_far_ahead_are_plausible() {
        let now = crate::data::db::now();
        assert!(super::plausible(now));
        assert!(super::plausible(946_684_800));
        assert!(!super::plausible(946_684_799));
        assert!(!super::plausible(now + 2 * 86_400));
        // Two times run together.
        assert!(!super::plausible(17_645_000_001_764_500_001));
    }
}
