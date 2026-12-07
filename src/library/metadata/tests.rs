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

#[cfg(test)]
mod helper_tests {
    use super::*;

    #[test]
    fn review_scores_are_read_from_a_wikidata_entity_one_per_site_the_preferred_method_first_then_the_newest() {
        let claim = |score: &str, by: &str, method: Option<&str>, time: &str, n: Option<&str>| {
            let mut q = json!({"P447": [{"datavalue": {"value": {"id": by}}}], "P585": [{"datavalue": {"value": {"time": time}}}]});
            if let Some(m) = method { q["P459"] = json!([{"datavalue": {"value": {"id": m}}}]); }
            if let Some(n) = n { q["P7887"] = json!([{"datavalue": {"value": {"amount": n}}}]); }
            json!({"mainsnak": {"datavalue": {"value": score}}, "qualifiers": q})
        };
        let e = json!({"claims": {
            "P444": [
                // IMDb: an older user rating and a newer one; the newer counts.
                claim("7.9/10", "Q37312", Some("Q107218751"), "+2019-05-01T00:00:00Z", Some("+1000")),
                claim("8.1/10", "Q37312", Some("Q107218751"), "+2023-02-10T00:00:00Z", Some("+2500")),
                // Metacritic: a newer score by another method loses to the Metascore.
                claim("70/100", "Q150248", Some("Q106515043"), "+2018-01-01T00:00:00Z", None),
                claim("8.0/10", "Q150248", Some("Q000"), "+2024-01-01T00:00:00Z", None),
                // Rotten Tomatoes: only a percentage counts as the Tomatometer.
                claim("7.1/10", "Q105584", None, "+2024-01-01T00:00:00Z", None),
                claim("88%", "Q105584", None, "+2020-01-01T00:00:00Z", Some("+250")),
                // An empty score and an unknown site are left out.
                claim("", "Q37312", Some("Q107218751"), "+2025-01-01T00:00:00Z", None),
                claim("5/5", "Q999", None, "+2025-01-01T00:00:00Z", None),
            ],
            "P1258": [{"mainsnak": {"datavalue": {"value": "m/heat"}}}],
            "P1712": [{"mainsnak": {"datavalue": {"value": "movie/heat"}}}],
            "P345": [{"mainsnak": {"datavalue": {"value": "tt0113277"}}}],
        }});
        let s = scores_from_entity(&e);
        assert_eq!(s, json!({
            "imdb": {"score": "8.1/10", "source": "Wikidata", "as_of": "2023-02-10", "count": 2500, "count_label": "votes", "url": "https://www.imdb.com/title/tt0113277/"},
            "metacritic": {"score": "70/100", "source": "Wikidata", "as_of": "2018-01-01", "url": "https://www.metacritic.com/movie/heat"},
            "rotten_tomatoes": {"score": "88%", "source": "Wikidata", "as_of": "2020-01-01", "count": 250, "count_label": "reviews", "url": "https://www.rottentomatoes.com/m/heat"},
        }));
        // An entity without scores has none, and no addresses either.
        assert_eq!(scores_from_entity(&json!({"claims": {"P345": [{"mainsnak": {"datavalue": {"value": "tt1"}}}]}})), json!({}));
    }

    #[test]
    fn review_scores_wait_an_hour_after_the_first_failure() {
        assert_eq!(review_scores_wait(0), 3600);
        assert_eq!(review_scores_wait(1000), 7 * 86400);
        // Never shorter than the one before.
        let w: Vec<u64> = (0..40).map(review_scores_wait).collect();
        assert!(w.windows(2).all(|p| p[0] <= p[1]), "{w:?}");
    }

    #[test]
    fn the_imdb_ratings_file_is_downloaded_only_when_it_is_gzip() {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::none());
        gz.write_all(&b"tconst\taverageRating\tnumVotes\ntt1\t7.0\t10\n".repeat(60)).unwrap();
        let packed = gz.finish().unwrap();
        let file = packed.clone();
        let _n = fake_internet::serve(move |p| match p {
            "datasets.imdbws.com/title.ratings.tsv.gz" => Some((200, "application/gzip", file.clone())),
            _ => None,
        });
        let dir = std::env::temp_dir().join(format!("lichtspiel-imdb-download-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dest = dir.join("imdb").join("ratings.tsv.gz");
        let got = download_imdb_ratings(&dest);
        let kept = std::fs::read(&dest).ok();
        let left = dest.with_extension("part").exists();
        drop(_n);
        // Something that is not the file (a web page, a short answer) is not kept.
        let _n = fake_internet::serve(|p| (p == "datasets.imdbws.com/title.ratings.tsv.gz").then(|| (200, "text/html", b"<html>busy</html>".repeat(100))));
        let wrong = download_imdb_ratings(&dir.join("other.gz"));
        drop(_n);
        let _n = fake_internet::serve(|_| None);
        let gone = download_imdb_ratings(&dir.join("other.gz"));
        let other = dir.join("other.gz").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, Ok(()));
        assert_eq!(kept, Some(packed));
        assert!(!left, "the part file stayed");
        assert_eq!(wrong.unwrap_err(), "the IMDb ratings file looks wrong (not gzip)");
        assert!(gone.unwrap_err().starts_with("could not download the IMDb ratings file"));
        assert!(!other);
    }

