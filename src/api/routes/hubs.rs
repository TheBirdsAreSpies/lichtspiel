//! The home page rows and search.

use super::*;

pub(super) fn routes(app: &Arc<App>, ctx: &Ctx, user: &db::User, m: &str, segs: &[&str]) -> Option<Resp> {
    handled(|hit| match (m, segs) {
        ("GET", ["hubs"]) | ("GET", ["hubs", "home"]) => {
            let db = app.db.lock().unwrap();
            let ix = Index::build(&db);
            let mut hubs = vec![hub_ix(&db, &user, "continueWatching", "Continue Watching", continue_watching(&db, &user), &ix)];
            let mut wl = crate::api::dashboard::watchlist_ids(&db, &user, "", None);
            wl.truncate(20);
            hubs.push(hub_ix(&db, &user, "watchlist", "Watchlist", wl, &ix));
            // Rows for the time of year (Halloween, Christmas ...); ?date=MM-DD tries another day.
            let day = ctx.param("date").and_then(related::month_day).or_else(|| related::month_day(&db::today())).unwrap_or((1, 1));
            for o in related::occasion_rows(&db, &user, day, 20) {
                hubs.push(hub_ix(&db, &user, &o.identifier, &o.title, o.ids, &ix));
            }
            let episodes = if db.settings.group_recent_episodes {
                let eps = recently_added(&db, &user, Some(ItemKind::Episode), 200);
                shows_of(&db, &eps, 20)
            } else {
                recently_added(&db, &user, Some(ItemKind::Episode), 20)
            };
            hubs.extend([
                hub_ix(&db, &user, "recentlyAddedMovies", "Recently Added Movies", recently_added(&db, &user, Some(ItemKind::Movie), 20), &ix),
                hub_ix(&db, &user, "recentlyAddedEpisodes", "Recently Added TV", episodes, &ix),
                hub_ix(&db, &user, "recentlyAddedAlbums", "Recently Added Music", recently_added(&db, &user, Some(ItemKind::Album), 20), &ix),
                hub_ix(&db, &user, "recentlyWatchedMovies", "Recently Watched Movies", related::recently_watched_movies(&db, &user, 20), &ix),
            ]);
            // Titles like the last one this person watched, from any library.
            for b in related::because_rows(&db, &user, None, 1, 20) {
                hubs.push(hub_ix(&db, &user, &b.identifier, &b.title, b.ids, &ix));
            }
            for p in db.playlists.iter().filter(|p| p.pinned && visible_playlist(p, &user)) {
                if matches!(p.default_key.as_deref(), Some("continue" | "recent_movies" | "recent_episodes")) { continue; }
                let mut ids = query::playlist_items(&db, &user, p);
                ids.truncate(20);
                hubs.push(hub_ix(&db, &user, &format!("playlist.{}", p.id), &p.title, ids, &ix));
            }
            hubs.retain(|h| h["size"].as_u64().unwrap_or(0) > 0);
            ok(json!({"MediaContainer": {"size": hubs.len(), "Hub": hubs}}))
        }
        ("GET", ["hubs", "sections", sid]) => {
            let Some(sid) = id(sid) else { return fail(404, "No such library") };
            let db = app.db.lock().unwrap();
            if !db.sections.iter().any(|s| s.id == sid) { return fail(404, "No such library") }
            if !db.can_see_section(&user, sid) { return fail(403, "You don't have access to this library"); }
            let day = ctx.param("date").and_then(related::month_day).or_else(|| related::month_day(&db::today())).unwrap_or((1, 1));
            let count = ctx.param("count").and_then(|c| c.parse().ok()).filter(|c: &usize| *c > 0).unwrap_or(related::SECTION_ROW_COUNT);
            let ix = Index::build(&db);
            let hubs: Vec<Value> = related::section_rows(&db, &user, sid, day, db::now() / 86400, count).into_iter().map(|hb| {
                let mut v = hub_ix(&db, &user, &hb.identifier, &hb.title, hb.ids, &ix);
                v["context"] = json!(hb.context);
                v["more"] = json!(hb.more);
                v
            }).collect();
            ok(json!({"MediaContainer": {"size": hubs.len(), "librarySectionID": sid, "Hub": hubs}}))
        }
        ("GET", ["hubs", "home", "continueWatching"]) | ("GET", ["hubs", "continueWatching"]) | ("GET", ["hubs", "continueWatching", "items"]) => {
            let db = app.db.lock().unwrap();
            let ids = continue_watching(&db, &user);
            list_resp(&db, &user, &ids, "continueWatching")
        }
        ("GET", ["hubs", "home", "onDeck"]) | ("GET", ["library", "onDeck"]) => {
            let db = app.db.lock().unwrap();
            let ids = on_deck(&db, &user);
            list_resp(&db, &user, &ids, "onDeck")
        }
        ("GET", ["hubs", "home", "recentlyAdded"]) | ("GET", ["library", "recentlyAdded"]) => {
            let db = app.db.lock().unwrap();
            let kind = ctx.param("type").and_then(ItemKind::parse);
            let ids = recently_added(&db, &user, kind, ctx.num("limit").unwrap_or(50) as usize);
            list_resp(&db, &user, &ids, "recentlyAdded")
        }
        ("GET", ["hubs", "search"]) | ("GET", ["library", "search"]) | ("GET", ["search"]) => {
            let q = ctx.param("query").or(ctx.param("q")).unwrap_or("").trim().to_lowercase();
            let db = app.db.lock().unwrap();
            if q.is_empty() { return list_resp(&db, &user, &[], "search"); }
            // Not only titles: genres, the year, the studio, and the people of a movie or show.
            let year: Option<u32> = q.parse().ok().filter(|y| (1800..=2200).contains(y));
            let qn = crate::library::metadata::normalize(&q);
            let words: Vec<&str> = qn.split(' ').filter(|w| !w.is_empty()).collect();
            let by_other = |i: &db::Item| {
                i.genres.iter().any(|g| g.to_lowercase() == q)
                    || year.is_some_and(|y| i.year == Some(y))
                    || (q.len() >= 3 && i.studio.to_lowercase().contains(&q))
                    || (q.len() >= 3 && matches!(i.kind, ItemKind::Album | ItemKind::Track) && match query::field(&db, user.id, i, "artist") {
                        query::FieldValue::Text(v) => v.iter().any(|n| n.to_lowercase().contains(&q)),
                        _ => false,
                    })
                    || (q.len() >= 3 && i.kind != ItemKind::Episode && ["director", "actor", "writer", "producer"].iter().any(|f| match query::field(&db, user.id, i, f) {
                        query::FieldValue::Text(v) => v.iter().any(|n| n.to_lowercase().contains(&q)),
                        _ => false,
                    }))
            };
            // A title and its year ("coup 2014", "coup (2014)"): the rest has to match the title, the year the
            // item's. The whole query still counts as a title too ("Blade Runner 2049").
            let split = title_and_year(&q);
            let split_n = split.as_ref().map(|(t, _)| crate::library::metadata::normalize(t));
            let split_words: Vec<&str> = split_n.as_deref().map(|n| n.split(' ').filter(|w| !w.is_empty()).collect()).unwrap_or_default();
            let rank_of = |i: &db::Item| {
                let whole = title_rank(&q, &qn, &words, &i.title);
                let with_year = split.as_ref().zip(split_n.as_deref())
                    .filter(|((_, y), _)| i.year == Some(*y))
                    .and_then(|((t, _), n)| title_rank(t, n, &split_words, &i.title));
                match (whole, with_year) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) }
            };
            // Best first: see title_rank; 4 is a match by genre, year, studio or person.
            let mut hits: Vec<(u8, &db::Item)> = db.items.values()
                .filter(|i| db.can_see_item(&user, i) && i.kind != ItemKind::Season && !i.hidden())
                .filter_map(|i| match rank_of(i) {
                    Some(r) if r < 4 => Some((r, i)),
                    r => if by_other(i) { Some((4, i)) } else { r.map(|r| (r, i)) },
                })
                .collect();
            // Titles with a typo only when nothing matches better.
            if hits.iter().any(|h| h.0 < 5) { hits.retain(|h| h.0 < 5); }
            hits.sort_by_key(|(r, it)| (*r, matches!(it.kind, ItemKind::Episode | ItemKind::Track), it.sort_title.clone()));
            let mut ids: Vec<u64> = hits.into_iter().map(|(_, it)| it.id).collect();
            ids.truncate(ctx.num("limit").unwrap_or(60) as usize);
            list_resp(&db, &user, &ids, "search")
        }
        _ => { *hit = false; fail(404, "") }
    })
}

