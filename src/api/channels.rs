//! Own channels: a programme that runs on its own, put together by an admin from a show (its episodes), a
//! collection or a genre (their movies and the episodes of their shows), in order or shuffled. It is counted
//! from when the channel began, like television: whoever switches on joins what is on at that moment, at its
//! place, and the next title follows on its own. Each person gets the programme of what they may see (age
//! limits, libraries). Watching on a channel counts for the statistics and screen time, but leaves no resume
//! point and does not mark anything watched (timeline with `channel=1`).

use crate::data::db::{Channel, Db, Item, ItemKind, User};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// How far ahead the programme guide goes at most (hours), and how many titles it lists at most.
const GUIDE_HOURS_MAX: u64 = 48;
const GUIDE_MAX: usize = 300;

fn switched_on(db: &Db) -> Result<(), Resp> {
    if db.settings.channels { Ok(()) } else { Err(fail(404, "Channels are switched off in the settings")) }
}

type Kids<'a> = HashMap<u64, Vec<&'a Item>>;

/// A title that can be on: it has a file and a length, is not an extra or another version, and the person may see it.
fn playable(db: &Db, user: &User, it: &Item) -> bool {
    it.file.is_some() && it.duration_ms > 0 && !it.hidden() && db.can_see_item(user, it)
}

/// A show's episodes in order, without the specials (season 0).
fn episodes<'a>(db: &Db, user: &User, kids: &Kids<'a>, show: &Item) -> Vec<&'a Item> {
    if !db.can_see_item(user, show) { return vec![]; }
    let mut out = vec![];
    for season in kids.get(&show.id).into_iter().flatten().filter(|s| s.kind == ItemKind::Season && s.index != Some(0)) {
        out.extend(kids.get(&season.id).into_iter().flatten().filter(|e| e.kind == ItemKind::Episode && playable(db, user, e)).copied());
    }
    out
}

/// Whether a movie or show belongs to a collection or a genre (`name` as written, case aside).
fn belongs(it: &Item, source: &str, name: &str) -> bool {
    let same = |s: &str| s.trim().eq_ignore_ascii_case(name.trim());
    match source {
        "genre" => it.genres.iter().any(|g| same(g)),
        "collection" => it.extra.get("collections").and_then(|c| c.as_array()).is_some_and(|a| a.iter().any(|c| c.as_str().is_some_and(same))),
        _ => false,
    }
}

/// What a channel shows for this person, in its order (before shuffling).
fn lineup<'a>(db: &'a Db, user: &User, kids: &Kids<'a>, ch: &Channel) -> Vec<&'a Item> {
    match ch.source.as_str() {
        "show" => ch.value.parse::<u64>().ok().and_then(|id| db.items.get(&id)).filter(|s| s.kind == ItemKind::Show)
            .map(|s| episodes(db, user, kids, s)).unwrap_or_default(),
        "collection" | "genre" => {
            let mut found: Vec<&Item> = db.items.values()
                .filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Video | ItemKind::Show) && !i.hidden())
                .filter(|i| ch.section.is_none_or(|s| i.section_id == s) && belongs(i, &ch.source, &ch.value))
                .collect();
            found.sort_by(|a, b| (a.year, &a.sort_title).cmp(&(b.year, &b.sort_title)));
            let mut out = vec![];
            for i in found {
                if i.kind == ItemKind::Show { out.extend(episodes(db, user, kids, i)); } else if playable(db, user, i) { out.push(i); }
            }
            out
        }
        _ => vec![],
    }
}

/// The order for one time round: as it is, or shuffled the same way for everyone (by the channel and the round).
fn order<'a>(list: &[&'a Item], ch: &Channel, round: u64) -> Vec<&'a Item> {
    let mut v = list.to_vec();
    if ch.shuffle && v.len() > 1 {
        let mut seed = ch.id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ round.wrapping_add(1).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mut next = || { seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15); let mut z = seed; z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); z ^ (z >> 31) };
        for i in (1..v.len()).rev() { let j = (next() % (i as u64 + 1)) as usize; v.swap(i, j); }
    }
    v
}

/// One title in the programme: from `start` to `end` (ms since 1970).
pub struct Slot<'a> {
    pub item: &'a Item,
    pub start: u64,
    pub end: u64,
}