    #[test]
    fn the_imdb_ratings_file_is_read_for_the_wanted_ids_only_and_bad_lines_are_skipped() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("lichtspiel-imdb-read-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("r.tsv.gz");
        {
            let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&file).unwrap(), flate2::Compression::default());
            gz.write_all(b"tconst\taverageRating\tnumVotes\ntt1\t7.0\t10\ntt2\tx\t5\ntt3\n\ntt4\t6.4\t1234\ntt5\t9.9\t1\n").unwrap();
        }
        let wanted: std::collections::HashSet<String> = ["tt1", "tt2", "tt3", "tt4", "tt9"].iter().map(|s| s.to_string()).collect();
        let got = read_imdb_ratings(&file, &wanted).unwrap();
        let missing = read_imdb_ratings(&dir.join("none.gz"), &wanted);
        // Not gzip: the file is damaged.
        std::fs::write(&file, b"tconst\taverageRating\n").unwrap();
        let damaged = read_imdb_ratings(&file, &wanted);
        let _ = std::fs::remove_dir_all(&dir);
        let mut ids: Vec<&String> = got.keys().collect();
        ids.sort();
        assert_eq!(ids, ["tt1", "tt4"]);
        assert_eq!(got["tt4"], (6.4, 1234));
        assert!(missing.is_err());
        assert!(damaged.is_err_and(|e| e.contains("damaged")), "a file that is not gzip read as empty");
        let s = imdb_score(6.44, 1234, "tt4");
        assert_eq!((s["score"].as_str(), s["count"].as_u64(), s["url"].as_str()), (Some("6.4/10"), Some(1234), Some("https://www.imdb.com/title/tt4/")));
        assert_eq!(s["as_of"], crate::data::db::today());
    }

    #[test]
    fn titles_with_a_typo_or_a_year_off_by_one_still_fit_and_other_years_do_not() {
        assert!(near("terminator", "terminater") && near("matrix", "matrixx") && near("matrix", "matix"));
        assert!(!near("matrix", "mtarix") && !near("alien", "aliens2") && !near("heat", "heap"), "short words must be equal");
        assert!(near("up", "up"));
        // Exact title: 1.0, plus 0.2 for the same year, 0.05 for one year off, minus 0.4 for others.
        assert_eq!(score("Heat", Some(1995), "Heat", Some(1995)), 1.2);
        assert_eq!(score("Heat", Some(1995), "Heat", Some(1996)), 1.05);
        assert_eq!(score("Heat", Some(1995), "Heat", None), 1.0);
        assert!((score("Heat", Some(1995), "Heat", Some(1986)) - 0.6).abs() < 1e-9);
        // A typo in one word of two.
        assert!(score("Termintor Genisys", None, "Terminator Genisys", None) > 0.85);
        // A title with its subtitle against the main title alone.
        assert!(score("Mission Impossible", Some(2018), "Mission: Impossible – Fallout", Some(2018)) < 0.85);
        assert!(score("Fallout", Some(2018), "Mission: Impossible – Fallout", Some(2018)) < 0.85);
        assert!(score("Die Abbotts", None, "Die Abbotts: Wenn Hass die Liebe toetet", None) >= 0.93);
        let c = |score: f64| Candidate { source: "tmdb".into(), id: "1".into(), title: "x".into(), year: None, summary: String::new(), thumb: None, score };
        assert!(acceptable(&c(0.85)) && !acceptable(&c(0.849)));
    }

    #[test]
    fn titles_are_compared_without_case_accents_apostrophes_or_a_leading_article() {
        assert_eq!(normalize("Amélie"), "amelie");
        assert_eq!(normalize("Schindler’s Liste"), "schindlers liste");
        assert_eq!(normalize("Das Boot"), "boot");
        assert_eq!(normalize("Der"), "der", "a title that is only an article keeps it");
        assert_eq!(normalize("  Léon:   The Professional!  "), "leon the professional");
        assert_eq!(normalize("Straße"), "strasse");
        assert_eq!(normalize("Ça & là"), "ca and la");
    }

    #[test]
    fn small_text_helpers() {
        assert_eq!(year_of("+1999-03-31T00:00:00Z"), Some(1999));
        assert_eq!(year_of("2021"), Some(2021));
        assert_eq!((year_of("1700-01-01"), year_of(""), year_of("19x9")), (None, None, None));
        assert_eq!(enc("Léon: The Professional/2"), "L%C3%A9on%3A%20The%20Professional%2F2");
        assert_eq!(enc("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(strip_html("<p>Tom &amp; Jerry&nbsp;<b>&quot;go&quot;</b> it&#39;s</p>\n"), "Tom & Jerry \"go\" it's");
        // Long text is cut after the last sentence in its second half, else with "…".
        assert_eq!(shorten("First sentence here. Second one is longer.", 30), "First sentence here.");
        assert_eq!(shorten("Short. A very long second sentence goes on", 30), "Short. A very long second sent…");
        assert_eq!(shorten("One\n\nTwo", 100), "One\nTwo");
        assert_eq!(shorten("äöüäöü", 3), "äöü…");
        assert_eq!(commons("Heat (1995).jpg", 300), "https://commons.wikimedia.org/wiki/Special:FilePath/Heat%20%281995%29.jpg?width=300");
        assert_eq!((region("de"), region("sv"), region("ja"), region("xx")), ("DE", "SE", "JP", "US"));
        let mut s = Settings::default();
        for (set, want) in [(" DE ", "de"), ("deu", "en"), ("", "en"), ("d1", "en"), ("fr", "fr")] {
            s.metadata_language = set.into();
            assert_eq!(lang_of(&s), want, "{set:?}");
        }
    }

    #[test]
    fn pictures_are_known_by_their_first_bytes_and_drawings_are_not_posters() {
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_type(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(image_type(b"GIF89a"), Some("image/gif"));
        assert_eq!(image_type(b""), None);
        let dir = std::env::temp_dir().join(format!("lichtspiel-imgtype-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("p.jpg"), b"\x89PNG\r\n\x1a\n....").unwrap();
        std::fs::write(dir.join("h.jpg"), b"<html>").unwrap();
        let got = (file_image_type(&dir.join("p.jpg")), file_image_type(&dir.join("h.jpg")), file_image_type(&dir.join("none.jpg")));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, (Some("image/png"), None, None));
        for f in ["Heat_wordmark.png", "Lost Title Card.jpg", "lost-titlecard.png", "LOGO.png"] {
            assert!(is_logo(f), "{f}");
        }
        assert!(!is_logo("Heat_poster.jpg"));
        // A thumbnail already, or not on Wikimedia, or not a drawing: nothing to convert.
        assert_eq!(raster_version("https://upload.wikimedia.org/wikipedia/commons/thumb/d/d0/A.svg/500px-A.svg.png"), None);
        assert_eq!(raster_version("https://upload.wikimedia.org/wikipedia/commons/d/d0/A.jpg"), None);
        assert_eq!(raster_version("https://commons.wikimedia.org/wiki/Special:FilePath/A.svg?width=300").as_deref(), Some("https://commons.wikimedia.org/wiki/Special:FilePath/A.svg?width=300"));
        assert_eq!(raster_version("https://commons.wikimedia.org/wiki/Special:FilePath/A.svg?lang=de").as_deref(), Some("https://commons.wikimedia.org/wiki/Special:FilePath/A.svg?lang=de&width=600"));
    }

    #[test]
    fn a_library_style_name_puts_its_article_back_in_front() {
        assert_eq!(move_article_front("Matrix, The").as_deref(), Some("The Matrix"));
        assert_eq!(move_article_front("  Boot, Das (1981) ").as_deref(), Some("Das Boot (1981)"));
        assert_eq!(move_article_front("Fabuleux destin d'Amélie Poulain, Le").as_deref(), Some("Le Fabuleux destin d'Amélie Poulain"));
        assert_eq!(move_article_front("Matrix, the").as_deref(), Some("the Matrix"));
        for t in ["Hallo, Welt", ", Der", "Matrix", "Boot, Das (zwei)", "Me, Myself, and Irene"] {
            assert_eq!(move_article_front(t), None, "{t}");
        }
        // The library-style name is still tried, right after the one with the article in front.
        let v = title_variants("Matrix, The");
        assert_eq!(v[..2], ["The Matrix".to_string(), "Matrix, The".to_string()]);
        assert!(title_variants("Hello, World!").contains(&"Hello World".to_string()));
        assert_eq!(title_variants("Up"), ["Up"]);
    }

    #[test]
    fn more_ids_in_the_search_box() {
        assert_eq!(typed_id("imdb=tt0113277"), Some(("imdb", "tt0113277".into())));
        assert_eq!(typed_id("TMDB 949"), Some(("tmdb", "949".into())));
        assert_eq!(typed_id("https://www.themoviedb.org/tv/1399-game-of-thrones"), Some(("tmdb", "1399".into())));
        // Too short to be an IMDb id; a TMDB id that is no number; an IMDb page that is no title.
        for s in ["tt123", "tmdb:abc", "imdb:603", "https://www.imdb.com/name/nm0000158/", "https://www.themoviedb.org/movie/the-matrix", "tmdb:"] {
            assert_eq!(typed_id(s), None, "{s}");
        }
    }

    #[test]
    fn coming_episodes_need_an_id_tvmaze_knows() {
        let s = Settings::default();
        assert_eq!(coming_episodes(&s, &json!({}), "2026-01-01"), Err("no id TVmaze knows".into()));
        // A TMDB id without a TMDB key, an id of 0 or empty: none of them is one.
        let mut s2 = Settings::default();
        s2.tmdb_api_key = " ".into();
        assert_eq!(coming_episodes(&s2, &json!({"tmdb": 1399, "tvdb": "0", "imdb": ""}), "2026-01-01"), Err("no id TVmaze knows".into()));
        // Episodes without a season or air date are left out; an empty list for no episodes.
        let v = json!({"_embedded": {"episodes": [{"number": 1, "airdate": "2027-01-01"}, {"season": 1, "number": 2, "airdate": null}]}});
        assert!(tvmaze_coming(&v, "2026-01-01").is_empty());
        assert!(tvmaze_coming(&json!({}), "2026-01-01").is_empty());
    }
}

#[cfg(test)]
mod tvmaze_tests {
    use super::*;
    use fake_internet::{json as answer, Answer};

    /// TVmaze knowing "Dark" as show 17861 (in English only), Wikidata and the German Wikipedia knowing it in German.
    fn net(path: &str, wikidata: bool, scores: bool) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "api.tvmaze.com/shows/17861" => answer(json!({"id": 17861, "name": "Dark", "premiered": "2017-12-01", "summary": "<p>A missing child.</p>",
                "webChannel": {"name": "Netflix"}, "externals": {"imdb": "tt5753856"}, "_embedded": {"episodes": [{"season": 1, "number": 1, "name": "Secrets"}]}})),
            "api.tvmaze.com/shows/17861/images" => Some((500, "text/plain", b"down".to_vec())),
            // The review scores (P444), and the show by its TVmaze id or its IMDb id.
            "query.wikidata.org/sparql" if q.contains("P444") => if scores { answer(json!({"results": {"bindings": []}})) } else { Some((500, "text/plain", b"down".to_vec())) },
            "query.wikidata.org/sparql" => answer(if wikidata { json!({"results": {"bindings": [{"item": {"value": "http://www.wikidata.org/entity/Q27665148"}}]}}) } else { json!({"results": {"bindings": []}}) }),
            "www.wikidata.org/w/api.php" => answer(json!({"entities": {"Q27665148": {"labels": {"de": {"value": "Dark (Serie)"}}, "sitelinks": {"dewiki": {"title": "Dark (Fernsehserie)"}}}}})),
            "de.wikipedia.org/w/api.php" if q.contains("Dark%20%28Fernsehserie%29") || q.contains("Dark+%28Fernsehserie%29") =>
                answer(json!({"query": {"pages": [{"extract": "Dark ist eine deutsche Science-Fiction-Serie über das Verschwinden von Kindern in Winden."}]}})),
            _ => None,
        }
    }

    fn german() -> Settings { let mut s = Settings::default(); s.metadata_language = "de".into(); s }

    #[test]
    fn a_show_from_tvmaze_gets_its_german_title_and_summary_from_wikidata_and_wikipedia() {
        let n = fake_internet::serve(|p| net(p, true, true));
        let d = tvmaze_fetch(&german(), "17861").unwrap();
        let m = &d.meta;
        assert_eq!((&m["title"], &m["extra"]["original_title"], &m["extra"]["metadata_language"]), (&json!("Dark (Serie)"), &json!("Dark"), &json!("de")), "{m}");
        assert!(m["summary"].as_str().unwrap().starts_with("Dark ist eine deutsche"), "{m}");
        assert_eq!((&m["studio"], &m["year"]), (&json!("Netflix"), &json!(2017)));
        assert_eq!((d.art_url, d.episodes.len()), (None, 1), "no background when TVmaze's pictures cannot be read");
        // Looked for by the TVmaze id and the IMDb id together.
        let asked = n.asked.lock().unwrap().clone();
        assert!(asked.iter().any(|a| a.starts_with("query.wikidata.org/sparql") && !a.contains("P444") && a.contains("P8600") && a.contains("tt5753856")), "{asked:?}");
    }

    #[test]
    fn without_wikidata_the_show_stays_english_and_failed_review_scores_are_noted() {
        let _n = fake_internet::serve(|p| net(p, false, false));
        let d = tvmaze_fetch(&german(), "17861").unwrap();
        let m = &d.meta;
        assert_eq!((&m["title"], &m["summary"], &m["extra"]["metadata_language"]), (&json!("Dark"), &json!("A missing child."), &json!("en")), "{m}");
        assert_eq!(m["extra"]["ratings"], json!({}));
        assert!(m["extra"]["review_scores_failed"].is_string(), "{m}");
        assert!(m["extra"].get("original_title").is_none());
    }
}

#[cfg(test)]
mod coming_episodes_tests {
    use super::*;
    use fake_internet::{json as answer, Answer};

    fn net(path: &str) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "api.themoviedb.org/3/tv/1399" => answer(json!({"status": "Returning Series", "next_episode_to_air": {"season_number": 2}})),
            "api.themoviedb.org/3/tv/1400" => answer(json!({"status": "Ended", "next_episode_to_air": null})),
            "api.themoviedb.org/3/tv/1399/season/2" if q.contains("language=de") => answer(json!({"episodes": [
                {"episode_number": 1, "name": "Gestern", "air_date": "2026-01-01"},
                {"episode_number": 2, "name": "Morgen", "air_date": "2027-02-01"},
                {"episode_number": 3, "name": "Irgendwann", "air_date": null}]})),
            "api.tvmaze.com/shows/169" if q == "embed=episodes" => answer(json!({"status": "Ended", "_embedded": {"episodes": [
                {"season": 5, "number": 16, "name": "Felina", "airdate": "2027-09-29"}]}})),
            "api.tvmaze.com/lookup/shows" if q == "thetvdb=81189" => answer(json!({"id": 169})),
            _ => None,
        }
    }

    fn settings(key: &str) -> Settings { let mut s = Settings::default(); s.tmdb_api_key = key.into(); s.metadata_language = "de".into(); s }

    #[test]
    fn coming_episodes_come_from_tmdb_with_a_key_and_its_id_else_from_tvmaze() {
        let _n = fake_internet::serve(net);
        // TMDB: the season of the next episode, from the day asked on, in the library's language.
        let got = coming_episodes(&settings("k"), &json!({"tmdb": 1399, "tvmaze": "169"}), "2026-06-01");
        assert_eq!(got, Ok((false, vec![(2, 2, "Morgen".to_string(), "2027-02-01".to_string())])));
        assert_eq!(coming_episodes(&settings("k"), &json!({"tmdb": "1400"}), "2026-06-01"), Ok((true, vec![])), "ended, nothing to come");
        // Without a key: TVmaze, by its own id or found by TheTVDB's.
        let felina = Ok((true, vec![(5, 16, "Felina".to_string(), "2027-09-29".to_string())]));
        assert_eq!(coming_episodes(&settings(""), &json!({"tmdb": 1399, "tvmaze": 169}), "2026-06-01"), felina);
        assert_eq!(coming_episodes(&settings(""), &json!({"tvdb": "81189", "imdb": "tt0903747"}), "2026-06-01"), felina);
        // Not known there, or no id at all (0 and "" count as none).
        assert!(coming_episodes(&settings(""), &json!({"imdb": "tt0000001"}), "2026-06-01").is_err());
        assert_eq!(coming_episodes(&settings("k"), &json!({"tvmaze": "0", "tvdb": ""}), "2026-06-01"), Err("no id TVmaze knows".to_string()));
    }
}

