//! Addresses open to everyone: the web app and its scripts, server identity and status, signing in,
//! invites, password reset, HLS segments, the RSS feed, the Android app and what plugins read with their own key.

use super::*;

pub(super) fn routes(app: &Arc<App>, ctx: &Ctx, m: &str, segs: &[&str]) -> Option<Resp> {
    handled(|hit| match (m, segs) {
        ("GET", ["web", "app.js"]) => return web_script(WEB_JS, &ctx.params),
        ("GET", ["web", "library.js"]) => return web_script(WEB_LIBRARY_JS, &ctx.params),
        ("GET", ["web", "player.js"]) => return web_script(WEB_PLAYER_JS, &ctx.params),
        ("GET", ["web", "pages.js"]) => return web_script(WEB_PAGES_JS, &ctx.params),
        ("GET", ["web", "dashboard.js"]) => return web_script(WEB_DASHBOARD_JS, &ctx.params),
        ("GET", ["web", "downloads.js"]) => return web_script(WEB_DOWNLOADS_JS, &ctx.params),
        ("GET", ["web", "cast.js"]) => return web_script(WEB_CAST_JS, &ctx.params),
        ("GET", ["web", "i18n.js"]) => return web_script(WEB_I18N_JS, &ctx.params),
        ("GET", ["web", "lang", file]) => {
            return match WEB_LANGS.iter().find(|l| l.0 == *file) {
                Some(l) => web_script(l.1, &ctx.params),
                None => fail(404, "Not found"),
            };
        }
        // The web app (web-vue/) at the plain address, its scripts under /assets/.
        ("GET", []) | ("GET", ["index.html"]) => return crate::server::vue_file(&[]),
        ("GET", ["assets", ..]) | ("GET", ["look.js"]) => return crate::server::vue_file(segs),
        // Its old address (/vue/, until 2026-11): on to the plain one; the browser keeps the #address.
        ("GET", ["vue", ..]) => {
            let mut r = bytes(302, "text/plain; charset=utf-8", Vec::new());
            r.add_header(crate::server::header("Location", "/"));
            return r;
        }
        // The classic web app (web/) at /classic/.
        ("GET", ["classic", ..]) | ("GET", ["web", ..]) => {
            // The server's own name goes in right away, so a reload does not show
            // "Lichtspiel" first and swap it for the name a moment later.
            let name = crate::server::display_name(&app.db.lock().unwrap().settings);
            let esc = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
            let tab = if name == crate::server::APP_NAME { esc.clone() } else { format!("{esc} · {}", crate::server::APP_NAME) };
            let page = WEB_APP
                .replacen("<title>Lichtspiel</title>", &format!("<title>{tab}</title>"), 1)
                .replacen("<span id=\"sname\">Lichtspiel</span>", &format!("<span id=\"sname\">{esc}</span>"), 1)
                // The scripts with the version's fingerprint, so the browser keeps them until the next update.
                .replace(".js\"></script>", &format!(".js?v={}\"></script>", web_version()));
            let mut r = bytes(200, "text/html; charset=utf-8", page.into_bytes());
            r.add_header(crate::server::header("Content-Security-Policy", crate::server::web_csp()));
            r.add_header(crate::server::header("Cache-Control", "no-cache"));
            return r;
        }
        // The transcode helper reads the video it converts (a key per stream, see playback::helper).
        ("GET", ["helper", "source", token]) => {
            let Some(path) = crate::playback::helper::source_path(token) else { return fail(404, "Not found") };
            return crate::api::handlers::serve_file(Path::new(&path), "application/octet-stream", ctx.range.as_deref(), false);
        }
        ("GET", ["identity"]) => {
            let db = app.db.lock().unwrap();
            return ok(json!({"MediaContainer": {"machineIdentifier": db.machine_id, "version": VERSION, "friendlyName": crate::server::display_name(&db.settings)}}));
        }
        ("GET", ["api", "status"]) => {
            let db = app.db.lock().unwrap();
            return ok(json!({"name": crate::server::display_name(&db.settings), "version": VERSION, "build": BUILD, "built_at": BUILT_AT.parse::<u64>().unwrap_or(0), "setup_needed": db.users.is_empty(), "machine_id": db.machine_id, "mail": crate::accounts::mail::ready(&db.settings),
                "started_at": app.started_at, "signed_in": ctx.user.as_ref().map(|u| u.username.clone()),
                // For a Chromecast, when the page was opened as localhost: the address it reaches the server at.
                "lan_url": ctx.user.as_ref().map(|_| format!("{}://{}:{}", crate::server::scheme(), crate::lan_address(), *app.port.lock().unwrap()))}));
        }
        ("POST", ["api", "setup"]) => return setup(app, ctx),
        ("POST", ["api", "login"]) => return login(app, ctx),
        ("POST", ["api", "link"]) => return link_start(ctx),
        ("GET", ["api", "link", lid]) => return link_poll(app, lid),
        ("GET", ["api", "home"]) => return home_profiles(app, ctx),
        ("POST", ["api", "home", uid, "login"]) => return home_login(app, ctx, uid),
        ("GET", ["api", "invites", code]) => return invite_info(app, code),
        // A profile picture: signed in, or a home profile on the sign-in screen (checked there).
        ("GET", ["api", "avatar", uid]) => return crate::accounts::avatar::get(app, ctx, uid),
        // Movie night: the guests on the couch take part with the night's code and a name, no sign-in.
        ("GET", ["api", "night", code]) => return crate::api::movie_night::get(app, ctx, code),
        ("POST", ["api", "night", code, "join"]) => return crate::api::movie_night::join(app, ctx, code),
        ("POST", ["api", "night", code, "vote"]) => return crate::api::movie_night::vote(app, ctx, code),
        ("GET", ["api", "night", code, "poster", iid]) => {
            // Only the posters of the night's movies, as their host sees them.
            let id = iid.parse::<u64>().unwrap_or(0);
            let Some(host) = crate::api::movie_night::poster_of(code, id) else { return fail(404, "Not found") };
            let Some(user) = app.db.lock().unwrap().user(host).cloned() else { return fail(404, "Not found") };
            return crate::api::handlers::thumb(app, &user, iid, ctx.num("w").map(|w| w.min(1000) as u32));
        }
        // A guest link: one title for someone without an account, with the link's code only.
        ("GET", ["api", "share", code]) => return crate::api::share::info(app, ctx, code),
        ("POST", ["api", "share", code, "start"]) => return crate::api::share::start(app, ctx, code),
        ("GET", ["api", "share", code, "poster"]) => return crate::api::share::poster(app, ctx, code),
        ("GET", ["api", "share", code, key, "stream", what @ ..]) => return crate::api::share::stream(app, ctx, code, key, what),
        // Guests in a "Watch together" room: the link's code and a name.
        ("GET", ["api", "guest-room", code]) => return crate::api::guest_room::get(app, ctx, code),
        ("POST", ["api", "guest-room", code, "join"]) => return crate::api::guest_room::join(app, ctx, code),
        ("POST", ["api", "guest-room", code, "update"]) => return crate::api::guest_room::update(app, ctx, code),
        ("GET", ["api", "guest-room", code, "poster"]) => return crate::api::guest_room::poster(app, ctx, code),
        ("GET", ["api", "guest-room", code, key, "stream", what @ ..]) => return crate::api::guest_room::stream(app, ctx, code, key, what),
        ("POST", ["api", "invites", code, "accept"]) => return invite_accept(app, ctx, code),
        ("POST", ["api", "password", "forgot"]) => return password_forgot(app, ctx),
        ("GET", ["api", "password", "reset", code]) => return password_reset_info(app, code),
        ("POST", ["api", "password", "reset", code]) => return password_reset(app, ctx, code),
        ("GET", ["video", "transcode", "hls", sid, file]) => return hls_file(app, sid, file),
        ("GET", ["rss", "watchlist", key]) => return crate::connect::rss::feed(app, ctx, key),
        ("GET", ["api", "plugins", pid, "library"]) => return plugin_library(app, ctx, pid),
        ("GET", ["api", "plugins", pid, "history"]) => return plugin_history(app, ctx, pid),
        ("GET", ["favicon.ico"]) => return bytes(200, "image/svg+xml", FAVICON.as_bytes().to_vec()),
        // The Android app from the newest GitHub release, kept by the server (connect::app_release):
        // a short address to type into Downloader on a Fire TV.
        ("GET", ["app.apk"]) => {
            return match crate::connect::app_release::apk(app) {
                Ok((path, v)) => crate::api::handlers::serve_file_as(&path, "application/vnd.android.package-archive", ctx.range.as_deref(), Some(&format!("lichtspiel-{v}-android.apk"))),
                Err(e) => fail(503, &e),
            };
        }
        ("GET", ["api", "app"]) => {
            // ?look=1 from someone signed in (the app's "Check for updates"): GitHub is asked now, not after hours.
            let mut v = crate::connect::app_release::info(app, ctx.user.is_some() && ctx.param("look") == Some("1"));
            // Signed in: the address at home and a QR code for it (as lan_url in /api/status).
            if ctx.user.is_some() {
                let url = format!("{}://{}:{}/app.apk", crate::server::scheme(), crate::lan_address(), *app.port.lock().unwrap());
                v["qr"] = json!(crate::accounts::totp::qr_svg(&url));
                v["url"] = json!(url);
            }
            return ok(v);
        }
        _ => { *hit = false; fail(404, "") }
    })
}