/// In a break after a movie the first one is what comes then (its start is still ahead).
/// The programme from what is on at `at_ms` until `until_ms` (at least the title on now and the next, at most GUIDE_MAX).
pub fn programme<'a>(db: &'a Db, user: &User, kids: &Kids<'a>, ch: &Channel, at_ms: u64, until_ms: u64) -> Vec<Slot<'a>> {
    let list = lineup(db, user, kids, ch);
    // (The break after a movie belongs to the programme, so everyone comes back to the same beginning.)
    let pause = |i: &Item| if matches!(i.kind, ItemKind::Movie | ItemKind::Video) { ch.pause * 60_000 } else { 0 };
    let total: u64 = list.iter().map(|i| i.duration_ms + pause(i)).sum();
    if list.is_empty() || total == 0 { return vec![]; }
    let begin = ch.started_at * 1000;
    let elapsed = at_ms.saturating_sub(begin);
    let (mut round, mut start) = (elapsed / total, begin + elapsed / total * total);
    let mut out = vec![];
    loop {
        for it in order(&list, ch, round) {
            let end = start + it.duration_ms;
            if end > at_ms { out.push(Slot { item: it, start, end }); }
            if (end >= until_ms && out.len() >= 2) || out.len() >= GUIDE_MAX { return out; }
            start = end + pause(it);
        }
        round += 1;
    }
}

fn slot_json(db: &Db, user: &User, ix: &Index, s: &Slot, now_ms: u64) -> Value {
    // (With the index: without one each title looks through the whole library for its versions, hundreds of times for a
    // guide. Its files and its cast are left out: the player asks for the title itself.)
    let mut item = item_json_ix(db, user, s.item, false, Some(ix));
    if let Some(o) = item.as_object_mut() { o.remove("Media"); o.remove("extra"); }
    json!({"start": s.start, "end": s.end, "offset": now_ms.saturating_sub(s.start), "item": item})
}

/// What a channel shows, as its editor gives it: "Show: Friends", "Collection: Star Wars", "Genre: Comedy".
fn source_label(db: &Db, ch: &Channel) -> String {
    match ch.source.as_str() {
        "show" => ch.value.parse::<u64>().ok().and_then(|id| db.items.get(&id)).map(|s| s.title.clone()).unwrap_or_else(|| ch.value.clone()),
        _ => ch.value.clone(),
    }
}

/// A channel with what is on now and next (and the guide until `until_ms`, when asked).
fn channel_json(db: &Db, user: &User, kids: &Kids, ix: &Index, ch: &Channel, now_ms: u64, guide_until: Option<u64>) -> Value {
    let prog = programme(db, user, kids, ch, now_ms, guide_until.unwrap_or(now_ms + 1));
    let mut v = json!({"id": ch.id, "name": ch.name, "source": ch.source, "value": ch.value, "section": ch.section, "shuffle": ch.shuffle, "pause": ch.pause,
        "label": source_label(db, ch), "now": prog.first().map(|s| slot_json(db, user, ix, s, now_ms)), "next": prog.get(1).map(|s| slot_json(db, user, ix, s, now_ms))});
    if guide_until.is_some() { v["guide"] = prog.iter().map(|s| slot_json(db, user, ix, s, now_ms)).collect(); }
    v
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// GET /api/channels?hours=: every channel with what is on now and next (one this person sees nothing on is left out),
/// with `hours` also each one's guide, for the overview of all of them.
pub fn list(app: &Arc<App>, user: &User, hours: Option<u64>) -> Resp {
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let (kids, ix) = (db.children_of_all(), Index::build(&db));
    let now = now_ms();
    let until = hours.map(|h| now + h.clamp(1, GUIDE_HOURS_MAX) * 3_600_000);
    let channels: Vec<Value> = db.channels.iter().map(|c| channel_json(&db, user, &kids, &ix, c, now, until))
        .filter(|c| user.admin || !c["now"].is_null()).collect();
    ok(json!({"channels": channels, "now": now, "can_edit": user.admin}))
}

/// GET /api/channels/{id}?hours=: the channel, what is on now (with how far it is: `offset`) and the guide.
pub fn one(app: &Arc<App>, user: &User, id: u64, hours: u64) -> Resp {
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let Some(ch) = db.channels.iter().find(|c| c.id == id) else { return fail(404, "Not found") };
    let (kids, ix) = (db.children_of_all(), Index::build(&db));
    let now = now_ms();
    let v = channel_json(&db, user, &kids, &ix, ch, now, Some(now + hours.clamp(1, GUIDE_HOURS_MAX) * 3_600_000));
    if v["now"].is_null() && !user.admin { return fail(404, "Not found"); }
    ok(json!({"channel": v, "now": now}))
}

/// GET /api/channels/sources?section=: what a channel can be made of: the shows, the collections and the genres.
pub fn sources(app: &Arc<App>, user: &User, section: Option<u64>) -> Resp {
    if !user.admin { return fail(403, "Only an admin can do this"); }
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let (mut shows, mut collections, mut genres) = (vec![], std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for i in db.items.values().filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Video | ItemKind::Show) && !i.hidden() && section.is_none_or(|s| i.section_id == s)) {
        if i.kind == ItemKind::Show { shows.push((i.sort_title.to_lowercase(), json!({"id": i.id, "title": i.title, "year": i.year, "section": i.section_id}))); }
        for c in i.extra.get("collections").and_then(|c| c.as_array()).into_iter().flatten().filter_map(|c| c.as_str()) { collections.insert(c.to_string()); }
        for g in &i.genres { genres.insert(g.clone()); }
    }
    shows.sort_by(|a, b| a.0.cmp(&b.0));
    ok(json!({"shows": shows.into_iter().map(|s| s.1).collect::<Vec<_>>(), "collections": collections, "genres": genres}))
}

