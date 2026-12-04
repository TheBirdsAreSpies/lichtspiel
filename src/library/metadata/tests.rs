//! Tests for the online details.

use super::*;
#[test]
fn pictures() {
    assert_eq!(image_type(&[0xff, 0xd8, 0xff, 0xe0]), Some("image/jpeg"));
    assert_eq!(image_type(b"\x89PNG\r\n"), Some("image/png"));
    assert_eq!(image_type(b"<?xml version=\"1.0\"?><svg"), None);
    assert_eq!(image_type(b"<!DOCTYPE html>"), None);
    assert!(is_logo("Pulp_Fiction_Logo.svg") && is_logo("x.SVG") && !is_logo("Pulp_Fiction_(1994)_poster.jpg"));
    assert_eq!(
        raster_version("https://upload.wikimedia.org/wikipedia/commons/d/d0/Pulp_Fiction_Logo.svg?utm_source=de.wikipedia.org").as_deref(),
        Some("https://upload.wikimedia.org/wikipedia/commons/thumb/d/d0/Pulp_Fiction_Logo.svg/500px-Pulp_Fiction_Logo.svg.png")
    );
    assert_eq!(raster_version("https://commons.wikimedia.org/wiki/Special:FilePath/A.svg").as_deref(), Some("https://commons.wikimedia.org/wiki/Special:FilePath/A.svg?width=600"));
    assert_eq!(raster_version("https://image.tmdb.org/t/p/w500/x.jpg"), None);
}
#[test]
fn what_is_not_translated_comes_from_english() {
    for (name, n) in [("Folge 3", 3), ("Episode 12", 12), ("3. Bölüm", 3), ("第3話", 3), ("第 3 集", 3), ("Эпизод 3", 3), ("", 3)] {
        assert!(only_a_number(name, n), "{name}");
    }
    for (name, n) in [("Folge 4", 3), ("Zimmer 3", 3), ("Folge 3: Der Mond", 3), ("3", 3), ("Max's Big Day", 3)] {
        assert!(!only_a_number(name, n), "{name}");
    }
    let mut sv = json!({"overview": "", "episodes": [
        {"episode_number": 1, "name": "Der Anfang", "overview": "Auf Deutsch."},
        {"episode_number": 2, "name": "Zwei", "overview": ""},
        {"episode_number": 3, "name": "Folge 3", "overview": ""},
        {"episode_number": 4, "name": "Folge 4", "overview": "Auf Deutsch."},
        {"episode_number": 5, "name": "Folge 5", "overview": ""}]});
    assert!(season_untranslated(&sv));
    let en = json!({"overview": "The season.", "episodes": [
        {"episode_number": 1, "name": "The Start", "overview": "In English."},
        {"episode_number": 2, "name": "Two", "overview": "In English."},
        {"episode_number": 3, "name": "Max's Big Day", "overview": "In English."},
        {"episode_number": 4, "name": "Episode 4", "overview": "In English."}]});
    season_from_english(&mut sv, &en);
    let got: Vec<(&str, &str)> = sv["episodes"].as_array().unwrap().iter().map(|e| (e["name"].as_str().unwrap(), e["overview"].as_str().unwrap())).collect();
    assert_eq!(got, [("Der Anfang", "Auf Deutsch."), ("Zwei", "In English."), ("Max's Big Day", "In English."), ("Folge 4", "Auf Deutsch."), ("Folge 5", "")]);
    assert_eq!(sv["overview"], "The season.");
    assert!(!season_untranslated(&json!({"episodes": [{"episode_number": 1, "name": "Der Anfang", "overview": "Auf Deutsch."}]})));
}
#[test]
fn matching() {
    assert_eq!(normalize("The Matrix"), "matrix");
    assert_eq!(normalize("Fast & Furious"), "fast and furious");
    assert!(score("The Matrix", Some(1999), "Matrix", Some(1999)) > 1.1);
    assert!(score("The Matrix", Some(1999), "The Matrix Reloaded", Some(2003)) < 0.85);
    assert!(score("Dune", Some(2021), "Dune", Some(1984)) < 0.85);
    assert_eq!(shorten("One. Two. Three.", 100), "One. Two. Three.");
    assert_eq!(strip_html("<p>Hi &amp; bye</p>"), "Hi & bye");
}