#[cfg(test)]
mod search_more_tests {
    use super::*;
    use fake_internet::{json as answer, Answer};

    /// TVmaze knowing "Arsen" (show 7) and Breaking Bad (169, also by its IMDb id); TMDB knowing nothing by name
    /// but Breaking Bad by its IMDb id (1396); Wikidata knowing TMDB's 1396 as TVmaze's 169; OMDb with IMDb's plot.
    fn net(path: &str) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "api.tvmaze.com/search/shows" if q == "q=Arsen" => answer(json!([{"show": {"id": 7, "name": "Arsen", "premiered": "1944-01-01"}}])),
            "api.tvmaze.com/search/shows" => answer(json!([])),
            "api.tvmaze.com/lookup/shows" if q == "imdb=tt0903747" => answer(json!({"id": 169})),
            "api.tvmaze.com/shows/169" => answer(json!({"id": 169, "name": "Breaking Bad", "premiered": "2008-01-20", "externals": {"imdb": "tt0903747"}, "image": {"original": "https://static.tvmaze.com/p.jpg"}})),
            "api.themoviedb.org/3/search/tv" | "api.themoviedb.org/3/search/movie" => answer(json!({"results": []})),
            "api.themoviedb.org/3/find/tt0903747" => answer(json!({"movie_results": [], "tv_results": [{"id": 1396}]})),
            "api.themoviedb.org/3/find/81189" => answer(json!({"movie_results": [], "tv_results": []})),
            "query.wikidata.org/sparql" if q.contains("P4983") => answer(json!({"results": {"bindings": [{"v": {"value": "169"}}]}})),
            "query.wikidata.org/sparql" => answer(json!({"results": {"bindings": []}})),
            "www.omdbapi.com/" if q.contains("i=tt0903747") => answer(json!({"Response": "True", "Plot": "IMDb's own plot."})),
            "www.omdbapi.com/" => answer(json!({"Response": "True", "Plot": "N/A"})),
            _ => None,
        }
    }

    fn with_key(key: &str) -> Settings { let mut s = Settings::default(); s.tmdb_api_key = key.into(); s }

    #[test]
    fn a_title_nobody_knows_is_tried_without_its_year_and_then_with_fewer_words() {
        let n = fake_internet::serve(net);
        let got = search(&with_key(""), ItemKind::Show, "Arsen und Spitzenhaeubchen", Some(1944)).unwrap();
        assert_eq!(got.iter().map(|c| (c.source.as_str(), c.id.as_str())).collect::<Vec<_>>(), [("tvmaze", "7")]);
        let asked = n.asked.lock().unwrap().clone();
        assert!(asked.iter().any(|a| a.contains("q=Arsen%20und%20Spitzenh%C3%A4ubchen")), "the umlaut spelling too: {asked:?}");
        // With a TMDB key that knows nothing: TVmaze after all; and nothing anywhere is no error.
        let got = search(&with_key("k"), ItemKind::Show, "Arsen", None).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(search(&with_key("k"), ItemKind::Show, "Niemand", None).map(|l| l.len()), Ok(0));
    }

    #[test]
    fn an_imdb_id_typed_in_finds_the_show_and_says_when_it_is_no_movie() {
        let _n = fake_internet::serve(net);
        let got = search(&with_key(""), ItemKind::Show, "tt0903747", None).unwrap();
        assert_eq!((got[0].source.as_str(), got[0].id.as_str(), got[0].title.as_str(), got[0].year), ("tvmaze", "169", "Breaking Bad", Some(2008)));
        assert_eq!(got[0].thumb.as_deref(), Some("https://static.tvmaze.com/p.jpg"));
        assert_eq!(search(&with_key(""), ItemKind::Movie, "imdb-tt0903747", None).unwrap_err(), "imdb-tt0903747 is a show, but this item is a movie");
    }

    #[test]
    fn an_id_is_resolved_through_tmdb_or_the_free_sources() {
        let _n = fake_internet::serve(net);
        assert_eq!(resolve_id(&with_key("k"), ItemKind::Show, "imdb", "tt0903747"), Ok(("tmdb".into(), "1396".into())));
        assert_eq!(resolve_id(&with_key("k"), ItemKind::Show, "tmdb", "1396"), Ok(("tmdb".into(), "1396".into())));
        // A TMDB id without a key: TVmaze's through Wikidata.
        assert_eq!(resolve_id(&with_key(""), ItemKind::Show, "tmdb", "1396"), Ok(("tvmaze".into(), "169".into())));
        // TheTVDB for a movie: TMDB only, and with it not known.
        assert_eq!(resolve_id(&with_key(""), ItemKind::Movie, "tvdb", "81189"), Err("A TheTVDB id needs a TMDB key for movies".into()));
        assert_eq!(resolve_id(&with_key("k"), ItemKind::Movie, "tvdb", "81189"), Err("Nothing found online for {tvdb-81189}".into()));
        assert_eq!(resolve_id(&with_key(""), ItemKind::Movie, "imdb", "tt0000001"), Err("Nothing found online for {imdb-tt0000001}".into()));
    }

    #[test]
    fn with_an_omdb_key_the_plot_is_imdbs() {
        let _n = fake_internet::serve(net);
        let mut s = with_key("");
        assert!(fetch(&s, ItemKind::Show, "nowhere", "1", &[]).unwrap_err().contains("unknown source"));
        s.omdb_api_key = "abc123".into();
        let d = fetch(&s, ItemKind::Show, "tvmaze", "169", &[]).unwrap();
        assert_eq!((&d.meta["summary"], &d.meta["extra"]["plot_source"]), (&json!("IMDb's own plot."), &json!("imdb")));
        assert_eq!(imdb_plot(&s, "tt0000001"), None, "N/A is no plot");
        assert_eq!(imdb_plot(&s, "nm0000001"), None, "not a title's id");
        s.omdb_api_key = "a b".into();
        assert_eq!(imdb_plot(&s, "tt0903747"), None, "a key that cannot be one");
    }
}