/// GET /api/channels/suggestions (admin): channels to make with one click, from what the library has most of:
/// the biggest genres (shuffled), the collections of three movies or more (in order) and the shows with the
/// most episodes (shuffled, like reruns). One that is there already is left out.
pub fn suggestions(app: &Arc<App>, user: &User) -> Resp {
    if !user.admin { return fail(403, "Only an admin can do this"); }
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let kids = db.children_of_all();
    let have = |source: &str, value: &str| db.channels.iter().any(|c| c.source == source && c.value.eq_ignore_ascii_case(value));
    // name (as first written) and how many titles, per lower-case name
    let (mut genres, mut collections): (HashMap<String, (String, usize)>, HashMap<String, (String, usize)>) = (HashMap::new(), HashMap::new());
    let mut shows: Vec<(String, u64, usize)> = vec![];
    for i in db.items.values().filter(|i| !i.hidden()) {
        match i.kind {
            ItemKind::Movie | ItemKind::Video if playable(&db, user, i) => {
                for g in &i.genres { genres.entry(g.to_lowercase()).or_insert((g.clone(), 0)).1 += 1; }
                for c in i.extra.get("collections").and_then(|c| c.as_array()).into_iter().flatten().filter_map(|c| c.as_str()) {
                    collections.entry(c.to_lowercase()).or_insert((c.to_string(), 0)).1 += 1;
                }
            }
            ItemKind::Show => {
                let n = episodes(&db, user, &kids, i).len();
                if n >= 20 { shows.push((i.title.clone(), i.id, n)); }
            }
            _ => {}
        }
    }
    let top = |m: HashMap<String, (String, usize)>, least: usize, most: usize| {
        let mut v: Vec<(String, usize)> = m.into_values().filter(|(_, n)| *n >= least).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(most);
        v
    };
    let mut out = vec![];
    for (g, n) in top(genres, 8, 6) {
        if !have("genre", &g) { out.push(json!({"name": g, "source": "genre", "value": g, "shuffle": true, "count": n})); }
    }
    for (c, n) in top(collections, 3, 6) {
        if !have("collection", &c) { out.push(json!({"name": c, "source": "collection", "value": c, "shuffle": false, "count": n})); }
    }
    shows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    for (title, id, n) in shows.into_iter().take(4) {
        if !have("show", &id.to_string()) { out.push(json!({"name": title, "source": "show", "value": id.to_string(), "shuffle": true, "count": n})); }
    }
    ok(json!({"suggestions": out}))
}

