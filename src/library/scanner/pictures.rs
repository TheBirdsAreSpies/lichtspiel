//! Pictures next to the videos, as tinyMediaManager, Kodi and Jellyfin leave them: posters,
//! backgrounds (`fanart.jpg`), logos (`clearlogo.png`), season posters (`season01-poster.jpg`,
//! `Season 1/poster.jpg`) and episode pictures (`<episode>-thumb.jpg`). Read at the end of every scan
//! (Settings → Movie and show details: `local_pictures`); a picture chosen by hand (locked) stays, and
//! with `local_pictures_first` one from the folders wins over the online one.

use super::*;

/// The picture kinds read from the folders: `poster` is the item's poster, the others are kept in
/// `extra` under the same name as the pictures downloaded online.
pub const LOCAL_SLOTS: [&str; 3] = ["poster", "art", "logo"];

const PHOTO: &[&str] = &["jpg", "jpeg", "png", "webp"];
const LOGO: &[&str] = &["png", "webp", "jpg", "jpeg"];

fn folder_setting(s: &str) -> Option<PathBuf> { Some(s.trim()).filter(|d| !d.is_empty()).map(PathBuf::from) }

/// The folder of its own for `.nfo` files (Settings → Movie and show details), when one is set.
pub fn nfo_root(db: &Db) -> Option<PathBuf> { folder_setting(&db.settings.nfo_dir) }

/// Where `.nfo` files go that could not be written next to their videos (`<data>/nfo`), when no folder of
/// their own is set: below it the videos' folders are mirrored. Set at start.
pub static NFO_STORE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The folder of its own for pictures, when one is set.
pub fn pictures_root(db: &Db) -> Option<PathBuf> { folder_setting(&db.settings.pictures_dir) }

/// A file's place in the folder of its own: the video's folder mirrored below it.
pub fn in_sidecar(root: &Path, file: &Path) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new(""));
    store_dir(root, dir).join(file.file_name().unwrap_or_default())
}

/// The folders pictures read from the disk may lie in: the libraries' and the pictures' own folder.
/// A picture elsewhere (the server's data folder) was downloaded or uploaded.
pub fn local_roots(db: &Db) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = db.sections.iter().flat_map(|s| s.paths.iter().map(PathBuf::from)).collect();
    v.extend(pictures_root(db));
    v
}

/// Where to look for one item's pictures, worked out from the library without touching the disk.
#[derive(Debug, Clone)]
pub(crate) struct Spot {
    id: u64,
    pub(crate) kind: ItemKind,
    /// An episode's number (to find its block in an NFO file with several).
    pub(crate) episode: Option<u32>,
    /// For each slot the folders and names (without extension, lower case) to try, in order.
    wanted: Vec<(&'static str, Vec<(PathBuf, Vec<String>)>)>,
}

impl Spot {
    pub(crate) fn id(&self) -> u64 { self.id }
}

/// The files of each folder looked at, by lower-case name: every folder is read once per scan.
#[derive(Default)]
pub(crate) struct Folders(HashMap<PathBuf, HashMap<String, String>>);

impl Folders {
    fn find(&mut self, dir: &Path, names: &[String], exts: &[&str]) -> Option<String> {
        let files = self.0.entry(dir.to_path_buf()).or_insert_with(|| {
            std::fs::read_dir(dir).into_iter().flatten().flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()))
                .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path().to_string_lossy().to_string()))
                .collect()
        });
        names.iter().find_map(|n| exts.iter().find_map(|x| files.get(&format!("{n}.{x}")).cloned()))
    }
}

/// The folder a path lies in below the library folder it belongs to (the longest that fits).
fn root_of<'a>(roots: &'a [PathBuf], p: &Path) -> Option<&'a PathBuf> {
    roots.iter().filter(|r| p.starts_with(r)).max_by_key(|r| r.as_os_str().len())
}

/// A show's own folder: the first folder below the library folder (none when the episodes lie in
/// the library folder itself).
fn show_dir(roots: &[PathBuf], file: &Path) -> Option<PathBuf> {
    let root = root_of(roots, file)?;
    let rel = file.strip_prefix(root).ok()?;
    if rel.components().count() < 2 { return None; }
    Some(root.join(rel.components().next()?.as_os_str()))
}

fn names(list: &[&str]) -> Vec<String> { list.iter().map(|s| s.to_string()).collect() }