/// A search with a year among other words ("coup 2014", "coup (2014)"): the other words and the year.
/// None for a year alone, or no year.
fn title_and_year(q: &str) -> Option<(String, u32)> {
    let toks: Vec<&str> = q.split_whitespace().collect();
    if toks.len() < 2 { return None; }
    let (pos, year) = toks.iter().enumerate().rev().find_map(|(n, t)| {
        let d = t.trim_matches(|c: char| "()[],.".contains(c));
        (d.len() == 4 && d.bytes().all(|b| b.is_ascii_digit())).then(|| d.parse::<u32>().ok()).flatten()
            .filter(|y| (1800..=2200).contains(y)).map(|y| (n, y))
    })?;
    let rest: Vec<&str> = toks.iter().enumerate().filter(|(n, _)| *n != pos).map(|(_, t)| *t).collect();
    Some((rest.join(" "), year))
}

/// How well a title matches the search `q` (lower case; `qn` and `words` are it normalized, see
/// metadata::normalize): 0 the title starts with it, 1 contains it, 2 contains it once umlauts, accents and
/// punctuation are evened out ("Spitzenhaeubchen", "Amelie", "Mission Impossible"), 3 has all its words in
/// any order ("hobbit reise"), 5 has all its words with at most one letter wrong in a long word ("Compliace").
fn title_rank(q: &str, qn: &str, words: &[&str], title: &str) -> Option<u8> {
    use crate::library::metadata::{near, normalize};
    let t = title.to_lowercase();
    if t.starts_with(q) { return Some(0); }
    if t.contains(q) { return Some(1); }
    if words.is_empty() { return None; }
    let tn = normalize(title);
    if tn.contains(qn) { return Some(2); }
    if words.iter().all(|w| tn.contains(w)) { return Some(3); }
    let tw: Vec<&str> = tn.split(' ').collect();
    // A word still being typed counts too: "complia" for "compliance" is in it, "complanc" one letter off its start.
    let close = |w: &str| {
        let n = w.chars().count();
        tn.contains(w) || tw.iter().any(|x| near(w, x) || [n, n + 1].iter().any(|&k| x.chars().count() > k && near(w, &x.chars().take(k).collect::<String>())))
    };
    words.iter().all(|w| close(w)).then_some(5)
}

