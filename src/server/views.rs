//! The JSON shapes of items, libraries, playlists and users, and the lists built from them (hubs,
//! continue watching, on deck), plus placeholder posters.

use super::*;

/// Who is whose child and which items are merged versions of which, found in one pass over the
/// library. A list of items builds it once; without it every item would scan the whole library.
pub struct Index {
    kids: HashMap<u64, Vec<u64>>,
    versions: HashMap<u64, Vec<u64>>,
}


impl Index {
    pub fn build(db: &Db) -> Index {
        let mut kids: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut versions: HashMap<u64, Vec<u64>> = HashMap::new();
        for i in db.items.values() {
            if let Some(p) = i.parent_id.filter(|_| !db.is_version(i)) { kids.entry(p).or_default().push(i.id); }
            if let Some(v) = i.version_of() { versions.entry(v).or_default().push(i.id); }
        }
        Index { kids, versions }
    }

    /// Everything playable below an item (like `Db::leaves`).
    pub fn leaves(&self, db: &Db, id: u64) -> Vec<u64> {
        let mut out = vec![];
        self.collect_leaves(db, id, &mut out);
        out
    }

    fn collect_leaves(&self, db: &Db, id: u64, out: &mut Vec<u64>) {
        let Some(item) = db.items.get(&id) else { return };
        if item.kind.playable() { out.push(id); return; }
        for c in self.kids.get(&id).into_iter().flatten() { self.collect_leaves(db, *c, out); }
    }
}


/// "What happened so far": after this many days without watching a show …
pub const CATCH_UP_DAYS: u64 = 14;
/// … an episode offers the last this many seconds before the credits of the episode before it.
pub const CATCH_UP_SECONDS: u64 = 180;

/// For an episode, when the person watched the episode before it and has not watched anything of
/// the show for CATCH_UP_DAYS: {"id", "from", "to" (ms), "parentIndex", "index", "title"} of that
/// episode, from a few minutes before its credits (or its end) up to them. Specials are left out.
pub fn catch_up(db: &Db, user: &User, it: &Item, now: u64) -> Option<Value> {
    if it.kind != ItemKind::Episode {
        return None;
    }
    let season = db.items.get(&it.parent_id?)?;
    let show = season.parent_id?;
    if season.index == Some(0) {
        return None;
    }
    let mut seasons: Vec<&Item> = db.children(show).into_iter().filter(|s| s.kind == ItemKind::Season && s.index.is_some_and(|i| i > 0)).collect();
    seasons.sort_by_key(|s| s.index);
    let episodes: Vec<&Item> = seasons.iter().flat_map(|s| db.children(s.id)).filter(|e| e.kind == ItemKind::Episode).collect();
    let last_seen = episodes.iter().map(|e| db.view(user.id, e.id).last_viewed_at).max().unwrap_or(0);
    if last_seen == 0 || now.saturating_sub(last_seen) < CATCH_UP_DAYS * 86400 {
        return None;
    }
    let at = episodes.iter().position(|e| e.id == it.id)?;
    let before = *episodes.get(at.checked_sub(1)?)?;
    if before.file.is_none() || db.view(user.id, before.id).view_count == 0 {
        return None;
    }
    let to = db.credits_markers(before).first().copied().filter(|c| *c > 0).unwrap_or(before.duration_ms);
    if to == 0 {
        return None;
    }
    Some(json!({"id": before.id, "from": to.saturating_sub(CATCH_UP_SECONDS * 1000), "to": to,
        "parentIndex": db.items.get(&before.parent_id?).and_then(|s| s.index), "index": before.index, "title": before.title}))
}


pub fn item_json(db: &Db, user: &User, it: &Item, detail: bool) -> Value {
    // (A show looks for the episodes of each season: one pass over the library instead of one per season.)
    let ix = (!it.kind.playable()).then(|| Index::build(db));
    item_json_ix(db, user, it, detail, ix.as_ref())
}


/// A person's name as a number, equal for names that differ only in case and spaces (as `name_key`, which is far
/// too slow to work out for everyone in a library each time a page opens).
fn name_hash(name: &str) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for word in name.split_whitespace() {
        for c in word.chars().flat_map(char::to_lowercase) { h.write_u32(c as u32); }
        h.write_u32(' ' as u32);
    }
    h.finish()
}