/// Adds the same places mirrored below `first` before those next to the videos, and below `last` after them.
pub(crate) fn add_sides(places: &mut Vec<(PathBuf, Vec<String>)>, first: Option<&Path>, last: Option<&Path>) {
    let mirrored = |side: Option<&Path>| -> Vec<(PathBuf, Vec<String>)> {
        side.map(|s| places.iter().map(|(d, n)| (store_dir(s, d), n.clone())).collect()).unwrap_or_default()
    };
    let (before, after) = (mirrored(first), mirrored(last));
    places.splice(0..0, before);
    places.extend(after);
}

/// Where the pictures of the movies, shows, seasons and episodes of a library are looked for
/// (`only`: just those in or above that folder).
pub(crate) fn spots(db: &Db, section: &Section, only: Option<&Path>, nfo: bool) -> Vec<Spot> {
    if !matches!(section.kind, SectionKind::Movie | SectionKind::Show) { return vec![]; }
    let roots: Vec<PathBuf> = section.paths.iter().map(PathBuf::from).collect();
    let (nfo_side, pic_side) = (nfo_root(db), pictures_root(db));
    let touches = |p: &Path| only.is_none_or(|o| p.starts_with(o) || o.starts_with(p));
    let kids = db.children_of_all();
    // A container's first episode file (seasons and shows have none of their own).
    fn first_file(kids: &HashMap<u64, Vec<&Item>>, id: u64) -> Option<PathBuf> {
        let mut list: Vec<&&Item> = kids.get(&id)?.iter().collect();
        list.sort_by_key(|i| (i.index.unwrap_or(u32::MAX), i.id));
        list.iter().find_map(|i| i.file.as_ref().map(|f| PathBuf::from(&f.path)).or_else(|| first_file(kids, i.id)))
    }
    let mut out = vec![];
    for it in db.items.values().filter(|i| i.section_id == section.id && !i.is_extra() && !db.is_version(i)) {
        let mut wanted: Vec<(&'static str, Vec<(PathBuf, Vec<String>)>)> = vec![];
        match it.kind {
            ItemKind::Movie | ItemKind::Episode => {
                let Some(f) = it.file.as_ref().map(|f| PathBuf::from(&f.path)) else { continue };
                if !touches(&f) { continue; }
                let (Some(dir), Some(stem)) = (f.parent(), f.file_stem()) else { continue };
                let stem = stem.to_string_lossy().to_lowercase();
                let own = |s: &[&str]| -> Vec<String> { s.iter().map(|x| if x.is_empty() { stem.clone() } else { format!("{stem}-{x}") }).collect() };
                if it.kind == ItemKind::Episode {
                    wanted.push(("poster", vec![(dir.to_path_buf(), own(&["thumb", ""]))]));
                    if nfo { wanted.push(("nfo", vec![(dir.to_path_buf(), own(&[""]))])); }
                } else {
                    // The folder's own names only in a folder of its own, not in one many movies share.
                    let alone = root_of(&roots, &f).is_some_and(|r| r.as_path() != dir);
                    let both = |mine: Vec<String>, shared: &[&str]| -> Vec<(PathBuf, Vec<String>)> {
                        let mut n = mine;
                        if alone { n.extend(names(shared)); }
                        vec![(dir.to_path_buf(), n)]
                    };
                    wanted.push(("poster", both(own(&["", "poster"]), &["poster", "folder", "cover", "movie"])));
                    wanted.push(("art", both(own(&["fanart", "backdrop", "background"]), &["fanart", "backdrop", "background", "art"])));
                    wanted.push(("logo", both(own(&["clearlogo", "logo"]), &["clearlogo", "logo"])));
                    if nfo { wanted.push(("nfo", both(own(&[""]), &["movie"]))); }
                }
            }
            ItemKind::Show => {
                let Some(dir) = first_file(&kids, it.id).and_then(|f| show_dir(&roots, &f)) else { continue };
                if !touches(&dir) { continue; }
                wanted.push(("poster", vec![(dir.clone(), names(&["poster", "folder", "cover", "show"]))]));
                wanted.push(("art", vec![(dir.clone(), names(&["fanart", "backdrop", "background", "art"]))]));
                if nfo { wanted.push(("nfo", vec![(dir.clone(), names(&["tvshow"]))])); }
                wanted.push(("logo", vec![(dir, names(&["clearlogo", "logo"]))]));
            }
            ItemKind::Season => {
                let Some(f) = first_file(&kids, it.id) else { continue };
                let Some(show) = show_dir(&roots, &f) else { continue };
                if !touches(&show) { continue; }
                let n = it.index.unwrap_or(1);
                let tag = |what: &str| -> Vec<String> {
                    if n == 0 { vec![format!("season-specials-{what}"), format!("season00-{what}")] } else { vec![format!("season{n:02}-{what}"), format!("season{n}-{what}")] }
                };
                // Pictures in the season's own folder ("Season 1/poster.jpg"), when it has one.
                let own = f.parent().filter(|d| *d != show.as_path()).map(Path::to_path_buf);
                let mut poster = vec![(show.clone(), tag("poster"))];
                let mut art = vec![(show, tag("fanart"))];
                if let Some(d) = own {
                    poster.push((d.clone(), names(&["poster", "folder", "cover"])));
                    art.push((d, names(&["fanart", "backdrop", "background"])));
                }
                wanted.push(("poster", poster));
                wanted.push(("art", art));
            }
            _ => continue,
        }
        // The folder of its own first, then next to the videos.
        for (slot, places) in wanted.iter_mut() {
            // (`.nfo` files without one: next to the videos, then the server's data folder.)
            let (side, spare) = if *slot == "nfo" { (&nfo_side, NFO_STORE.get().filter(|_| nfo_side.is_none())) } else { (&pic_side, None) };
            add_sides(places, side.as_deref(), spare.map(PathBuf::as_path));
        }
        out.push(Spot { id: it.id, kind: it.kind, episode: it.index.filter(|_| it.kind == ItemKind::Episode), wanted });
    }
    out
}

/// The pictures found for each spot (read from the disk, without the library lock).
pub(crate) fn look(spots: &[Spot]) -> Vec<(u64, Vec<(&'static str, Option<String>)>)> {
    let mut folders = Folders::default();
    spots.iter().map(|s| {
        let found = s.wanted.iter().map(|(slot, places)| {
            let exts = match *slot { "logo" => LOGO, "nfo" => &["nfo"], _ => PHOTO };
            (*slot, places.iter().find_map(|(dir, n)| folders.find(dir, n, exts)))
        }).collect();
        (s.id, found)
    }).collect()
}

/// A picture's path as it is kept for `slot` (`poster` or an `extra` key).
pub fn picture_of(it: &Item, slot: &str) -> Option<String> {
    if slot == "poster" { it.poster.clone() } else { it.extra.get(slot).and_then(|v| v.as_str()).map(String::from) }
}

fn set_picture(it: &mut Item, slot: &str, p: Option<String>) {
    match (slot, p) {
        ("poster", p) => it.poster = p,
        (_, Some(p)) => { it.extra.insert(slot.into(), Value::from(p)); }
        (_, None) => { it.extra.remove(slot); }
    }
}

/// Puts the pictures found in place; the ids whose pictures changed. `on` off takes away the
/// pictures read from the folders before; `first` lets them win over online ones.
pub(crate) fn apply(db: &mut Db, found: &[(u64, Vec<(&'static str, Option<String>)>)], on: bool, first: bool) -> Vec<u64> {
    let folders = local_roots(db);
    // A picture in a library folder was put there by hand or by another program; downloaded and
    // uploaded ones are in the server's data folder.
    let ours = |p: &str| folders.iter().any(|f| Path::new(p).starts_with(f));
    let mut changed = vec![];
    for (id, slots) in found {
        let Some(it) = db.items.get_mut(id) else { continue };
        let mut any = false;
        for (slot, local) in slots.iter().filter(|s| LOCAL_SLOTS.contains(&s.0)) {
            if it.locked.iter().any(|l| l == slot) { continue; }
            let now = picture_of(it, slot);
            let from_folder = now.as_deref().is_some_and(&ours);
            let new = match (on, local) {
                (true, Some(l)) if now.as_deref() == Some(l.as_str()) => continue,
                (true, Some(l)) if now.is_none() || from_folder || first => Some(l.clone()),
                // Gone from the folder, or reading the folders switched off.
                (_, None) | (false, _) if from_folder => None,
                _ => continue,
            };
            set_picture(it, slot, new);
            any = true;
        }
        if any {
            it.updated_at = now();
            changed.push(*id);
        }
    }
    changed
}

/// The pictures in the folders for some items of one library, read now (for "Unmatch", which goes
/// back to them).
pub fn local_pictures(db: &Db, ids: &[u64]) -> HashMap<u64, Vec<(&'static str, Option<String>)>> {
    let Some(it) = ids.first().and_then(|i| db.items.get(i)) else { return HashMap::new() };
    let Some(section) = db.sections.iter().find(|s| s.id == it.section_id) else { return HashMap::new() };
    let spots: Vec<Spot> = spots(db, section, None, false).into_iter().filter(|s| ids.contains(&s.id)).collect();
    look(&spots).into_iter().collect()
}
