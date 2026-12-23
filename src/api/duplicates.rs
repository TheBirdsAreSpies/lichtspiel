//! "Clean up duplicates" (the owner's page): the copies of a movie or episode that are in the library more than
//! once, side by side with what their files have, the best one marked; keeping one deletes the others' files,
//! and their watched state, ratings, history and playlist places go to the one kept.

use crate::data::db::{Db, Item, User, ViewState};
use crate::library::query::{copy_groups, duplicate_groups, item_edition, resolution_name};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The page is on (Settings → Library) and the person is the owner or an admin.
fn allowed(db: &Db, user: &User) -> Result<(), Resp> {
    if !user.admin { return Err(fail(403, "Only an admin can do this")); }
    if !db.settings.duplicate_cleanup { return Err(fail(403, "Cleaning up duplicates is switched off in the settings")); }
    Ok(())
}

/// How good a copy is, to pick the best: the picture (resolution, then Dolby Vision / HDR, colour depth), then
/// the sound (most channels, most languages), the subtitles' languages, and the bitrate. Ties: the older one,
/// which has the history.
fn rank(it: &Item) -> (u32, u32, u32, u32, usize, usize, u64, std::cmp::Reverse<u64>) {
    let Some(f) = &it.file else { return (0, 0, 0, 0, 0, 0, 0, std::cmp::Reverse(it.id)) };
    let v = f.video();
    let res = match v.map(|v| v.width.min(v.height * 16 / 9).max(v.height)).unwrap_or(0) {
        h if h >= 2000 => 4,
        h if h >= 1000 => 3,
        h if h >= 700 => 2,
        0 => 0,
        _ => 1,
    };
    let hdr = v.map(|v| if v.dovi { 2 } else if v.is_hdr() { 1 } else { 0 }).unwrap_or(0);
    let audio = f.streams.iter().filter(|s| s.kind == "audio");
    let channels = audio.clone().map(|s| s.channels).max().unwrap_or(0);
    let languages = audio.map(|s| s.language.as_str()).filter(|l| !l.is_empty()).collect::<BTreeSet<_>>().len();
    (res, hdr, v.map(|v| v.bit_depth).unwrap_or(0), channels, languages, subtitle_languages(it).len(), f.bitrate, std::cmp::Reverse(it.id))
}

