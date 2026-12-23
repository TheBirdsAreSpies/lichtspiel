//! What a file is: a movie, an episode or an extra (trailers, featurettes …), from its place and name.

use super::*;

/// Folders for a movie's extras, as Plex names them, and the kind of extra.
pub const EXTRA_FOLDERS: &[(&str, &str)] = &[
    ("behind the scenes", "behindthescenes"), ("deleted scenes", "deleted"), ("featurettes", "featurette"),
    ("interviews", "interview"), ("scenes", "scene"), ("shorts", "short"), ("trailers", "trailer"),
    ("other", "other"), ("extras", "other"),
];
/// The kind of extra an extras folder holds, by its folder name
/// ("^trailer.?$", "^deleted.?(scene.?)?$", "^behind.?the.?scenes$",
/// "^featurette.?$", "^interview.?$", "^scene.?$", "^short.?$", "^other.?$",
/// "\bextras?\b"); ".?" is any one character, so "Trailers" and "Trailer_" count too.
pub fn extra_folder_kind(name: &str) -> Option<&'static str> {
    let n = name.trim().to_lowercase();
    // The pattern's words in order, with at most one character of any kind
    // between them (and after the last one when it ends in "").
    fn m(s: &str, parts: &[&str]) -> bool {
        let Some(rest) = s.strip_prefix(parts[0]) else { return false };
        if parts.len() == 1 {
            return rest.is_empty();
        }
        if m(rest, &parts[1..]) {
            return true;
        }
        let mut c = rest.chars();
        c.next().is_some() && m(c.as_str(), &parts[1..])
    }
    let found = [
        (&["trailer", ""][..], "trailer"),
        (&["deleted", ""][..], "deleted"),
        (&["deleted", "scene", ""][..], "deleted"),
        (&["behind", "the", "scenes"][..], "behindthescenes"),
        (&["featurette", ""][..], "featurette"),
        (&["interview", ""][..], "interview"),
        (&["scene", ""][..], "scene"),
        (&["short", ""][..], "short"),
        (&["other", ""][..], "other"),
    ];
    if let Some((_, kind)) = found.iter().find(|(parts, _)| m(&n, parts)) {
        return Some(kind);
    }
    // "\bextras?\b": the word "extra" or "extras" anywhere in the name.
    n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "extra" || w == "extras").then_some("other")
}

/// File name endings for extras next to the movie ("Avatar (2009)-trailer.mkv").
pub const EXTRA_SUFFIXES: &[&str] = &["behindthescenes", "deleted", "featurette", "interview", "scene", "short", "trailer", "other"];

/// A file that looks like an extra of a movie.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraFile {
    /// trailer, behindthescenes, deleted, featurette, interview, scene, short, other
    pub kind: &'static str,
    /// The folder the movie it belongs to is in.
    pub movie_dir: PathBuf,
    /// Its own name, shown on the movie's page.
    pub title: String,
    /// For "Movie (2009)-trailer": "Movie (2009)", to tell movies in one folder apart.
    pub prefix: Option<String>,
}

/// Whether a file is an extra: it lies in an extras folder inside a movie's
/// folder ("Avatar (2009)/Trailers/Teaser.mkv"), or its name ends in an extra
/// word ("Avatar (2009)-trailer.mkv"). An extras folder right in the library
/// folder does not count (that may be a folder of movies called "Shorts").
pub fn extra_of(root: &Path, path: &Path) -> Option<ExtraFile> {
    let rel = path.strip_prefix(root).ok()?;
    let comps: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    let stem = path.file_stem()?.to_string_lossy().to_string();
    for i in 1..comps.len().saturating_sub(1) {
        let name = comps[i].to_lowercase();
        if let Some(kind) = EXTRA_FOLDERS.iter().find(|(f, _)| *f == name).map(|x| x.1).or_else(|| extra_folder_kind(&name)) {
            let movie_dir = comps[..i].iter().fold(root.to_path_buf(), |p, c| p.join(c));
            return Some(ExtraFile { kind, movie_dir, title: tidy(&stem), prefix: None });
        }
    }
    let lower = stem.to_lowercase();
    // A file called just "trailer" or "movie-trailer" is the trailer of the
    // movie in the same folder.
    if lower == "trailer" || lower == "movie-trailer" {
        return Some(ExtraFile { kind: "trailer", movie_dir: path.parent()?.to_path_buf(), title: "Trailer".into(), prefix: None });
    }
    for kind in EXTRA_SUFFIXES {
        let Some(before) = lower.strip_suffix(kind).and_then(|b| b.strip_suffix('-')) else { continue };
        let prefix = stem[..before.len()].trim_end().to_string();
        if prefix.is_empty() {
            continue;
        }
        let title = match *kind {
            "trailer" => "Trailer",
            "behindthescenes" => "Behind the scenes",
            "deleted" => "Deleted scene",
            "featurette" => "Featurette",
            "interview" => "Interview",
            "scene" => "Scene",
            "short" => "Short",
            _ => "Extra",
        };
        return Some(ExtraFile { kind, movie_dir: path.parent()?.to_path_buf(), title: title.into(), prefix: Some(prefix) });
    }
    None
}