/// Like `item_json`; with an index (for lists) the children and versions are looked up, not searched for.
pub fn item_json_ix(db: &Db, user: &User, it: &Item, detail: bool, ix: Option<&Index>) -> Value {
    let v = db.view(user.id, it.id);
    let mut o = json!({
        "ratingKey": it.id.to_string(),
        "id": it.id,
        "key": format!("/library/metadata/{}", it.id),
        "type": it.kind.as_str(),
        "metadataType": it.kind.code(),
        "title": it.title,
        "titleSort": it.sort_title,
        "librarySectionID": it.section_id,
        "summary": it.summary,
        "tagline": it.tagline,
        "genres": it.genres,
        "addedAt": it.added_at,
        "updatedAt": it.updated_at,
        "duration": it.duration_ms,
        // "?v=" changes with the item, so a browser that kept an old (or broken)
        // picture fetches the new one instead of showing it from its cache.
        "thumb": format!("/library/metadata/{}/thumb?v={}", it.id, it.updated_at),
        "favorite": v.favorite,
        "watchlist": v.watchlist_at > 0,
    });
    if v.watchlist_at > 0 { o["watchlistedAt"] = json!(v.watchlist_at); }
    if let Some(y) = it.year { o["year"] = json!(y); }
    if let Some(d) = it.extra.get("originally_available").and_then(|v| v.as_str()).filter(|d| !d.is_empty()) { o["originallyAvailableAt"] = json!(d); }
    if let Some(r) = it.extra.get("ratings").and_then(|r| r.as_object()) {
        let scores: serde_json::Map<String, Value> = r.iter().filter_map(|(k, v)| v.get("score").and_then(|s| s.as_str()).map(|s| (k.clone(), json!(s)))).collect();
        if !scores.is_empty() { o["scores"] = Value::Object(scores); }
    }
    if let Some(l) = it.extra.get("loudness_lufs").filter(|v| v.is_number()) { o["loudness"] = l.clone(); }
    if it.extra.contains_key(crate::library::scanner::MISSING) { o["missing"] = json!(true); }
    if let Some(r) = it.rating { o["rating"] = json!(r); }
    if let Some(r) = v.rating { o["userRating"] = json!(r); }
    if !it.content_rating.is_empty() { o["contentRating"] = json!(it.content_rating); }
    if !it.studio.is_empty() { o["studio"] = json!(it.studio); }
    if it.kind == ItemKind::Movie {
        // {edition-Theatrical} in the file name (or set by hand), shown under the poster.
        let e = it.extra.get("edition").and_then(|v| v.as_str()).map(String::from)
            .unwrap_or_else(|| it.file.as_ref().map(|f| crate::library::query::edition_of(&f.path)).unwrap_or_default());
        if !e.is_empty() { o["editionTitle"] = json!(e); }
    }
    if let Some(i) = it.index { o["index"] = json!(i); }
    // One of several episodes in one file: the first one's id, and the first and last episode.
    if let Some((first, last)) = it.file_episodes() { o["sharedFile"] = json!({"id": it.file_of().unwrap_or(it.id), "first": first, "last": last}); }
    for (k, name) in [("logo", "clearLogo"), ("square", "squareThumb")] {
        if it.extra.get(k).and_then(|v| v.as_str()).is_some() { o[name] = json!(format!("/library/metadata/{}/{k}?v={}", it.id, it.updated_at)); }
    }
    if it.kind.playable() {
        o["viewOffset"] = json!(v.view_offset_ms);
        o["viewCount"] = json!(v.view_count);
        if v.last_viewed_at > 0 { o["lastViewedAt"] = json!(v.last_viewed_at); }
    } else {
        let leaves = match ix { Some(ix) => ix.leaves(db, it.id), None => db.leaves(it.id) };
        // Those whose file is gone (kept in the trash) are counted apart.
        let (gone, leaves): (Vec<u64>, Vec<u64>) = leaves.into_iter().partition(|l| db.items.get(l).is_some_and(|x| x.extra.contains_key(crate::library::scanner::MISSING)));
        if !gone.is_empty() { o["missingLeafCount"] = json!(gone.len()); }
        let seen = leaves.iter().filter(|l| db.view(user.id, **l).view_count > 0).count();
        o["leafCount"] = json!(leaves.len());
        o["viewedLeafCount"] = json!(seen);
        o["childCount"] = json!(match ix { Some(ix) => ix.kids.get(&it.id).map_or(0, |k| k.len()), None => db.children(it.id).len() });
        if it.kind == ItemKind::Album { o["releaseType"] = it.extra.get("release").cloned().unwrap_or(json!("album")); }
    }
    if let Some(p) = it.parent_id.and_then(|p| db.items.get(&p)) {
        o["parentRatingKey"] = json!(p.id.to_string());
        o["parentTitle"] = json!(p.title);
        if let Some(i) = p.index { o["parentIndex"] = json!(i); }
        if let Some(g) = p.parent_id.and_then(|g| db.items.get(&g)) {
            o["grandparentRatingKey"] = json!(g.id.to_string());
            o["grandparentTitle"] = json!(g.title);
            o["grandparentThumb"] = json!(format!("/library/metadata/{}/thumb?v={}", g.id, g.updated_at));
        }
    }
    // Where the end credits start (ms), for the player's "Skip credits".
    if detail && it.kind.playable() {
        let credits = db.credits_markers(it);
        if !credits.is_empty() { o["credits"] = json!(credits); }
        // Where the intro runs (ms), for the player's "Skip intro".
        if let Some((s, e)) = db.intro_marker(it) { o["intro"] = json!({"start": s, "end": e}); }
        // Where the recap ("Previously on") runs, for "Skip recap".
        if let Some((s, e)) = db.recap_marker(it) { o["recap"] = json!({"start": s, "end": e}); }
        if let Some(c) = catch_up(db, user, it, now()) { o["catchUp"] = c; }
        // The sound and subtitles chosen for its movie or show (the detail page's "Audio" / "Subtitles").
        let t = db.view(user.id, title_of(db, it));
        if !t.audio_pick.is_empty() || !t.sub_pick.is_empty() { o["trackPick"] = json!({"audio": t.audio_pick, "subtitle": t.sub_pick}); }
    }
    // The file, then (if merged by hand) the other versions of it: 4K first.
    {
        let mut versions: Vec<&Item> = match ix {
            Some(ix) => ix.versions.get(&it.id).into_iter().flatten().filter_map(|i| db.items.get(i)).collect(),
            None => db.items.values().filter(|x| x.version_of() == Some(it.id)).collect(),
        };
        // (A version whose file is gone can't be played.)
        versions.retain(|x| !x.extra.contains_key(crate::library::scanner::MISSING));
        versions.sort_by_key(|x| (std::cmp::Reverse(x.file.as_ref().and_then(|f| f.video()).map(|v| v.height).unwrap_or(0)), x.id));
        let mut list: Vec<Value> = vec![];
        for m in std::iter::once(it).chain(versions) {
            let Some(f) = &m.file else { continue };
        let vid = f.video();
            let aud = f.audio();
            let mut media = json!({
                "id": m.id,
                "container": f.container,
                "formatName": f.format_name,
                "size": f.size,
                "bitrate": f.bitrate / 1000,
                "videoCodec": vid.map(|v| v.codec.clone()).unwrap_or_default(),
                "width": vid.map(|v| v.width).unwrap_or(0),
                "height": vid.map(|v| v.height).unwrap_or(0),
                "bitDepth": vid.map(|v| v.bit_depth).unwrap_or(0),
                "audioCodec": aud.map(|a| a.codec.clone()).unwrap_or_default(),
                "audioChannels": aud.map(|a| a.channels).unwrap_or(0),
                "probed": f.probed,
                "deepAnalysisVersion": if crate::playback::deep::is_current(f) { f.deep_version } else { 0 },
                "requiredBandwidths": if crate::playback::deep::is_current(f) { f.required_kbps.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",") } else { String::new() },
                // A split movie has a Part per file; they play one after the other.
                "Part": m.all_files().iter().enumerate().map(|(n, p)| json!({
                    "key": if n == 0 { format!("/library/parts/{}/file", m.id) } else { format!("/library/parts/{}/file?part={n}", m.id) },
                    "part": n, "size": p.size, "container": p.container, "duration": p.duration_ms,
                })).collect::<Vec<_>>(),
            });
            if detail {
                media["streams"] = json!(f.streams);
                let mut subs: Vec<Value> = f
                    .streams
                    .iter()
                    .filter(|s| s.kind == "subtitle")
                    .enumerate()
                    .map(|(n, s)| json!({"key": format!("/library/parts/{}/subtitles/{}", m.id, n), "language": s.language, "codec": s.codec, "title": s.title, "forced": s.forced, "sdh": s.sdh, "embedded": true,
                        "offsetMs": crate::api::handlers::subtitle_timing(m, &n.to_string()).map(|t| t.offset_ms)}))
                    .collect();
                for (n, p) in f.external_subtitles.iter().enumerate() {
                    let name = Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let video = Path::new(&f.path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let (language, forced, sdh) = subtitle_file_info(&name, &video);
                    subs.push(json!({"key": format!("/library/parts/{}/subtitles/x{}", m.id, n), "file": name, "embedded": false,
                        "language": language, "forced": forced, "sdh": sdh,
                        "offsetMs": crate::api::handlers::subtitle_timing(m, &format!("x{n}")).map(|t| t.offset_ms)}));
                }
                media["subtitles"] = json!(subs);
                if user.admin {
                    media["file"] = json!(f.path);
                }
            }
            media["edition"] = json!(m.extra.get("edition").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| crate::library::query::edition_of(&f.path)));
            list.push(media);
            }
        if !list.is_empty() { o["Media"] = json!(list); }
    }
    // Trailers, featurettes, deleted scenes … of a movie.
    if detail && it.kind == ItemKind::Movie {
        let mut extras: Vec<&Item> = db.items.values().filter(|x| x.parent_id == Some(it.id) && x.is_extra()).collect();
        extras.sort_by(|a, b| (a.extra["extra_type"].as_str() != Some("trailer"), &a.sort_title).cmp(&(b.extra["extra_type"].as_str() != Some("trailer"), &b.sort_title)));
        if !extras.is_empty() {
            o["Extras"] = json!(extras.iter().map(|x| json!({
                "ratingKey": x.id.to_string(), "id": x.id, "type": "clip", "title": x.title,
                "extraType": x.extra["extra_type"], "duration": x.duration_ms,
                "thumb": format!("/library/metadata/{}/thumb?v={}", x.id, x.updated_at),
            })).collect::<Vec<_>>());
        }
    }
    if !it.extra.is_empty() {
        o["extra"] = Value::Object(it.extra.clone());
        if !db.settings.trailers_online { o["extra"].as_object_mut().map(|m| m.remove("trailers")); }
        // Each person on a detail page carries
        // how many items of the same library they appear in.
        if detail {
            if let Some(Value::Array(cast)) = o["extra"].get_mut("cast") {
                // People are counted by name.
                let by_name = |c: &Value| name_hash(c["name"].as_str().unwrap_or(""));
                let keys: Vec<u64> = cast.iter().map(by_name).collect();
                let mut counts: HashMap<u64, u64> = keys.iter().map(|k| (*k, 0)).collect();
                let mut seen: Vec<u64> = vec![];
                for other in db.items.values().filter(|i| i.section_id == it.section_id && i.parent_id.is_none()) {
                    if let Some(Value::Array(oc)) = other.extra.get("cast") {
                        seen.clear();
                        for c in oc {
                            let k = by_name(c);
                            if let Some(n) = counts.get_mut(&k) {
                                if !seen.contains(&k) {
                                    *n += 1;
                                    seen.push(k);
                                }
                            }
                        }
                    }
                }
                for (c, k) in cast.iter_mut().zip(keys.iter()) {
                    c["count"] = json!(counts.get(k).copied().unwrap_or(1).max(1));
                }
            }
        }
    }
    o
}


