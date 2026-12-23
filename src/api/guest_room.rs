//! Guests in a "Watch together" room: someone in the room makes a link; whoever has it joins with just a name,
//! no account, and watches along in the browser (the player of the guest links, api::share). The link is good
//! for that room only: for the title it was made with, or, for an episode, its whole show; it ends with the room.
//! Guests follow; whether they may also play, pause and jump is chosen in the room. Their streams run as the
//! person who asked them in, without an admin's rights, so guests get nothing that person may not see.

use crate::api::actions::{rooms, Room};
use crate::api::share;
use crate::data::db::{random_hex, Db, Item, ItemKind, Settings, User};
use crate::server::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

const MAX_GUESTS: usize = 8;
/// A guest not heard from for so long is no longer shown (as the room's members).
const SEEN_SECS: u64 = 20;

pub(super) struct Guest { key: String, id: i64, name: String, seen: Instant }

/// The guests' way into a room.
pub(super) struct Access {
    code: String,
    /// Who asked them in: their streams run as this person.
    by: u64,
    /// The title it was made with.
    item: u64,
    /// Guests may play, pause and jump too.
    control: bool,
    guests: Vec<Guest>,
}

impl Access {
    /// The guests here now, for the room's list of people. Their ids are below zero, so they are nobody's.
    pub(super) fn people(&self) -> Vec<Value> {
        self.guests.iter().filter(|g| g.seen.elapsed().as_secs() < SEEN_SECS).map(|g| json!({"id": g.id, "name": g.name, "host": false, "guest": true})).collect()
    }
}

/// Who may ask guests in: admins, and with "Everyone may invite guests" everyone but kids' profiles.
pub fn may_invite(st: &Settings, u: &User) -> bool {
    st.guest_links && (u.admin || (st.guest_rooms_all && !u.kids_now(st)))
}

fn over() -> Resp { fail(404, "This watch-together link has ended") }

fn access_json(a: &Access, base: &str) -> Value {
    let link = format!("{base}/#/join/{}", a.code);
    json!({"link": link, "qr": crate::accounts::totp::qr_svg(&link), "control": a.control, "guests": a.people().len()})
}

/// GET (the guests' link of this room, or null), POST {control} (makes it, or changes whether guests may steer)
/// and DELETE (ends it) /api/together/{code}/guest, for someone in the room.
pub fn manage(app: &Arc<App>, ctx: &Ctx, user: &User, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    if !may_invite(&db.settings, user) { return fail(403, "You may not invite guests"); }
    let base = base_url(&db, ctx);
    let mut map = rooms().lock().unwrap();
    let Some(room) = map.get_mut(code) else { return over() };
    if !room.members.contains_key(&user.id) { return fail(403, "Open the link to join first"); }
    match ctx.method.as_str() {
        "DELETE" => { room.guest = None; return ok(json!({"ok": true})); }
        "POST" => {
            let control = ctx.body["control"].as_bool();
            // One whose maker may not invite any more (or who is gone) is made anew.
            if room.guest.as_ref().is_some_and(|a| person(&db, a).is_none()) { room.guest = None; }
            let a = match room.guest.take() {
                Some(a) => Access { control: control.unwrap_or(a.control), ..a },
                None => {
                    if !db.items.get(&room.item_id).is_some_and(|i| share::shareable(i) && db.can_see_item(user, i)) { return fail(400, "Only a movie or an episode can be shared with a guest link"); }
                    Access { code: random_hex(16), by: user.id, item: room.item_id, control: control.unwrap_or(false), guests: vec![] }
                }
            };
            room.guest = Some(a);
        }
        _ => {}
    }
    ok(json!({"guest": room.guest.as_ref().map(|a| access_json(a, &base)), "publicUrl": !db.settings.public_url.trim().is_empty()}))
}

/// The person the guests' streams run as, while they may still ask guests in.
fn person(db: &Db, a: &Access) -> Option<User> {
    let u = db.user(a.by).filter(|u| may_invite(&db.settings, u))?;
    Some(share::as_guest(u))
}

fn top(db: &Db, id: u64) -> u64 {
    let mut cur = id;
    while let Some(p) = db.items.get(&cur).and_then(|i| i.parent_id) { cur = p; }
    cur
}

/// What the room plays, when the link is good for it: its title, or another episode of the same show.
fn title<'a>(db: &'a Db, room: &Room, a: &Access, u: &User) -> Option<&'a Item> {
    let it = db.items.get(&room.item_id).filter(|i| share::shareable(i) && db.can_see_item(u, i))?;
    (it.id == a.item || (it.kind == ItemKind::Episode && top(db, it.id) == top(db, a.item))).then_some(it)
}

/// The room a guests' code leads to, while someone with an account was in it within the hour.
fn find<'a>(map: &'a mut HashMap<String, Room>, code: &str) -> Option<&'a mut Room> {
    map.values_mut().find(|r| r.guest.as_ref().is_some_and(|a| crate::accounts::auth::same(&a.code, code)) && r.alive())
}

