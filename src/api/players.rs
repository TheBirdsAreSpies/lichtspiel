//! "Play on …": a running app (on a Fire TV, a phone, a computer) is a player that waits here for
//! orders; another device of the same person (or of the same home) starts a movie or an episode on it.
//! Kept in memory: a player is listed while it asks, at most [`GONE_SECONDS`] after its last question.

use crate::data::db::{Db, User};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How long one wait for an order lasts before it answers with none (the app asks again at once).
const WAIT_SECONDS: u64 = 25;
/// A player that has not asked for this long is no longer listed.
const GONE_SECONDS: u64 = 45;
/// An order nobody picked up is dropped after this long (the TV was switched off meanwhile).
const ORDER_SECONDS: u64 = 60;

struct Player {
    user: u64,
    name: String,
    product: String,
    seen: Instant,
    /// Whether a wait is running right now (then it is certainly listening).
    waiting: bool,
    orders: Vec<(Instant, Value)>,
    /// What it plays, as it last said ({item, title, position, duration, paused, …}); null when nothing.
    state: Value,
    state_at: Instant,
    /// When a remote control last asked for the state: then the player reports more often.
    watched_at: Option<Instant>,
}

/// The orders a remote control may send besides "play".
const COMMANDS: [&str; 8] = ["pause", "resume", "toggle", "seek", "skip", "next", "stop", "volume"];

struct Players {
    map: Mutex<HashMap<String, Player>>,
    wake: Condvar,
}

fn players() -> &'static Players {
    static P: OnceLock<Players> = OnceLock::new();
    P.get_or_init(|| Players { map: Mutex::new(HashMap::new()), wake: Condvar::new() })
}

/// A player's id comes from the app; only letters, digits and dashes, at most 64.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn clean(s: Option<String>, fallback: &str, max: usize) -> String {
    let s: String = s.unwrap_or_default().chars().filter(|c| !c.is_control()).take(max).collect();
    if s.trim().is_empty() { fallback.to_string() } else { s.trim().to_string() }
}

/// Whether `by` may start something on a player signed in as `owner`: the same account,
/// or both are home profiles (the household).
fn may_control(db: &Db, by: &User, owner: u64) -> bool {
    owner == by.id || (by.home && db.user(owner).is_some_and(|u| u.home))
}

/// GET /api/players/wait?id=&name=&product=: the app waits for an order → {orders: [{action: "play", item, offset?, by, title}]}
/// (empty after about 25 seconds). Asking keeps the player listed.
pub fn wait(ctx: &Ctx, user: &User) -> Resp {
    let Some(id) = ctx.param("id").filter(|i| valid_id(i)).map(str::to_string) else { return fail(400, "id is needed (letters, digits and dashes)") };
    let name = clean(ctx.body_or_param("name"), &ctx.device, 60);
    let product = clean(ctx.body_or_param("product"), "Lichtspiel", 40);
    let p = players();
    let mut map = p.map.lock().unwrap();
    map.retain(|_, pl| pl.waiting || pl.seen.elapsed().as_secs() < GONE_SECONDS);
    let pl = map.entry(id.clone()).or_insert_with(|| Player { user: user.id, name: name.clone(), product: product.clone(), seen: Instant::now(), waiting: false, orders: vec![],
        state: Value::Null, state_at: Instant::now(), watched_at: None });
    if pl.user != user.id { pl.orders.clear(); pl.state = Value::Null; } // signed in as someone else now
    pl.user = user.id;
    pl.name = name;
    pl.product = product;
    pl.seen = Instant::now();
    pl.waiting = true;
    let until = Instant::now() + Duration::from_secs(ctx.num("wait").unwrap_or(WAIT_SECONDS).min(WAIT_SECONDS));
    loop {
        let Some(pl) = map.get_mut(&id) else { return ok(json!({"orders": []})) };
        pl.orders.retain(|(at, _)| at.elapsed().as_secs() < ORDER_SECONDS);
        if !pl.orders.is_empty() || Instant::now() >= until {
            let orders: Vec<Value> = pl.orders.drain(..).map(|(_, o)| o).collect();
            pl.waiting = false;
            pl.seen = Instant::now();
            return ok(json!({"orders": orders}));
        }
        let left = until.saturating_duration_since(Instant::now());
        map = p.wake.wait_timeout(map, left).unwrap().0;
    }
}