pub fn section_json(db: &Db, s: &Section) -> Value {
    let top = db.items.values().filter(|i| i.section_id == s.id && i.parent_id.is_none() && i.version_of().is_none()).count();
    let playable = db.items.values().filter(|i| i.section_id == s.id && i.kind.playable() && !i.hidden()).count();
    let trash = db.items.values().filter(|i| i.section_id == s.id && i.extra.contains_key(crate::library::scanner::MISSING)).count();
    json!({
        "key": s.id.to_string(), "id": s.id, "title": s.name, "type": s.kind.as_str(),
        "Location": s.paths.iter().map(|p| json!({"path": p})).collect::<Vec<_>>(),
        "paths": s.paths, "createdAt": s.created_at, "scannedAt": s.scanned_at, "creditsDetection": s.credits_detection, "introDetection": s.intro_detection, "language": s.language, "scanIntervalMinutes": s.scan_interval_minutes,
        "sources": s.sources_view().into_iter().map(|(id, on)| json!({"id": id, "on": on})).collect::<Vec<_>>(), "sourcesOwn": s.sources.is_some(),
        "count": top, "videoCount": playable, "trash": trash,
    })
}


pub fn playlist_json(db: &Db, user: &User, p: &Playlist) -> (Value, usize, u64) {
    playlist_json_with(db, user, p, query::playlist_items(db, user, p))
}


/// `playlist_json` for items that were worked out already (a smart playlist runs over the whole library).
pub fn playlist_json_with(db: &Db, user: &User, p: &Playlist, items: Vec<u64>) -> (Value, usize, u64) {
    let duration: u64 = items.iter().filter_map(|i| db.items.get(i)).map(|i| i.duration_ms).sum();
    let thumb = items.first().map(|i| format!("/library/metadata/{i}/thumb"));
    // Up to four different pictures spread over the list, for the playlist's own picture.
    let mut thumbs: Vec<String> = vec![];
    let step = (items.len() / 4).max(1);
    for k in 0..items.len().min(4) {
        let top = items.get((k * step + (p.id as usize % step.max(1))).min(items.len() - 1)).and_then(|i| db.items.get(i));
        let top = top.map(|t| if t.kind == crate::data::db::ItemKind::Episode { t.parent_id.and_then(|s| db.items.get(&s)).and_then(|s| s.parent_id).and_then(|s| db.items.get(&s)).unwrap_or(t) } else { t });
        if let Some(t) = top { let u = format!("/library/metadata/{}/thumb?v={}", t.id, t.updated_at); if !thumbs.contains(&u) { thumbs.push(u); } }
    }
    let owner = if p.owner_id == 0 { "server".to_string() } else { db.user(p.owner_id).map(|u| u.username.clone()).unwrap_or_default() };
    let kind = if p.is_default() { "default" } else if p.kind == PlaylistKind::Smart { "smart" } else { "manual" };
    let v = json!({
        "ratingKey": p.id.to_string(), "id": p.id, "key": format!("/playlists/{}/items", p.id),
        "type": "playlist", "playlistType": if !items.is_empty() && items.iter().all(|i| db.items.get(i).is_some_and(|x| x.kind == crate::data::db::ItemKind::Track)) { "audio" } else { "video" }, "title": p.title, "summary": p.summary,
        "smart": p.kind == PlaylistKind::Smart, "kind": kind,
        "default": p.is_default(), "defaultKey": p.default_key, "query": p.query,
        "leafCount": items.len(), "duration": duration, "thumb": thumb, "composite": thumb, "thumbs": thumbs,
        "owner": owner, "ownerId": p.owner_id, "shared": p.shared, "pinned": p.pinned,
        "addedAt": p.created_at, "updatedAt": p.updated_at,
        "editable": p.owner_id == user.id || user.admin,
    });
    (v, items.len(), duration)
}


pub fn page<T: Clone>(ctx: &Ctx, list: &[T]) -> (Vec<T>, usize) {
    let off = ctx.num("offset").or(ctx.num("start")).unwrap_or(0) as usize;
    let lim = ctx.num("limit").or(ctx.num("size")).map(|l| l as usize).unwrap_or(usize::MAX);
    (list.iter().skip(off).take(lim).cloned().collect(), off)
}


pub fn user_json(u: &User) -> Value {
    json!({"id": u.id, "username": u.username, "email": u.email, "admin": u.admin, "created_at": u.created_at,
        "allowed_sections": u.allowed_sections, "allow_transcode": u.allow_transcode.unwrap_or(true), "allow_delete": u.allow_delete, "allow_download": u.admin || u.allow_download.unwrap_or(true), "invited_by": u.invited_by,
        "home": u.home, "has_pin": !u.pin_hash.is_empty(), "max_age": u.max_age, "block_unrated": u.block_unrated, "full_name": u.full_name, "display_name": u.display_name(), "two_factor": !u.totp_secret.is_empty(),
        "screen_time": {"minutes": u.screen.minutes, "weekend_minutes": u.screen.weekend_minutes, "bedtime": u.screen.bedtime, "until": u.screen.until}, "kids": u.kids,
        "avatar": u.avatar, "avatar_url": crate::accounts::avatar::url(u)})
}