/// What a file turned out to be.
#[derive(Debug, Clone)]
pub struct Parsed {
    pub kind: ItemKind,
    pub title: String,
    pub year: Option<u32>,
    pub show: Option<(String, Option<u32>)>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// The last episode in a file with several (S01E04E06: 6); None for a file with one.
    pub last_episode: Option<u32>,
    /// A song: who, which album, which number.
    pub music: Option<crate::library::music::MusicInfo>,
}

/// A number that stands alone in a file's name: the season and episode it means, and where it ends in the name.
pub(super) type BareNumber = (u32, u32, usize);

/// The episodes whose files only have a number of their own ("75 - Title", "Show_04_H264", "show-x264-102"), by
/// path. One name alone doesn't tell such a number from one in the title: it counts when most files of the folder
/// without a proper episode number are named alike up to it and differ in it. "102" is episode 2 of season 1 in
/// that season's folder, or when all of them are such numbers and no folder names the season. When one would
/// be an episode the show has already (also "Bonus 1" next to S01E01), all of these files stay without a number.
pub(super) fn bare_numbers(section: &Section, files: &[(&Path, &Path)]) -> HashMap<PathBuf, BareNumber> {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let show = |root: &Path, p: &Path| p.strip_prefix(root).ok().and_then(|r| r.components().next()).map(|c| root.join(c.as_os_str())).unwrap_or_default();
    // The episodes known by a proper number, and the other files by folder.
    let mut taken: HashSet<(PathBuf, u32, u32)> = HashSet::new();
    let mut folders: HashMap<&Path, Vec<(&Path, &Path, String)>> = HashMap::new();
    for (root, p) in files {
        let name = stem(p);
        if parse_episode(&name).is_some() {
            let e = classify(section, root, p);
            for n in e.episode.unwrap_or(0)..=e.last_episode.or(e.episode).unwrap_or(0) { taken.insert((show(root, p), e.season.unwrap_or(1), n)); }
        } else if let Some(dir) = p.parent().filter(|d| d != root) {
            folders.entry(dir).or_default().push((root, p, name));
        }
    }
    // Numbers of up to three digits with nothing glued to them, or four with a zero first ("0102", no year):
    // (start, end, number).
    let numbers = |name: &str| -> Vec<(usize, usize, u32)> {
        let b = name.as_bytes();
        let (mut v, mut i) = (vec![], 0);
        while i < b.len() {
            let n = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            let apart = |c: Option<&u8>| c.is_none_or(|c| c.is_ascii() && !c.is_ascii_alphanumeric());
            if ((1..=3).contains(&n) || (n == 4 && b[i] == b'0')) && apart(i.checked_sub(1).and_then(|k| b.get(k))) && apart(b.get(i + n)) {
                if let Ok(x) = name[i..i + n].parse() { v.push((i, i + n, x)); }
            }
            i += n.max(1);
        }
        v
    };
    type Named<'a> = (&'a Path, &'a Path, BareNumber);
    let mut groups: Vec<Vec<Named>> = vec![];
    for (dir, files) in folders {
        // By the name up to the number.
        let mut alike: HashMap<String, Vec<(usize, usize, u32)>> = HashMap::new();
        for (at, (_, _, name)) in files.iter().enumerate() {
            for (start, end, n) in numbers(name) { alike.entry(name[..start].to_lowercase()).or_default().push((at, end, n)); }
        }
        let differ = |g: &Vec<(usize, usize, u32)>| g.iter().map(|x| x.2).collect::<HashSet<_>>().len();
        // The first such number in the names (a counter may follow: "101-2", "102-3").
        let Some((_, g)) = alike.into_iter().filter(|(_, g)| g.len() * 2 > files.len() && differ(g) > 1 && differ(g) * 2 >= g.len() && g.iter().all(|x| x.2 > 0))
            .min_by_key(|(start, _)| start.len()) else { continue };
        let season = Some(dir).filter(|d| d.parent() != Some(files[0].0)).and_then(|d| d.file_name()).and_then(|d| season_in_folder(&d.to_string_lossy()));
        let short = match season {
            Some(s) => s > 0 && g.iter().all(|x| x.2 / 100 == s && x.2 % 100 > 0),
            None => g.iter().all(|x| x.2 > 100 && (1..=40).contains(&(x.2 % 100))),
        };
        groups.push(g.into_iter().map(|(at, end, n)| {
            let (root, p, _) = &files[at];
            (*root, *p, if short { (n / 100, n % 100, end) } else { (season.unwrap_or(1), n, end) })
        }).collect());
    }
    // An episode two folders (or a proper number) claim: neither is sure.
    let mut claims: HashMap<(PathBuf, u32, u32), HashSet<usize>> = HashMap::new();
    for (at, g) in groups.iter().enumerate() {
        for (root, p, (s, e, _)) in g { claims.entry((show(root, p), *s, *e)).or_default().insert(at); }
    }
    let unsure: HashSet<usize> = claims.iter().filter(|(k, by)| by.len() > 1 || taken.contains(*k)).flat_map(|(_, by)| by.iter().copied()).collect();
    groups.into_iter().enumerate().filter(|(at, _)| !unsure.contains(at)).flat_map(|(_, g)| g).map(|(_, p, n)| (p.to_path_buf(), n)).collect()
}

