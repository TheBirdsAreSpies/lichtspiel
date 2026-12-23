//! Filtering and sorting, shared by library browsing, smart playlists,
//! playlist contents and the playlist list itself.

use crate::data::db::{now, Db, Item, ItemKind, Playlist, Rule, SmartQuery, User};
use crate::server::Index;
use serde_json::Value;
use std::cmp::Ordering;

/// Every field a rule or a sort can use, with a short description (also
/// returned by GET /api/filters so clients can build rule editors).
pub const ITEM_FIELDS: &[(&str, &str, &str)] = &[
    ("title", "text", "Title"),
    ("kind", "text", "movie, show, season, episode, video, artist, album or track"),
    ("year", "number", "Release year"),
    ("genre", "text", "Genre"),
    ("rating", "number", "Rating 0-10"),
    ("user_rating", "number", "Your own rating 0-10"),
    ("content_rating", "text", "Age rating such as PG-13 or FSK 12"),
    ("studio", "text", "Studio or network"),
    ("summary", "text", "Description"),
    ("show", "text", "Show title (episodes)"),
    ("artist", "text", "Artist (songs and albums)"),
    ("release", "text", "Kind of release: album, ep, single, live, compilation or soundtrack (albums and songs)"),
    ("album", "text", "Album title (songs)"),
    ("track", "number", "Track number (songs)"),
    ("season", "number", "Season number (episodes)"),
    ("episode", "number", "Episode number"),
    ("section", "number", "Library id"),
    ("added_at", "date", "Date added (use in_last_days)"),
    ("last_viewed_at", "date", "Date you last watched it"),
    ("duration", "number", "Length in minutes"),
    ("watched", "bool", "Seen at least once"),
    ("in_progress", "bool", "Started but not finished"),
    ("view_count", "number", "How often you watched it"),
    ("favorite", "bool", "Marked as favorite"),
    ("watchlist", "bool", "On your watchlist"),
    ("container", "text", "File type: mkv, mp4, avi …"),
    ("video_codec", "text", "h264, hevc, av1 …"),
    ("audio_codec", "text", "aac, ac3, dts …"),
    ("resolution", "number", "Picture height in pixels (2160, 1080, 720 …)"),
    ("audio_channels", "number", "2 = stereo, 6 = 5.1"),
    ("audio_language", "text", "Audio language code (eng, ger …)"),
    ("subtitle_language", "text", "Subtitle language code"),
    ("size", "number", "File size in MB"),
    ("decade", "number", "Decade of release (1990, 2000 …)"),
    ("collection", "text", "Collection (film series)"),
    ("director", "text", "Director"),
    ("actor", "text", "Actor"),
    ("writer", "text", "Writer"),
    ("producer", "text", "Producer"),
    ("country", "text", "Country of production"),
    ("network", "text", "TV network (the show's studio)"),
    ("label", "text", "Your own labels"),
    ("edition", "text", "Edition, from {edition-…} in the file name"),
    ("video_resolution", "text", "4k, 1080, 720, 480 or sd"),
    ("hdr", "bool", "HDR picture (HDR10, HLG or HDR10+)"),
    ("hdr10plus", "bool", "HDR10+ picture"),
    ("dovi", "bool", "Dolby Vision picture"),
    ("atmos", "bool", "Dolby Atmos sound"),
    ("subtitle_codec", "text", "srt, ass, pgs …"),
    ("audio_layout", "text", "mono, stereo, 5.1, 7.1 …"),
    ("folder", "text", "Folder the file is in"),
    ("unwatched", "bool", "Not seen yet"),
    ("unwatched_leaves", "bool", "Show or season with episodes not seen yet"),
    ("unmatched", "bool", "No online details found yet"),
    ("duplicate", "bool", "The same movie or episode is in the library more than once (also as several versions of one title)"),
    ("audience_rating", "number", "Audience rating 0-10"),
    ("critic_rating", "number", "Critics' rating 0-10 (Rotten Tomatoes or Metacritic)"),
    ("release_date", "date", "Release date"),
    ("progress", "number", "How far you watched it, percent"),
    ("bitrate", "number", "Bitrate in kbit/s"),
    ("random", "sort", "Random order (sort only)"),
];

/// The filters offered on a library page, per kind of item, in order.
pub const MOVIE_FILTERS: &[&str] = &[
    "genre", "year", "decade", "content_rating", "collection", "director", "actor", "writer", "producer", "country", "studio",
    "video_resolution", "hdr", "dovi", "hdr10plus", "atmos", "unwatched", "in_progress", "unmatched", "video_codec", "audio_codec",
    "subtitle_codec", "audio_layout", "audio_language", "subtitle_language", "edition", "label", "folder", "duplicate",
];
pub const SHOW_FILTERS: &[&str] = &[
    "genre", "year", "content_rating", "network", "country", "collection", "director", "actor", "writer", "producer",
    "unwatched_leaves", "unmatched", "edition", "label",
];
pub const EPISODE_FILTERS: &[&str] = &[
    "year", "collection", "video_resolution", "hdr", "dovi", "hdr10plus", "atmos", "unwatched", "in_progress", "video_codec", "audio_codec",
    "subtitle_codec", "audio_layout", "audio_language", "subtitle_language", "unmatched", "folder", "duplicate",
];
/// Shown only to the server's owner ( adds them when the account is 1).
pub const OWNER_FILTERS: &[&str] = &["label", "folder"];
/// Shown only when the client asks for ?includeAdvanced=1 (the only advanced
/// filter).
pub const ADVANCED_FILTERS: &[&str] = &["duplicate"];

pub const ALBUM_FILTERS: &[&str] = &["genre", "year", "decade", "release", "artist", "label"];
pub const TRACK_FILTERS: &[&str] = &["genre", "year", "decade", "release", "artist", "album", "audio_codec", "unwatched", "label"];

pub fn filters_for(kind: ItemKind) -> &'static [&'static str] {
    match kind {
        ItemKind::Artist => &["label"],
        ItemKind::Album => ALBUM_FILTERS,
        ItemKind::Track => TRACK_FILTERS,
        ItemKind::Show | ItemKind::Season => SHOW_FILTERS,
        ItemKind::Episode => EPISODE_FILTERS,
        _ => MOVIE_FILTERS,
    }
}

/// The names a URL may use for a field (lower case), mapped to this build's fields.
pub fn canonical_field(name: &str) -> &str {
    match name {
        "type" => "kind",
        "videocodec" => "video_codec",
        "audiocodec" => "audio_codec",
        "subtitlecodec" => "subtitle_codec",
        "audiolanguage" => "audio_language",
        "subtitlelanguage" => "subtitle_language",
        "audiolayout" | "audiochannellayout" => "audio_layout",
        "videoresolution" => "video_resolution",
        "contentrating" => "content_rating",
        "inprogress" => "in_progress",
        "unwatchedleaves" => "unwatched_leaves",
        "userrating" => "user_rating",
        "addedat" => "added_at",
        "lastviewedat" => "last_viewed_at",
        "viewcount" => "view_count",
        "location" => "folder",
        "editiontitle" => "edition",
        other => other,
    }
}

/// The name for a picture size: the longer side
/// counts as the width; a size reaches a step when its width or its height
/// does (table, width × height).
pub const RESOLUTION_STEPS: &[(u32, u32, &str)] = &[
    (15360, 8640, "16k"),
    (7680, 4320, "8k"),
    (3776, 2112, "4k"),
    (2688, 1472, "2.7k"),
    (2032, 1072, "2k"),
    (1904, 1072, "1080"),
    (1264, 704, "720"),
    (1008, 560, "576"),
    (848, 464, "480"),
];

pub fn resolution_name(width: u32, height: u32) -> &'static str {
    if width == 0 || height == 0 {
        return "";
    }
    let (w, h) = if width < height { (height, width) } else { (width, height) };
    for (sw, sh, name) in RESOLUTION_STEPS {
        // "2k" is reached by the width alone.
        let reached = if *name == "2k" { w >= *sw } else { w >= *sw || h >= *sh };
        if reached {
            return name;
        }
    }
    "sd"
}

fn layout_name(s: &crate::data::db::Stream) -> String {
    let l = s.channel_layout.split('(').next().unwrap_or("").trim();
    if !l.is_empty() {
        return l.to_string();
    }
    match s.channels {
        0 => String::new(),
        1 => "mono".into(),
        2 => "stereo".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n} channels"),
    }
}

/// The text inside {edition-…} in a file or folder name.
pub fn edition_of(path: &str) -> String {
    let lower = path.to_lowercase();
    let Some(at) = lower.rfind("{edition-") else { return String::new() };
    let rest = &path[at + "{edition-".len()..];
    rest.split('}').next().unwrap_or("").trim().to_string()
}

/// The edition of a movie: set by hand, else the {edition-…} in its file name ("" = none).
pub fn item_edition(item: &Item) -> String {
    item.extra.get("edition").and_then(|v| v.as_str()).map(String::from)
        .unwrap_or_else(|| item.file.as_ref().map(|f| edition_of(&f.path)).unwrap_or_default())
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from).or_else(|| x["name"].as_str().map(String::from))).collect(),
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => vec![],
    }
}