pub fn invite_json(db: &Db, i: &Invite, base: &str) -> Value {
    let status = if i.used_by.is_some() { "used" } else if i.expires_at < now() { "expired" } else { "open" };
    json!({"code": i.code, "url": format!("{base}/#/invite/{}", i.code), "email": i.email, "note": i.note, "created_at": i.created_at,
        "expires_at": i.expires_at, "allowed_sections": i.allowed_sections, "admin": i.admin, "status": status,
        "used_by": i.used_by.and_then(|u| db.user(u)).map(|u| u.username.clone()), "created_by": db.user(i.created_by).map(|u| u.username.clone())})
}


pub fn visible_playlist(p: &Playlist, user: &User) -> bool {
    p.owner_id == 0 || p.owner_id == user.id || p.shared
}


pub fn paths_from(ctx: &Ctx) -> Vec<String> {
    match ctx.body.get("paths") {
        Some(Value::Array(a)) => a.iter().filter_map(|p| p.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Some(Value::String(s)) => s.split(['\n', ';']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => ctx.params.iter().filter(|(k, _)| k == "location" || k == "path").map(|(_, v)| v.clone()).collect(),
    }
}


pub fn ids_from(ctx: &Ctx) -> Vec<u64> {
    let mut out = vec![];
    if let Some(Value::Array(a)) = ctx.body.get("ids") {
        out.extend(a.iter().filter_map(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))));
    }
    if let Some(s) = ctx.param("ids") {
        out.extend(s.split(',').filter_map(|x| x.trim().parse::<u64>().ok()));
    }
    if let Some(uri) = ctx.param("uri") {
        // as a list: .../library/metadata/12,13
        if let Some(tail) = uri.rsplit("/library/metadata/").next() {
            out.extend(tail.split(',').filter_map(|x| x.trim().parse::<u64>().ok()));
        }
    }
    out
}


pub fn with_item(app: &Arc<App>, user: &User, iid: &str, f: impl FnOnce(&Db, &Item) -> Resp) -> Resp {
    let db = app.db.lock().unwrap();
    match iid.parse::<u64>().ok().and_then(|i| db.items.get(&i)) {
        Some(it) if db.can_see_item(user, it) => f(&db, it),
        Some(_) => fail(403, "You don't have access to this library"),
        None => fail(404, "Not found"),
    }
}


/// The movie or show an item belongs to (an episode's or season's show; else the item itself), where the sound and
/// subtitles chosen for it are kept.
pub fn title_of(db: &Db, it: &Item) -> u64 {
    let mut cur = it;
    for _ in 0..3 {
        if cur.kind != ItemKind::Episode && cur.kind != ItemKind::Season { break; }
        match cur.parent_id.and_then(|p| db.items.get(&p)) { Some(p) => cur = p, None => break }
    }
    cur.id
}


/// One row of the home page; `ix` is built once for all the rows.
pub fn hub_ix(db: &Db, user: &User, key: &str, title: &str, ids: Vec<u64>, ix: &Index) -> Value {
    let list: Vec<Value> = ids.iter().filter_map(|i| db.items.get(i)).map(|i| item_json_ix(db, user, i, false, Some(ix))).collect();
    json!({"hubIdentifier": key, "title": title, "size": list.len(), "Metadata": list})
}


pub fn recently_added(db: &Db, user: &User, kind: Option<ItemKind>, limit: usize) -> Vec<u64> {
    let mut v: Vec<&Item> = db
        .items
        .values()
        .filter(|i| db.can_see_item(user, i))
        .filter(|i| match kind {
            Some(k) => i.kind == k,
            None => i.kind.playable(),
        } && !i.hidden())
        .collect();
    v.sort_by(|a, b| b.added_at.cmp(&a.added_at).then(b.id.cmp(&a.id)));
    v.into_iter().take(limit).map(|i| i.id).collect()
}


/// The shows the given episodes belong to, each once, in the order of their newest episode.
pub fn shows_of(db: &Db, ids: &[u64], limit: usize) -> Vec<u64> {
    let mut out: Vec<u64> = vec![];
    for id in ids {
        let mut cur = db.items.get(id);
        for _ in 0..4 {
            match cur {
                Some(i) if i.kind == ItemKind::Show => { if !out.contains(&i.id) { out.push(i.id); } break; }
                Some(i) => cur = i.parent_id.and_then(|p| db.items.get(&p)),
                None => break,
            }
        }
        if out.len() >= limit { break; }
    }
    out
}


/// One week in seconds, for the Continue Watching window:
/// last viewed + weeks × one week >= now.
pub const WEEK_SECONDS: u64 = 604800;


/// Next unwatched episode of each show the user has been watching.
pub fn on_deck(db: &Db, user: &User) -> Vec<u64> {
    on_deck_at(db, user).into_iter().map(|s| s.0).collect()
}

/// [`on_deck`] with, for each episode, when the person last watched anything of its show.
fn on_deck_at(db: &Db, user: &User) -> Vec<(u64, u64)> {
    let window = db.settings.continue_watching_weeks * WEEK_SECONDS;
    let mut shows: Vec<(u64, u64, u64)> = vec![];
    // One pass over all items instead of one per show and season (db.leaves scans everything each time).
    let mut kids: HashMap<u64, Vec<u64>> = HashMap::new();
    for i in db.items.values() {
        if let Some(p) = i.parent_id { kids.entry(p).or_default().push(i.id); }
    }
    fn leaves_of(db: &Db, kids: &HashMap<u64, Vec<u64>>, id: u64, out: &mut Vec<u64>) {
        let Some(item) = db.items.get(&id) else { return };
        if item.kind.playable() { out.push(id); return; }
        for c in kids.get(&id).into_iter().flatten() { leaves_of(db, kids, *c, out); }
    }
    for show in db.items.values().filter(|i| i.kind == ItemKind::Show && db.can_see_item(user, i)) {
        let mut eps = vec![];
        leaves_of(db, &kids, show.id, &mut eps);
        // Most shows were never begun: no need to sort their episodes.
        if !eps.iter().any(|e| db.view(user.id, *e).view_count > 0) { continue; }
        let latest = eps.iter().map(|e| db.view(user.id, *e).last_viewed_at).max().unwrap_or(0);
        query::sort_items(db, user.id, &mut eps, "episode_order");
        let Some(pos) = eps.iter().rposition(|e| db.view(user.id, *e).view_count > 0) else { continue };
        let when = db.view(user.id, eps[pos]).last_viewed_at;
        let Some(next) = eps.iter().skip(pos + 1).find(|e| db.view(user.id, **e).view_count == 0) else { continue };
        // Season premieres: a show comes back without the time window when the episode up next is
        // episode 1 of a season other than season 1 that was ADDED to the library inside the window,
        // i.e. the person had seen up to the season before. A new season of a show left in season 1
        // years ago does not bring back its old next episode.
        // "New" is when the episode first aired where that is known (a scan or an import makes an old season
        // look just added), else when it came into the library; either way after the person stopped watching,
        // so a season that came out years ago does not bring back a show left back then.
        let cutoff = now().saturating_sub(window);
        let premiere = db.settings.continue_watching_include_premieres
            && db.items.get(next).is_some_and(|e| {
                let new_at = e.extra.get("originally_available").and_then(|v| v.as_str())
                    .and_then(query::date_to_unix).map(|s| s.max(0.0) as u64).unwrap_or(e.added_at);
                e.index == Some(1)
                    && new_at > cutoff
                    && new_at > when
                    && e.parent_id.and_then(|s| db.items.get(&s)).and_then(|s| s.index) != Some(1)
            });
        if now().saturating_sub(when) > window && !premiere {
            continue;
        }
        shows.push((*next, when, latest));
    }
    shows.sort_by(|a, b| b.1.cmp(&a.1));
    shows.into_iter().map(|s| (s.0, s.2)).collect()
}