#[cfg(test)]
mod tmdb_more_tests {
    use super::*;
    use fake_internet::{json as answer, Answer};

    fn de(key: &str) -> Settings { let mut s = Settings::default(); s.tmdb_api_key = key.into(); s.metadata_language = "de".into(); s }

    /// TMDB knowing Al Pacino (1158, no German biography), the show 1399 in German with an untranslated
    /// season 1 and no poster of its own, and a film only when searched without its year.
    fn tmdb(path: &str) -> Option<Answer> {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        match p {
            "api.themoviedb.org/3/search/person" if q.contains("query=Al%20Pacino") => answer(json!({"results": [{"id": 1158}]})),
            "api.themoviedb.org/3/search/person" => answer(json!({"results": []})),
            "api.themoviedb.org/3/person/1158" if q.contains("language=en") => answer(json!({"biography": "An American actor."})),
            "api.themoviedb.org/3/person/1158" => answer(json!({"name": "Al Pacino", "biography": "", "birthday": "1940-04-25", "known_for_department": "Acting",
                "external_ids": {"imdb_id": "nm0000199"}, "images": {"profiles": [{"file_path": "/a.jpg"}]},
                "combined_credits": {
                    "cast": [{"id": 949, "media_type": "movie", "title": "Heat", "release_date": "1995-12-15", "character": "Vincent Hanna"},
                             {"id": 238, "media_type": "movie", "title": "The Godfather", "release_date": "1972-03-14", "character": "Michael"},
                             {"id": 5, "media_type": "tv", "name": "Late Show", "first_air_date": "2015-09-08", "genre_ids": [10767]}],
                    "crew": [{"id": 949, "media_type": "movie", "title": "Heat", "release_date": "1995-12-15", "job": "Producer"},
                             {"id": 949, "media_type": "movie", "title": "Heat", "release_date": "1995-12-15", "job": "Caterer"},
                             {"id": 77, "media_type": "movie", "title": "Chinese Coffee", "release_date": "2000-09-02", "job": "Director"}]}})),
            "api.themoviedb.org/3/search/movie" if q.contains("year=1999") => answer(json!({"results": []})),
            "api.themoviedb.org/3/search/movie" => answer(json!({"results": [{"id": 603, "title": "Matrix", "original_title": "The Matrix", "release_date": "1999-03-30"}]})),
            "api.themoviedb.org/3/tv/1399" if q.starts_with("language=en") => answer(json!({"overview": "Seven noble families fight."})),
            "api.themoviedb.org/3/tv/1399" => answer(json!({"name": "Game of Thrones", "original_name": "Game of Thrones", "overview": "", "first_air_date": "2011-04-17",
                "status": "Ended", "vote_average": 8.46, "vote_count": 100, "networks": [{"name": "HBO"}], "genres": [{"name": "Drama"}],
                "created_by": [{"name": "David Benioff"}], "external_ids": {"imdb_id": "tt0944947", "tvdb_id": 121361},
                "content_ratings": {"results": [{"iso_3166_1": "US", "rating": "TV-MA"}, {"iso_3166_1": "DE", "rating": "16"}]},
                "aggregate_credits": {"cast": [{"id": 22970, "name": "Peter Dinklage", "roles": [{"character": "Tyrion"}], "profile_path": "/p.jpg"}]},
                "seasons": [{"season_number": 1, "overview": "", "poster_path": "/s1.jpg"}]})),
            "api.themoviedb.org/3/tv/1399/images" => answer(json!({"posters": [{"file_path": "/en.jpg"}], "backdrops": [{"file_path": "/bg.jpg"}]})),
            "api.themoviedb.org/3/tv/1399/season/1" if q.contains("language=en") => answer(json!({"overview": "Winter is coming.", "episodes": [
                {"episode_number": 1, "name": "Winter Is Coming", "overview": "Lord Stark is asked."}]})),
            "api.themoviedb.org/3/tv/1399/season/1" => answer(json!({"overview": "", "episodes": [
                {"episode_number": 1, "name": "Folge 1", "overview": "", "air_date": "2011-04-17", "vote_average": 8.1, "still_path": "/e1.jpg"}]})),
            "query.wikidata.org/sparql" => answer(json!({"results": {"bindings": []}})),
            _ => None,
        }
    }

