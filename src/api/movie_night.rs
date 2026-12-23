//! Movie night: someone signed in starts it with a choice of movies, shows or both (unwatched ones by default, a
//! genre, a library, at most so long); the others on the couch join on their phones with the link or QR code and a
//! name only — no account. Each swipes through the same movies, thumbs up or down; as soon as everyone
//! likes one, it is a match and the host plays it. With no match once all are through, the movies most
//! liked are shown. Who closed the page does not hold up the others: after a minute and a half without a sign of
//! them they are away and not waited for, until they are back. Kept in memory only: a night ends after six hours,
//! when nobody has been there for a quarter of an hour, or when the host ends it.
//! Guests see only the movies of the night (from what the host may see), their posters through the night's
//! own address, and nothing else of the server.

use crate::data::db::{random_hex, Db, Item, ItemKind, User};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const HOURS: u64 = 6;
/// Seconds without a sign of someone until they count as away. (An open page asks every few seconds; browsers slow
/// that down to once a minute for a page in the background.)
const AWAY: u64 = 90;
/// Seconds until a night nobody is at any more ends.
const EMPTY: u64 = 15 * 60;
const MAX_NIGHTS: usize = 20;
const MAX_PEOPLE: usize = 12;
const CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, Debug)]
pub struct Guest {
    pub key: String,
    pub name: String,
    pub votes: HashMap<u64, bool>,
    /// When their page last asked (unix seconds).
    pub seen: u64,
}

impl Guest {
    fn here(&self) -> bool { self.seen + AWAY > crate::data::db::now() }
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
    n.retain(|x| x.created + HOURS * 3600 > t && (x.matched.is_some() || x.people.iter().any(|g| g.seen + EMPTY > t)));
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

/// What a night is chosen from: `kind` "movie" (the default), "show" or "both".
fn kinds(body: &Value) -> (bool, bool) {
    match body["kind"].as_str().unwrap_or("movie") {
        "show" => (false, true),
        "both" => (true, true),
        _ => (true, false),
    }
}

/// Per show: how many episodes with a file it has, how many of them this person has seen, and their
/// average length (a show has none of its own). One pass through the library.
fn shows(db: &Db, user: &User) -> HashMap<u64, (usize, usize, u64)> {
    let mut m: HashMap<u64, (usize, usize, u64)> = HashMap::new();
    for e in db.items.values().filter(|e| e.kind == ItemKind::Episode && e.file.is_some()) {
        let Some(season) = e.parent_id.and_then(|p| db.items.get(&p)) else { continue };
        let show = if season.kind == ItemKind::Show { season.id } else { match season.parent_id { Some(s) => s, None => continue } };
        let x = m.entry(show).or_default();
        x.0 += 1;
        if db.view(user.id, e.id).view_count > 0 { x.1 += 1; }
        x.2 += e.duration_ms;
    }
    for x in m.values_mut() { x.2 /= x.0.max(1) as u64; }
    m
}

/// The movies and shows a night can offer the host: not hidden, theirs to see, a movie with a file or a show
/// with episodes; by the choices in `body` (for a show, "unwatched" is one not started yet, and its length
/// that of an episode). `max_age` is for who else is on the couch, on top of the host's own age limit: only
/// titles rated for that age, none without a rating. `year_from`/`year_to`: released in these years (a show:
/// begun), none without a year. Without `genre`/`max_minutes` given, all of them.
fn candidates<'a>(db: &'a Db, user: &User, body: &Value, eps: &HashMap<u64, (usize, usize, u64)>) -> Vec<&'a Item> {
    let (movies, series) = kinds(body);
    let unwatched = body["unwatched"].as_bool().unwrap_or(true);
    let max_age = body["max_age"].as_u64().or_else(|| body["max_age"].as_str().and_then(|s| s.parse().ok()));
    let year = |k: &str| body[k].as_u64().or_else(|| body[k].as_str().and_then(|s| s.parse().ok()));
    let (from, to) = (year("year_from"), year("year_to"));
    let section = body["section"].as_u64().or_else(|| body["section"].as_str().and_then(|s| s.parse().ok()));
    db.items.values()
        .filter(|it: &&Item| match it.kind {
            ItemKind::Movie => movies && it.file.is_some(),
            ItemKind::Show => series && eps.contains_key(&it.id),
            _ => false,
        })
        .filter(|it| !it.hidden() && db.can_see_item(user, it))
        .filter(|it| section.is_none_or(|s| it.section_id == s))
        .filter(|it| (from.is_none() && to.is_none()) || it.year.is_some_and(|y| from.is_none_or(|f| u64::from(y) >= f) && to.is_none_or(|t| u64::from(y) <= t)))
        .filter(|it| max_age.is_none_or(|m| crate::data::db::rating_age(&it.content_rating).is_some_and(|a| u64::from(a) <= m)))
        .filter(|it| !unwatched || match it.kind {
            ItemKind::Show => eps.get(&it.id).is_none_or(|x| x.1 == 0),
            _ => db.view(user.id, it.id).view_count == 0,
        })
        .collect()
}