/// How the room stands for a guest. `known`: the title their player has already (then without its details).
fn state(db: &Db, room: &Room, a: &Access, u: &User, key: Option<&str>, known: Option<u64>) -> Value {
    let me = key.and_then(|k| a.guests.iter().find(|g| crate::accounts::auth::same(&g.key, k)));
    let it = title(db, room, a, u);
    let mut v = match it {
        Some(i) if known != Some(i.id) => share::title_json(db, i, u, me.is_some()),
        _ => json!({}),
    };
    v["from"] = json!(db.user(a.by).map(|u| u.display_name()));
    v["poster"] = json!(format!("/api/guest-room/{}/poster?item={}", a.code, it.map_or(0, |i| i.id)));
    v["item"] = json!(it.map(|i| i.id));
    v["playing"] = json!(me.is_some());
    v["name"] = json!(me.map(|g| g.name.clone()));
    v["room"] = json!({"position": room.position(), "paused": room.paused, "seq": room.seq, "by": room.by, "control": a.control,
        // The room went on to something the link is not for: the guest waits.
        "elsewhere": it.is_none(),
        "people": room.people().iter().map(|p| p["name"].clone()).collect::<Vec<_>>()});
    v
}

/// GET /api/guest-room/{code}?key=&item=: the title and where the room is; with their key, a guest stays in it.
pub fn get(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let Some(room) = find(&mut map, code) else { return over() };
    let Some(a) = room.guest.as_mut() else { return over() };
    let Some(u) = person(&db, a) else { return over() };
    if let Some(g) = ctx.param("key").and_then(|k| a.guests.iter_mut().find(|g| crate::accounts::auth::same(&g.key, k))) { g.seen = Instant::now(); }
    let Some(a) = room.guest.as_ref() else { return over() };
    ok(state(&db, room, a, &u, ctx.param("key"), ctx.num("item")))
}

/// POST /api/guest-room/{code}/join {name, key}: takes part → the state with the guest's key (with one's own key: the same again).
pub fn join(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let name: String = ctx.body["name"].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(30).collect();
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let Some(room) = find(&mut map, code) else { return over() };
    let taken: Vec<String> = room.people().iter().filter_map(|p| p["name"].as_str().map(String::from)).collect();
    let Some(a) = room.guest.as_mut() else { return over() };
    let Some(u) = person(&db, a) else { return over() };
    let old = ctx.body["key"].as_str().and_then(|k| a.guests.iter_mut().find(|g| crate::accounts::auth::same(&g.key, k)));
    let key = match old {
        Some(g) => { g.seen = Instant::now(); g.key.clone() }
        None => {
            if name.is_empty() { return fail(400, "A name is needed"); }
            if a.people().len() >= MAX_GUESTS { return fail(409, "There are as many guests in this room as it can take"); }
            // Whoever left a while ago makes room.
            a.guests.retain(|g| g.seen.elapsed().as_secs() < 3600);
            let mut shown = name.clone();
            for i in 2.. {
                if !taken.contains(&shown) { break; }
                shown = format!("{name} {i}");
            }
            let id = a.guests.iter().map(|g| g.id).min().unwrap_or(0) - 1;
            let key = random_hex(16);
            a.guests.push(Guest { key: key.clone(), id, name: shown, seen: Instant::now() });
            key
        }
    };
    let Some(a) = room.guest.as_ref() else { return over() };
    let mut v = state(&db, room, a, &u, Some(&key), None);
    v["key"] = json!(key);
    ok(v)
}

/// POST /api/guest-room/{code}/update {key, position (ms), paused}: play, pause or a jump for everyone, where guests may.
pub fn update(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let Some(room) = find(&mut map, code) else { return over() };
    let Some(a) = room.guest.as_ref() else { return over() };
    let Some(u) = person(&db, a) else { return over() };
    let key = ctx.body["key"].as_str().unwrap_or("");
    let Some(name) = a.guests.iter().find(|g| crate::accounts::auth::same(&g.key, key)).map(|g| g.name.clone()) else { return fail(403, "Open the link to join first") };
    if !a.control || title(&db, room, a, &u).is_none() { return fail(403, "Guests only watch along in this room"); }
    room.moved(ctx.body["position"].as_f64(), ctx.body["paused"].as_bool(), name);
    ok(json!({"seq": room.seq}))
}

/// The title the room plays and the person a guest's stream runs as; `key`: only for someone who joined.
fn playing(app: &Arc<App>, code: &str, key: Option<&str>) -> Option<(Item, User)> {
    let db = app.db.lock().unwrap();
    let mut map = rooms().lock().unwrap();
    let room = find(&mut map, code)?;
    let a = room.guest.as_ref()?;
    if let Some(k) = key { a.guests.iter().find(|g| crate::accounts::auth::same(&g.key, k))?; }
    let u = person(&db, a)?;
    title(&db, room, a, &u).map(|i| (i.clone(), u.clone()))
}

pub fn poster(app: &Arc<App>, ctx: &Ctx, code: &str) -> Resp {
    let Some((it, u)) = playing(app, code, None) else { return over() };
    share::poster_of(app, ctx, &it, &u)
}

/// GET /api/guest-room/{code}/{key}/stream/{what}: as api::share::stream, for what the room plays.
pub fn stream(app: &Arc<App>, ctx: &Ctx, code: &str, key: &str, what: &[&str]) -> Resp {
    let Some((it, u)) = playing(app, code, Some(key)) else { return over() };
    share::stream_item(app, ctx, &it, &u, what)
}