#[cfg(test)]
mod trailer_tests {
    use super::*;

    #[test]
    fn online_trailers_order() {
        let r = json!([
            {"site": "YouTube", "key": "c1", "type": "Clip", "name": "A clip", "iso_639_1": "de", "official": true},
            {"site": "Vimeo", "key": "v1", "type": "Trailer", "name": "Elsewhere", "iso_639_1": "de"},
            {"site": "YouTube", "key": "e1", "type": "Trailer", "name": "Trailer", "iso_639_1": "en", "official": true},
            {"site": "YouTube", "key": "d1", "type": "Trailer", "name": "Offizieller Trailer", "iso_639_1": "de", "official": true},
            {"site": "YouTube", "key": "r1", "type": "Trailer", "name": "Red Band Trailer", "iso_639_1": "en", "official": true},
            {"site": "YouTube", "key": "t1", "type": "Teaser", "name": "Teaser", "iso_639_1": "de", "official": false},
        ]);
        let keys: Vec<String> = tmdb_trailers(&r, "de-DE", false).iter().map(|v| v["key"].as_str().unwrap().to_string()).collect();
        assert_eq!(keys, vec!["d1", "e1", "t1", "c1"]);
        assert_eq!(video_langs("de-DE", true), "de,en,null");
        assert_eq!(video_langs("de-DE", false), "de,null");
        assert_eq!(video_langs("en-US", true), "en,null");
        assert!(tmdb_trailers(&r, "de-DE", true).iter().any(|v| v["key"] == "r1"));
    }
}

#[cfg(test)]
mod match_tests {
    use super::*;
    #[test]
    fn titles_match_despite_umlauts_apostrophes_and_subtitles() {
        assert!(score("angels share ein schluck für die engel", Some(2012), "Angel's Share - Ein Schluck für die Engel", Some(2012)) >= 1.15);
        assert!(score("arsen und spitzenhaeubchen", Some(1944), "Arsen und Spitzenhäubchen", Some(1944)) >= 1.15);
        assert!(score("die abbotts", Some(1997), "Die Abbotts - Wenn Haß die Liebe tötet", Some(1997)) >= 1.1);
        assert!(score("die abbotts", Some(1997), "Die Simpsons", Some(1997)) < 0.85);
    }
}

#[cfg(test)]
mod variant_tests {
    use super::title_variants;

    #[test]
    fn umlaut_spellings_are_tried() {
        let v = title_variants("Arsen und Spitzenhaeubchen");
        assert!(v.contains(&"Arsen und Spitzenhäubchen".to_string()), "{v:?}");
        let w = title_variants("Käse für Größe");
        assert!(w.contains(&"Kaese fuer Groesse".to_string()), "{w:?}");
        assert!(w.contains(&"Kase fur Grosse".to_string()), "{w:?}");
        let a = title_variants("Affe im Menschen, Der");
        assert_eq!(a[0], "Der Affe im Menschen", "{a:?}");
        assert_eq!(title_variants("Affe im Menschen, Der (1990)")[0], "Der Affe im Menschen (1990)");
        assert_eq!(title_variants("Hallo, Welt")[0], "Hallo, Welt");
    }
}

#[cfg(test)]
mod genre_tests {
    use super::clean_genre;
    #[test]
    fn genre_suffixes_are_cut() {
        assert_eq!(clean_genre("Buddy-Film"), "Buddy");
        assert_eq!(clean_genre("Buddy-Cop-Film"), "Buddy-Cop");
        assert_eq!(clean_genre("drama film"), "Drama");
        assert_eq!(clean_genre("buddy-"), "Buddy");
        assert_eq!(clean_genre("Film"), "Film");
        assert_eq!(clean_genre("Komödie"), "Komödie");
    }
}

