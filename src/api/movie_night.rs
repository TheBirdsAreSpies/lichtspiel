//! Movie night: someone signed in starts it with a choice of movies (unwatched ones by default, a genre, a
//! library, at most so long); the others on the couch join on their phones with the link or QR code and a
//! name only — no account. Each swipes through the same movies, thumbs up or down; as soon as everyone
//! likes one, it is a match and the host plays it. With no match once all are through, the movies most
//! liked are shown. Kept in memory only: a night ends after six hours, or when the host ends it.
//! Guests see only the movies of the night (from what the host may see), their posters through the night's
//! own address, and nothing else of the server.

use crate::data::db::{random_hex, Db, Item, ItemKind, User};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const HOURS: u64 = 6;
const MAX_NIGHTS: usize = 20;
const MAX_PEOPLE: usize = 12;
const CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, Debug)]
pub struct Guest {
    pub key: String,
    pub name: String,
    pub votes: HashMap<u64, bool>,
}

#[derive(Clone, Debug)]
pub struct Night {
    pub code: String,
    pub host: u64,
    pub created: u64,
    pub films: Vec<u64>,
    pub people: Vec<Guest>,
    pub matched: Option<u64>,
}

static NIGHTS: Mutex<Vec<Night>> = Mutex::new(Vec::new());

fn switched_on(db: &Db) -> Result<(), Resp> {
    if db.settings.movie_night { Ok(()) } else { Err(fail(404, "Movie night is switched off in the settings")) }
}

/// The nights still running (older ones go).
fn nights() -> std::sync::MutexGuard<'static, Vec<Night>> {
    let mut n = NIGHTS.lock().unwrap_or_else(|e| e.into_inner());
    let t = crate::data::db::now();
    n.retain(|x| x.created + HOURS * 3600 > t);
    n
}