/// Movies and episodes that are in the same library more than once (same
/// title and year, or the same episode of the same season). Worked out once
/// for many items in a row.
fn duplicates(db: &Db) -> std::rc::Rc<std::collections::HashSet<u64>> {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::rc::Rc;
    type Cached = Option<((usize, usize, u64), Rc<HashSet<u64>>)>;
    thread_local! {
        static CACHE: RefCell<Cached> = const { RefCell::new(None) };
    }
    let key = (db as *const Db as usize, db.items.len(), now() / 10);
    if let Some(hit) = CACHE.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
        return hit;
    }
    // The titles in the lists: a merged version is hidden, its title stands for it.
    let set: HashSet<u64> = duplicate_groups(db).into_iter().flatten().filter(|i| db.items.get(i).is_some_and(|x| x.version_of().is_none())).collect();
    let set = Rc::new(set);
    CACHE.with(|c| *c.borrow_mut() = Some((key, set.clone())));
    set
}

/// The copies of one movie or episode that are in the library more than once, a group each (the titles and
/// their merged versions; ids in order): the same title and year in a library, or the same episode of the
/// same season, or a title with versions merged into it. Editions (Director's Cut, Extended …) are meant to
/// be there next to the normal cut and are left out; so is a group all of whose copies were marked "keep
/// them all" (`dup_ok`, set by the duplicates page), until another copy comes.
pub fn duplicate_groups(db: &Db) -> Vec<Vec<u64>> {
    copy_groups(db, false)
}

/// [`duplicate_groups`], with `all` also the groups marked "keep them all".
pub fn copy_groups(db: &Db, all: bool) -> Vec<Vec<u64>> {
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    // (A copy whose file is gone, kept in the trash, is none.)
    let there = |i: &Item| i.file.is_some() && !i.extra.contains_key(crate::library::scanner::MISSING);
    let mut versions: HashMap<u64, Vec<u64>> = HashMap::new();
    for i in db.items.values().filter(|i| there(i) && !i.is_extra()) {
        if let Some(p) = i.version_of().filter(|p| db.items.contains_key(p)) { versions.entry(p).or_default().push(i.id); }
    }
    let mut groups: BTreeMap<(u64, String), BTreeSet<u64>> = BTreeMap::new();
    for i in db.items.values().filter(|i| there(i) && !i.hidden() && item_edition(i).is_empty()) {
        let k = match i.kind {
            // (Not known to be the same one.)
            ItemKind::Episode if crate::library::scanner::unnumbered(i) => continue,
            ItemKind::Episode => match (i.parent_id, i.index) {
                (Some(p), Some(n)) => (p, format!("e{n}")),
                _ => continue,
            },
            ItemKind::Movie | ItemKind::Video => (i.section_id, format!("{}|{}", i.sort_title.to_lowercase(), i.year.unwrap_or(0))),
            _ => continue,
        };
        groups.entry(k).or_default().insert(i.id);
    }
    let mut out: Vec<Vec<u64>> = vec![];
    let mut taken: BTreeSet<u64> = BTreeSet::new();
    let with_versions = |ids: &BTreeSet<u64>| -> BTreeSet<u64> {
        ids.iter().flat_map(|i| std::iter::once(*i).chain(versions.get(i).into_iter().flatten().copied())).collect()
    };
    for g in groups.into_values() {
        let all = with_versions(&g);
        if all.len() > 1 { taken.extend(all.iter().copied()); out.push(all.into_iter().collect()); }
    }
    // A title with versions merged into it, alone under its name (an edition, too).
    let mut mains: Vec<u64> = versions.keys().copied().filter(|m| !taken.contains(m)).collect();
    mains.sort_unstable();
    for m in mains {
        let g: Vec<u64> = with_versions(&BTreeSet::from([m])).into_iter().filter(|i| db.items.get(i).is_some_and(there)).collect();
        if g.len() > 1 { out.push(g); }
    }
    out.retain(|g| all || g.iter().any(|i| db.items.get(i).is_some_and(|x| x.extra.get("dup_ok").and_then(|v| v.as_bool()) != Some(true))));
    out
}

pub const OPERATORS: &[(&str, &str)] = &[
    ("is", "equals"),
    ("is_not", "does not equal"),
    ("contains", "contains the text"),
    ("not_contains", "does not contain the text"),
    ("starts_with", "begins with"),
    ("ends_with", "ends with"),
    ("gt", "greater than"),
    ("gte", "at least"),
    ("lt", "less than"),
    ("lte", "at most"),
    ("between", "between two values [low, high]"),
    ("in_last_days", "within the last N days"),
    ("not_in_last_days", "not within the last N days"),
    ("in", "one of a list"),
];

/// A field's value for one item and one user.
#[derive(Debug, Clone)]
pub enum FieldValue {
    Text(Vec<String>),
    Num(Option<f64>),
    Bool(bool),
}

/// A review score from the stored online ratings, on a scale of 0 to 10 ("93%", "71/100", "7.4/10").
fn score_of(item: &Item, sources: &[&str]) -> Option<f64> {
    let ratings = item.extra.get("ratings")?;
    sources.iter().find_map(|k| {
        let raw = ratings.get(*k)?.get("score")?;
        let text = raw.as_str().map(String::from).unwrap_or_else(|| raw.to_string());
        let n: f64 = text.split(|c: char| !(c.is_ascii_digit() || c == '.')).find(|p| !p.is_empty())?.parse().ok()?;
        Some(if text.contains('%') || text.contains("/100") { n / 10.0 } else { n })
    })
}

/// Days since 1970-01-01 of a civil date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// "2019-04-26" → unix seconds.
pub fn date_to_unix(s: &str) -> Option<f64> {
    let mut p = s.trim().split('-');
    let y: i64 = p.next()?.parse().ok()?;
    let m: u32 = p.next().and_then(|x| x.parse().ok()).unwrap_or(1);
    let d: u32 = p.next().and_then(|x| x.get(..2).unwrap_or(x).parse().ok()).unwrap_or(1);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    Some((days_from_civil(y, m, d) * 86400) as f64)
}

pub fn field(db: &Db, user_id: u64, item: &Item, name: &str) -> FieldValue {
    field_ix(db, None, user_id, item, name)
}

/// The fields that look at every episode below a show or season.
const LEAF_FIELDS: [&str; 4] = ["watched", "in_progress", "unwatched", "unwatched_leaves"];

/// An index of the library's children when one of the rules looks below shows and seasons: built once,
/// so filtering a TV library doesn't search the whole library again for every show.
pub fn index_for(db: &Db, rules: &[Rule]) -> Option<Index> {
    rules.iter().any(|r| LEAF_FIELDS.contains(&r.field.as_str())).then(|| Index::build(db))
}