#[cfg(test)]
mod typed_id_tests {
    use super::typed_id;
    #[test]
    fn ids_in_the_search_box() {
        assert_eq!(typed_id("tt0068646"), Some(("imdb", "tt0068646".into())));
        assert_eq!(typed_id(" IMDb: tt0068646 "), Some(("imdb", "tt0068646".into())));
        assert_eq!(typed_id("tmdb-603"), Some(("tmdb", "603".into())));
        assert_eq!(typed_id("https://www.themoviedb.org/movie/603-the-matrix"), Some(("tmdb", "603".into())));
        assert_eq!(typed_id("https://www.imdb.com/title/tt0068646/?ref_=x"), Some(("imdb", "tt0068646".into())));
        assert_eq!(typed_id("https://www.imdb.com/de/title/tt0813980/"), Some(("imdb", "tt0813980".into())));
        assert_eq!(typed_id("1917"), None);
        assert_eq!(typed_id("Tt Man"), None);
    }
}

#[cfg(test)]
mod coming_tests {
    use super::*;

    #[test]
    fn tvmaze_episodes_from_today_on_and_no_specials_without_a_number() {
        let v = json!({"_embedded": {"episodes": [
            {"season": 2, "number": 7, "name": "Old", "airdate": "2026-11-14"},
            {"season": 2, "number": 8, "name": "Today", "airdate": "2026-11-21"},
            {"season": 2, "number": null, "name": "Special", "airdate": "2026-11-25"},
            {"season": 2, "number": 9, "name": "Unknown", "airdate": ""},
            {"season": 2, "number": 10, "name": "Later", "airdate": "2026-12-05"}]}});
        let got = tvmaze_coming(&v, "2026-11-21");
        assert_eq!(got, vec![(2, 8, "Today".into(), "2026-11-21".into()), (2, 10, "Later".into(), "2026-12-05".into())]);
    }
}

#[test]
fn the_logo_is_in_the_language_else_english_else_without_words_and_never_a_drawing() {
    let logos = serde_json::json!([
        {"file_path": "/fr.png", "iso_639_1": "fr", "vote_average": 9.0},
        {"file_path": "/en.png", "iso_639_1": "en", "vote_average": 5.0},
        {"file_path": "/de.svg", "iso_639_1": "de", "vote_average": 9.0},
        {"file_path": "/de.png", "iso_639_1": "de", "vote_average": 2.0},
        {"file_path": "/none.png", "iso_639_1": null, "vote_average": 8.0}]);
    assert_eq!(best_logo(&logos, "de").as_deref(), Some("https://image.tmdb.org/t/p/w500/de.png"));
    assert_eq!(best_logo(&logos, "es").as_deref(), Some("https://image.tmdb.org/t/p/w500/en.png"));
    assert_eq!(best_logo(&serde_json::json!([{"file_path": "/x.svg", "iso_639_1": "en"}]), "de"), None);
    assert_eq!(best_logo(&serde_json::Value::Null, "de"), None);
}

#[cfg(test)]
mod count_through_tests {
    use super::*;

    fn online(seasons: &[u32], episodes: u32) -> Details {
        Details {
            seasons: seasons.iter().map(|n| Season { index: *n, ..Default::default() }).collect(),
            episodes: std::iter::once((0, 1)).chain((1..=episodes).map(|n| (1, n)))
                .map(|(season, episode)| Episode { season, episode, title: format!("{season}-{episode}"), ..Default::default() }).collect(),
            ..Default::default()
        }
    }
    fn files(seasons: &[(u32, u32)]) -> Vec<(u32, u32)> {
        seasons.iter().flat_map(|(s, n)| (1..=*n).map(move |e| (*s, e))).collect()
    }
    fn title(d: &Details, s: u32, e: u32) -> Option<&str> {
        d.episodes.iter().find(|x| x.season == s && x.episode == e).map(|x| x.title.as_str())
    }
    const FIVE: [(u32, u32); 6] = [(0, 1), (1, 28), (2, 25), (3, 48), (4, 21), (5, 31)];

    #[test]
    fn one_long_season_online_is_counted_through_the_seasons_here() {
        let mut d = online(&[0, 1], 153);
        // A file missing in the middle of a season does not matter.
        let mut f = files(&FIVE);
        f.retain(|x| *x != (2, 7));
        assert_eq!(count_through(&mut d, &f), Ok(true));
        assert_eq!(title(&d, 1, 28), Some("1-28"));
        assert_eq!(title(&d, 2, 1), Some("1-29"));
        assert_eq!(title(&d, 3, 17), Some("1-70"));
        assert_eq!(title(&d, 5, 31), Some("1-153"));
        assert_eq!(title(&d, 0, 1), Some("0-1"));
        assert_eq!(d.episodes.len(), 154);
    }