/// GET /api/players?self=: the players you may start something on → {players: [{id, name, product, user}]}
/// (without the asking device itself).
pub fn list(app: &Arc<App>, ctx: &Ctx, user: &User) -> Resp {
    let me = ctx.param("self").unwrap_or("");
    let db = app.db.lock().unwrap();
    let map = players().map.lock().unwrap();
    let mut list: Vec<Value> = map.iter()
        .filter(|(id, pl)| id.as_str() != me && (pl.waiting || pl.seen.elapsed().as_secs() < GONE_SECONDS) && may_control(&db, user, pl.user))
        .map(|(id, pl)| json!({"id": id, "name": pl.name, "product": pl.product,
            "user": db.user(pl.user).map(|u| u.display_name()).unwrap_or_default(), "mine": pl.user == user.id,
            "playing": pl.state.get("title").cloned().unwrap_or(Value::Null)}))
        .collect();
    list.sort_by_key(|v| v["name"].as_str().unwrap_or("").to_lowercase());
    ok(json!({"players": list}))
}

/// POST /api/players/{id}/play {item, offset?}: the player opens the item (offset in ms; without one it resumes
/// where the player's account stopped). Only a movie, an episode or another entry with a video.
pub fn play(app: &Arc<App>, ctx: &Ctx, user: &User, id: &str) -> Resp {
    let Some(iid) = ctx.body_or_param("item").and_then(|v| v.parse::<u64>().ok()) else { return fail(400, "item is needed") };
    let offset = ctx.body.get("offset").and_then(|v| v.as_f64()).or_else(|| ctx.param("offset").and_then(|v| v.parse().ok())).map(|v| v.max(0.0) as u64);
    let db = app.db.lock().unwrap();
    let p = players();
    let mut map = p.map.lock().unwrap();
    let Some(pl) = map.get_mut(id).filter(|pl| pl.waiting || pl.seen.elapsed().as_secs() < GONE_SECONDS) else {
        return fail(404, "This player is not reachable any more. Is the app open on it?");
    };
    if !may_control(&db, user, pl.user) { return fail(403, "You may not start anything on this player") }
    let Some(it) = db.items.get(&iid).filter(|it| db.can_see_item(user, it)) else { return fail(404, "Not found") };
    if it.file.is_none() { return fail(400, "This entry has no video file") }
    if !db.user(pl.user).is_some_and(|owner| db.can_see_item(owner, it)) { return fail(403, "The player's account may not see this title") }
    let mut order = json!({"action": "play", "item": iid, "by": user.display_name(), "title": it.title});
    if let Some(o) = offset { order["offset"] = json!(o); }
    pl.orders.retain(|(at, _)| at.elapsed().as_secs() < ORDER_SECONDS);
    pl.orders.clear(); // only the newest order counts
    pl.orders.push((Instant::now(), order));
    let name = pl.name.clone();
    drop(map);
    p.wake.notify_all();
    ok(json!({"ok": true, "player": name}))
}

/// POST /api/players/state?id= {state}: the player itself says what it plays (state null: nothing any more)
/// → {watched}: whether a remote control is looking (then it reports every second or two).
pub fn report(ctx: &Ctx, user: &User) -> Resp {
    let Some(id) = ctx.param("id").filter(|i| valid_id(i)) else { return fail(400, "id is needed (letters, digits and dashes)") };
    let mut map = players().map.lock().unwrap();
    let Some(pl) = map.get_mut(id) else { return fail(404, "Wait for orders first (GET /api/players/wait)") };
    if pl.user != user.id { return fail(403, "This player belongs to another account") }
    let mut state = ctx.body.get("state").cloned().unwrap_or(Value::Null);
    if !state.is_object() { state = Value::Null; }
    if serde_json::to_string(&state).map_or(true, |s| s.len() > 8192) { return fail(400, "state is too big") }
    pl.state = state;
    pl.state_at = Instant::now();
    pl.seen = Instant::now();
    let watched = pl.watched_at.is_some_and(|w| w.elapsed().as_secs() < 10);
    ok(json!({"ok": true, "watched": watched}))
}