    #[test]
    fn a_persons_details_with_the_english_biography_and_one_line_per_title() {
        let _n = fake_internet::serve(tmdb);
        assert!(person_details(&de(""), "tmdb-1158", "").unwrap_err().contains("TMDB API key"));
        assert_eq!(person_details(&de("k"), "x-1", " ").unwrap_err(), "Unknown person");
        assert_eq!(person_details(&de("k"), "x-1", "Niemand").unwrap_err(), "No person of that name found at TMDB");
        // Found by name (a person from another source).
        let v = person_details(&de("k"), "wikidata-Q41163", "Al Pacino").unwrap();
        assert_eq!((&v["tmdb_id"], &v["biography"], &v["imdb_id"]), (&json!(1158), &json!("An American actor."), &json!("nm0000199")));
        assert_eq!(v["photos"][0]["url"], "https://image.tmdb.org/t/p/w342/a.jpg");
        // Actor and producer of Heat on one line; a talk show and other jobs left out; the newest first.
        let lines: Vec<(String, String)> = v["credits"].as_array().unwrap().iter().map(|c| (c["title"].as_str().unwrap().to_string(), c["role"].as_str().unwrap().to_string())).collect();
        assert_eq!(lines, [("Chinese Coffee".to_string(), "Director".to_string()), ("Heat".into(), "Vincent Hanna · Producer".into()), ("The Godfather".into(), "Michael".into())]);
    }