/// Started-but-unfinished items plus the next episode of shows in progress,
/// newest first, limited by the window in weeks and a count.
pub fn continue_watching(db: &Db, user: &User) -> Vec<u64> {
    let window = db.settings.continue_watching_weeks * WEEK_SECONDS;
    // Only this person's watch states ("user:item" keys), not every item in the library.
    let t_now = now();
    let mut started: Vec<(u64, u64)> = db
        .views
        .range(format!("{}:", user.id)..format!("{};", user.id))
        // Less than a minute in is a look in or a wrong click, not something begun (S09E10 stopped at 0.4 s).
        .filter(|(_, v)| v.view_offset_ms >= crate::data::db::SESSION_MIN_MS && t_now.saturating_sub(v.last_viewed_at) <= window)
        .filter_map(|(k, v)| {
            let id = k.split_once(':')?.1.parse::<u64>().ok()?;
            let i = db.items.get(&id)?;
            (i.kind.playable() && !i.hidden() && db.can_see_item(user, i)).then_some((id, v.last_viewed_at))
        })
        .collect();
    // An episode up next counts from when anything of its show was watched last (worked out by on_deck_at:
    // db.leaves per show would go through the whole library each time).
    for (id, when) in on_deck_at(db, user) {
        if !started.iter().any(|s| s.0 == id) {
            started.push((id, when));
        }
    }
    // Taken off by hand: stays off until the person watches (the show or the title) again.
    started.retain(|(id, when)| { let h = db.view(user.id, *id).cw_hidden_at; h == 0 || *when > h });
    started.sort_by(|a, b| b.1.cmp(&a.1));
    started.truncate(db.settings.continue_watching_limit.max(1));
    started.into_iter().map(|s| s.0).collect()
}


/// A gradient poster with the title, for items without a picture.
pub fn placeholder_svg(title: &str, kind: &str, id: u64) -> String {
    let hue = (id.wrapping_mul(47) % 360) as u32;
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut lines = vec![String::new()];
    for w in title.split_whitespace() {
        if lines.last().unwrap().len() + w.len() > 14 && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        let l = lines.last_mut().unwrap();
        if !l.is_empty() {
            l.push(' ');
        }
        l.push_str(w);
    }
    lines.truncate(4);
    let text: String = lines
        .iter()
        .enumerate()
        .map(|(i, l)| format!("<text x='100' y='{}' text-anchor='middle' font-family='sans-serif' font-size='19' font-weight='bold' fill='#fff'>{}</text>", 130 + i as i32 * 24, esc(l)))
        .collect();
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='200' height='300' viewBox='0 0 200 300'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='hsl({hue},45%,38%)'/><stop offset='1' stop-color='hsl({},50%,14%)'/></linearGradient></defs><rect width='200' height='300' fill='url(#g)'/>{text}<text x='100' y='280' text-anchor='middle' font-family='sans-serif' font-size='12' fill='rgba(255,255,255,.6)'>{}</text></svg>",
        (hue + 40) % 360,
        kind.to_uppercase()
    )
}