/// The fields of a channel from a request (all of them for a new one, those given for a change).
fn read(db: &Db, user: &User, body: &Value, mut ch: Channel) -> Result<Channel, Resp> {
    if let Some(n) = body.get("name").and_then(|v| v.as_str()) { ch.name = n.trim().to_string(); }
    if let Some(s) = body.get("source").and_then(|v| v.as_str()) { ch.source = s.to_string(); }
    if let Some(v) = body.get("value") { ch.value = v.as_str().map(|s| s.trim().to_string()).or_else(|| v.as_u64().map(|n| n.to_string())).unwrap_or_default(); }
    if let Some(s) = body.get("section") { ch.section = s.as_u64(); }
    if let Some(s) = body.get("shuffle").and_then(|v| v.as_bool()) { ch.shuffle = s; }
    if let Some(p) = body.get("pause").and_then(|v| v.as_u64()) { ch.pause = p.min(30); }
    if ch.name.is_empty() { return Err(fail(400, "Give the channel a name")); }
    if !matches!(ch.source.as_str(), "show" | "collection" | "genre") { return Err(fail(400, "A channel shows a show, a collection or a genre")); }
    if ch.source == "show" { ch.section = None; }
    let kids = db.children_of_all();
    if lineup(db, user, &kids, &ch).is_empty() { return Err(fail(400, "There is nothing to show for this")); }
    Ok(ch)
}

/// POST /api/channels (admin): a new channel; its programme begins now.
pub fn create(app: &Arc<App>, user: &User, body: &Value) -> Resp {
    if !user.admin { return fail(403, "Only an admin can do this"); }
    let mut db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let id = db.channels.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    let blank = Channel { id, name: String::new(), source: String::new(), value: String::new(), section: None, shuffle: false, pause: 0, started_at: crate::data::db::now() };
    let ch = match read(&db, user, body, blank) { Ok(c) => c, Err(r) => return r };
    let kids = db.children_of_all();
    let v = channel_json(&db, user, &kids, &Index::build(&db), &ch, now_ms(), None);
    drop(kids);
    db.channels.push(ch);
    drop(db);
    app.save();
    ok(v)
}

/// PATCH /api/channels/{id} (admin): another name, source or order; the programme goes on from where it is.
pub fn change(app: &Arc<App>, user: &User, id: u64, body: &Value) -> Resp {
    if !user.admin { return fail(403, "Only an admin can do this"); }
    let mut db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let Some(at) = db.channels.iter().position(|c| c.id == id) else { return fail(404, "Not found") };
    let ch = match read(&db, user, body, db.channels[at].clone()) { Ok(c) => c, Err(r) => return r };
    let kids = db.children_of_all();
    let v = channel_json(&db, user, &kids, &Index::build(&db), &ch, now_ms(), None);
    drop(kids);
    db.channels[at] = ch;
    drop(db);
    app.save();
    ok(v)
}