/// Files whose "S01E07-10" does not mean the episodes 7 to 10: the number after the dash is a counter (HandBrake
/// appends one), as another file of the folder is "S01E08-11", and episodes are not in two files each. Nor when the
/// folder has a "S01E08" named alike up to the number: that file's episode would be in the other one, too.
pub(super) fn counted_files(files: &[(&Path, &Path)]) -> HashSet<PathBuf> {
    let mut folders: HashMap<(&Path, u32), Vec<(u32, u32, &Path, String)>> = HashMap::new();
    // The files with one episode: folder, season, the name up to the number -> episodes.
    let mut single: HashMap<(&Path, u32, String), Vec<u32>> = HashMap::new();
    for (_, p) in files {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let (Some(dir), Some((season, first, start, end, last))) = (p.parent(), parse_episode(&stem)) else { continue };
        // Only a bare number after the dash: "S01E07-E10" says what it means.
        if last > first && stem[..end].trim_end_matches(|c: char| c.is_ascii_digit()).ends_with('-') {
            folders.entry((dir, season)).or_default().push((first, last, p, stem[..start].to_lowercase()));
        } else if last == first {
            single.entry((dir, season, stem[..start].to_lowercase())).or_default().push(first);
        }
    }
    folders.into_iter().filter(|((dir, season), f)| f.iter().any(|a| f.iter().any(|b| a.0 < b.0 && b.0 <= a.1)
            || single.get(&(*dir, *season, a.3.clone())).is_some_and(|s| s.iter().any(|n| a.0 < *n && *n <= a.1))))
        .flat_map(|(_, f)| f).map(|f| f.2.to_path_buf()).collect()
}

/// The season a folder names: "Season 2", "Staffel 2", also within a release's name ("Show.S02.German.1080p").
fn season_in_folder(name: &str) -> Option<u32> {
    season_from_folder(name).or_else(|| name.to_lowercase().split(|c: char| !c.is_alphanumeric())
        .find_map(|w| w.strip_prefix('s').filter(|d| (1..=2).contains(&d.len())).and_then(|d| d.parse().ok())))
}