/// Like [`field`]; with an index the episodes below a show are looked up, not searched for.
pub fn field_ix(db: &Db, ix: Option<&Index>, user_id: u64, item: &Item, name: &str) -> FieldValue {
    use FieldValue::*;
    let leaves_of = |id: u64| ix.map_or_else(|| db.leaves(id), |x| x.leaves(db, id));
    // Looked up only by the fields that need it: building the key for every field of every item was a large part of the cost.
    let view = || db.view(user_id, item.id);
    let file = item.file.as_ref();
    let show = || -> Option<&Item> {
        let season = db.items.get(&item.parent_id?)?;
        match season.kind {
            ItemKind::Season => db.items.get(&season.parent_id?),
            ItemKind::Show => Some(season),
            _ => None,
        }
    };
    // Seasons and episodes share the show's people, collections and country.
    let top = || -> &Item {
        match item.kind {
            ItemKind::Season => item.parent_id.and_then(|p| db.items.get(&p)).unwrap_or(item),
            ItemKind::Episode => show().unwrap_or(item),
            _ => item,
        }
    };
    let inherited = |key: &str| -> Vec<String> {
        let own = str_list(item.extra.get(key));
        if own.is_empty() { str_list(top().extra.get(key)) } else { own }
    };
    let watched_container = |db: &Db| -> (bool, bool) {
        // A show/season counts as watched when every episode is.
        let leaves = leaves_of(item.id);
        if leaves.is_empty() {
            return (false, false);
        }
        let seen = leaves.iter().filter(|l| db.view(user_id, **l).view_count > 0).count();
        (seen == leaves.len(), seen > 0 && seen < leaves.len())
    };
    match name {
        "title" => Text(vec![item.title.clone()]),
        "kind" | "type" => Text(vec![item.kind.as_str().into()]),
        "year" => Num(item.year.map(|y| y as f64)),
        "genre" => Text(item.genres.clone()),
        "rating" => Num(item.rating.map(|r| r as f64)),
        "user_rating" => Num(view().rating.map(|r| r as f64)),
        "content_rating" => Text(vec![item.content_rating.clone()]),
        "studio" => Text(vec![item.studio.clone()]),
        "summary" => Text(vec![item.summary.clone()]),
        "show" => Text(vec![show().map(|s| s.title.clone()).unwrap_or_default()]),
        "artist" => Text(vec![match item.kind {
            ItemKind::Artist => Some(item),
            ItemKind::Album => item.parent_id.and_then(|p| db.items.get(&p)),
            ItemKind::Track => item.parent_id.and_then(|p| db.items.get(&p)).and_then(|a| a.parent_id).and_then(|p| db.items.get(&p)),
            _ => None,
        }.map(|a| a.title.clone()).unwrap_or_default()]),
        "release" => Text(vec![match item.kind {
            ItemKind::Album => Some(item),
            ItemKind::Track => item.parent_id.and_then(|p| db.items.get(&p)),
            _ => None,
        }.map(|a| a.extra.get("release").and_then(|r| r.as_str()).unwrap_or("album").to_string()).unwrap_or_default()]),
        "album" => Text(vec![match item.kind {
            ItemKind::Album => Some(item),
            ItemKind::Track => item.parent_id.and_then(|p| db.items.get(&p)),
            _ => None,
        }.map(|a| a.title.clone()).unwrap_or_default()]),
        "track" => Num(if item.kind == ItemKind::Track { item.index.map(|v| v as f64) } else { None }),
        "season" => Num(match item.kind {
            ItemKind::Season => item.index.map(|v| v as f64),
            ItemKind::Episode => item.parent_id.and_then(|p| db.items.get(&p)).and_then(|s| s.index).map(|v| v as f64),
            _ => None,
        }),
        "episode" => Num(if item.kind == ItemKind::Episode { item.index.map(|v| v as f64) } else { None }),
        "section" => Num(Some(item.section_id as f64)),
        "added_at" => Num(Some(item.added_at as f64)),
        "audience_rating" => Num(item.rating.map(|r| r as f64).or_else(|| score_of(top(), &["imdb", "tmdb"]))),
        "critic_rating" => Num(score_of(top(), &["rotten_tomatoes", "metacritic"])),
        "release_date" => Num(item.extra.get("originally_available").and_then(|v| v.as_str()).and_then(date_to_unix).or(item.year.map(|y| (days_from_civil(y as i64, 1, 1) * 86400) as f64))),
        "progress" => Num(if item.duration_ms > 0 && view().view_offset_ms > 0 { Some(view().view_offset_ms as f64 * 100.0 / item.duration_ms as f64) } else { None }),
        "bitrate" => Num(file.map(|f| (f.bitrate / 1000) as f64).filter(|b| *b > 0.0)),
        "last_viewed_at" => Num(if view().last_viewed_at > 0 { Some(view().last_viewed_at as f64) } else { None }),
        "duration" => Num(Some(item.duration_ms as f64 / 60000.0)),
        "watched" => Bool(if item.kind.playable() { view().view_count > 0 } else { watched_container(db).0 }),
        "in_progress" => Bool(if item.kind.playable() {
            view().view_offset_ms > 0
        } else {
            watched_container(db).1
        }),
        "unwatched" => Bool(if item.kind.playable() { view().view_count == 0 } else { !watched_container(db).0 }),
        "unwatched_leaves" => Bool(if item.kind.playable() {
            view().view_count == 0
        } else {
            leaves_of(item.id).iter().any(|l| db.view(user_id, *l).view_count == 0)
        }),
        "decade" => Num(item.year.or(top().year).map(|y| (y / 10 * 10) as f64)),
        "collection" => Text(inherited("collections")),
        "director" => Text(inherited("directors")),
        "writer" => Text(inherited("writers")),
        "producer" => Text(inherited("producers")),
        "country" => Text(inherited("countries")),
        "actor" => Text(inherited("cast")),
        "label" => Text(str_list(item.extra.get("labels"))),
        "network" => Text(vec![top().studio.clone()]),
        "edition" => Text({
            let e = item.extra.get("edition").and_then(|v| v.as_str()).map(String::from)
                .unwrap_or_else(|| file.map(|f| edition_of(&f.path)).unwrap_or_default());
            if e.is_empty() { vec![] } else { vec![e] }
        }),
        "unmatched" => Bool({
            let t = top();
            matches!(t.kind, ItemKind::Movie | ItemKind::Show) && !t.extra.contains_key("metadata_source")
        }),
        "duplicate" => Bool(duplicates(db).contains(&item.id)),
        "video_resolution" => Text(file.and_then(|f| f.video()).map(|v| resolution_name(v.width, v.height)).filter(|r| !r.is_empty()).map(|r| vec![r.to_string()]).unwrap_or_default()),
        "hdr" => Bool(file.and_then(|f| f.video()).is_some_and(|v| v.is_hdr())),
        "hdr10plus" => Bool(file.and_then(|f| f.video()).is_some_and(|v| v.hdr10plus)),
        "dovi" => Bool(file.and_then(|f| f.video()).is_some_and(|v| v.dovi)),
        "atmos" => Bool(file.is_some_and(|f| f.streams.iter().any(|s| s.kind == "audio" && s.is_atmos()))),
        "subtitle_codec" => Text(file.map(|f| {
            let mut v: Vec<String> = f.streams.iter().filter(|s| s.kind == "subtitle").map(|s| s.codec.clone()).collect();
            v.extend(f.external_subtitles.iter().filter_map(|p| p.rsplit('.').next().map(|e| e.to_lowercase())));
            v
        }).unwrap_or_default()),
        "audio_layout" => Text(file.map(|f| f.streams.iter().filter(|s| s.kind == "audio").map(layout_name).filter(|s| !s.is_empty()).collect()).unwrap_or_default()),
        "folder" => Text(file.and_then(|f| std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().to_string())).into_iter().collect()),
        "view_count" => Num(Some(view().view_count as f64)),
        "favorite" => Bool(view().favorite),
        "watchlist" => Bool(view().watchlist_at > 0),
        "container" => Text(vec![file.map(|f| f.container.clone()).unwrap_or_default()]),
        "video_codec" => Text(vec![file.and_then(|f| f.video()).map(|v| v.codec.clone()).unwrap_or_default()]),
        "audio_codec" => Text(file.map(|f| f.streams.iter().filter(|s| s.kind == "audio").map(|s| s.codec.clone()).collect()).unwrap_or_default()),
        "resolution" => Num(file.and_then(|f| f.video()).map(|v| v.height as f64)),
        "audio_channels" => Num(file.and_then(|f| f.audio()).map(|a| a.channels as f64)),
        "audio_language" => Text(file.map(|f| f.streams.iter().filter(|s| s.kind == "audio").map(|s| s.language.clone()).collect()).unwrap_or_default()),
        "subtitle_language" => Text(file.map(|f| f.streams.iter().filter(|s| s.kind == "subtitle").map(|s| s.language.clone()).collect()).unwrap_or_default()),
        "size" => Num(file.map(|f| f.size as f64 / 1_048_576.0)),
        other => {
            // Plugin-provided fields live in `extra`.
            match item.extra.get(other) {
                Some(Value::Number(n)) => Num(n.as_f64()),
                Some(Value::Bool(b)) => Bool(*b),
                Some(Value::String(s)) => Text(vec![s.clone()]),
                Some(Value::Array(a)) => Text(a.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).collect()),
                _ => Text(vec![]),
            }
        }
    }
}

fn as_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(*b as u8 as f64),
        _ => None,
    }
}

fn as_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => matches!(s.to_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        _ => false,
    }
}

fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.to_lowercase(),
        Value::Null => String::new(),
        other => other.to_string().to_lowercase(),
    }
}

pub fn rule_matches(db: &Db, ix: Option<&Index>, user_id: u64, item: &Item, rule: &Rule) -> bool {
    let fv = field_ix(db, ix, user_id, item, &rule.field);
    let op = rule.op.as_str();
    let days = |d: &Value| as_num(d).unwrap_or(0.0) * 86400.0;
    match fv {
        FieldValue::Bool(b) => match op {
            "is_not" => b != as_bool(&rule.value),
            _ => b == as_bool(&rule.value),
        },
        FieldValue::Num(n) => {
            if op == "in_last_days" {
                return n.is_some_and(|n| n >= now() as f64 - days(&rule.value));
            }
            if op == "not_in_last_days" {
                return n.is_none_or(|n| n < now() as f64 - days(&rule.value));
            }
            if op == "between" {
                let (lo, hi) = match &rule.value {
                    Value::Array(a) if a.len() == 2 => (as_num(&a[0]), as_num(&a[1])),
                    Value::String(s) if s.contains(',') || s.contains('-') => {
                        let mut p = s.split([',', '-']);
                        (p.next().and_then(|x| x.trim().parse().ok()), p.next().and_then(|x| x.trim().parse().ok()))
                    }
                    _ => (None, None),
                };
                return matches!((n, lo, hi), (Some(n), Some(lo), Some(hi)) if n >= lo && n <= hi);
            }
            if op == "in" {
                let list: Vec<f64> = match &rule.value {
                    Value::Array(a) => a.iter().filter_map(as_num).collect(),
                    Value::String(s) => s.split(',').filter_map(|x| x.trim().parse().ok()).collect(),
                    v => as_num(v).into_iter().collect(),
                };
                return n.is_some_and(|n| list.iter().any(|x| (x - n).abs() < 1e-9));
            }
            let Some(target) = as_num(&rule.value) else {
                // "is empty" style rule: value null means "has no value".
                return match op {
                    "is_not" => n.is_some(),
                    _ => n.is_none(),
                };
            };
            let Some(n) = n else { return op == "is_not" };
            match op {
                "is" => (n - target).abs() < 1e-9,
                "is_not" => (n - target).abs() >= 1e-9,
                "gt" => n > target,
                "gte" => n >= target,
                "lt" => n < target,
                "lte" => n <= target,
                _ => false,
            }
        }
        FieldValue::Text(values) => {
            let values: Vec<String> = values.iter().map(|v| v.to_lowercase()).collect();
            let wanted: Vec<String> = match &rule.value {
                Value::Array(a) => a.iter().map(as_text).collect(),
                v if op == "in" => as_text(v).split(',').map(|s| s.trim().to_string()).collect(),
                v => vec![as_text(v)],
            };
            let any = |f: &dyn Fn(&str, &str) -> bool| values.iter().any(|v| wanted.iter().any(|w| f(v, w)));
            match op {
                "is" | "in" => any(&|v, w| v == w),
                "is_not" => !any(&|v, w| v == w),
                "contains" => any(&|v, w| v.contains(w)),
                "not_contains" => !any(&|v, w| v.contains(w)),
                "starts_with" => any(&|v, w| v.starts_with(w)),
                "ends_with" => any(&|v, w| v.ends_with(w)),
                "gt" => any(&|v, w| v > w),
                "lt" => any(&|v, w| v < w),
                _ => false,
            }
        }
    }
}