/// A movie's length, or a show's per episode.
fn length(it: &Item, eps: &HashMap<u64, (usize, usize, u64)>) -> u64 {
    if it.kind == ItemKind::Show { eps.get(&it.id).map_or(it.duration_ms, |x| x.2) } else { it.duration_ms }
}

fn pool(db: &Db, user: &User, body: &Value) -> Vec<u64> {
    let eps = shows(db, user);
    let genre = body["genre"].as_str().unwrap_or("").trim().to_lowercase();
    let max_ms = body["max_minutes"].as_u64().filter(|m| *m > 0).map(|m| m * 60_000);
    candidates(db, user, body, &eps).into_iter()
        .filter(|it| genre.is_empty() || it.genres.iter().any(|g| g.to_lowercase() == genre))
        .filter(|it| max_ms.is_none_or(|m| { let l = length(it, &eps); l > 0 && l <= m }))
        .map(|it| it.id)
        .collect()
}

/// GET /api/night?kind=&unwatched=&section=&max_age=&year_from=&year_to=: what the choices of a new night can be: the genres there are,
/// with how many titles each (the most first), and how many titles there are in all.
pub fn choices(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let body = json!({"kind": ctx.param("kind").unwrap_or("movie"), "unwatched": ctx.param("unwatched").is_none_or(|v| v != "0" && v != "false"),
        "section": ctx.param("section").unwrap_or(""), "max_age": ctx.param("max_age").unwrap_or(""),
        "year_from": ctx.param("year_from").unwrap_or(""), "year_to": ctx.param("year_to").unwrap_or("")});
    let eps = shows(&db, user);
    let all = candidates(&db, user, &body, &eps);
    let mut genres: HashMap<String, usize> = HashMap::new();
    for it in &all { for g in &it.genres { *genres.entry(g.clone()).or_default() += 1; } }
    let mut genres: Vec<(String, usize)> = genres.into_iter().collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    ok(json!({"count": all.len(), "genres": genres.into_iter().map(|(g, n)| json!({"name": g, "count": n})).collect::<Vec<_>>()}))
}

/// Up to three names of a list a title has ("directors", "creators").
fn names(it: &Item, field: &str) -> Vec<String> {
    it.extra.get(field).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|n| n.as_str()).take(3).map(String::from).collect()
}

/// The first ten of a title's cast with their roles (names only: no photos for guests).
fn cast(it: &Item) -> Vec<Value> {
    it.extra.get("cast").and_then(|v| v.as_array()).into_iter().flatten().filter(|c| c["name"].is_string()).take(10)
        .map(|c| json!({"name": c["name"], "role": c["role"].as_str().unwrap_or("")})).collect()
}

/// The night as one person sees it (`key`: their own; the host's comes with their sign-in).
fn night_json(db: &Db, n: &Night, key: Option<&str>, base: &str) -> Value {
    let me = key.and_then(|k| n.people.iter().find(|g| g.key == k));
    let eps = if n.films.iter().any(|f| db.items.get(f).is_some_and(|it| it.kind == ItemKind::Show)) { db.user(n.host).map(|u| shows(db, u)).unwrap_or_default() } else { HashMap::new() };
    let film = |id: u64| db.items.get(&id).map(|it| json!({"id": id.to_string(), "title": it.title, "year": it.year,
        "type": if it.kind == ItemKind::Show { "show" } else { "movie" }, "episodes": eps.get(&id).map(|x| x.0),
        "summary": it.summary.chars().take(2000).collect::<String>(), "tagline": it.tagline,
        "directors": names(it, if it.kind == ItemKind::Show { "creators" } else { "directors" }), "cast": cast(it), "duration": length(it, &eps), "genres": it.genres.iter().take(3).collect::<Vec<_>>(),
        "rating": it.rating, "contentRating": it.content_rating, "poster": format!("/api/night/{}/poster/{id}", n.code)}));
    let all_done = n.people.iter().any(Guest::here) && n.people.iter().filter(|g| g.here()).all(|g| g.votes.len() >= n.films.len());
    // Once everyone is through without a match: the most liked first.
    let top: Vec<Value> = if all_done && n.matched.is_none() {
        let mut likes: Vec<(u64, usize)> = n.films.iter().map(|f| (*f, n.people.iter().filter(|g| g.votes.get(f) == Some(&true)).count())).filter(|x| x.1 > 0).collect();
        likes.sort_by(|a, b| b.1.cmp(&a.1));
        likes.into_iter().take(3).filter_map(|(f, c)| film(f).map(|mut v| { v["likes"] = json!(c); v })).collect()
    } else { vec![] };
    let link = format!("{base}/#/night/{}", n.code);
    json!({"code": n.code, "link": link, "qr": crate::accounts::totp::qr_svg(&link),
        "host": db.user(n.host).map(|u| u.display_name()),
        "people": n.people.iter().map(|g| json!({"name": g.name, "voted": g.votes.len(), "done": g.votes.len() >= n.films.len(), "away": !g.here()})).collect::<Vec<_>>(),
        "films": n.films.iter().filter_map(|f| film(*f)).collect::<Vec<_>>(),
        "matched": n.matched.and_then(film), "done": all_done, "top": top,
        "me": me.map(|g| json!({"name": g.name, "votes": g.votes.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>()}))})
}