/// [`classify`], with the number of a file that only has a bare one (see [`bare_numbers`]) and without the further
/// episodes of one that only seems to have them (see [`counted_files`]).
pub(super) fn classify_with(section: &Section, root: &Path, path: &Path, bare: &HashMap<PathBuf, BareNumber>, counted: &HashSet<PathBuf>) -> Parsed {
    let mut p = classify(section, root, path);
    if counted.contains(path) { p.last_episode = None; }
    if let Some((season, episode, end)) = bare.get(path) {
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let (title, _) = parse_title_year(&tidy(stem.get(*end..).unwrap_or("")));
        // What is left may be a counter or the release only ("-2", "_H264").
        let first = title.split_whitespace().next().unwrap_or("").to_lowercase();
        let named = title.chars().any(char::is_alphabetic) && !STOP_WORDS.contains(&first.as_str());
        (p.season, p.episode) = (Some(*season), Some(*episode));
        p.title = if named { title } else { format!("Episode {episode}") };
    }
    p
}

pub fn classify(section: &Section, root: &Path, path: &Path) -> Parsed {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let rel = path.strip_prefix(root).unwrap_or(path);
    let comps: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    match section.kind {
        SectionKind::Movie => {
            // "Movie (2008) - pt1": the title without the part marker.
            let (stem, _) = split_part(&stem);
            // Prefer the folder name when the file has a generic name.
            let (mut title, mut year) = parse_title_year(&stem);
            if comps.len() >= 2 {
                let folder = &comps[comps.len() - 2];
                let (ft, fy) = parse_title_year(folder);
                let generic = stem.len() < 4
                    || ["movie", "film", "video", "main", "feature"]
                        .contains(&stem.to_lowercase().as_str());
                if generic || (year.is_none() && fy.is_some()) {
                    title = ft;
                    year = fy.or(year);
                }
            }
            Parsed { kind: ItemKind::Movie, title, year, show: None, season: None, episode: None, last_episode: None, music: None }
        }
        SectionKind::Show => {
            let show_folder = if comps.len() >= 2 { comps[0].clone() } else { String::new() };
            let season_folder = if comps.len() >= 3 {
                season_from_folder(&comps[comps.len() - 2])
            } else {
                None
            };
            let ep = parse_episode(&stem);
            let (season, episode, title) = match ep {
                Some((s, e, start, end, _)) => {
                    // S00E01 (or 0x01) names the specials; 0 from "Episode 1" or "E01" only means none was given.
                    let named = stem.as_bytes().get(start).is_some_and(|c| matches!(c, b's' | b'S') || c.is_ascii_digit());
                    let season = if s == 0 && named { 0 } else if s == 0 && season_folder.is_some() { season_folder.unwrap() } else if s == 0 { 1 } else { s };
                    let after = tidy(stem.get(end..).unwrap_or(""));
                    let after = after.trim_start_matches(['-', ' ', '.']).to_string();
                    let (after, _) = parse_title_year(&after);
                    let title = if after.trim().is_empty() { format!("Episode {e}") } else { after };
                    (season, e, title)
                }
                None => (season_folder.unwrap_or(1), 0, tidy(&stem)),
            };
            let show_raw = if !show_folder.is_empty() {
                show_folder
            } else if let Some((_, _, start, ..)) = ep {
                tidy(&stem[..start])
            } else {
                tidy(&stem)
            };
            let (show_title, show_year) = parse_title_year(&show_raw);
            Parsed {
                kind: ItemKind::Episode,
                title,
                year: None,
                show: Some((show_title, show_year)),
                season: Some(season),
                episode: Some(episode),
                last_episode: ep.map(|e| e.4).filter(|last| *last > episode),
                music: None,
            }
        }
        SectionKind::Other => {
            Parsed { kind: ItemKind::Video, title: tidy(&stem), year: None, show: None, season: None, episode: None, last_episode: None, music: None }
        }
        SectionKind::Music => {
            let m = crate::library::music::info(root, path, None);
            Parsed { kind: ItemKind::Track, title: m.title.clone(), year: m.year, show: None, season: None, episode: m.track, last_episode: None, music: Some(m) }
        }
    }
}
