//! Tests for the stored data.

use super::*;

#[test]
fn shown_name_is_the_full_name_or_the_user_name() {
    let mut u: User = serde_json::from_value(serde_json::json!({"id": 1, "username": "fab92", "admin": false, "password_hash": "", "salt": "", "created_at": 0})).unwrap();
    assert_eq!(u.display_name(), "fab92");
    u.full_name = "  ".into();
    assert_eq!(u.display_name(), "fab92");
    u.full_name = " Fabian Bauer ".into();
    assert_eq!(u.display_name(), "Fabian Bauer");
}

#[cfg(test)]
mod normalize_tests {
    use super::*;
    #[test]
    fn age_ratings_and_genres_get_one_spelling() {
        for r in ["12", "FSK 12", "FSK12", "DE-12", "ab 12", "Germany:12", "FSK-12"] { assert_eq!(normalize_age_rating(r), "FSK 12", "{r}"); }
        assert_eq!(normalize_age_rating("0"), "FSK 0");
        assert_eq!(normalize_age_rating("PG-13"), "PG-13");
        assert_eq!(normalize_age_rating("TV-MA"), "TV-MA");
        assert_eq!(normalize_genre("Horrorfilm"), "Horror");
        assert_eq!(normalize_genre("Familienfilm"), "Familie");
        assert_eq!(normalize_genre("Sci-Fi"), "Science Fiction");
        assert_eq!(normalize_genre("Film Noir"), "Film Noir");
        assert_eq!(normalize_genre("Drama"), "Drama");
        assert_eq!(normalize_genre("Buddy-Film"), "Buddy");
        assert_eq!(normalize_genre("Buddy-Cop-Film"), "Buddy-Cop");
    }
    #[test]
    fn articles_are_left_off_when_asked() {
        set_articles(true, "the, die");
        assert_eq!(sort_title("The Matrix"), "matrix");
        assert_eq!(sort_title("Die Abbotts"), "abbotts");
        set_articles(false, "the");
        assert_eq!(sort_title("The Matrix"), "the matrix");
        set_articles(true, DEFAULT_ARTICLES);
    }
}

#[test]
fn kinds_of_libraries_and_titles_by_their_names_and_numbers() {
    for (name, kind, top) in [("Movies", SectionKind::Movie, ItemKind::Movie), ("tv", SectionKind::Show, ItemKind::Show),
        ("homevideo", SectionKind::Other, ItemKind::Video), ("8", SectionKind::Music, ItemKind::Artist)] {
        let k = SectionKind::parse(name).unwrap();
        assert_eq!((k, k.top_kind()), (kind, top));
        assert_eq!(SectionKind::parse(k.as_str()), Some(k), "{name}");
    }
    assert_eq!(SectionKind::parse("photos"), None);
    // Plex's numbers and names: a clip is a video, a song a track; a video counts as a movie.
    for (name, kind, code) in [("1", ItemKind::Movie, 1), ("Show", ItemKind::Show, 2), ("3", ItemKind::Season, 3), ("episode", ItemKind::Episode, 4),
        ("clip", ItemKind::Video, 1), ("8", ItemKind::Artist, 8), ("album", ItemKind::Album, 9), ("song", ItemKind::Track, 10)] {
        let k = ItemKind::parse(name).unwrap();
        assert_eq!((k, k.code()), (kind, code), "{name}");
        assert_eq!(ItemKind::parse(k.as_str()), Some(k));
    }
    assert_eq!(ItemKind::parse("photo"), None);
}

#[test]
fn the_last_part_of_a_movie_in_several_files_holds_the_credits() {
    let file = |path: &str, ms: u64| MediaFile { path: path.into(), duration_ms: ms, ..Default::default() };
    let mut it: Item = serde_json::from_value(serde_json::json!({"id": 1, "section_id": 1, "kind": "movie", "title": "x", "sort_title": "x",
        "added_at": 0, "updated_at": 0})).unwrap();
    assert!(it.last_file_mut().is_none());
    it.file = Some(file("/m/a.mkv", 1000));
    assert_eq!(it.last_file_start_ms(), 0);
    it.last_file_mut().unwrap().duration_ms = 1500;
    assert_eq!(it.file.as_ref().unwrap().duration_ms, 1500, "one file: that one");
    it.parts = vec![file("/m/b.mkv", 2000), file("/m/c.mkv", 3000)];
    assert_eq!(it.last_file_start_ms(), 3500);
    it.last_file_mut().unwrap().duration_ms = 3100;
    assert_eq!((it.last_file().unwrap().path.as_str(), it.parts[1].duration_ms), ("/m/c.mkv", 3100));
    assert_eq!(it.part(1).map(|f| f.path.as_str()), Some("/m/b.mkv"));
    assert!(it.part(3).is_none());
}
