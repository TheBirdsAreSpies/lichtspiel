//! Notifications ("the bell"): new episodes of shows a person watches (or has on the watchlist), a converted
//! download that is ready, a wished title that arrived, and what plugins report. New episodes of one show
//! that come within a day are one notification ("3 new episodes"). Each person keeps the newest 100, for 90
//! days at most. Switched off in the settings, nothing new is kept and the bell is gone.

use crate::data::db::{Db, ItemKind, Notice, User};
use crate::server::*;
use serde_json::{json, Value};
use std::sync::Arc;

const KEEP: usize = 100;
const KEEP_DAYS: u64 = 90;
/// New episodes of a show this close after one not yet read are added to it.
const MERGE_SECS: u64 = 86400;

/// Adds a notification for a person (merged into an unread one about the same show's new episodes).
pub fn add(db: &mut Db, mut n: Notice) {
    if !db.settings.notifications { return; }
    let t = crate::data::db::now();
    n.at = t;
    if n.kind == "episode" {
        if let Some(o) = db.notices.iter_mut().find(|o| o.user_id == n.user_id && o.kind == "episode" && o.item_id == n.item_id && !o.read && o.at + MERGE_SECS > t) {
            o.count += n.count.max(1);
            o.at = t;
            o.detail.clear();
            o.latest = n.latest;
            return;
        }
    }
    n.id = db.notices.iter().map(|o| o.id).max().unwrap_or(0) + 1;
    n.count = n.count.max(1);
    db.notices.push(n);
    // The oldest go: after 90 days, and past the newest 100 of a person.
    db.notices.retain(|o| o.at + KEEP_DAYS * 86400 > t);
    let user = db.notices.last().map(|o| o.user_id).unwrap_or(0);
    let mine = db.notices.iter().filter(|o| o.user_id == user).count();
    if mine > KEEP {
        let mut drop = mine - KEEP;
        db.notices.retain(|o| { let go = drop > 0 && o.user_id == user; if go { drop -= 1; } !go });
    }
}

/// New titles from a scan: each new episode tells the people who watched an episode of its show before (or
/// have the show on their watchlist) and may see it.
pub fn on_added(app: &Arc<App>, ids: &[u64]) {
    let mut db = app.db.lock().unwrap();
    if !db.settings.notifications { return; }
    // The new episodes, by show, in order.
    let mut by_show: Vec<(u64, Vec<u64>)> = vec![];
    for &id in ids {
        let Some(it) = db.items.get(&id) else { continue };
        if it.kind != ItemKind::Episode || it.hidden() { continue; }
        let Some(show) = it.parent_id.and_then(|s| db.items.get(&s)).and_then(|s| s.parent_id) else { continue };
        match by_show.iter_mut().find(|(s, _)| *s == show) {
            Some((_, l)) => l.push(id),
            None => by_show.push((show, vec![id])),
        }
    }
    let mut out = vec![];
    for (show, new) in by_show {
        let Some(show_it) = db.items.get(&show) else { continue };
        let old: Vec<u64> = db.leaves(show).into_iter().filter(|e| !new.contains(e)).collect();
        for u in &db.users {
            let follows = db.view(u.id, show).watchlist_at > 0 || old.iter().any(|e| db.view(u.id, *e).view_count > 0);
            if !follows || !db.can_see_item(u, show_it) { continue; }
            let seen: Vec<u64> = new.iter().copied().filter(|e| db.items.get(e).is_some_and(|it| db.can_see_item(u, it))).collect();
            let Some(&last) = seen.last() else { continue };
            let detail = if seen.len() == 1 {
                db.items.get(&last).map(|e| {
                    let season = e.parent_id.and_then(|p| db.items.get(&p)).and_then(|s| s.index).unwrap_or(0);
                    format!("S{season}E{} · {}", e.index.unwrap_or(0), e.title)
                }).unwrap_or_default()
            } else { String::new() };
            out.push(Notice { user_id: u.id, kind: "episode".into(), item_id: show, latest: last, count: seen.len() as u32, detail, ..Default::default() });
        }
    }
    let any = !out.is_empty();
    for n in out { add(&mut db, n); }
    drop(db);
    if any { app.save(); }
}