/// `ix`: from [`index_for`] when many items are checked against the same rules.
pub fn matches_all(db: &Db, ix: Option<&Index>, user_id: u64, item: &Item, rules: &[Rule], match_all: bool) -> bool {
    if rules.is_empty() {
        return true;
    }
    if match_all {
        rules.iter().all(|r| rule_matches(db, ix, user_id, item, r))
    } else {
        rules.iter().any(|r| rule_matches(db, ix, user_id, item, r))
    }
}

fn cmp_field(a: &FieldValue, b: &FieldValue) -> Ordering {
    use FieldValue::*;
    match (a, b) {
        (Num(x), Num(y)) => match (x, y) {
            (Some(x), Some(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            _ => Ordering::Equal,
        },
        (Bool(x), Bool(y)) => x.cmp(y),
        (Text(x), Text(y)) => {
            let xs = x.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let ys = y.first().map(|s| s.to_lowercase()).unwrap_or_default();
            xs.cmp(&ys)
        }
        _ => Ordering::Equal,
    }
}

/// Parses "added_at:desc,title" into [("added_at", desc=true), ("title", false)].
pub fn parse_sort(sort: &str) -> Vec<(String, bool)> {
    sort.split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (f, dir) = s.split_once(':').unwrap_or((s, "asc"));
            let f = f.trim();
            let (f, desc) = match f.strip_prefix('-') {
                Some(rest) => (rest, true),
                None => (f, dir.eq_ignore_ascii_case("desc")),
            };
            let f = match f {
                "originally_available" | "originallyavailableat" => "release_date",
                "rated" | "rating_by_you" => "user_rating",
                "plays" | "play_count" | "viewcount" => "view_count",
                "viewed" | "date_viewed" | "lastviewedat" => "last_viewed_at",
                "addedat" | "date_added" => "added_at",
                "audiencerating" => "audience_rating",
                "criticrating" => "critic_rating",
                other => other,
            };
            (f.to_string(), desc)
        })
        .collect()
}

fn hash_mix(x: u64, seed: u64) -> u64 {
    let mut z = x.wrapping_add(seed).wrapping_mul(0x9E3779B97F4A7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z ^ (z >> 31)
}

pub fn sort_items(db: &Db, user_id: u64, ids: &mut Vec<u64>, sort: &str) {
    let keys = parse_sort(sort);
    if keys.is_empty() {
        return;
    }
    let seed = now() / 3600; // random order changes once an hour
    use std::collections::HashMap;
    // What each key sorts by is worked out once per item here, not again at every comparison
    // (that was a watch-state copy and some strings per comparison: slow on big libraries).
    enum Key {
        Random,
        Title,
        Episode(HashMap<u64, (String, i64)>),
        Field(HashMap<u64, FieldValue>),
    }
    let per_item = |f: &mut dyn FnMut(&Item) -> Option<()>| {
        for id in ids.iter() {
            if let Some(it) = db.items.get(id) { f(it); }
        }
    };
    let prepared: Vec<Key> = keys
        .iter()
        .map(|(f, _)| match f.as_str() {
            "random" => Key::Random,
            "title" => Key::Title,
            "episode_order" | "index" => {
                let mut m = HashMap::new();
                per_item(&mut |i: &Item| {
                    let s = match field(db, user_id, i, "season") {
                        FieldValue::Num(n) => n.unwrap_or(0.0),
                        _ => 0.0,
                    };
                    m.insert(i.id, (sort_show(db, i), (s * 10000.0) as i64 + i.index.unwrap_or(0) as i64));
                    Some(())
                });
                Key::Episode(m)
            }
            other => {
                let mut m = HashMap::new();
                let ix = LEAF_FIELDS.contains(&other).then(|| Index::build(db));
                per_item(&mut |i: &Item| { m.insert(i.id, field_ix(db, ix.as_ref(), user_id, i, other)); Some(()) });
                Key::Field(m)
            }
        })
        .collect();
    ids.sort_by(|a, b| {
        let (Some(ia), Some(ib)) = (db.items.get(a), db.items.get(b)) else {
            return Ordering::Equal;
        };
        for ((_, desc), key) in keys.iter().zip(&prepared) {
            let o = match key {
                Key::Random => hash_mix(*a, seed).cmp(&hash_mix(*b, seed)),
                Key::Title => ia.sort_title.cmp(&ib.sort_title),
                Key::Episode(m) => m[a].cmp(&m[b]),
                Key::Field(m) => {
                    let (x, y) = (&m[a], &m[b]);
                    // Items without a value come last, whichever way it is sorted.
                    let empty = |v: &FieldValue| matches!(v, FieldValue::Num(None)) || matches!(v, FieldValue::Text(t) if t.iter().all(|s| s.is_empty()));
                    match (empty(x), empty(y)) {
                        (true, true) => Ordering::Equal,
                        (true, false) => return Ordering::Greater,
                        (false, true) => return Ordering::Less,
                        _ => cmp_field(x, y),
                    }
                }
            };
            let o = if *desc { o.reverse() } else { o };
            if o != Ordering::Equal {
                return o;
            }
        }
        ia.sort_title.cmp(&ib.sort_title)
    });
}

fn sort_show(db: &Db, i: &Item) -> String {
    match field(db, 0, i, "show") {
        FieldValue::Text(t) => t.first().cloned().unwrap_or_default().to_lowercase(),
        _ => String::new(),
    }
}

/// Runs a smart query for one user: only libraries they may see, only
/// playable items unless the rules ask for shows or seasons.
pub fn run_smart(db: &Db, user: &User, q: &SmartQuery) -> Vec<u64> {
    let asks_container = q.rules.iter().any(|r| {
        (r.field == "kind" || r.field == "type")
            && as_text(&r.value).split(',').any(|k| matches!(k.trim(), "show" | "season"))
    });
    let ix = index_for(db, &q.rules);
    let mut ids: Vec<u64> = db
        .items
        .values()
        .filter(|i| db.can_see_item(user, i))
        .filter(|i| q.sections.is_empty() || q.sections.contains(&i.section_id))
        .filter(|i| (i.kind.playable() || asks_container) && !i.hidden())
        .filter(|i| matches_all(db, ix.as_ref(), user.id, i, &q.rules, q.match_all))
        .map(|i| i.id)
        .collect();
    sort_items(db, user.id, &mut ids, if q.sort.is_empty() { "title" } else { &q.sort });
    if let Some(limit) = q.limit {
        ids.truncate(limit);
    }
    ids
}

/// The items a playlist holds right now for this user.
pub fn playlist_items(db: &Db, user: &User, p: &Playlist) -> Vec<u64> {
    match (&p.kind, &p.query) {
        (crate::data::db::PlaylistKind::Smart, Some(q)) => run_smart(db, user, q),
        _ => p
            .items
            .iter()
            .copied()
            .filter(|id| db.items.get(id).is_some_and(|i| db.can_see_item(user, i)))
            .collect(),
    }
}

/// Turns URL query parameters into rules. Supported forms:
///   genre=Drama            (is)
///   year>=2000  year<=2010 (written year%3E=2000 when encoded; gte / lte)
///   title~=matrix          (contains)
///   kind!=episode          (is_not)
///   rating.gt=7            (any operator after a dot)
pub fn rules_from_params(params: &[(String, String)]) -> Vec<Rule> {
    const RESERVED: &[&str] = &[
        "sort", "limit", "offset", "start", "size", "token", "match", "q", "query",
        "smart", "playlisttype", "owner", "includecollections", "container-start", "container-size",
        "filter", "includeadvanced", "includemeta", "includeguids",
    ];
    let mut rules = vec![];
    for (k, v) in params {
        let lk = k.to_lowercase();
        if RESERVED.contains(&lk.as_str()) {
            continue;
        }
        let (fieldname, op) = if let Some(f) = lk.strip_suffix('>') {
            (f.trim_end_matches('>').to_string(), "gte")
        } else if let Some(f) = lk.strip_suffix('<') {
            (f.trim_end_matches('<').to_string(), "lte")
        } else if let Some(f) = lk.strip_suffix('!') {
            (f.to_string(), "is_not")
        } else if let Some(f) = lk.strip_suffix('~') {
            (f.to_string(), "contains")
        } else if let Some((f, o)) = lk.split_once('.') {
            (f.to_string(), OPERATORS.iter().find(|x| x.0 == o).map(|x| x.0).unwrap_or("is"))
        } else {
            (lk.clone(), "is")
        };
        let mut fieldname = canonical_field(&fieldname).to_string();
        // The resolution filter uses names (4k, 1080, sd); a number stays a picture height.
        if fieldname == "resolution" && v.split(',').any(|x| x.trim().parse::<f64>().is_err()) {
            fieldname = "video_resolution".into();
        }
        let value = if v.contains(',') && (op == "is" || op == "in") {
            return_rules_in(&mut rules, &fieldname, v);
            continue;
        } else {
            Value::String(v.clone())
        };
        rules.push(Rule { field: fieldname, op: op.into(), value });
    }
    rules
}

fn return_rules_in(rules: &mut Vec<Rule>, field: &str, v: &str) {
    rules.push(Rule { field: field.into(), op: "in".into(), value: Value::String(v.into()) });
}

/// Which part of a library's filters is asked for.
#[derive(Clone, Copy, PartialEq)]
pub enum FilterPart<'a> {
    /// Every filter with all its values.
    All,
    /// Every filter, the yes/no ones counted, the others without values (`"values": null`): what the panel
    /// needs to open, as Plex does it; the values of one come with [`FilterPart::One`] when it is chosen.
    Kinds,
    /// Only this filter, with its values.
    One(&'a str),
}

/// The part of the filters an address asks for: ?filter=genre for one, ?values=0 for the kinds only.
pub fn filter_part<'a>(filter: Option<&'a str>, values: Option<&str>) -> FilterPart<'a> {
    match (filter.filter(|f| !f.is_empty()), values) {
        (Some(f), _) => FilterPart::One(f),
        (None, Some("0") | Some("false")) => FilterPart::Kinds,
        _ => FilterPart::All,
    }
}

