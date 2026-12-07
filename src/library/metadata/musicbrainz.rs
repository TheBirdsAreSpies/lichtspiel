//! Music: artists and their albums on MusicBrainz, album covers from the Cover Art Archive, an artist's
//! picture and biography from Wikidata / Wikipedia (found through the artist's Wikidata link on MusicBrainz).
//! No account or key is needed. MusicBrainz is asked at most once a second, as it asks of everyone.

use super::*;
use std::sync::Mutex;
use std::time::Instant;

const MUSICBRAINZ: &str = "https://musicbrainz.org/ws/2";
const COVER_ART: &str = "https://coverartarchive.org";

/// An artist as MusicBrainz and Wikipedia know them.
#[derive(Default, Debug, Clone)]
pub struct MusicArtist {
    pub id: String,
    pub name: String,
    /// The opening of the artist's Wikipedia article (in the details' language, else English).
    pub summary: String,
    /// The language `summary` is in.
    pub language: String,
    pub genres: Vec<String>,
    /// A photo on Wikimedia Commons (Wikidata's "image").
    pub picture_url: Option<String>,
    pub wikidata: Option<String>,
}

/// An album (a release group: every edition of it together) of an artist on MusicBrainz.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct ReleaseGroup {
    pub id: String,
    pub title: String,
    /// The first release: "1975-11-21", "1975-11" or "1975"; empty when unknown.
    pub date: String,
    /// album, ep, single, live, compilation or soundtrack (as `music::release_type`); None for other kinds.
    pub release: Option<&'static str>,
}

/// MusicBrainz takes one request a second from each program: the callers wait their turn.
fn mb_json(path: &str) -> Result<Value, String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let gap = if cfg!(test) { Duration::ZERO } else { Duration::from_millis(1100) };
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *last {
            let since = t.elapsed();
            if since < gap { std::thread::sleep(gap - since); }
        }
        *last = Some(Instant::now());
    }
    let sep = if path.contains('?') { '&' } else { '?' };
    get_json(&format!("{MUSICBRAINZ}/{path}{sep}fmt=json"), None)
}