/// The first movie everyone who is there (at least two) likes.
fn find_match(n: &mut Night) {
    let here: Vec<&Guest> = n.people.iter().filter(|g| g.here()).collect();
    if n.matched.is_some() || here.len() < 2 { return; }
    n.matched = n.films.iter().copied().find(|f| here.iter().all(|g| g.votes.get(f) == Some(&true)));
}

fn new_code(taken: &[Night]) -> String {
    let mut d = Dice::new();
    loop {
        let c: String = (0..6).map(|_| CODE_CHARS[(d.next() % CODE_CHARS.len() as u64) as usize] as char).collect();
        if !taken.iter().any(|n| n.code == c) { return c; }
    }
}

/// POST /api/night {count, kind (movie, show, both), unwatched, genre, section, max_minutes, max_age, year_from, year_to}: a new night with up to `count` titles
/// (20) in a random order; the host takes part with their name.
pub fn create(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let body = &ctx.body;
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let mut films = pool(&db, user, body);
    if films.len() < 2 { return fail(400, "There are not enough titles for these choices"); }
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
        people: vec![Guest { key: key.clone(), name: user.display_name(), votes: HashMap::new(), seen: crate::data::db::now() }], matched: None };
    let mut v = night_json(&db, &n, Some(&key), &base);
    all.push(n);
    v["key"] = json!(key);
    ok(v)
}

/// GET /api/night/{code}?key=: how the night stands (for a guest with their key, no sign-in).
pub fn get(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let mut all = nights();
    let Some(n) = all.iter_mut().find(|n| n.code.eq_ignore_ascii_case(code)) else { return fail(404, "This movie night is over") };
    if let Some(g) = ctx.param("key").and_then(|k| n.people.iter_mut().find(|g| g.key == k)) { g.seen = crate::data::db::now(); }
    // Someone who went may have been the only one without a thumb up.
    find_match(n);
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
    n.people.push(Guest { key: key.clone(), name: shown, votes: HashMap::new(), seen: crate::data::db::now() });
    let mut v = night_json(&db, n, Some(&key), &crate::server::base_url(&db, ctx));
    v["key"] = json!(key);
    ok(v)
}

/// POST /api/night/{code}/vote {key, id, like}: a thumb up or down for one movie; {key, id, undo: true} takes it
/// back (not once there is a match).
pub fn vote(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let b = &ctx.body;
    let Some(key) = b["key"].as_str() else { return fail(400, "key is needed") };
    let Some(id) = b["id"].as_u64().or_else(|| b["id"].as_str().and_then(|s| s.parse().ok())) else { return fail(400, "id is needed") };
    let like = b["like"].as_bool().unwrap_or(false);
    let undo = b["undo"].as_bool().unwrap_or(false);
    let db = app.db.lock().unwrap();
    if let Err(r) = switched_on(&db) { return r; }
    let mut all = nights();
    let Some(n) = all.iter_mut().find(|n| n.code.eq_ignore_ascii_case(code)) else { return fail(404, "This movie night is over") };
    if !n.films.contains(&id) { return fail(404, "Not found"); }
    let Some(g) = n.people.iter_mut().find(|g| g.key == key) else { return fail(403, "Join the movie night first") };
    g.seen = crate::data::db::now();
    if undo {
        if n.matched.is_none() { g.votes.remove(&id); }
    } else {
        g.votes.insert(id, like);
        find_match(n);
    }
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
mod tests {
    use super::*;

    #[test]
    fn a_match_needs_everyone_and_at_least_two() {
        let g = |name: &str, likes: &[(u64, bool)]| Guest { key: name.into(), name: name.into(), votes: likes.iter().copied().collect(), seen: crate::data::db::now() };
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
        // Who is away is not waited for; one alone is still no match.
        n.matched = None;
        n.people[2].votes.clear();
        find_match(&mut n);
        assert_eq!(n.matched, None);
        n.people[2].seen -= AWAY + 1;
        n.people[1].seen -= AWAY + 1;
        find_match(&mut n);
        assert_eq!(n.matched, None);
        n.people[1].seen += AWAY + 1;
        find_match(&mut n);
        assert_eq!(n.matched, Some(2));
        let taken = vec![n];
        let c = new_code(&taken);
        assert!(c.len() == 6 && c.bytes().all(|b| CODE_CHARS.contains(&b)));
    }

    #[test]
    fn a_night_nobody_is_at_any_more_ends() {
        let t = crate::data::db::now();
        let night = |code: &str, seen: u64, matched| Night { code: code.into(), host: 987_654, created: t - 3600, films: vec![1], matched,
            people: vec![Guest { key: code.into(), name: code.into(), votes: HashMap::new(), seen }] };
        nights().extend([night("empty", t - EMPTY - 1, None), night("away", t - AWAY - 1, None), night("matched", t - EMPTY - 1, Some(1))]);
        let left: Vec<String> = nights().iter().filter(|n| n.host == 987_654).map(|n| n.code.clone()).collect();
        nights().retain(|n| n.host != 987_654);
        assert_eq!(left, ["away", "matched"]);
    }
}
