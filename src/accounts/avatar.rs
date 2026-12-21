//! Profile pictures: an emoji, or a picture of one's own (JPEG, PNG, WebP or GIF, at most 2 MB, kept as
//! avatars/<user id> in the data folder). Shown on the sign-in screen's home profiles, in the menu at the top
//! and under Users & invites. Set by the person themselves (not in kids mode) or by an admin.

use crate::data::db::User;
use crate::server::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

const MAX_BYTES: usize = 2 * 1024 * 1024;

/// Where a person's own picture is kept.
pub fn path(app: &App, id: u64) -> PathBuf {
    app.data_dir.join("avatars").join(id.to_string())
}

/// The address of a person's own picture (it changes with each new one), or null.
pub fn url(u: &User) -> Value {
    if u.avatar_at > 0 { json!(format!("/api/avatar/{}?v={}", u.id, u.avatar_at)) } else { Value::Null }
}

/// PUT …/avatar {emoji} | {data: base64 picture} | {remove: true}: sets or takes away the profile picture of `id`.
pub fn set(app: &Arc<App>, id: u64, body: &Value) -> Resp {
    if app.db.lock().unwrap().user(id).is_none() { return fail(404, "No such user"); }
    let mut picture = None;
    let mut emoji = None;
    if body["remove"].as_bool() == Some(true) {
        emoji = Some(String::new());
        let _ = std::fs::remove_file(path(app, id));
    } else if let Some(d) = body["data"].as_str() {
        let d = d.split_once(',').map_or(d, |(_, rest)| rest);
        let Some(bytes) = crate::api::handlers::b64_decode(d) else { return fail(400, "The picture data is not valid") };
        if bytes.len() > MAX_BYTES { return fail(413, "The picture is larger than 2 MB"); }
        if crate::library::metadata::image_type(&bytes).is_none() { return fail(415, "That is not a JPEG, PNG, WebP or GIF picture"); }
        let p = path(app, id);
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        if let Err(e) = std::fs::write(&p, &bytes) { return fail(500, &format!("The picture could not be saved: {e}")); }
        picture = Some(crate::data::db::now());
    } else if let Some(e) = body["emoji"].as_str() {
        let e = e.trim();
        // A few characters: one emoji (with its joiners and skin tone).
        if e.chars().count() > 8 || e.chars().any(|c| c.is_alphanumeric() || c.is_control()) { return fail(400, "Choose one emoji"); }
        emoji = Some(e.to_string());
        let _ = std::fs::remove_file(path(app, id));
    } else {
        return fail(400, "Send {emoji}, {data} (a picture as base64) or {remove: true}");
    }
    let v = {
        let mut db = app.db.lock().unwrap();
        let Some(u) = db.users.iter_mut().find(|u| u.id == id) else { return fail(404, "No such user") };
        if let Some(e) = emoji { u.avatar = e; u.avatar_at = 0; }
        if let Some(at) = picture { u.avatar_at = at; }
        json!({"ok": true, "avatar": u.avatar, "avatar_url": url(u)})
    };
    app.save();
    ok(v)
}

/// GET /api/avatar/{id}: a person's own picture, for someone signed in, or for a home profile on the sign-in
/// screen in the local network.
pub fn get(app: &Arc<App>, ctx: &Ctx, id: &str) -> Resp {
    let Some(id) = id.parse::<u64>().ok() else { return fail(404, "Not found") };
    let shown = {
        let db = app.db.lock().unwrap();
        db.user(id).is_some_and(|u| u.avatar_at > 0 && (ctx.user.is_some()
            || (db.settings.home_profiles && ctx.is_local() && crate::api::handlers::pickable(u))))
    };
    let Ok(pic) = std::fs::read(path(app, id)).map_err(|_| ()).and_then(|b| if shown { Ok(b) } else { Err(()) }) else { return fail(404, "Not found") };
    let kind = crate::library::metadata::image_type(&pic).unwrap_or("image/jpeg");
    let mut r = bytes(200, kind, pic);
    r.add_header(crate::server::header("Cache-Control", "private, max-age=86400"));
    r
}