/// What the name of a subtitle file next to a video says, named the Plex way: its language and whether it
/// is forced or for the hard of hearing. "Movie (2020).de.srt" → ("de", false, false), "Movie.en.forced.srt",
/// "Movie.German.sdh.srt", "Movie.ger.cc.srt". Only the words after the video's own name count (else the last
/// two before the extension), so a word of the title is not taken for a language.
pub fn subtitle_file_info(file: &str, video_stem: &str) -> (Option<String>, bool, bool) {
    const NAMES: [(&str, &str); 24] = [("english", "en"), ("german", "de"), ("deutsch", "de"), ("french", "fr"), ("francais", "fr"), ("français", "fr"),
        ("spanish", "es"), ("espanol", "es"), ("español", "es"), ("italian", "it"), ("italiano", "it"), ("portuguese", "pt"), ("dutch", "nl"),
        ("nederlands", "nl"), ("swedish", "sv"), ("danish", "da"), ("norwegian", "no"), ("finnish", "fi"), ("polish", "pl"), ("russian", "ru"),
        ("turkish", "tr"), ("japanese", "ja"), ("korean", "ko"), ("chinese", "zh")];
    const THREE: [&str; 23] = ["eng", "ger", "deu", "fre", "fra", "spa", "ita", "por", "dut", "nld", "swe", "dan", "nor", "fin", "pol", "rus",
        "tur", "jpn", "kor", "chi", "zho", "cze", "hun"];
    let stem = file.rsplit_once('.').map(|(a, _)| a).unwrap_or(file);
    let words: Vec<&str> = match stem.strip_prefix(video_stem).filter(|_| !video_stem.is_empty()) {
        Some(rest) => rest.split(['.', '_']).filter(|w| !w.is_empty()).collect(),
        None => { let all: Vec<&str> = stem.split('.').collect(); all[all.len().saturating_sub(2).max(1).min(all.len())..].to_vec() }
    };
    let (mut lang, mut forced, mut sdh) = (None, false, false);
    for w in words {
        let l = w.to_lowercase();
        match l.as_str() {
            "forced" | "erzwungen" => forced = true,
            // (Not "hi": that is Hindi.)
            "sdh" | "cc" => sdh = true,
            _ if lang.is_none() => {
                let base = l.split('-').next().unwrap_or("");
                if let Some((_, code)) = NAMES.iter().find(|(n, _)| *n == l) { lang = Some(code.to_string()); }
                else if base.len() == 2 && base.chars().all(|c| c.is_ascii_lowercase()) { lang = Some(base.to_string()); }
                else if THREE.contains(&base) { lang = Some(base.to_string()); }
            }
            _ => {}
        }
    }
    (lang, forced, sdh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_counts_the_same_in_any_case_and_spacing() {
        assert_eq!(name_hash(" Zoë  KRAVITZ "), name_hash("zoë kravitz"));
        assert_ne!(name_hash("Ann Actor"), name_hash("Anna Ctor"));
    }

    #[test]
    fn a_subtitle_files_name_tells_its_language() {
        let f = |file: &str| subtitle_file_info(file, "Big Test (2020)");
        assert_eq!(f("Big Test (2020).de.srt"), (Some("de".into()), false, false));
        assert_eq!(f("Big Test (2020).en.forced.srt"), (Some("en".into()), true, false));
        assert_eq!(f("Big Test (2020).German.sdh.srt"), (Some("de".into()), false, true));
        assert_eq!(f("Big Test (2020).ger.srt"), (Some("ger".into()), false, false));
        assert_eq!(f("Big Test (2020).pt-BR.srt"), (Some("pt".into()), false, false));
        assert_eq!(f("Big Test (2020).srt"), (None, false, false));
        assert_eq!(f("Big Test (2020).hi.srt"), (Some("hi".into()), false, false));
        // A name that does not start with the video's: only the last words count, not the title's.
        assert_eq!(subtitle_file_info("It Follows.srt", "other"), (None, false, false));
        assert_eq!(subtitle_file_info("Up.2009.en.srt", "other"), (Some("en".into()), false, false));
    }

    fn item(id: u64, kind: ItemKind, parent: Option<u64>, index: u32) -> Item {
        let mut it: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind.as_str(), "title": format!("t{id}"), "added_at": 1, "updated_at": 1})).unwrap();
        it.parent_id = parent;
        it.index = Some(index);
        if kind == ItemKind::Episode {
            it.file = Some(crate::data::db::MediaFile { path: format!("/e{id}.mkv"), duration_ms: 40 * 60000, ..Default::default() });
            it.duration_ms = 40 * 60000;
        }
        it
    }

    #[test]
    fn after_a_break_the_end_of_the_episode_before() {
        let mut db = Db::default();
        // Show 1: season 1 (episodes 11, 12), season 2 (episode 21).
        for it in [item(1, ItemKind::Show, None, 0), item(10, ItemKind::Season, Some(1), 1), item(11, ItemKind::Episode, Some(10), 1),
            item(12, ItemKind::Episode, Some(10), 2), item(20, ItemKind::Season, Some(1), 2), item(21, ItemKind::Episode, Some(20), 1)] {
            db.items.insert(it.id, it);
        }
        let user: User = serde_json::from_value(json!({"id": 1, "username": "a", "password_hash": "", "salt": "", "admin": false, "created_at": 0})).unwrap();
        let day = 86400;
        let t = 100 * day;
        let ep = |db: &Db, id: u64| catch_up(db, &user, db.items.get(&id).unwrap(), t);
        // Nothing watched yet: nothing to remember.
        assert_eq!(ep(&db, 12), None);
        { let v = db.view_mut(1, 11); v.view_count = 1; v.last_viewed_at = t - 3 * day; }
        // Watched three days ago: no need.
        assert_eq!(ep(&db, 12), None);
        db.view_mut(1, 11).last_viewed_at = t - 20 * day;
        let c = ep(&db, 12).expect("offered after 20 days");
        assert_eq!((c["id"].as_u64(), c["from"].as_u64(), c["to"].as_u64()), (Some(11), Some(37 * 60000), Some(40 * 60000)));
        // The first episode of a season gets the last one of the season before, up to its credits.
        { let v = db.view_mut(1, 12); v.view_count = 1; v.last_viewed_at = t - 30 * day; }
        db.items.get_mut(&12).unwrap().file.as_mut().unwrap().credits_ms = vec![38 * 60000];
        db.sections.push(serde_json::from_value(json!({"id": 1, "name": "TV", "kind": "show", "paths": [], "created_at": 0, "credits_detection": true})).unwrap());
        let c = ep(&db, 21).expect("offered");
        assert_eq!((c["id"].as_u64(), c["to"].as_u64(), c["parentIndex"].as_u64()), (Some(12), Some(38 * 60000), Some(1)));
        // The very first episode has none before it.
        assert_eq!(ep(&db, 11), None);
    }

    #[test]
    fn a_new_season_brings_a_show_back_only_when_seen_up_to_it() {
        let mut db = Db::default();
        // Season 1 (episodes 11, 12) watched long ago; season 2 (episode 21) just added.
        for it in [item(1, ItemKind::Show, None, 0), item(10, ItemKind::Season, Some(1), 1), item(11, ItemKind::Episode, Some(10), 1),
            item(12, ItemKind::Episode, Some(10), 2), item(20, ItemKind::Season, Some(1), 2), item(21, ItemKind::Episode, Some(20), 1)] {
            db.items.insert(it.id, it);
        }
        db.items.get_mut(&21).unwrap().added_at = now();
        db.settings.continue_watching_include_premieres = true;
        let user: User = serde_json::from_value(json!({"id": 1, "username": "a", "password_hash": "", "salt": "", "admin": false, "created_at": 0})).unwrap();
        let long_ago = now() - 520 * WEEK_SECONDS;
        // Left in season 1: the new season does not bring back episode 12.
        { let v = db.view_mut(1, 11); v.view_count = 1; v.last_viewed_at = long_ago; }
        assert_eq!(on_deck(&db, &user), Vec::<u64>::new());
        // Seen up to the end of season 1: the premiere is up next.
        { let v = db.view_mut(1, 12); v.view_count = 1; v.last_viewed_at = long_ago; }
        assert_eq!(on_deck(&db, &user), vec![21]);
        // An old season a scan only just added (it aired years ago, after season 1 was seen): not new.
        db.items.get_mut(&21).unwrap().extra.insert("originally_available".into(), json!("2019-11-10"));
        assert_eq!(on_deck(&db, &user), Vec::<u64>::new());
        // One that aired today is.
        db.items.get_mut(&21).unwrap().extra.insert("originally_available".into(), json!(crate::data::db::today()));
        assert_eq!(on_deck(&db, &user), vec![21]);
        // Not when premieres are turned off.
        db.settings.continue_watching_include_premieres = false;
        assert_eq!(on_deck(&db, &user), Vec::<u64>::new());
    }

    #[test]
    fn a_look_in_is_not_something_begun() {
        let mut db = Db::default();
        // Season 1 (episodes 11, 12), nothing of it watched; episode 12 was opened for a moment.
        for it in [item(1, ItemKind::Show, None, 0), item(10, ItemKind::Season, Some(1), 1), item(11, ItemKind::Episode, Some(10), 1),
            item(12, ItemKind::Episode, Some(10), 2)] {
            db.items.insert(it.id, it);
        }
        let user: User = serde_json::from_value(json!({"id": 1, "username": "a", "password_hash": "", "salt": "", "admin": false, "created_at": 0})).unwrap();
        { let v = db.view_mut(1, 12); v.view_offset_ms = 407; v.last_viewed_at = now(); }
        assert_eq!(continue_watching(&db, &user), Vec::<u64>::new());
        // A few minutes in: begun.
        db.view_mut(1, 12).view_offset_ms = 5 * 60000;
        assert_eq!(continue_watching(&db, &user), vec![12]);
    }
}