    #[test]
    fn nothing_is_counted_through_when_the_numbers_do_not_fit() {
        let same = |d: &Details| d.episodes.iter().all(|e| e.title == format!("{}-{}", e.season, e.episode));
        // The last file of a season is missing; a season is missing.
        for f in [files(&[(1, 27), (2, 25), (3, 48), (4, 21), (5, 31)]), files(&[(1, 28), (3, 125)])] {
            let mut d = online(&[1], 153);
            assert!(count_through(&mut d, &f).is_err());
            assert!(same(&d));
        }
        // The seasons are online as well, one season here, or the episodes could not be read.
        let mut d = online(&[0, 1, 2], 153);
        assert_eq!(count_through(&mut d, &files(&FIVE)), Ok(false));
        let mut d1 = online(&[1], 153);
        assert_eq!(count_through(&mut d1, &files(&[(0, 3), (1, 153)])), Ok(false));
        assert!(same(&d) && same(&d1));
        let mut none = online(&[1], 0);
        none.episodes.clear();
        assert_eq!(count_through(&mut none, &files(&FIVE)), Ok(false));
    }
}

#[test]
fn review_scores_stay_when_wikidata_could_not_be_asked() {
    let rt = json!({"score": "36%"});
    let old = json!({"imdb": {"score": "6.5/10"}, "rotten_tomatoes": rt, "metacritic": {"score": "49/100"}, "tmdb": {"score": "6.1/10"}});
    // A failed fetch keeps the review sites; what the fetch did bring (TMDB's own) wins.
    let kept = keep_review_scores(&json!({"tmdb": {"score": "6.2/10"}}), &old);
    assert_eq!(kept, json!({"imdb": {"score": "6.5/10"}, "rotten_tomatoes": rt, "metacritic": {"score": "49/100"}, "tmdb": {"score": "6.2/10"}}));
    assert_eq!(keep_review_scores(&json!({}), &Value::Null), json!({}));
    // Asked again: Wikidata's answer counts (a site it no longer has goes), IMDb's file rating stays.
    let fresh = json!({"imdb": {"score": "6.4/10"}, "rotten_tomatoes": {"score": "37%"}});
    let took = take_review_scores(&old, &fresh);
    assert_eq!(took, json!({"imdb": {"score": "6.5/10"}, "rotten_tomatoes": {"score": "37%"}, "tmdb": {"score": "6.1/10"}}));
    assert_eq!(take_review_scores(&json!({}), &fresh)["imdb"], fresh["imdb"]);
    // 1 hour, 4, 16, 64, then a week.
    let h = 3600;
    assert_eq!([1, 2, 3, 4, 5, 30].map(review_scores_wait), [h, 4 * h, 16 * h, 64 * h, 7 * 24 * h, 7 * 24 * h]);
}

#[test]
fn the_rotten_tomatoes_audience_score_is_the_popcornmeter_not_the_critics_average() {
    let rs = |method: &str, score: &str| ReviewScore { by: "Q105584".into(), method: method.into(), time: "2021-10-05".into(), score: score.into(), count: None };
    // Sleuth (2007) on Wikidata: the Tomatometer and the critics' average, no Popcornmeter.
    let r = pick_scores(&[rs("Q108403393", "36%"), rs("Q108403540", "5.2/10")], Some("m/sleuth"), None, None);
    assert_eq!(r["rotten_tomatoes"]["score"], "36%");
    assert!(r.get("rotten_tomatoes_audience").is_none(), "the critics' average is no audience score");
    // With a Popcornmeter it is the audience score, and never taken for the Tomatometer.
    let r = pick_scores(&[rs("Q131100566", "51%"), rs("Q108403393", "36%")], None, None, None);
    assert_eq!((r["rotten_tomatoes"]["score"].as_str(), r["rotten_tomatoes_audience"]["score"].as_str()), (Some("36%"), Some("51%")));
    let r = pick_scores(&[rs("Q131100566", "51%")], None, None, None);
    assert!(r.get("rotten_tomatoes").is_none() && r["rotten_tomatoes_audience"]["score"] == "51%");
}