#[cfg(test)]
mod tests {
    fn rank(q: &str, title: &str) -> Option<u8> {
        let q = q.to_lowercase();
        let qn = crate::library::metadata::normalize(&q);
        let words: Vec<&str> = qn.split(' ').filter(|w| !w.is_empty()).collect();
        super::title_rank(&q, &qn, &words, title)
    }

    #[test]
    fn title_and_year() {
        use super::title_and_year as ty;
        assert_eq!(ty("coup 2014"), Some(("coup".into(), 2014)));
        assert_eq!(ty("coup (2014)"), Some(("coup".into(), 2014)));
        assert_eq!(ty("2014 coup"), Some(("coup".into(), 2014)));
        assert_eq!(ty("blade runner 2049"), Some(("blade runner".into(), 2049)));
        assert_eq!(ty("2014"), None);
        assert_eq!(ty("coup"), None);
        assert_eq!(ty("ocean's 11"), None);
    }

    #[test]
    fn fuzzy_search() {
        assert_eq!(rank("comp", "Compliance"), Some(0));
        assert_eq!(rank("matrix", "The Matrix"), Some(1));
        assert_eq!(rank("Arsen und Spitzenhaeubchen", "Arsen und Spitzenhäubchen"), Some(2));
        assert_eq!(rank("amelie", "Die fabelhafte Welt der Amélie"), Some(2));
        assert_eq!(rank("mission impossible", "Mission: Impossible"), Some(2));
        assert_eq!(rank("hobbit reise", "Der Hobbit – Eine unerwartete Reise"), Some(3));
        assert_eq!(rank("Compliace", "Compliance"), Some(5));
        assert_eq!(rank("complanc", "Compliance"), Some(5));
        assert_eq!(rank("Inteerstellar", "Interstellar"), Some(5));
        // Short words have to be right, and every word has to be found.
        assert_eq!(rank("hoem", "Home Alone"), None);
        assert_eq!(rank("hobbit zug", "Der Hobbit – Eine unerwartete Reise"), None);
        assert_eq!(rank("xyz", "Compliance"), None);
    }
}