/// DELETE /api/channels/{id} (admin).
pub fn remove(app: &Arc<App>, user: &User, id: u64) -> Resp {
    if !user.admin { return fail(403, "Only an admin can do this"); }
    let mut db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let before = db.channels.len();
    db.channels.retain(|c| c.id != id);
    if db.channels.len() == before { return fail(404, "Not found"); }
    drop(db);
    app.save();
    ok(json!({"ok": true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::db::{MediaFile, Settings};

    fn item(id: u64, kind: ItemKind, parent: Option<u64>, title: &str, index: Option<u32>, minutes: u64) -> Item {
        let mut it: Item = serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "parent_id": parent, "title": title, "sort_title": title.to_lowercase(),
            "index": index, "added_at": 0, "updated_at": 0, "duration_ms": minutes * 60_000})).unwrap();
        if minutes > 0 { it.file = Some(MediaFile { path: format!("/m/{id}.mkv"), ..Default::default() }); }
        it
    }
    fn db() -> (Db, User) {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 99, "settings": Settings::default(),
            "sections": [], "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        let mut put = |i: Item| { db.items.insert(i.id, i); };
        put(item(1, ItemKind::Show, None, "Kitchen", None, 0));
        put(item(2, ItemKind::Season, Some(1), "Season 1", Some(1), 0));
        put(item(3, ItemKind::Season, Some(1), "Specials", Some(0), 0));
        put(item(4, ItemKind::Episode, Some(2), "Pilot", Some(1), 20));
        put(item(5, ItemKind::Episode, Some(2), "Soup", Some(2), 30));
        put(item(6, ItemKind::Episode, Some(3), "Behind it", Some(1), 10));
        let mut m = item(7, ItemKind::Movie, None, "Bravo", None, 90);
        m.year = Some(2001);
        m.genres = vec!["Comedy".into()];
        put(m);
        let mut m = item(8, ItemKind::Movie, None, "Alpha", None, 100);
        m.year = Some(1999);
        m.genres = vec!["comedy".into()];
        put(m);
        let user: User = serde_json::from_value(json!({"id": 2, "username": "kid", "password_hash": "x", "salt": "x", "admin": false, "created_at": 0})).unwrap();
        (db, user)
    }
    fn channel(source: &str, value: &str, shuffle: bool) -> Channel {
        Channel { id: 1, name: "Eins".into(), source: source.into(), value: value.into(), section: None, shuffle, pause: 0, started_at: 1_000 }
    }
    fn titles(p: &[Slot]) -> Vec<String> { p.iter().map(|s| s.item.title.clone()).collect() }

    #[test]
    fn a_show_runs_its_episodes_in_order_without_specials_and_starts_over() {
        let (db, user) = db();
        let kids = db.children_of_all();
        let ch = channel("show", "1", false);
        // 25 minutes in: the second episode, 5 minutes into it.
        let at = 1_000_000 + 25 * 60_000;
        let p = programme(&db, &user, &kids, &ch, at, at + 60 * 60_000);
        assert_eq!(titles(&p), ["Soup", "Pilot", "Soup"]);
        assert_eq!((p[0].start, p[0].end), (1_000_000 + 20 * 60_000, 1_000_000 + 50 * 60_000));
        assert_eq!(at - p[0].start, 5 * 60_000);
        // Before it began: the first one, and the next.
        assert_eq!(titles(&programme(&db, &user, &kids, &ch, 0, 1)), ["Pilot", "Soup"]);
    }

    #[test]
    fn a_break_after_each_movie_stands_in_the_programme() {
        let (db, user) = db();
        let kids = db.children_of_all();
        let mut ch = channel("genre", "Comedy", false);
        ch.pause = 5;
        let (begin, min) = (1_000_000, 60_000);
        let p = programme(&db, &user, &kids, &ch, begin, begin + 4 * 3_600_000);
        assert_eq!(p.iter().map(|s| ((s.start - begin) / min, (s.end - begin) / min)).collect::<Vec<_>>(), [(0, 100), (105, 195), (200, 300)]);
        // In the break: the title that comes then, its start still ahead.
        let p = programme(&db, &user, &kids, &ch, begin + 102 * min, begin + 103 * min);
        assert_eq!((p[0].item.title.as_str(), (p[0].start - begin) / min), ("Bravo", 105));
        // Not after a show's episodes.
        let mut ch = channel("show", "1", false);
        ch.pause = 5;
        let p = programme(&db, &user, &kids, &ch, begin, begin + 1);
        assert_eq!(p[0].end, p[1].start);
    }

    #[test]
    fn a_genre_has_its_movies_by_year_and_shuffled_the_same_for_everyone() {
        let (db, user) = db();
        let kids = db.children_of_all();
        let ch = channel("genre", "Comedy", false);
        assert_eq!(titles(&programme(&db, &user, &kids, &ch, 1_000_000, 1_000_000 + 4 * 3_600_000)), ["Alpha", "Bravo", "Alpha"]);
        // Shuffled: each round in its own order, the same one each time it is asked.
        let ch = channel("genre", "Comedy", true);
        let list = lineup(&db, &user, &kids, &ch);
        let firsts: Vec<String> = (0..16).map(|r| order(&list, &ch, r)[0].title.clone()).collect();
        assert!(firsts.contains(&"Alpha".to_string()) && firsts.contains(&"Bravo".to_string()), "{firsts:?}");
        assert_eq!(titles(&programme(&db, &user, &kids, &ch, 5_000_000_000, 5_000_000_001)), titles(&programme(&db, &user, &kids, &ch, 5_000_000_000, 5_000_000_001)));
        // Nothing to show: an empty programme.
        assert!(programme(&db, &user, &kids, &channel("genre", "Horror", false), 0, 1).is_empty());
    }

    #[test]
    fn what_a_person_may_not_see_is_not_on_for_them() {
        let (mut db, mut user) = db();
        db.items.get_mut(&8).unwrap().content_rating = "18".into();
        user.max_age = Some(12);
        let kids = db.children_of_all();
        assert_eq!(titles(&programme(&db, &user, &kids, &channel("genre", "Comedy", false), 1_000_000, 1_000_000 + 4 * 3_600_000)), ["Bravo", "Bravo", "Bravo"]);
    }
}