/// For a library page: every filter offered for this kind of
/// item, with the values found and how many items have each.
#[cfg(test)]
pub fn section_filters(db: &Db, user_id: u64, items: &[&Item], kind: ItemKind, owner: bool, advanced: bool) -> Vec<Value> {
    section_filters_part(db, user_id, items, kind, owner, advanced, FilterPart::All)
}

/// Like [`section_filters`], only the part asked for.
pub fn section_filters_part(db: &Db, user_id: u64, items: &[&Item], kind: ItemKind, owner: bool, advanced: bool, part: FilterPart) -> Vec<Value> {
    use std::collections::{BTreeMap, HashMap};
    let label = |f: &'static str| -> &'static str { ITEM_FIELDS.iter().find(|x| x.0 == f).map(|x| x.2).unwrap_or(f) };
    let is_bool_field = |f: &str| ITEM_FIELDS.iter().any(|x| x.0 == f && x.1 == "bool");
    let wanted = |f: &str| match part { FilterPart::One(o) => o == f, _ => true };
    let mut out = vec![];
    // The filters that look at the episodes below a show are looked up in an index made once;
    // searching the whole library for every show took seconds.
    let ix = filters_for(kind).iter().any(|f| LEAF_FIELDS.contains(f) && wanted(f)).then(|| Index::build(db));
    for f in filters_for(kind) {
        if (!owner && OWNER_FILTERS.contains(f)) || (!advanced && ADVANCED_FILTERS.contains(f)) || !wanted(f) {
            continue;
        }
        if part == FilterPart::Kinds && !is_bool_field(f) {
            out.push(serde_json::json!({
                "filter": f,
                "title": label(f),
                "type": if *f == "decade" || *f == "year" { "integer" } else { "string" },
                "advanced": ADVANCED_FILTERS.contains(f),
                "count": null,
                "values": null,
            }));
            continue;
        }
        // Counted by the value in lower case (one key per value, sorted once at the end): a large movie library
        // has tens of thousands of actors, and three copies of each name per title made the panel slow to open.
        let mut counts: HashMap<String, (String, usize, u64)> = HashMap::new();
        let mut nums: BTreeMap<i64, (String, usize)> = BTreeMap::new();
        let mut is_bool = false;
        let mut yes = 0;
        for (row, it) in items.iter().enumerate() {
            let row = row as u64 + 1;
            match field_ix(db, ix.as_ref(), user_id, it, f) {
                FieldValue::Bool(b) => {
                    is_bool = true;
                    yes += b as usize;
                }
                FieldValue::Num(Some(n)) => {
                    nums.entry(n.round() as i64).or_insert_with(|| (format!("{n}"), 0)).1 += 1;
                }
                FieldValue::Num(None) => {}
                FieldValue::Text(vals) => {
                    for v in vals {
                        let v = v.trim();
                        if v.is_empty() {
                            continue;
                        }
                        // The last row that counted it: the same value twice on one title counts once.
                        let e = counts.entry(v.to_lowercase()).or_insert_with(|| (v.to_string(), 0, 0));
                        if e.2 != row {
                            e.2 = row;
                            e.1 += 1;
                        }
                    }
                }
            }
        }
        let mut values: Vec<(String, usize)> = if nums.is_empty() {
            let mut keyed: Vec<(String, (String, usize, u64))> = counts.into_iter().collect();
            keyed.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            keyed.into_iter().map(|(_, (v, n, _))| (v, n)).collect()
        } else {
            nums.into_values().collect()
        };
        if *f == "year" || *f == "decade" {
            values.reverse();
        }
        if *f == "collection" {
            let min = db.settings.collection_min_items.max(1) as usize;
            values.retain(|(_, n)| *n >= min);
        }
        if *f == "video_resolution" {
            let rank = |v: &str| RESOLUTION_STEPS.iter().position(|x| x.2 == v).unwrap_or(RESOLUTION_STEPS.len());
            values.sort_by_key(|(v, _)| rank(v));
        }
        out.push(serde_json::json!({
            "filter": f,
            "title": label(f),
            "type": if is_bool { "boolean" } else if *f == "decade" || *f == "year" { "integer" } else { "string" },
            "advanced": ADVANCED_FILTERS.contains(f),
            "count": if is_bool { Some(yes) } else { None },
            "values": values.iter().map(|(v, c)| serde_json::json!({"value": v, "count": c})).collect::<Vec<_>>(),
        }));
    }
    out
}