/// The state with the position moved on by the time since it was reported (while it plays).
fn state_now(pl: &Player) -> Value {
    let mut s = pl.state.clone();
    if s.is_object() && s["paused"] != json!(true) {
        if let Some(p) = s["position"].as_f64() {
            let mut now = p + pl.state_at.elapsed().as_millis() as f64;
            if let Some(d) = s["duration"].as_f64().filter(|d| *d > 0.0) { now = now.min(d); }
            s["position"] = json!(now as u64);
        }
    }
    s
}

/// GET /api/players/{id}: one player for the remote control → {id, name, product, online, state}.
pub fn get(app: &Arc<App>, user: &User, id: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let mut map = players().map.lock().unwrap();
    let Some(pl) = map.get_mut(id) else { return fail(404, "This player is not reachable any more. Is the app open on it?") };
    if !may_control(&db, user, pl.user) { return fail(403, "You may not start anything on this player") }
    pl.watched_at = Some(Instant::now());
    let online = pl.waiting || pl.seen.elapsed().as_secs() < GONE_SECONDS;
    ok(json!({"id": id, "name": pl.name, "product": pl.product, "online": online, "state": if online { state_now(pl) } else { Value::Null }}))
}

/// POST /api/players/{id}/command {action: pause|resume|toggle|seek|skip|next|stop|volume, value?}:
/// seek to `value` ms, skip by `value` ms (minus goes back), volume `value` 0–100.
pub fn command(app: &Arc<App>, ctx: &Ctx, user: &User, id: &str) -> Resp {
    let action = ctx.body_or_param("action").unwrap_or_default();
    if !COMMANDS.contains(&action.as_str()) { return fail(400, "action is one of pause, resume, toggle, seek, skip, next, stop, volume") }
    let value = ctx.body.get("value").and_then(|v| v.as_f64()).or_else(|| ctx.param("value").and_then(|v| v.parse().ok()));
    if matches!(action.as_str(), "seek" | "skip" | "volume") && value.is_none() { return fail(400, "value is needed") }
    let db = app.db.lock().unwrap();
    let p = players();
    let mut map = p.map.lock().unwrap();
    let Some(pl) = map.get_mut(id).filter(|pl| pl.waiting || pl.seen.elapsed().as_secs() < GONE_SECONDS) else {
        return fail(404, "This player is not reachable any more. Is the app open on it?");
    };
    if !may_control(&db, user, pl.user) { return fail(403, "You may not start anything on this player") }
    drop(db);
    let mut order = json!({"action": action, "by": user.display_name()});
    if let Some(v) = value { order["value"] = json!(v); }
    pl.orders.retain(|(at, _)| at.elapsed().as_secs() < ORDER_SECONDS);
    if pl.orders.len() >= 20 { pl.orders.remove(0); }
    // Seen at once on the phone: the state moves along before the player reports back.
    if pl.state.is_object() {
        let now = state_now(pl);
        match action.as_str() {
            "pause" => { pl.state = now; pl.state["paused"] = json!(true); pl.state_at = Instant::now(); }
            "resume" => { pl.state = now; pl.state["paused"] = json!(false); pl.state_at = Instant::now(); }
            "toggle" => { let paused = now["paused"] == json!(true); pl.state = now; pl.state["paused"] = json!(!paused); pl.state_at = Instant::now(); }
            "seek" | "skip" => {
                let base = if action == "skip" { now["position"].as_f64().unwrap_or(0.0) } else { 0.0 };
                pl.state = now;
                pl.state["position"] = json!((base + value.unwrap_or(0.0)).max(0.0) as u64);
                pl.state_at = Instant::now();
            }
            // So the slider does not jump back while the player has not reported its new volume yet.
            "volume" => { pl.state = now; pl.state["volume"] = json!(value.unwrap_or(100.0).clamp(0.0, 100.0).round() as u64); pl.state_at = Instant::now(); }
            _ => {}
        }
    }
    pl.orders.push((Instant::now(), order));
    drop(map);
    p.wake.notify_all();
    ok(json!({"ok": true}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_names() {
        assert!(valid_id("a1b2-c3"));
        assert!(!valid_id(""));
        assert!(!valid_id("a/b"));
        assert!(!valid_id(&"x".repeat(65)));
        assert_eq!(clean(Some("  Wohnzimmer\n ".into()), "x", 60), "Wohnzimmer");
        assert_eq!(clean(Some("   ".into()), "Fire TV", 60), "Fire TV");
        assert_eq!(clean(None, "Fire TV", 60), "Fire TV");
    }
}