/// A name as a phrase in a MusicBrainz search ("AC/DC" → "\"AC/DC\"").
fn phrase(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Artists with this name, the best first.
pub fn mb_artist_search(name: &str) -> Result<Vec<Candidate>, String> {
    let v = mb_json(&format!("artist?query={}&limit=10", enc(&format!("artist:{}", phrase(name)))))?;
    let mut found: Vec<Candidate> = v["artists"].as_array().cloned().unwrap_or_default().iter().enumerate().map(|(n, a)| {
        let title = a["name"].as_str().unwrap_or("").to_string();
        // A name written differently (the sort name "Beatles, The", an alias) counts as well.
        let sort = a["sort-name"].as_str().map(|s| match s.split_once(", ") { Some((a, b)) => format!("{b} {a}"), None => s.to_string() });
        let own = score(name, None, &title, None).max(sort.map_or(0.0, |s| score(name, None, &s, None)));
        let mb = a["score"].as_f64().unwrap_or(0.0) / 100.0;
        let about = [a["disambiguation"].as_str(), a["type"].as_str(), a["country"].as_str(), a["life-span"]["begin"].as_str()]
            .into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        Candidate {
            source: "musicbrainz".into(), id: a["id"].as_str().unwrap_or("").to_string(), title,
            year: a["life-span"]["begin"].as_str().and_then(year_of), summary: about, thumb: None,
            score: own.min(mb.max(0.5)) - n as f64 * 0.001,
        }
    }).filter(|c| !c.id.is_empty()).collect();
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    Ok(found)
}

/// An artist's details: genres from MusicBrainz, the picture and the biography through its Wikidata link.
pub fn mb_artist(settings: &Settings, id: &str) -> Result<MusicArtist, String> {
    let v = mb_json(&format!("artist/{}?inc=url-rels+genres", enc(id)))?;
    let mut genres: Vec<(u64, String)> = v["genres"].as_array().cloned().unwrap_or_default().iter()
        .filter_map(|g| Some((g["count"].as_u64().unwrap_or(0), g["name"].as_str()?.to_string()))).collect();
    genres.sort_by(|a, b| b.0.cmp(&a.0));
    let wikidata = v["relations"].as_array().cloned().unwrap_or_default().iter()
        .filter(|r| r["type"] == "wikidata")
        .find_map(|r| r["url"]["resource"].as_str()?.rsplit('/').next().filter(|q| q.starts_with('Q')).map(String::from));
    let mut a = MusicArtist {
        id: id.to_string(),
        name: v["name"].as_str().unwrap_or("").to_string(),
        genres: genres.into_iter().take(5).map(|(_, g)| title_case(&g)).collect(),
        wikidata: wikidata.clone(),
        ..Default::default()
    };
    if let Some(q) = wikidata {
        let lang = lang_of(settings);
        // (Without Wikidata the artist simply has no picture or biography.)
        if let Ok(ents) = wd_entities(std::slice::from_ref(&q), &lang, "claims|sitelinks") {
            let e = &ents[q.as_str()];
            a.picture_url = claim_str(e, "P18").filter(|f| !is_logo(f)).map(|f| commons(&f, 1000));
            for l in [lang.as_str(), "en"] {
                if let Some(text) = e["sitelinks"][format!("{l}wiki")]["title"].as_str().and_then(|t| wiki_intro(l, t)) {
                    a.summary = text;
                    a.language = l.to_string();
                    break;
                }
            }
        }
    }
    Ok(a)
}

/// "hard rock" → "Hard Rock", "hip hop" → "Hip Hop" (MusicBrainz writes its genres in small letters).
fn title_case(g: &str) -> String {
    g.split(' ').map(|w| {
        let mut c = w.chars();
        match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
    }).collect::<Vec<_>>().join(" ")
}

/// Every album, EP and single of an artist (at most 500).
pub fn mb_release_groups(artist_id: &str) -> Result<Vec<ReleaseGroup>, String> {
    let mut out = vec![];
    let mut offset = 0;
    loop {
        let v = mb_json(&format!("release-group?artist={}&limit=100&offset={offset}", enc(artist_id)))?;
        let page = v["release-groups"].as_array().cloned().unwrap_or_default();
        for g in &page {
            let secondary: Vec<String> = g["secondary-types"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
            let has = |t: &str| secondary.iter().any(|s| s == t);
            let release = if has("live") { Some("live") } else if has("soundtrack") { Some("soundtrack") } else if has("compilation") { Some("compilation") } else {
                match g["primary-type"].as_str().map(|s| s.to_lowercase()).as_deref() {
                    Some("album") => Some("album"), Some("ep") => Some("ep"), Some("single") => Some("single"), _ => None,
                }
            };
            out.push(ReleaseGroup {
                id: g["id"].as_str().unwrap_or("").to_string(),
                title: g["title"].as_str().unwrap_or("").to_string(),
                date: g["first-release-date"].as_str().unwrap_or("").to_string(),
                release,
            });
        }
        offset += page.len();
        let total = v["release-group-count"].as_u64().unwrap_or(0) as usize;
        if page.is_empty() || offset >= total || offset >= 500 { break; }
    }
    out.retain(|g| !g.id.is_empty());
    Ok(out)
}

/// An album title without what editions add: "Nevermind (Remastered)", "Rumours [Deluxe Edition]" → "Nevermind", "Rumours".
fn plain_album(t: &str) -> String {
    let mut s = t.trim().to_string();
    while let Some(open) = s.rfind(['(', '[']) {
        if open == 0 || !s.ends_with([')', ']']) { break; }
        s.truncate(open);
        s = s.trim_end().to_string();
    }
    s
}

/// The release group an album of the artist is: the same title (an edition's addition left out), the year
/// telling apart two of the same name. The original year is not asked for: a reissue carries its own.
pub fn mb_album_match<'a>(groups: &'a [ReleaseGroup], title: &str, year: Option<u32>) -> Option<&'a ReleaseGroup> {
    let want = plain_album(title);
    let mut best: Option<(f64, &ReleaseGroup)> = None;
    for g in groups {
        let mut s = score(title, None, &g.title, None).max(score(&want, None, &plain_album(&g.title), None) - 0.01);
        if s < 0.85 { continue; }
        // The same year first, an album before a single of the same name.
        if year.is_some() && year == year_of(&g.date) { s += 0.05; }
        if g.release == Some("album") { s += 0.02; }
        if best.is_none_or(|(b, _)| s > b) { best = Some((s, g)); }
    }
    best.map(|(_, g)| g)
}