/// Filter and sort for the list of playlists.
pub fn playlist_matches(p: &Playlist, user: &User, params: &[(String, String)], item_count: usize) -> bool {
    for (k, v) in params {
        let v = v.to_lowercase();
        let ok = match k.to_lowercase().as_str() {
            "smart" => (p.kind == crate::data::db::PlaylistKind::Smart) == (v == "1" || v == "true"),
            "kind" => match v.as_str() {
                "default" => p.is_default(),
                "smart" => p.kind == crate::data::db::PlaylistKind::Smart && !p.is_default(),
                "manual" | "regular" => p.kind == crate::data::db::PlaylistKind::Manual,
                _ => true,
            },
            "default" => p.is_default() == (v == "1" || v == "true"),
            "title" | "q" | "query" => p.title.to_lowercase().contains(&v),
            "owner" => match v.as_str() {
                "me" => p.owner_id == user.id,
                "others" => p.owner_id != user.id && p.owner_id != 0,
                "server" => p.owner_id == 0,
                n => n.parse::<u64>().map(|n| n == p.owner_id).unwrap_or(true),
            },
            "shared" => p.shared == (v == "1" || v == "true"),
            "pinned" => p.pinned == (v == "1" || v == "true"),
            "min_items" | "item_count>" => v.parse::<usize>().map(|n| item_count >= n).unwrap_or(true),
            "max_items" | "item_count<" => v.parse::<usize>().map(|n| item_count <= n).unwrap_or(true),
            "playlisttype" => v == "video" || v.is_empty(),
            "section" => true,
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

pub fn sort_playlists(list: &mut [(Playlist, usize, u64)], sort: &str) {
    let keys = parse_sort(if sort.is_empty() { "pinned:desc,title" } else { sort });
    list.sort_by(|(a, ca, da), (b, cb, db_)| {
        for (f, desc) in &keys {
            let o = match f.as_str() {
                "title" => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                "created_at" | "added_at" => a.created_at.cmp(&b.created_at),
                "updated_at" => a.updated_at.cmp(&b.updated_at),
                "item_count" | "leaf_count" | "size" => ca.cmp(cb),
                "duration" => da.cmp(db_),
                "kind" | "smart" => (a.kind as u8).cmp(&(b.kind as u8)),
                "pinned" => a.pinned.cmp(&b.pinned),
                "owner" => a.owner_id.cmp(&b.owner_id),
                _ => Ordering::Equal,
            };
            let o = if *desc { o.reverse() } else { o };
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::db::{MediaFile, Stream};
    use serde_json::json;

    fn item(id: u64, title: &str, year: u32, extra: Value) -> Item {
        serde_json::from_value(json!({"id": id, "section_id": 1, "kind": "movie", "title": title, "sort_title": title.to_lowercase(),
            "year": year, "added_at": 0, "updated_at": 0, "extra": extra})).unwrap()
    }

    /// A TV library of `n` shows × 2 seasons × 10 episodes next to some movies.
    fn tv_library(n: usize, movies: usize) -> (Db, Vec<u64>) {
        let mut db = Db::default();
        let mut id = 0;
        let mut next = |db: &mut Db, kind: &str, section: u64, parent: Option<u64>, index: u64| {
            id += 1;
            let it: Item = serde_json::from_value(json!({"id": id, "section_id": section, "kind": kind, "title": format!("{kind} {id}"),
                "sort_title": format!("{kind} {id}"), "parent_id": parent, "index": index, "added_at": 0, "updated_at": 0})).unwrap();
            db.items.insert(id, it);
            id
        };
        let mut shows = vec![];
        for s in 0..n {
            let show = next(&mut db, "show", 2, None, 0);
            shows.push(show);
            for n in 1..=2 {
                let season = next(&mut db, "season", 2, Some(show), n);
                for e in 1..=10 {
                    let ep = next(&mut db, "episode", 2, Some(season), e);
                    // Every other show is watched to the end.
                    if s % 2 == 0 { db.view_mut(1, ep).view_count = 1; }
                }
            }
        }
        for _ in 0..movies { next(&mut db, "movie", 1, None, 0); }
        (db, shows)
    }

    #[test]
    fn a_collection_on_the_home_page_is_a_pinned_playlist_in_year_order() {
        let mut db = Db::default();
        for (id, title, year, cols) in [(1, "Part 2", 2002, json!(["Saga"])), (2, "Part 1", 1999, json!(["Saga"])), (3, "Other", 2000, json!([]))] {
            db.items.insert(id, item(id, title, year, json!({"collections": cols})));
        }
        db.next_id = 10;
        db.playlists.clear();
        let admin: User = serde_json::from_value(json!({"id": 1, "username": "a", "admin": true, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
        assert!(!db.collection_on_home(1, 1, "Saga"));
        assert!(db.set_collection_on_home(1, 1, "Saga", true));
        assert!(!db.set_collection_on_home(1, 1, "Saga", true));
        assert!(db.collection_on_home(1, 1, "Saga"));
        assert!(!db.collection_on_home(2, 1, "Saga"));
        assert_eq!(db.playlists.len(), 1);
        assert_eq!(playlist_items(&db, &admin, &db.playlists[0]), vec![2, 1]);
        // Taken off on the playlist's page and put on again: still one playlist.
        db.playlists[0].pinned = false;
        assert!(!db.collection_on_home(1, 1, "Saga"));
        assert!(db.set_collection_on_home(1, 1, "Saga", true));
        assert_eq!(db.playlists.len(), 1);
        assert!(db.set_collection_on_home(1, 1, "Saga", false));
        assert!(db.playlists.is_empty());
    }

    #[test]
    fn top_rated_holds_movies_and_shows_not_single_episodes() {
        let (mut db, shows) = tv_library(2, 2);
        for it in db.items.values_mut() {
            it.rating = Some(match it.kind { ItemKind::Episode => 9.5, ItemKind::Show => 8.5, _ => 8.2 });
        }
        let low = db.items.values().filter(|i| i.kind == ItemKind::Movie).map(|i| i.id).max().unwrap();
        db.items.get_mut(&low).unwrap().rating = Some(7.0);
        // A server from before: "Top Rated" had only the rating rule.
        db.ensure_default_playlists();
        let p = db.playlists.iter_mut().find(|p| p.default_key.as_deref() == Some("top_rated")).unwrap();
        p.query.as_mut().unwrap().rules.retain(|r| r.field == "rating");
        db.after_load();
        let admin: User = serde_json::from_value(json!({"id": 1, "username": "a", "admin": true, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
        let p = db.playlists.iter().find(|p| p.default_key.as_deref() == Some("top_rated")).unwrap();
        let ids = playlist_items(&db, &admin, p);
        let kinds: Vec<ItemKind> = ids.iter().map(|i| db.items[i].kind.clone()).collect();
        let mut first: Vec<u64> = ids[..2].to_vec();
        first.sort();
        assert_eq!(first, shows);
        assert_eq!(kinds, vec![ItemKind::Show, ItemKind::Show, ItemKind::Movie]);
    }

    #[test]
    fn versions_of_an_episode_are_not_listed_or_counted_as_episodes() {
        let (mut db, shows) = tv_library(1, 0);
        let season = db.children(shows[0])[0].id;
        let eps: Vec<u64> = db.children(season).iter().map(|e| e.id).collect();
        assert_eq!(eps.len(), 10);
        // Episode 2 got a second file, merged under it as a version.
        let extra = db.items[&eps[1]].clone();
        let mut v = extra;
        v.id = 9999;
        v.extra.insert("version_of".into(), json!(eps[1]));
        db.items.insert(9999, v);
        assert_eq!(db.children(season).len(), 10, "the version was listed as an episode");
        assert_eq!(db.leaves(shows[0]).len(), 20, "the version was counted as an episode");
        let ix = crate::server::Index::build(&db);
        assert_eq!(ix.leaves(&db, shows[0]).len(), 20, "the index counted the version as an episode");
        // A version whose main title is gone is a title of its own again.
        db.items.remove(&eps[1]);
        assert_eq!(db.children(season).len(), 10);
    }

    #[test]
    fn show_filters_agree_with_and_without_the_index() {
        let (mut db, shows) = tv_library(4, 3);
        // Show 3: one episode watched (in progress, not watched, has unwatched episodes).
        let ep = db.leaves(shows[1])[0];
        db.view_mut(1, ep).view_count = 1;
        for field in LEAF_FIELDS {
            for v in ["1", "0"] {
                let rules = rules_from_params(&[(field.to_string(), v.to_string())]);
                let ix = index_for(&db, &rules);
                assert!(ix.is_some());
                let with: Vec<bool> = shows.iter().map(|s| matches_all(&db, ix.as_ref(), 1, &db.items[s], &rules, true)).collect();
                let without: Vec<bool> = shows.iter().map(|s| matches_all(&db, None, 1, &db.items[s], &rules, true)).collect();
                assert_eq!(with, without, "{field}={v}");
            }
        }
    }

    /// `cargo test --release --no-default-features -- --ignored --nocapture unwatched_filter_cost`
    #[test]
    #[ignore]
    fn unwatched_filter_cost() {
        // 500 shows next to 38,500 movies: 50k items.
        let (db, shows) = tv_library(500, 38_500);
        for field in ["unwatched_leaves", "unwatched"] {
            let rules = rules_from_params(&[(field.to_string(), "1".to_string())]);
            let mut times = vec![];
            let mut kept = 0;
            for _ in 0..5 {
                let t0 = std::time::Instant::now();
                let mut ids = shows.clone();
                let ix = index_for(&db, &rules);
                ids.retain(|i| db.items.get(i).is_some_and(|it| matches_all(&db, ix.as_ref(), 1, it, &rules, true)));
                times.push(t0.elapsed());
                kept = ids.len();
            }
            times.sort();
            println!("unwatched_filter_cost {field}: {:?} (median of 5), {kept} of {} shows kept", times[2], shows.len());
            assert_eq!(kept, 250);
        }
    }

    #[test]
    fn editions_are_not_duplicates() {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 9, "settings": crate::data::db::Settings::default(),
            "sections": [], "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        let file = |p: &str| Some(MediaFile { path: p.into(), ..Default::default() });
        let mut dune = item(1, "Dune", 2021, json!({}));
        dune.file = file("/m/Dune (2021).mkv");
        let mut ext = item(2, "Dune", 2021, json!({}));
        ext.file = file("/m/Dune (2021) {edition-Extended}.mkv");
        let (mut a, mut b) = (item(3, "Exit 8", 2025, json!({})), item(4, "Exit 8", 2025, json!({})));
        a.file = file("/m/Exit.8.WebRip.mkv");
        b.file = file("/m/Exit.8.BD.mkv");
        let (mut heat, mut heat_v) = (item(5, "Heat", 1995, json!({})), item(6, "Heat", 1995, json!({"version_of": 5})));
        heat.file = file("/m/Heat.mkv");
        heat_v.file = file("/m/Heat.4k.mkv");
        for i in [dune, ext, a, b, heat, heat_v] { db.items.insert(i.id, i); }
        let dups = duplicates(&db);
        let mut ids: Vec<u64> = dups.iter().copied().collect();
        ids.sort();
        // The two Exit 8 files and Heat (which has a merged version); Dune and its edition are not duplicates.
        assert_eq!(ids, vec![3, 4, 5]);
    }

    #[test]
    fn every_way_a_rule_compares_numbers_texts_and_yes_or_no() {
        let mut db = Db::default();
        let mut a = item(1, "Heat", 1995, json!({"ratings": {"rotten_tomatoes": {"score": "88%"}, "imdb": {"score": "8.3/10"}},
            "plugin_score": 42, "plugin_flag": true, "plugin_tags": ["Noir", 7], "plugin_text": "Michael Mann"}));
        a.genres = vec!["Crime".into(), "Drama".into()];
        a.duration_ms = 170 * 60_000;
        let mut b = item(2, "Alien", 1979, json!({"ratings": {"metacritic": {"score": "89/100"}, "tmdb": {"score": 8.1}}}));
        b.genres = vec!["Horror".into()];
        let c = item(3, "Up", 2009, json!({}));
        for i in [a, b, c] { db.items.insert(i.id, i); }
        db.view_mut(1, 2).view_count = 1;
        db.view_mut(1, 3).last_viewed_at = now() - 3 * 86400;
        let hits = |field: &str, op: &str, value: Value| -> Vec<u64> {
            let r = Rule { field: field.into(), op: op.into(), value };
            let mut ids: Vec<u64> = db.items.values().filter(|i| rule_matches(&db, None, 1, i, &r)).map(|i| i.id).collect();
            ids.sort();
            ids
        };
        // Numbers.
        assert_eq!(hits("year", "between", json!([1980, 2010])), vec![1, 3]);
        assert_eq!(hits("year", "between", json!("1970-1996")), vec![1, 2]);
        assert_eq!(hits("year", "between", json!("1970")), Vec::<u64>::new(), "one end only");
        assert_eq!(hits("year", "in", json!("1979, 2009")), vec![2, 3]);
        assert_eq!(hits("year", "in", json!([1995])), vec![1]);
        assert_eq!(hits("year", "in", json!(2009)), vec![3]);
        assert_eq!(hits("year", "gte", json!("1995")), vec![1, 3]);
        assert_eq!(hits("year", "lte", json!(1995)), vec![1, 2]);
        assert_eq!(hits("year", "is_not", json!(1995)), vec![2, 3]);
        assert_eq!(hits("year", "near", json!(1995)), Vec::<u64>::new(), "an unknown comparison");
        assert_eq!(hits("duration", "gt", json!(120)), vec![1]);
        // Seen in the last week; not seen in it (never seen counts too).
        assert_eq!(hits("last_viewed_at", "in_last_days", json!(7)), vec![3]);
        assert_eq!(hits("last_viewed_at", "not_in_last_days", json!("2")), vec![1, 2, 3]);
        assert_eq!(hits("last_viewed_at", "not_in_last_days", json!(7)), vec![1, 2]);
        // No value given: "has none" or "has one".
        assert_eq!(hits("last_viewed_at", "is", Value::Null), vec![1, 2]);
        assert_eq!(hits("last_viewed_at", "is_not", Value::Null), vec![3]);
        assert_eq!(hits("bitrate", "is_not", json!(5)), vec![1, 2, 3], "nothing known is not 5");
        // Online ratings on one scale: "88%" and "89/100" are 8.8 and 8.9, "8.3/10" is 8.3.
        assert_eq!(hits("critic_rating", "gt", json!(8.85)), vec![2]);
        assert_eq!(hits("critic_rating", "gte", json!(8.8)), vec![1, 2]);
        assert_eq!(hits("audience_rating", "gte", json!(8.2)), vec![1]);
        assert_eq!(hits("audience_rating", "lt", json!(8.2)), vec![2]);
        // Texts.
        assert_eq!(hits("genre", "in", json!("horror, crime")), vec![1, 2]);
        assert_eq!(hits("genre", "is", json!(["DRAMA"])), vec![1]);
        assert_eq!(hits("genre", "is_not", json!("Horror")), vec![1, 3]);
        assert_eq!(hits("title", "contains", json!("e")), vec![1, 2]);
        assert_eq!(hits("title", "not_contains", json!("e")), vec![3]);
        assert_eq!(hits("title", "starts_with", json!("al")), vec![2]);
        assert_eq!(hits("title", "ends_with", json!("AT")), vec![1]);
        assert_eq!(hits("title", "gt", json!("h")), vec![1, 3]);
        assert_eq!(hits("title", "lt", json!("b")), vec![2]);
        assert_eq!(hits("title", "matches", json!("up")), Vec::<u64>::new());
        // Yes or no, in every way a URL writes it.
        assert_eq!(hits("watched", "is", json!("yes")), vec![2]);
        assert_eq!(hits("watched", "is", json!(1)), vec![2]);
        assert_eq!(hits("watched", "is_not", json!("true")), vec![1, 3]);
        assert_eq!(hits("watched", "is", json!(null)), vec![1, 3]);
        // A plugin's own fields.
        assert_eq!(hits("plugin_score", "gt", json!(40)), vec![1]);
        assert_eq!(hits("plugin_flag", "is", json!("on")), vec![1]);
        assert_eq!(hits("plugin_tags", "is", json!("noir")), vec![1]);
        assert_eq!(hits("plugin_tags", "is", json!(7)), vec![1]);
        assert_eq!(hits("plugin_text", "contains", json!("mann")), vec![1]);
        // All rules or any of them; none at all lets everything through.
        let rules = [Rule { field: "year".into(), op: "lt".into(), value: json!(1990) }, Rule { field: "genre".into(), op: "is".into(), value: json!("Crime") }];
        let both = |all: bool| { let mut v: Vec<u64> = db.items.values().filter(|i| matches_all(&db, None, 1, i, &rules, all)).map(|i| i.id).collect(); v.sort(); v };
        assert_eq!((both(true), both(false)), (vec![], vec![1, 2]));
        assert!(db.items.values().all(|i| matches_all(&db, None, 1, i, &[], true)));
    }

    #[test]
    fn an_address_s_filters_become_rules() {
        let p = |pairs: &[(&str, &str)]| -> Vec<(String, String, Value)> {
            let params: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            rules_from_params(&params).into_iter().map(|r| (r.field, r.op, r.value)).collect()
        };
        let r = |f: &str, op: &str, v: &str| (f.to_string(), op.to_string(), json!(v));
        assert_eq!(p(&[("year>", "2000"), ("year<", "2010"), ("type!", "episode"), ("Title~", "matrix"), ("rating.gt", "7"), ("rating.near", "7")]),
            vec![r("year", "gte", "2000"), r("year", "lte", "2010"), r("kind", "is_not", "episode"), r("title", "contains", "matrix"), r("rating", "gt", "7"), r("rating", "is", "7")]);
        // year>>= as an encoded "year>=" can come; a list is "in"; the words of the paging and sorting are no filters.
        assert_eq!(p(&[("year>>", "1990"), ("genre", "Drama,Crime"), ("sort", "title"), ("X-Plex-Token", "t")]),
            vec![r("year", "gte", "1990"), r("genre", "in", "Drama,Crime"), r("x-plex-token", "is", "t")]);
        // Resolution by name (4k, sd) or as a picture height.
        assert_eq!(p(&[("resolution", "4k,1080")]), vec![r("video_resolution", "in", "4k,1080")]);
        assert_eq!(p(&[("resolution", "720")]), vec![r("resolution", "is", "720")]);
        assert_eq!(p(&[("videoResolution", "sd"), ("audioChannelLayout", "5.1")]), vec![r("video_resolution", "is", "sd"), r("audio_layout", "is", "5.1")]);
        assert!(matches!(filter_part(Some("genre"), None), FilterPart::One("genre")));
        assert!(matches!(filter_part(Some(""), Some("0")), FilterPart::Kinds));
        assert!(matches!(filter_part(None, Some("false")), FilterPart::Kinds));
        assert!(matches!(filter_part(None, Some("1")), FilterPart::All));
    }

    #[test]
    fn picture_sizes_sound_layouts_and_the_filters_of_each_kind() {
        assert_eq!(resolution_name(0, 1080), "");
        assert_eq!(resolution_name(1080, 1920), "1080", "an upright video by its longer side");
        assert_eq!(resolution_name(320, 240), "sd");
        let layout = |channels: u32, l: &str| layout_name(&Stream { channels, channel_layout: l.into(), ..Default::default() });
        assert_eq!([layout(6, "5.1(side)"), layout(0, ""), layout(1, ""), layout(2, ""), layout(6, ""), layout(8, ""), layout(3, "")],
            ["5.1", "", "mono", "stereo", "5.1", "7.1", "3 channels"]);
        assert_eq!(filters_for(ItemKind::Artist), ["label"]);
        assert_eq!(filters_for(ItemKind::Album), ALBUM_FILTERS);
        assert_eq!(filters_for(ItemKind::Track), TRACK_FILTERS);
        assert_eq!(str_list(Some(&json!("Noir"))), ["Noir"]);
        assert_eq!(str_list(Some(&json!(""))), Vec::<String>::new());
        assert_eq!(str_list(Some(&json!([{"name": "Ann"}, "Bo", 3]))), ["Ann", "Bo"]);
        assert_eq!((as_num(&json!(" 7.5 ")), as_num(&json!(true)), as_num(&json!([1]))), (Some(7.5), Some(1.0), None));
        assert_eq!((as_text(&json!("AbC")), as_text(&Value::Null), as_text(&json!(12))), ("abc".to_string(), String::new(), "12".to_string()));
    }

    #[test]
    fn music_fields_and_sorting_with_values_missing() {
        let mut db = Db::default();
        for (id, kind, title, parent, index, extra) in [
            (1u64, "artist", "Air", None, None, json!({})),
            (2, "album", "Moon Safari", Some(1u64), None, json!({"release": "ep"})),
            (3, "track", "La Femme d'Argent", Some(2), Some(1u32), json!({})),
            (4, "track", "Sexy Boy", Some(2), Some(2), json!({})),
            (5, "album", "Talkie Walkie", Some(1), None, json!({})),
            (6, "movie", "Heat", None, None, json!({})),
        ] {
            db.items.insert(id, serde_json::from_value(json!({"id": id, "section_id": 1, "kind": kind, "title": title, "sort_title": title.to_lowercase(),
                "parent_id": parent, "index": index, "added_at": 0, "updated_at": 0, "extra": extra})).unwrap());
        }
        let text = |id: u64, f: &str| match field(&db, 1, &db.items[&id], f) { FieldValue::Text(t) => t.join("|"), other => panic!("{other:?}") };
        assert_eq!([text(1, "artist"), text(2, "artist"), text(3, "artist"), text(6, "artist")], ["Air", "Air", "Air", ""]);
        assert_eq!([text(2, "release"), text(3, "release"), text(5, "release"), text(6, "release")], ["ep", "ep", "album", ""]);
        assert_eq!([text(2, "album"), text(4, "album"), text(6, "album")], ["Moon Safari", "Moon Safari", ""]);
        assert!(matches!(field(&db, 1, &db.items[&4], "track"), FieldValue::Num(Some(n)) if n == 2.0));
        assert!(matches!(field(&db, 1, &db.items[&2], "track"), FieldValue::Num(None)));
        // The tracks by number, the highest first; the ones without a number (not tracks) come last either way.
        for sort in ["track:desc", "-track"] {
            let mut ids = vec![6, 3, 4, 2];
            sort_items(&db, 1, &mut ids, sort);
            assert_eq!(&ids[..2], [4, 3], "{sort}");
        }
        let mut ids = vec![3, 6, 4];
        sort_items(&db, 1, &mut ids, "track");
        assert_eq!(ids, [3, 4, 6]);
        // No sorting asked: left as it is.
        let mut ids = vec![6, 1, 3];
        sort_items(&db, 1, &mut ids, "");
        assert_eq!(ids, [6, 1, 3]);
        // Ones that are no field compare as equal (the order stays).
        assert_eq!(cmp_field(&FieldValue::Bool(true), &FieldValue::Text(vec![])), Ordering::Equal);
        assert_eq!(cmp_field(&FieldValue::Bool(false), &FieldValue::Bool(true)), Ordering::Less);
        assert_eq!(cmp_field(&FieldValue::Num(None), &FieldValue::Num(None)), Ordering::Equal);
        assert_eq!(cmp_field(&FieldValue::Num(Some(1.0)), &FieldValue::Num(None)), Ordering::Less);
    }

    #[test]
    fn the_list_of_playlists_filtered_and_sorted() {
        let me: User = serde_json::from_value(json!({"id": 1, "username": "a", "admin": true, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
        let list: Vec<Playlist> = [
            json!({"id": 1, "owner_id": 1, "title": "Mine", "kind": "manual", "shared": true, "created_at": 3, "updated_at": 9}),
            json!({"id": 2, "owner_id": 2, "title": "Annas", "kind": "smart", "pinned": true, "created_at": 2, "updated_at": 8}),
            json!({"id": 3, "owner_id": 0, "title": "Neu", "kind": "smart", "default_key": "recent", "created_at": 1, "updated_at": 7}),
        ].into_iter().map(|v| serde_json::from_value(v).unwrap()).collect();
        let hits = |pairs: &[(&str, &str)], count: usize| -> Vec<u64> {
            let params: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            list.iter().filter(|p| playlist_matches(p, &me, &params, count)).map(|p| p.id).collect()
        };
        assert_eq!(hits(&[("smart", "1")], 0), [2, 3]);
        assert_eq!(hits(&[("kind", "default")], 0), [3]);
        assert_eq!(hits(&[("kind", "smart")], 0), [2]);
        assert_eq!(hits(&[("kind", "regular")], 0), [1]);
        assert_eq!(hits(&[("kind", "other")], 0), [1, 2, 3]);
        assert_eq!(hits(&[("default", "0")], 0), [1, 2]);
        assert_eq!(hits(&[("q", "NE")], 0), [1, 3]);
        assert_eq!(hits(&[("owner", "me")], 0), [1]);
        assert_eq!(hits(&[("owner", "others")], 0), [2]);
        assert_eq!(hits(&[("owner", "server")], 0), [3]);
        assert_eq!(hits(&[("owner", "2")], 0), [2]);
        assert_eq!(hits(&[("owner", "whoever")], 0), [1, 2, 3]);
        assert_eq!(hits(&[("shared", "true")], 0), [1]);
        assert_eq!(hits(&[("pinned", "1")], 0), [2]);
        assert_eq!(hits(&[("min_items", "5")], 4), Vec::<u64>::new());
        assert_eq!(hits(&[("item_count<", "5"), ("max_items", "x")], 4), [1, 2, 3]);
        assert_eq!(hits(&[("playlistType", "audio")], 0), Vec::<u64>::new());
        assert_eq!(hits(&[("playlistType", "video"), ("section", "1"), ("whatever", "x")], 0), [1, 2, 3]);

        let order = |sort: &str| -> Vec<u64> {
            let mut l: Vec<(Playlist, usize, u64)> = list.iter().cloned().zip([(5usize, 10u64), (1, 30), (9, 20)]).map(|(p, (c, d))| (p, c, d)).collect();
            sort_playlists(&mut l, sort);
            l.into_iter().map(|(p, ..)| p.id).collect()
        };
        assert_eq!(order(""), [2, 1, 3], "pinned first, then by title");
        assert_eq!(order("created_at"), [3, 2, 1]);
        assert_eq!(order("updated_at:desc"), [1, 2, 3]);
        assert_eq!(order("item_count"), [2, 1, 3]);
        assert_eq!(order("duration:desc"), [2, 3, 1]);
        assert_eq!(order("kind,title"), [1, 2, 3]);
        assert_eq!(order("owner"), [3, 1, 2]);
        assert_eq!(order("nonsense"), [1, 2, 3]);
    }

    #[test]
    fn original_library_filters() {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 9, "settings": crate::data::db::Settings::default(),
            "sections": [], "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        let mut a = item(1, "Alpha", 1994, json!({"directors": ["Dee Rector"], "countries": ["France"], "collections": ["Alpha Saga"],
            "cast": [{"name": "Ann Actor"}], "labels": ["Kids"], "metadata_source": "tmdb"}));
        a.file = Some(MediaFile {
            path: "/m/Alpha (1994) {edition-Director's Cut}/a.mkv".into(), probed: true,
            streams: vec![
                Stream { kind: "video".into(), codec: "hevc".into(), width: 3840, height: 2160, color_transfer: "smpte2084".into(), hdr10plus: true, ..Default::default() },
                Stream { kind: "audio".into(), codec: "truehd".into(), channels: 8, profile: "Dolby TrueHD + Dolby Atmos".into(), channel_layout: "7.1".into(), ..Default::default() },
                Stream { kind: "subtitle".into(), codec: "subrip".into(), ..Default::default() },
            ],
            ..Default::default()
        });
        let mut b = item(2, "Beta", 2003, json!({}));
        b.file = Some(MediaFile { path: "/m/b.mp4".into(), streams: vec![Stream { kind: "video".into(), codec: "h264".into(), width: 1280, height: 720, ..Default::default() },
            Stream { kind: "audio".into(), codec: "aac".into(), channels: 2, ..Default::default() }], ..Default::default() });
        let mut c = b.clone();
        c.id = 3;
        for i in [a, b, c] {
            db.items.insert(i.id, i);
        }
        let hits = |params: &[(&str, &str)]| -> Vec<u64> {
            let p: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let rules = rules_from_params(&p);
            let mut ids: Vec<u64> = db.items.values().filter(|i| matches_all(&db, None, 1, i, &rules, true)).map(|i| i.id).collect();
            ids.sort();
            ids
        };
        assert_eq!(hits(&[("decade", "1990")]), vec![1]);
        assert_eq!(hits(&[("director", "Dee Rector")]), vec![1]);
        assert_eq!(hits(&[("actor", "ann actor")]), vec![1]);
        assert_eq!(hits(&[("country", "France")]), vec![1]);
        assert_eq!(hits(&[("collection", "Alpha Saga")]), vec![1]);
        assert_eq!(hits(&[("label", "kids")]), vec![1]);
        assert_eq!(hits(&[("edition", "Director's Cut")]), vec![1]);
        assert_eq!(hits(&[("resolution", "4k")]), vec![1]);
        assert_eq!(hits(&[("resolution", "720")]), vec![2, 3]);
        assert_eq!(hits(&[("videoResolution", "720")]), vec![2, 3]);
        assert_eq!(hits(&[("hdr", "1")]), vec![1]);
        assert_eq!(hits(&[("hdr10plus", "1")]), vec![1]);
        assert_eq!(hits(&[("atmos", "1")]), vec![1]);
        assert_eq!(hits(&[("audioLayout", "7.1")]), vec![1]);
        assert_eq!(hits(&[("audio_layout", "stereo")]), vec![2, 3]);
        assert_eq!(hits(&[("subtitleCodec", "subrip")]), vec![1]);
        assert_eq!(hits(&[("videoCodec", "hevc")]), vec![1]);
        assert_eq!(hits(&[("unmatched", "1")]), vec![2, 3]);
        assert_eq!(hits(&[("duplicate", "1")]), vec![2, 3]);
        assert_eq!(hits(&[("folder", "/m")]), vec![2, 3]);
        assert_eq!(hits(&[("unwatched", "1")]), vec![1, 2, 3]);
        let all: Vec<&Item> = db.items.values().collect();
        let f = section_filters(&db, 1, &all, ItemKind::Movie, true, true);
        assert_eq!(f.len(), MOVIE_FILTERS.len());
        assert_eq!(section_filters(&db, 1, &all, ItemKind::Movie, false, false).len(), MOVIE_FILTERS.len() - 3);
        let res = f.iter().find(|x| x["filter"] == "video_resolution").unwrap();
        assert_eq!(res["values"][0]["value"], "4k");
        assert_eq!(res["values"][1]["count"], 2);
        assert_eq!(f.iter().find(|x| x["filter"] == "hdr").unwrap()["count"], 1);
        // The panel opens with the kinds only (yes/no ones counted); one kind's values come when chosen.
        let kinds = section_filters_part(&db, 1, &all, ItemKind::Movie, true, true, FilterPart::Kinds);
        assert_eq!(kinds.len(), MOVIE_FILTERS.len());
        assert!(kinds.iter().find(|x| x["filter"] == "video_resolution").unwrap()["values"].is_null());
        assert_eq!(kinds.iter().find(|x| x["filter"] == "hdr").unwrap()["count"], 1);
        let one = section_filters_part(&db, 1, &all, ItemKind::Movie, true, true, FilterPart::One("video_resolution"));
        assert_eq!(one.len(), 1);
        assert_eq!(one[0]["values"], res["values"]);
        assert_eq!(edition_of("Film {Edition-Extended}.mkv"), "Extended");
        assert_eq!(resolution_name(1920, 800), "1080");
        assert_eq!(resolution_name(2048, 858), "2k");
        assert_eq!(resolution_name(3840, 1600), "4k");
        assert_eq!(resolution_name(2704, 1520), "2.7k");
        assert_eq!(resolution_name(1080, 1920), "1080");
        assert_eq!(resolution_name(720, 576), "576");
        assert_eq!(resolution_name(720, 480), "480");
        assert_eq!(resolution_name(640, 360), "sd");
        assert_eq!(resolution_name(7680, 4320), "8k");
        assert_eq!(filters_for(ItemKind::Movie).len(), 29);
        assert_eq!(filters_for(ItemKind::Show).len(), 14);
        assert_eq!(filters_for(ItemKind::Episode).len(), 18);
    }
}