/// A small random number source, from the system's randomness.
struct Dice(u64);
impl Dice {
    fn new() -> Dice { Dice(u64::from_str_radix(&random_hex(8), 16).unwrap_or(0x9e37_79b9_7f4a_7c15) | 1) }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// The movies a night can offer the host: with a file, not hidden, theirs to see; by the choices in `body`.
fn pool(db: &Db, user: &User, body: &Value) -> Vec<u64> {
    let unwatched = body["unwatched"].as_bool().unwrap_or(true);
    let genre = body["genre"].as_str().unwrap_or("").trim().to_lowercase();
    let section = body["section"].as_u64().or_else(|| body["section"].as_str().and_then(|s| s.parse().ok()));
    let max_ms = body["max_minutes"].as_u64().filter(|m| *m > 0).map(|m| m * 60_000);
    db.items.values()
        .filter(|it: &&Item| it.kind == ItemKind::Movie && it.file.is_some() && !it.hidden() && db.can_see_item(user, it))
        .filter(|it| section.is_none_or(|s| it.section_id == s))
        .filter(|it| genre.is_empty() || it.genres.iter().any(|g| g.to_lowercase() == genre))
        .filter(|it| max_ms.is_none_or(|m| it.duration_ms > 0 && it.duration_ms <= m))
        .filter(|it| !unwatched || db.view(user.id, it.id).view_count == 0)
        .map(|it| it.id)
        .collect()
}

/// The night as one person sees it (`key`: their own; the host's comes with their sign-in).
fn night_json(db: &Db, n: &Night, key: Option<&str>, base: &str) -> Value {
    let me = key.and_then(|k| n.people.iter().find(|g| g.key == k));
    let film = |id: u64| db.items.get(&id).map(|it| json!({"id": id.to_string(), "title": it.title, "year": it.year,
        "summary": it.summary.chars().take(400).collect::<String>(), "duration": it.duration_ms, "genres": it.genres.iter().take(3).collect::<Vec<_>>(),
        "rating": it.rating, "contentRating": it.content_rating, "poster": format!("/api/night/{}/poster/{id}", n.code)}));
    let all_done = !n.people.is_empty() && n.people.iter().all(|g| g.votes.len() >= n.films.len());
    // Once everyone is through without a match: the most liked first.
    let top: Vec<Value> = if all_done && n.matched.is_none() {
        let mut likes: Vec<(u64, usize)> = n.films.iter().map(|f| (*f, n.people.iter().filter(|g| g.votes.get(f) == Some(&true)).count())).filter(|x| x.1 > 0).collect();
        likes.sort_by(|a, b| b.1.cmp(&a.1));
        likes.into_iter().take(3).filter_map(|(f, c)| film(f).map(|mut v| { v["likes"] = json!(c); v })).collect()
    } else { vec![] };
    let link = format!("{base}/#/night/{}", n.code);
    json!({"code": n.code, "link": link, "qr": crate::accounts::totp::qr_svg(&link),
        "host": db.user(n.host).map(|u| u.display_name()),
        "people": n.people.iter().map(|g| json!({"name": g.name, "voted": g.votes.len(), "done": g.votes.len() >= n.films.len()})).collect::<Vec<_>>(),
        "films": n.films.iter().filter_map(|f| film(*f)).collect::<Vec<_>>(),
        "matched": n.matched.and_then(film), "done": all_done, "top": top,
        "me": me.map(|g| json!({"name": g.name, "votes": g.votes.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>()}))})
}

/// The first movie everyone (at least two) likes.
fn find_match(n: &mut Night) {
    if n.matched.is_some() || n.people.len() < 2 { return; }
    n.matched = n.films.iter().copied().find(|f| n.people.iter().all(|g| g.votes.get(f) == Some(&true)));
}

fn new_code(taken: &[Night]) -> String {
    let mut d = Dice::new();
    loop {
        let c: String = (0..6).map(|_| CODE_CHARS[(d.next() % CODE_CHARS.len() as u64) as usize] as char).collect();
        if !taken.iter().any(|n| n.code == c) { return c; }
    }
}

/// POST /api/night {count, unwatched, genre, section, max_minutes}: a new night with up to `count` movies
/// (20) in a random order; the host takes part with their name.
pub fn create(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let body = &ctx.body;
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let mut films = pool(&db, user, body);
    if films.len() < 2 { return fail(400, "There are not enough movies for these choices"); }
    let count = body["count"].as_u64().unwrap_or(20).clamp(2, 40) as usize;
    let mut d = Dice::new();
    for i in (1..films.len()).rev() { films.swap(i, (d.next() % (i as u64 + 1)) as usize); }
    films.truncate(count);
    let base = crate::server::base_url(&db, ctx);
    let mut all = nights();
    if all.len() >= MAX_NIGHTS { all.remove(0); }
    // A host's older night ends with the new one.
    all.retain(|n| n.host != user.id);
    let key = random_hex(16);
    let n = Night { code: new_code(&all), host: user.id, created: crate::data::db::now(), films,
        people: vec![Guest { key: key.clone(), name: user.display_name(), votes: HashMap::new() }], matched: None };
    let mut v = night_json(&db, &n, Some(&key), &base);
    all.push(n);
    v["key"] = json!(key);
    ok(v)
}

/// GET /api/night/{code}?key=: how the night stands (for a guest with their key, no sign-in).
pub fn get(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let all = nights();
    let Some(n) = all.iter().find(|n| n.code.eq_ignore_ascii_case(code)) else { return fail(404, "This movie night is over") };
    ok(night_json(&db, n, ctx.param("key"), &crate::server::base_url(&db, ctx)))
}

/// POST /api/night/{code}/join {name}: takes part (no sign-in) → {key, night}.
pub fn join(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let name: String = ctx.body["name"].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(30).collect();
    if name.is_empty() { return fail(400, "A name is needed"); }
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let mut all = nights();
    let Some(n) = all.iter_mut().find(|n| n.code.eq_ignore_ascii_case(code)) else { return fail(404, "This movie night is over") };
    if n.people.len() >= MAX_PEOPLE { return fail(409, "This movie night is full"); }
    // The same name twice: "Anna 2".
    let mut shown = name.clone();
    for i in 2.. {
        if !n.people.iter().any(|g| g.name == shown) { break; }
        shown = format!("{name} {i}");
    }
    let key = random_hex(16);
    n.people.push(Guest { key: key.clone(), name: shown, votes: HashMap::new() });
    let mut v = night_json(&db, n, Some(&key), &crate::server::base_url(&db, ctx));
    v["key"] = json!(key);
    ok(v)
}

/// POST /api/night/{code}/vote {key, id, like}: a thumb up or down for one movie.
pub fn vote(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let b = &ctx.body;
    let Some(key) = b["key"].as_str() else { return fail(400, "key is needed") };
    let Some(id) = b["id"].as_u64().or_else(|| b["id"].as_str().and_then(|s| s.parse().ok())) else { return fail(400, "id is needed") };
    let like = b["like"].as_bool().unwrap_or(false);
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let mut all = nights();
    let Some(n) = all.iter_mut().find(|n| n.code.eq_ignore_ascii_case(code)) else { return fail(404, "This movie night is over") };
    if !n.films.contains(&id) { return fail(404, "Not found"); }
    let Some(g) = n.people.iter_mut().find(|g| g.key == key) else { return fail(403, "Join the movie night first") };
    g.votes.insert(id, like);
    find_match(n);
    ok(night_json(&db, n, Some(key), &crate::server::base_url(&db, ctx)))
}

/// DELETE /api/night/{code}: the host (or an admin) ends it.
pub fn end(user: &User, code: &str) -> Resp {
    let mut all = nights();
    let before = all.len();
    all.retain(|n| !(n.code.eq_ignore_ascii_case(code) && (n.host == user.id || user.admin)));
    if all.len() == before { return fail(404, "Not found"); }
    ok(json!({"ok": true}))
}

/// The movie a poster address of a night names, with the host who may see it (None: not one of the night's).
pub fn poster_of(code: &str, id: u64) -> Option<u64> {
    nights().iter().find(|n| n.code.eq_ignore_ascii_case(code) && n.films.contains(&id)).map(|n| n.host)
}

#[cfg(test)]
pub fn forget_all() { NIGHTS.lock().unwrap().clear(); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_needs_everyone_and_at_least_two() {
        let g = |name: &str, likes: &[(u64, bool)]| Guest { key: name.into(), name: name.into(), votes: likes.iter().copied().collect() };
        let mut n = Night { code: "X".into(), host: 1, created: 0, films: vec![1, 2, 3], people: vec![g("a", &[(1, true), (2, true)])], matched: None };
        find_match(&mut n);
        assert_eq!(n.matched, None, "one alone is no match");
        n.people.push(g("b", &[(1, false), (2, true)]));
        n.people.push(g("c", &[(2, false)]));
        find_match(&mut n);
        assert_eq!(n.matched, None);
        n.people[2].votes.insert(2, true);
        find_match(&mut n);
        assert_eq!(n.matched, Some(2));
        let taken = vec![n];
        let c = new_code(&taken);
        assert!(c.len() == 6 && c.bytes().all(|b| CODE_CHARS.contains(&b)));
    }
}