/// A plugin's answer with `"notify": [{"users": [user names], "kind": "wish"|…, "id": item id, "text": …}]`.
pub fn from_plugin(app: &Arc<App>, answer: &Value) {
    let Some(list) = answer["notify"].as_array() else { return };
    let mut db = app.db.lock().unwrap();
    let mut any = false;
    for n in list {
        let kind = match n["kind"].as_str() { Some("wish") => "wish", _ => "plugin" };
        let text: String = n["text"].as_str().unwrap_or("").chars().take(300).collect();
        let item = n["id"].as_u64().or_else(|| n["id"].as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
        if kind == "plugin" && text.is_empty() { continue; }
        let users: Vec<u64> = n["users"].as_array().into_iter().flatten().filter_map(|u| u.as_str())
            .filter_map(|login| db.users.iter().find(|u| u.username == login).map(|u| u.id)).collect();
        for user_id in users {
            add(&mut db, Notice { user_id, kind: kind.into(), item_id: item, text: text.clone(), ..Default::default() });
            any = true;
        }
    }
    drop(db);
    if any { app.save(); }
}

/// GET /api/notifications: the person's, newest first, with how many are unread.
pub fn list(app: &Arc<App>, user: &User) -> Resp {
    let db = app.db.lock().unwrap();
    if !db.settings.notifications { return ok(json!({"unread": 0, "notifications": []})); }
    let list: Vec<Value> = db.notices.iter().rev().filter(|n| n.user_id == user.id).map(|n| {
        let item = db.items.get(&n.item_id).filter(|it| db.can_see_item(user, it)).map(|it| item_json(&db, user, it, false));
        json!({"id": n.id, "kind": n.kind, "at": n.at, "read": n.read, "count": n.count, "detail": n.detail, "text": n.text,
            "latest": if n.latest > 0 { Value::from(n.latest.to_string()) } else { Value::Null }, "item": item})
    }).collect();
    let unread = db.notices.iter().filter(|n| n.user_id == user.id && !n.read).count();
    ok(json!({"unread": unread, "notifications": list}))
}

/// POST /api/notifications/read {id}: one read, or without an id all of them.
pub fn read(app: &Arc<App>, user: &User, body: &Value) -> Resp {
    let id = body["id"].as_u64().or_else(|| body["id"].as_str().and_then(|s| s.parse().ok()));
    {
        let mut db = app.db.lock().unwrap();
        for n in db.notices.iter_mut().filter(|n| n.user_id == user.id && id.is_none_or(|i| n.id == i)) { n.read = true; }
    }
    app.save();
    ok(json!({"ok": true}))
}

/// DELETE /api/notifications: all of the person's go.
pub fn clear(app: &Arc<App>, user: &User) -> Resp {
    app.db.lock().unwrap().notices.retain(|n| n.user_id != user.id);
    app.save();
    ok(json!({"ok": true}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_episodes_of_one_show_within_a_day_are_one_notification_and_a_person_keeps_the_newest_100() {
        let mut db = Db::default();
        let ep = |user_id, latest| Notice { user_id, kind: "episode".into(), item_id: 7, latest, detail: "S1E2 · Zwei".into(), ..Default::default() };
        add(&mut db, ep(1, 10));
        add(&mut db, ep(1, 11));
        add(&mut db, ep(2, 10));
        assert_eq!(db.notices.len(), 2);
        assert_eq!((db.notices[0].count, db.notices[0].latest, db.notices[0].detail.as_str()), (2, 11, ""));
        // Read: the next one is new.
        db.notices[0].read = true;
        add(&mut db, ep(1, 12));
        assert_eq!(db.notices.len(), 3);
        for i in 0..120 { add(&mut db, Notice { user_id: 1, kind: "download".into(), item_id: i, ..Default::default() }); }
        assert_eq!(db.notices.iter().filter(|n| n.user_id == 1).count(), 100);
        assert_eq!(db.notices.iter().filter(|n| n.user_id == 2).count(), 1);
        assert!(db.notices.iter().all(|n| n.kind == "download" || n.user_id == 2), "the oldest went");
        db.settings.notifications = false;
        add(&mut db, ep(3, 1));
        assert!(db.notices.iter().all(|n| n.user_id != 3));
    }
}