    #[test]
    fn a_key_that_is_a_token_is_sent_as_one_and_a_search_without_hits_drops_its_year() {
        let n = fake_internet::serve_calls(|c| tmdb(&c.path));
        let got = tmdb_search(&de("eyJtoken"), ItemKind::Movie, "Matrix", Some(1999)).unwrap();
        assert_eq!((got[0].id.as_str(), got[0].year), ("603", Some(1999)));
        let calls = n.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 2, "again without the year");
        assert!(calls.iter().all(|c| c.auth == "Bearer eyJtoken" && !c.path.contains("api_key")), "{:?}", calls.iter().map(|c| &c.path).collect::<Vec<_>>());
    }

    #[test]
    fn a_show_in_german_takes_what_is_missing_from_english() {
        let _n = fake_internet::serve(tmdb);
        let d = tmdb_fetch(&de("k"), ItemKind::Show, "1399", &[1]).unwrap();
        let m = &d.meta;
        assert_eq!((&m["title"], &m["summary"], &m["studio"], &m["content_rating"], &m["year"], &m["rating"]),
            (&json!("Game of Thrones"), &json!("Seven noble families fight."), &json!("HBO"), &json!("16"), &json!(2011), &json!(8.5)), "{m}");
        let x = &m["extra"];
        assert_eq!((&x["creators"], &x["ids"]["tvdb"], &x["show_status"], &x["cast"][0]["role"]), (&json!(["David Benioff"]), &json!(121361), &json!("Ended"), &json!("Tyrion")));
        assert_eq!(x["ratings"]["tmdb"]["score"], "8.5/10");
        // No poster in German: TMDB's English one.
        assert_eq!((d.poster_url.as_deref(), d.art_url.as_deref()), (Some("https://image.tmdb.org/t/p/w500/en.jpg"), Some("https://image.tmdb.org/t/p/w1280/bg.jpg")));
        // The season and its episode in English where German has nothing.
        assert_eq!(d.seasons[0].summary, "Winter is coming.");
        let e = &d.episodes[0];
        assert_eq!((e.season, e.episode, e.title.as_str(), e.summary.as_str(), e.rating), (1, 1, "Winter Is Coming", "Lord Stark is asked.", Some(8.1)));
    }
}
