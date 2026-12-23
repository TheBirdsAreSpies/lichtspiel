//! `.nfo` files next to the videos (see `library::nfo`): what they say put back after an online lookup,
//! and the details written into them.

use super::*;
use crate::library::nfo;

impl App {
    /// A title and what lies below it (seasons, episodes).
    fn with_below(db: &Db, id: u64) -> Vec<u64> {
        let mut ids = vec![id];
        for s in db.children(id).iter().map(|c| c.id).collect::<Vec<_>>() {
            ids.push(s);
            ids.extend(db.children(s).iter().map(|e| e.id));
        }
        ids
    }

    /// Puts what the NFO files of a title (and of its episodes) say over the online details again,
    /// after a lookup or "Unmatch" (the files are only read when `nfo_read` is on).
    pub fn reapply_nfo(&self, id: u64) {
        let (wanted, machine) = {
            let db = self.db.lock().unwrap();
            if !db.settings.nfo_read { return; }
            let wanted: Vec<(u64, String, ItemKind, Option<u32>)> = Self::with_below(&db, id).into_iter().filter_map(|i| {
                let it = db.items.get(&i)?;
                let p = it.extra.get("nfo")?["path"].as_str()?.to_string();
                Some((i, p, it.kind, it.index.filter(|_| it.kind == ItemKind::Episode)))
            }).collect();
            (wanted, db.machine_id.clone())
        };
        let read: Vec<(u64, Value)> = wanted.into_iter()
            .filter_map(|(i, p, kind, ep)| nfo::read_file(Path::new(&p), kind, ep, &machine).map(|m| (i, m))).collect();
        if read.is_empty() { return; }
        let mut db = self.db.lock().unwrap();
        for (i, m) in &read {
            if let Some(it) = db.items.get_mut(i) { nfo::apply(it, m); }
        }
    }

    /// Writes the details of these titles into NFO files next to their videos (`deep`: also their
    /// seasons' episodes). A file another program wrote is left as it is. Returns how many files were
    /// written, left alone and could not be written.
    pub fn write_nfo(&self, ids: &[u64], deep: bool) -> (usize, usize, usize) {
        let (written, kept, failed, _) = self.write_nfo_files(ids, deep);
        (written, kept, failed)
    }

    /// The same, and how many of those written went into the data folder (`nfo`): where the video's folder
    /// cannot be written to (a media folder mounted read-only) and no folder of their own is set.
    fn write_nfo_files(&self, ids: &[u64], deep: bool) -> (usize, usize, usize, usize) {
        let files: Vec<(PathBuf, String)> = {
            let db = self.db.lock().unwrap();
            let all: Vec<u64> = if deep { ids.iter().flat_map(|i| Self::with_below(&db, *i)).collect() } else { ids.to_vec() };
            all.iter().filter_map(|i| db.items.get(i)).filter(|it| matches!(it.kind, ItemKind::Movie | ItemKind::Show | ItemKind::Episode) && !it.is_extra() && !db.is_version(it))
                .filter_map(|it| Some((nfo::path_for(&db, it)?, nfo::write(&db, it)))).collect()
        };
        let (machine, side) = { let db = self.db.lock().unwrap(); (db.machine_id.clone(), scanner::nfo_root(&db)) };
        let (mut written, mut kept, mut failed, mut aside) = (0, 0, 0, 0);
        for (path, text) in files {
            // In the folder of its own, when one is set (its folders are made as needed).
            let path = match &side { Some(s) => scanner::in_sidecar(s, &path), None => path };
            if let (Some(_), Some(dir)) = (&side, path.parent()) { let _ = std::fs::create_dir_all(dir); }
            if !nfo::may_write(&path, &machine) { kept += 1; continue; }
            if std::fs::read_to_string(&path).is_ok_and(|old| old == text) { written += 1; continue; }
            let mut result = std::fs::write(&path, &text);
            // (A video's folder that is not there, such as a disk that is off, is a failure as before.)
            if result.is_err() && side.is_none() && path.parent().is_some_and(Path::is_dir) {
                let spare = scanner::in_sidecar(&self.data_dir.join("nfo"), &path);
                if let Some(dir) = spare.parent() { let _ = std::fs::create_dir_all(dir); }
                result = std::fs::write(&spare, &text);
                if result.is_ok() { aside += 1; }
            }
            match result {
                Ok(()) => written += 1,
                Err(e) => {
                    if failed == 0 { elog!("NFO file {}: {e}", path.display()); }
                    failed += 1;
                }
            }
        }
        (written, kept, failed, aside)
    }

    /// Writes the NFO files of every movie and show (with their episodes), as a job shown at the top
    /// of the page. Err when another job is running.
    pub fn write_all_nfo(&self) -> Result<String, String> {
        let tops: Vec<u64> = {
            let db = self.db.lock().unwrap();
            let video: Vec<u64> = db.sections.iter().filter(|s| matches!(s.kind, db::SectionKind::Movie | db::SectionKind::Show)).map(|s| s.id).collect();
            let mut v: Vec<u64> = db.items.values().filter(|i| video.contains(&i.section_id) && matches!(i.kind, ItemKind::Movie | ItemKind::Show)).map(|i| i.id).collect();
            v.sort();
            v
        };
        {
            let mut job = self.job.lock().unwrap();
            if job.is_some() { return Err("Another job is running".into()); }
            *job = Some(("Writing .nfo files".into(), 0, tops.len()));
        }
        let (mut w, mut k, mut f, mut aside) = (0, 0, 0, 0);
        for (n, id) in tops.iter().enumerate() {
            let (a, b, c, d) = self.write_nfo_files(&[*id], true);
            (w, k, f, aside) = (w + a, k + b, f + c, aside + d);
            if let Some(j) = self.job.lock().unwrap().as_mut() { j.1 = n + 1; }
        }
        *self.job.lock().unwrap() = None;
        let mut msg = format!("{w} .nfo files written");
        if aside > 0 { msg.push_str(&format!(" ({aside} of them into the data folder: the media folder is read-only)")); }
        if k > 0 { msg.push_str(&format!(", {k} from other programs left as they are")); }
        if f > 0 { msg.push_str(&format!(", {f} could not be written (is the media folder read-only?)")); }
        let result = if f > 0 && w == 0 { Err(msg) } else { Ok(msg) };
        let mut p = self.meta_progress.lock().unwrap();
        p.done += 1;
        p.last = json!({"id": null, "title": ".nfo files", "ok": result.is_ok(), "message": match &result { Ok(m) | Err(m) => m.clone() }, "at": now()});
        result
    }

    /// After a title's details changed (a lookup, an edit): its NFO files are written when `nfo_write` is on.
    pub fn nfo_after_change(&self, id: u64, deep: bool) {
        if self.db.lock().unwrap().settings.nfo_write { self.write_nfo(&[id], deep); }
    }
}