/// The front cover of a release group on the Cover Art Archive (500 pixels wide; 404 when it has none).
pub fn cover_url(release_group: &str) -> String {
    format!("{COVER_ART}/release-group/{release_group}/front-500")
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::fake_internet::{self, json as answer};

    fn rg(id: &str, title: &str, date: &str, release: Option<&'static str>) -> ReleaseGroup {
        ReleaseGroup { id: id.into(), title: title.into(), date: date.into(), release }
    }

    #[test]
    fn an_album_is_found_among_the_artists_by_its_title_with_editions_and_years_told_apart() {
        let groups = [
            rg("1", "Nevermind", "1991-09-24", Some("album")),
            rg("2", "Nevermind", "1992", Some("single")),
            rg("3", "In Utero", "1993-09-13", Some("album")),
            rg("4", "Live at Reading", "2009", Some("live")),
            rg("5", "Weezer", "1994", Some("album")),
            rg("6", "Weezer", "2001", Some("album")),
        ];
        assert_eq!(mb_album_match(&groups, "Nevermind (Remastered)", Some(2011)).map(|g| g.id.as_str()), Some("1"));
        assert_eq!(mb_album_match(&groups, "In Utero [20th Anniversary Deluxe Edition]", None).map(|g| g.id.as_str()), Some("3"));
        assert_eq!(mb_album_match(&groups, "Weezer", Some(2001)).map(|g| g.id.as_str()), Some("6"));
        assert_eq!(mb_album_match(&groups, "Bleach", None), None);
        assert_eq!(plain_album("(What's the Story) Morning Glory?"), "(What's the Story) Morning Glory?");
        assert_eq!(title_case("hard rock"), "Hard Rock");
    }

    #[test]
    fn an_artist_is_searched_and_read_with_picture_and_biography_from_wikipedia() {
        let _net = fake_internet::serve(|p| {
            let (path, q) = p.split_once('?').unwrap_or((p, ""));
            match path {
                "musicbrainz.org/ws/2/artist" if q.contains("Beatles") => answer(serde_json::json!({"artists": [
                    {"id": "b1", "name": "The Beatles", "sort-name": "Beatles, The", "score": 100, "type": "Group", "country": "GB", "life-span": {"begin": "1960"}},
                    {"id": "b2", "name": "The Beatles Revival Band", "score": 60},
                ]})),
                "musicbrainz.org/ws/2/artist/b1" => answer(serde_json::json!({"id": "b1", "name": "The Beatles",
                    "genres": [{"name": "pop", "count": 3}, {"name": "rock", "count": 9}],
                    "relations": [{"type": "official homepage", "url": {"resource": "https://thebeatles.com"}}, {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q1299"}}]})),
                "www.wikidata.org/w/api.php" => answer(serde_json::json!({"entities": {"Q1299": {
                    "claims": {"P18": [{"mainsnak": {"datavalue": {"value": "Beatles 1964.jpg"}}}]},
                    "sitelinks": {"enwiki": {"title": "The Beatles"}}}}})),
                "en.wikipedia.org/w/api.php" => answer(serde_json::json!({"query": {"pages": [{"extract": "The Beatles were an English rock band formed in Liverpool in 1960."}]}})),
                "musicbrainz.org/ws/2/release-group" => answer(serde_json::json!({"release-group-count": 1, "release-groups": [
                    {"id": "r1", "title": "Abbey Road", "first-release-date": "1969-09-26", "primary-type": "Album", "secondary-types": []}]})),
                _ => None,
            }
        });
        let c = mb_artist_search("Beatles").unwrap();
        assert_eq!((c[0].id.as_str(), c[0].year), ("b1", Some(1960)));
        assert!(acceptable(&c[0]) && !acceptable(&c[1]), "{c:?}");
        let mut settings = Settings::default();
        settings.metadata_language = "de".into();
        let a = mb_artist(&settings, "b1").unwrap();
        assert_eq!(a.genres, vec!["Rock", "Pop"]);
        assert_eq!(a.wikidata.as_deref(), Some("Q1299"));
        assert_eq!(a.picture_url.as_deref(), Some("https://commons.wikimedia.org/wiki/Special:FilePath/Beatles%201964.jpg?width=1000"));
        // No German article: the English one.
        assert!(a.summary.starts_with("The Beatles were") && a.language == "en", "{a:?}");
        assert_eq!(mb_release_groups("b1").unwrap(), vec![rg("r1", "Abbey Road", "1969-09-26", Some("album"))]);
        assert_eq!(cover_url("r1"), "https://coverartarchive.org/release-group/r1/front-500");
    }
}