/// The JSON of a title with everything a detail page shows, and the smaller shapes around it.
#[cfg(test)]
mod shape_tests {
    use super::*;

    fn item(v: Value) -> Item { serde_json::from_value(v).unwrap() }
    fn stream(v: Value) -> crate::data::db::Stream { serde_json::from_value(v).unwrap() }
    fn user(id: u64, admin: bool) -> User {
        serde_json::from_value(json!({"id": id, "username": format!("u{id}"), "password_hash": "", "salt": "", "admin": admin, "created_at": 0})).unwrap()
    }

    /// Heat ({edition-Director's Cut} in its file name, 1080p) merged with a 4K version, with a trailer and a
    /// featurette, an embedded and a side subtitle, credits and an intro set by hand, review scores, its loudness, a logo, the cast
    /// (Al Pacino also in another movie) and online trailers that are switched off.
    fn library() -> Db {
        let mut db = Db::default();
        db.settings.trailers_online = false;
        let mut heat = item(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat", "year": 1995, "rating": 8.3, "content_rating": "R",
            "studio": "Warner", "added_at": 1, "updated_at": 9, "duration_ms": 6_000_000,
            "extra": {"intro_ms": [1000, 61_000], "originally_available": "1995-12-15", "ratings": {"imdb": {"score": "8.3"}, "rt": {"count": 5}}, "loudness_lufs": -23.5, "logo": "logo.png",
                "trailers": [{"key": "x"}], "cast": [{"name": "Al Pacino", "role": "Hanna"}, {"name": "Val Kilmer", "role": "Chris"}]}}));
        let mut f = crate::data::db::MediaFile { path: "/m/Heat (1995) {edition-Director's Cut}.mkv".into(), container: "mkv".into(), size: 10, bitrate: 8_000_000,
            credits_ms: vec![5_700_000], probed: true, ..Default::default() };
        f.streams = vec![stream(json!({"kind": "video", "index": 0, "codec": "h264", "width": 1920, "height": 1080, "bit_depth": 8})),
            stream(json!({"kind": "audio", "index": 1, "codec": "ac3", "channels": 6})),
            stream(json!({"kind": "subtitle", "index": 2, "codec": "subrip", "language": "ger", "forced": true}))];
        f.external_subtitles = vec!["/m/Heat (1995) {edition-Director's Cut}.en.sdh.srt".into()];
        heat.file = Some(f);
        db.items.insert(1, heat);
        let mut uhd = item(json!({"id": 2, "section_id": 1, "kind": "movie", "title": "Heat", "sort_title": "Heat", "added_at": 1, "updated_at": 1, "extra": {"version_of": 1, "edition": "4K"}}));
        uhd.file = Some(crate::data::db::MediaFile { path: "/m4k/Heat.mkv".into(), container: "mkv".into(),
            streams: vec![stream(json!({"kind": "video", "index": 0, "codec": "hevc", "width": 3840, "height": 2160}))], ..Default::default() });
        db.items.insert(2, uhd);
        for (id, title, kind) in [(3, "Featurette", "featurette"), (4, "Trailer", "trailer")] {
            db.items.insert(id, item(json!({"id": id, "section_id": 1, "kind": "video", "title": title, "sort_title": title, "parent_id": 1, "added_at": 1, "updated_at": 1,
                "duration_ms": 90_000, "extra": {"extra_type": kind}})));
        }
        db.items.insert(5, item(json!({"id": 5, "section_id": 1, "kind": "movie", "title": "Insider", "sort_title": "Insider", "added_at": 1, "updated_at": 1,
            "extra": {"cast": [{"name": "Al Pacino"}, {"name": "al pacino"}]}})));
        db.items.insert(6, item(json!({"id": 6, "section_id": 1, "kind": "movie", "title": "Gone", "sort_title": "Gone", "added_at": 1, "updated_at": 1, "extra": {"missing_since": 5}})));
        db.users.push(user(1, true));
        db.users.push(user(2, false));
        let v = db.view_mut(1, 1);
        (v.favorite, v.watchlist_at, v.rating, v.audio_pick, v.sub_pick) = (true, 77, Some(9.0), "ger".into(), "off".into());
        db
    }

    #[test]
    fn a_titles_detail_has_its_files_versions_extras_markers_and_cast() {
        let db = library();
        let admin = user(1, true);
        let o = item_json(&db, &admin, &db.items[&1], true);
        assert_eq!([&o["year"], &o["originallyAvailableAt"], &o["contentRating"], &o["studio"], &o["rating"], &o["userRating"], &o["favorite"], &o["watchlist"], &o["watchlistedAt"]],
            [&json!(1995), &json!("1995-12-15"), &json!("R"), &json!("Warner"), &json!(8.3f32), &json!(9.0), &json!(true), &json!(true), &json!(77)]);
        assert_eq!((&o["scores"], &o["loudness"], &o["editionTitle"]), (&json!({"imdb": "8.3"}), &json!(-23.5), &json!("Director's Cut")));
        assert_eq!(o["clearLogo"], json!("/library/metadata/1/logo?v=9"));
        assert!(o.get("squareThumb").is_none());
        assert_eq!((&o["credits"], &o["intro"]), (&json!([5_700_000]), &json!({"start": 1000, "end": 61_000})));
        assert_eq!(o["trackPick"], json!({"audio": "ger", "subtitle": "off"}));
        let media = o["Media"].as_array().unwrap();
        assert_eq!(media.iter().map(|m| (m["id"].as_u64().unwrap(), m["height"].as_u64().unwrap(), m["edition"].as_str().unwrap())).collect::<Vec<_>>(),
            [(1, 1080, "Director's Cut"), (2, 2160, "4K")], "its own file first, then the other versions");
        let m = &media[0];
        assert_eq!([&m["bitrate"], &m["videoCodec"], &m["audioCodec"], &m["audioChannels"], &m["file"]], [&json!(8000), &json!("h264"), &json!("ac3"), &json!(6), &json!("/m/Heat (1995) {edition-Director's Cut}.mkv")]);
        assert_eq!(m["Part"], json!([{"key": "/library/parts/1/file", "part": 0, "size": 10, "container": "mkv", "duration": 0}]));
        assert_eq!(m["subtitles"], json!([
            {"key": "/library/parts/1/subtitles/0", "language": "ger", "codec": "subrip", "title": "", "forced": true, "sdh": false, "embedded": true, "offsetMs": null},
            {"key": "/library/parts/1/subtitles/x0", "file": "Heat (1995) {edition-Director's Cut}.en.sdh.srt", "embedded": false, "language": "en", "forced": false, "sdh": true, "offsetMs": null}]));
        assert_eq!(o["Extras"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Trailer", "Featurette"], "the trailer first");
        assert!(o["extra"].get("trailers").is_none(), "online trailers are switched off");
        assert_eq!(o["extra"]["cast"].as_array().unwrap().iter().map(|c| c["count"].as_u64().unwrap()).collect::<Vec<_>>(), [2, 1], "counted once per movie, by name");
        // Someone else: no file path, no choices of their own; in a list neither streams nor extras.
        let other = item_json(&db, &user(2, false), &db.items[&1], true);
        assert!(other["Media"][0].get("file").is_none() && other.get("trackPick").is_none() && other.get("userRating").is_none());
        let brief = item_json(&db, &admin, &db.items[&1], false);
        assert!(brief["Media"][0].get("streams").is_none() && brief.get("Extras").is_none() && brief.get("credits").is_none());
        assert_eq!(item_json(&db, &admin, &db.items[&6], false)["missing"], json!(true));
    }

    #[test]
    fn a_shows_episodes_whose_files_are_gone_are_counted_apart_and_a_version_gone_is_none() {
        let mut db = library();
        db.items.insert(20, item(json!({"id": 20, "section_id": 1, "kind": "show", "title": "Alone", "sort_title": "Alone", "added_at": 1, "updated_at": 1})));
        db.items.insert(21, item(json!({"id": 21, "section_id": 1, "kind": "season", "title": "Season 1", "sort_title": "Season 1", "parent_id": 20, "index": 1, "added_at": 1, "updated_at": 1})));
        for n in 1..=3 {
            let extra = if n == 3 { json!({"missing_since": 5}) } else { json!({}) };
            db.items.insert(21 + n, item(json!({"id": 21 + n, "section_id": 1, "kind": "episode", "title": "E", "sort_title": "E", "parent_id": 21, "index": n, "added_at": 1, "updated_at": 1, "extra": extra})));
        }
        for n in [22, 23, 24] { db.view_mut(1, n).view_count = 1; }
        let u = user(1, true);
        for id in [20, 21] {
            let o = item_json(&db, &u, &db.items[&id], false);
            assert_eq!([&o["leafCount"], &o["viewedLeafCount"], &o["missingLeafCount"]], [&json!(2), &json!(2), &json!(1)]);
        }
        db.items.get_mut(&24).unwrap().extra.remove("missing_since");
        assert!(item_json(&db, &u, &db.items[&20], false).get("missingLeafCount").is_none());
        db.items.get_mut(&2).unwrap().extra.insert("missing_since".into(), json!(5));
        assert_eq!(item_json(&db, &u, &db.items[&1], true)["Media"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_library_counts_titles_videos_and_what_is_missing() {
        let db = library();
        let s: Section = serde_json::from_value(json!({"id": 1, "name": "Filme", "kind": "movie", "paths": ["/m", "/m4k"], "created_at": 3})).unwrap();
        let v = section_json(&db, &s);
        assert_eq!([&v["count"], &v["videoCount"], &v["trash"], &v["Location"]], [&json!(3), &json!(3), &json!(1), &json!([{"path": "/m"}, {"path": "/m4k"}])],
            "the 4K version and the extras are not titles of their own");
    }

    #[test]
    fn a_playlist_its_pictures_owner_and_kind() {
        let mut db = library();
        db.items.insert(7, item(json!({"id": 7, "section_id": 9, "kind": "track", "title": "Teardrop", "sort_title": "Teardrop", "added_at": 1, "updated_at": 1, "duration_ms": 330_000})));
        let pl = |id: u64, owner: u64, items: Vec<u64>| Playlist { id, owner_id: owner, title: "L".into(), summary: String::new(), kind: PlaylistKind::Manual, items, query: None,
            default_key: None, shared: false, pinned: false, created_at: 0, updated_at: 0 };
        let (songs, n, length) = playlist_json_with(&db, &user(2, false), &pl(1, 0, vec![]), vec![7]);
        let (movies, ..) = playlist_json_with(&db, &user(2, false), &pl(2, 2, vec![]), vec![1, 5, 1, 5, 6]);
        let (theirs, ..) = playlist_json_with(&db, &user(2, false), &pl(3, 1, vec![]), vec![]);
        assert_eq!((&songs["playlistType"], &songs["owner"], &songs["editable"], n, length), (&json!("audio"), &json!("server"), &json!(false), 1, 330_000));
        assert_eq!((&movies["playlistType"], &movies["owner"], &movies["editable"], &movies["kind"]), (&json!("video"), &json!("u2"), &json!(true), &json!("manual")));
        assert_eq!(movies["thumbs"].as_array().unwrap().len(), 2, "each picture once: {}", movies["thumbs"]);
        assert_eq!((&theirs["owner"], &theirs["thumb"], &theirs["playlistType"]), (&json!("u1"), &Value::Null, &json!("video")));
        assert!(visible_playlist(&pl(4, 0, vec![]), &user(2, false)) && !visible_playlist(&pl(4, 1, vec![]), &user(2, false)));
    }

    #[test]
    fn people_invites_and_what_a_request_names() {
        let mut db = library();
        let mut u = user(3, false);
        (u.allow_download, u.pin_hash, u.totp_secret) = (Some(false), "h".into(), "s".into());
        let j = user_json(&u);
        assert_eq!([&j["allow_download"], &j["allow_transcode"], &j["has_pin"], &j["two_factor"]], [&json!(false), &json!(true), &json!(true), &json!(true)]);
        let inv = |code: &str, expires: u64, used: Option<u64>| Invite { code: code.into(), email: String::new(), note: String::new(), created_by: 1, created_at: 0, expires_at: expires,
            allowed_sections: None, admin: false, used_by: used, used_at: Default::default() };
        db.users.push(u);
        let st: Vec<(Value, Value)> = [inv("a", u64::MAX, None), inv("b", 1, None), inv("c", u64::MAX, Some(3))].iter()
            .map(|i| { let v = invite_json(&db, i, "https://kino"); (v["status"].clone(), v["used_by"].clone()) }).collect();
        assert_eq!(st, [(json!("open"), Value::Null), (json!("expired"), Value::Null), (json!("used"), json!("u3"))]);
        assert_eq!(invite_json(&db, &inv("a", u64::MAX, None), "https://kino")["url"], json!("https://kino/#/invite/a"));
        let ctx = |params: &[(&str, &str)], body: Value| Ctx { method: "GET".into(), path: "/".into(), params: params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            body, user: None, host: String::new(), range: None, token: None, remote: None, remote_trusted: true, lan_extra: false, device: String::new() };
        assert_eq!(ids_from(&ctx(&[("ids", "4, 5,x"), ("uri", "server://x/library/metadata/7,8")], json!({"ids": [1, "2", "z"]}))), [1, 2, 4, 5, 7, 8]);
        assert_eq!(paths_from(&ctx(&[], json!({"paths": " /a ;/b\n\n"}))), ["/a", "/b"]);
        assert_eq!(paths_from(&ctx(&[], json!({"paths": ["/a", " ", "/c"]}))), ["/a", "/c"]);
        assert_eq!(paths_from(&ctx(&[("location", "/x"), ("path", "/y"), ("other", "/z")], Value::Null)), ["/x", "/y"]);
        let list = [1, 2, 3, 4, 5];
        assert_eq!(page(&ctx(&[("start", "1"), ("size", "2")], Value::Null), &list), (vec![2, 3], 1));
        assert_eq!(page(&ctx(&[("offset", "3")], Value::Null), &list), (vec![4, 5], 3));
    }
}