/// The languages of a copy's subtitles, in the file and next to it.
fn subtitle_languages(it: &Item) -> Vec<String> {
    let Some(f) = &it.file else { return vec![] };
    let mut v: BTreeSet<String> = f.streams.iter().filter(|s| s.kind == "subtitle").map(|s| if s.language.is_empty() { "?".into() } else { s.language.clone() }).collect();
    let video = std::path::Path::new(&f.path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    for p in &f.external_subtitles {
        let name = std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let (lang, _, _) = crate::server::subtitle_file_info(&name, &video);
        v.insert(lang.filter(|l| !l.is_empty()).unwrap_or_else(|| "?".into()));
    }
    v.into_iter().collect()
}

/// One copy: what its file has, and how much hangs on it (who watched it, in how many playlists).
fn copy_json(db: &Db, it: &Item, best: bool) -> Value {
    let f = it.file.as_ref();
    let v = f.and_then(|f| f.video());
    let hdr = v.map(|v| if v.dovi { "Dolby Vision" } else if v.hdr10plus { "HDR10+" } else if v.is_hdr() { "HDR" } else { "" }).unwrap_or("");
    let audio: Vec<Value> = f.map(|f| f.streams.iter().filter(|s| s.kind == "audio")
        .map(|s| json!({"language": s.language, "codec": s.codec, "channels": s.channels, "atmos": s.is_atmos()})).collect()).unwrap_or_default();
    let watched = db.users.iter().filter(|u| { let s = db.view(u.id, it.id); s.view_count > 0 || s.view_offset_ms > 0 }).count();
    let playlists = db.playlists.iter().filter(|p| p.items.contains(&it.id)).count();
    json!({
        "id": it.id, "versionOf": it.version_of(), "title": it.title, "year": it.year, "edition": item_edition(it),
        "path": f.map(|f| f.path.clone()).unwrap_or_default(), "parts": it.all_files().len(),
        "size": it.all_files().iter().map(|p| p.size).sum::<u64>(), "bitrate": f.map(|f| f.bitrate / 1000).unwrap_or(0),
        "duration": it.all_files().iter().map(|p| p.duration_ms).sum::<u64>(), "container": f.map(|f| f.container.clone()).unwrap_or_default(),
        "videoCodec": v.map(|v| v.codec.clone()).unwrap_or_default(), "width": v.map(|v| v.width).unwrap_or(0), "height": v.map(|v| v.height).unwrap_or(0),
        "resolution": v.map(|v| resolution_name(v.width, v.height)).unwrap_or(""), "bitDepth": v.map(|v| v.bit_depth).unwrap_or(0), "hdr": hdr,
        "audio": audio, "subtitles": subtitle_languages(it), "addedAt": it.added_at, "probed": f.is_some_and(|f| f.probed),
        "watchedBy": watched, "playlists": playlists, "sharedFile": !db.file_mates(it.id).is_empty(), "best": best,
    })
}

/// GET /api/duplicates (?section=): every group, the best copy first.
pub fn list(app: &Arc<App>, user: &User, section: Option<u64>) -> Resp {
    let db = app.db.lock().unwrap();
    if let Err(e) = allowed(&db, user) { return e; }
    let mut groups: Vec<Value> = vec![];
    for g in duplicate_groups(&db) {
        let mut copies: Vec<&Item> = g.iter().filter_map(|i| db.items.get(i)).collect();
        let Some(first) = copies.first() else { continue };
        if section.is_some_and(|s| s != first.section_id) { continue; }
        copies.sort_by_key(|c| std::cmp::Reverse(rank(c)));
        let best = copies[0].id;
        // The title the group is listed under: the one the others are merged into, else the best.
        let main = copies.iter().find(|c| c.version_of().is_none()).copied().unwrap_or(copies[0]);
        let season = main.parent_id.and_then(|p| db.items.get(&p));
        let show = season.and_then(|s| s.parent_id).and_then(|g| db.items.get(&g));
        groups.push(json!({
            "id": main.id, "type": main.kind.as_str(), "title": show.map(|s| s.title.clone()).unwrap_or_else(|| main.title.clone()),
            "episodeTitle": show.map(|_| main.title.clone()), "season": show.and(season).and_then(|s| s.index), "episode": show.and(main.index),
            "year": show.and_then(|s| s.year).or(main.year), "sectionId": main.section_id,
            "thumb": format!("/library/metadata/{}/thumb?v={}", show.map(|s| s.id).unwrap_or(main.id), show.map(|s| s.updated_at).unwrap_or(main.updated_at)),
            "best": best, "copies": copies.iter().map(|c| copy_json(&db, c, c.id == best)).collect::<Vec<_>>(),
        }));
    }
    groups.sort_by(|a, b| (a["title"].as_str().unwrap_or("").to_lowercase(), a["season"].as_u64(), a["episode"].as_u64())
        .cmp(&(b["title"].as_str().unwrap_or("").to_lowercase(), b["season"].as_u64(), b["episode"].as_u64())));
    ok(json!({"size": groups.len(), "groups": groups}))
}

/// What one person did with `from` goes to `into`: the viewings add up, where they stopped is taken from the
/// one watched last, a rating, favourite, watchlist place or chosen sound and subtitles only where `into` has none.
fn merge_view(into: &mut ViewState, from: &ViewState) {
    into.view_count += from.view_count;
    if from.last_viewed_at > into.last_viewed_at {
        into.last_viewed_at = from.last_viewed_at;
        into.view_offset_ms = from.view_offset_ms;
        into.finished = from.finished;
        into.cw_hidden_at = from.cw_hidden_at;
    }
    if into.rating.is_none() && from.rating.is_some() { into.rating = from.rating; into.rated_at = from.rated_at; }
    into.favorite |= from.favorite;
    if into.watchlist_at == 0 { into.watchlist_at = from.watchlist_at; }
    if into.audio_pick.is_empty() { into.audio_pick = from.audio_pick.clone(); }
    if into.sub_pick.is_empty() { into.sub_pick = from.sub_pick.clone(); }
}

/// Everything kept about `from` (gone) for the people goes to `to`: watch states, history, statistics, playlists.
pub fn move_states(db: &mut Db, from: u64, to: u64) {
    let suffix = format!(":{from}");
    let keys: Vec<String> = db.views.keys().filter(|k| k.ends_with(&suffix)).cloned().collect();
    for k in keys {
        let Some(old) = db.views.remove(&k) else { continue };
        let user = k.trim_end_matches(&suffix).to_string();
        let mut into = db.views.get(&format!("{user}:{to}")).cloned().unwrap_or_default();
        merge_view(&mut into, &old);
        db.views.insert(format!("{user}:{to}"), into);
    }
    for e in db.history.iter_mut().filter(|e| e.item_id == from) { e.item_id = to; }
    for s in db.sessions.iter_mut().filter(|s| s.item_id == from) { s.item_id = to; }
    for p in db.playlists.iter_mut().filter(|p| p.items.contains(&from)) {
        let mut seen = BTreeSet::new();
        p.items = p.items.iter().map(|i| if *i == from { to } else { *i }).filter(|i| seen.insert(*i)).collect();
    }
}

/// POST /api/duplicates/resolve {keep, remove: [ids]}: deletes the files of `remove` (as "Delete" does) and
/// moves what hangs on them to `keep` (or to the title it is a version of). Versions merged into a copy that
/// goes are merged into the one kept.
pub fn resolve(app: &Arc<App>, user: &User, body: &Value) -> Resp {
    let num = |v: &Value| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()));
    let Some(keep) = body.get("keep").and_then(num) else { return fail(400, "keep is needed") };
    let remove: Vec<u64> = body.get("remove").and_then(|r| r.as_array()).map(|a| a.iter().filter_map(num).collect::<BTreeSet<_>>().into_iter().collect()).unwrap_or_default();
    if remove.is_empty() { return fail(400, "remove is needed"); }
    if remove.contains(&keep) { return fail(400, "The copy kept can't be deleted as well"); }
    let target = {
        let mut db = app.db.lock().unwrap();
        if let Err(e) = allowed(&db, user) { return e; }
        if !db.settings.allow_media_deletion { return fail(403, "Deleting media is switched off in the settings"); }
        let Some(group) = copy_groups(&db, true).into_iter().find(|g| g.contains(&keep)) else { return fail(404, "That is not one of several copies") };
        if let Some(r) = remove.iter().find(|r| !group.contains(r)) { return fail(400, &format!("{r} is not a copy of the same title")); }
        if let Some(r) = remove.iter().find(|r| !db.file_mates(**r).is_empty()) {
            return fail(400, &format!("{r} shares its file with other episodes; delete it from its own page"));
        }
        // The one kept stands on its own when the title it was a version of goes, and takes in the versions of what goes.
        let gone = |i: u64| remove.contains(&i);
        if db.items.get(&keep).and_then(|k| k.version_of()).is_some_and(gone) {
            if let Some(k) = db.items.get_mut(&keep) { k.extra.remove("version_of"); }
        }
        let target = db.items.get(&keep).and_then(|k| k.version_of()).unwrap_or(keep);
        let moved: Vec<u64> = db.items.values().filter(|x| x.id != keep && !gone(x.id) && x.version_of().is_some_and(gone)).map(|x| x.id).collect();
        for i in moved {
            if let Some(x) = db.items.get_mut(&i) { x.extra.insert("version_of".into(), json!(target)); }
        }
        target
    };
    app.save();
    let mut deleted = 0;
    let mut failed: Vec<String> = vec![];
    for r in &remove {
        let (code, body) = crate::api::actions::delete_media_json(app, user, *r);
        deleted += body["deleted"].as_u64().unwrap_or(0);
        if code >= 400 { failed.push(body["error"].as_str().unwrap_or("could not be deleted").to_string()); }
    }
    let mut moved = 0;
    {
        let mut db = app.db.lock().unwrap();
        for r in &remove {
            if db.items.contains_key(r) { continue; }
            move_states(&mut db, *r, target);
            moved += 1;
        }
    }
    app.save();
    let mut out = json!({"ok": failed.is_empty(), "kept": target, "removed": moved, "deleted": deleted});
    if !failed.is_empty() { out["error"] = json!(failed.join("; ")); return js(500, out); }
    ok(out)
}

/// POST /api/duplicates/keep {ids: [..]}: these copies are meant to be there (they are no duplicates); the
/// group is left out of the page and the filter until another copy comes.
pub fn keep_all(app: &Arc<App>, user: &User, body: &Value) -> Resp {
    let ids: Vec<u64> = body.get("ids").and_then(|r| r.as_array()).map(|a| a.iter().filter_map(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).collect()).unwrap_or_default();
    if ids.is_empty() { return fail(400, "ids is needed"); }
    let mut db = app.db.lock().unwrap();
    if let Err(e) = allowed(&db, user) { return e; }
    let mut n = 0;
    for i in &ids {
        if let Some(it) = db.items.get_mut(i) { it.extra.insert("dup_ok".into(), json!(true)); n += 1; }
    }
    drop(db);
    app.save();
    ok(json!({"ok": true, "marked": n}))
}
