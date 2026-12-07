//! `.nfo` files next to the videos, as Kodi, Jellyfin and tinyMediaManager write them: read at every
//! scan (Settings → Movie and show details: `nfo_read`), their details come before the online ones and
//! their IMDb / TMDB / TheTVDB id decides the match; written on request or after every change
//! (`nfo_write`), so the details move with the files. A file this server wrote carries its machine id
//! in a comment: this server does not read it back (it has the details already), another one does.

use crate::data::db::{Db, Item, ItemKind};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// One XML element: its name, attributes, text and the elements inside it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    fn attr(&self, k: &str) -> Option<&str> { self.attrs.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()) }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a { self.children.iter().filter(move |c| c.name.eq_ignore_ascii_case(name)) }
    fn get(&self, name: &str) -> Option<&Node> { self.children.iter().find(|c| c.name.eq_ignore_ascii_case(name)) }
    /// The trimmed text of the first child of that name, when it has some.
    fn text_of(&self, name: &str) -> Option<String> { self.get(name).map(|c| c.text.trim().to_string()).filter(|t| !t.is_empty()) }
    fn texts(&self, name: &str) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for t in self.all(name).map(|c| c.text.trim().to_string()).filter(|t| !t.is_empty()) {
            // Kodi also writes several in one ("Drama / Crime").
            for p in t.split(" / ").map(str::trim).filter(|p| !p.is_empty()) {
                if !v.iter().any(|x| x == p) { v.push(p.to_string()); }
            }
        }
        v
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else { out.push('&'); rest = &rest[1..]; continue };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => { out.push(c); rest = &rest[end + 1..]; }
            None => { out.push('&'); rest = &rest[1..]; }
        }
    }
    out.push_str(rest);
    out
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Reads the elements at the top of an XML text (an episode file can hold several), and the comments.
/// Forgiving: text outside the elements (Kodi allows a TMDB or IMDb link after them) is left out, and
/// an element left open ends with the text.
pub fn parse(s: &str) -> (Vec<Node>, Vec<String>) {
    let s = s.trim_start_matches('\u{feff}');
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut comments = vec![];
    let mut i = 0;
    let b = s.as_bytes();
    while i < s.len() {
        if b[i] != b'<' {
            let end = s[i..].find('<').map_or(s.len(), |e| i + e);
            if stack.len() > 1 { stack.last_mut().unwrap().text.push_str(&unescape(&s[i..end])); }
            i = end;
            continue;
        }
        let rest = &s[i..];
        if let Some(r) = rest.strip_prefix("<!--") {
            let end = r.find("-->").unwrap_or(r.len());
            comments.push(r[..end].trim().to_string());
            i += 4 + end + 3;
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").unwrap_or(r.len());
            if stack.len() > 1 { stack.last_mut().unwrap().text.push_str(&r[..end]); }
            i += 9 + end + 3;
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            i += rest.find('>').map_or(rest.len(), |e| e + 1);
        } else if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>').unwrap_or(r.len());
            let name = r[..end].trim();
            // Close up to the matching element (one left open by mistake closes with it).
            if let Some(pos) = stack.iter().rposition(|n| n.name == name).filter(|p| *p > 0) {
                while stack.len() > pos {
                    let n = stack.pop().unwrap();
                    stack.last_mut().unwrap().children.push(n);
                }
            }
            i += 2 + end + 1;
        } else {
            // An opening tag; quotes may hold '>'.
            let mut j = 1;
            let mut quote = None;
            while j < rest.len() {
                let c = rest.as_bytes()[j];
                match quote {
                    Some(q) if c == q => quote = None,
                    Some(_) => {}
                    None if c == b'"' || c == b'\'' => quote = Some(c),
                    None if c == b'>' => break,
                    None => {}
                }
                j += 1;
            }
            let inner = &rest[1..j.min(rest.len())];
            let closed = inner.ends_with('/');
            let inner = inner.trim_end_matches('/');
            let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
            let mut node = Node { name: inner[..name_end].to_string(), ..Default::default() };
            let mut a = &inner[name_end..];
            while let Some(eq) = a.find('=') {
                let key = a[..eq].trim().to_string();
                let v = a[eq + 1..].trim_start();
                let Some(q) = v.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
                let Some(close) = v[1..].find(q) else { break };
                node.attrs.push((key, unescape(&v[1..1 + close])));
                a = &v[close + 2..];
            }
            i += j + 1;
            if node.name.is_empty() { continue; }
            if closed { stack.last_mut().unwrap().children.push(node); } else { stack.push(node); }
        }
    }
    while stack.len() > 1 {
        let n = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(n);
    }
    (stack.pop().unwrap_or_default().children, comments)
}

/// The comment this server writes into its own files.
pub fn mark(machine_id: &str) -> String { format!("written by Lichtspiel {machine_id}") }

/// What one `.nfo` file says, as details for `apply_metadata` (`extra.nfo_ids`: the ids in it).
/// `episode`: for an episode file the number of the episode wanted (a file with several holds one
/// block each). None when it is not an NFO of that kind or this server wrote it.
pub fn read(text: &str, kind: ItemKind, episode: Option<u32>, machine_id: &str) -> Option<Value> {
    let (roots, comments) = parse(text);
    if comments.iter().any(|c| *c == mark(machine_id)) { return None; }
    let want = match kind { ItemKind::Movie => "movie", ItemKind::Show => "tvshow", ItemKind::Episode => "episodedetails", _ => return None };
    let blocks: Vec<&Node> = roots.iter().filter(|n| n.name.eq_ignore_ascii_case(want)).collect();
    let n = match episode {
        Some(e) if blocks.len() > 1 => blocks.iter().find(|b| b.text_of("episode").and_then(|t| t.parse::<u32>().ok()) == Some(e)).or(blocks.first()),
        _ => blocks.first(),
    }?;
    Some(to_meta(n, kind))
}

fn to_meta(n: &Node, kind: ItemKind) -> Value {
    let mut m = Map::new();
    let mut x = Map::new();
    if let Some(t) = n.text_of("title") { m.insert("title".into(), json!(t)); }
    if let Some(t) = n.text_of("sorttitle") { m.insert("sort_title".into(), json!(t)); }
    if let Some(t) = n.text_of("plot").or_else(|| n.text_of("outline")) { m.insert("summary".into(), json!(t)); }
    if let Some(t) = n.text_of("tagline") { m.insert("tagline".into(), json!(t)); }
    let date = n.text_of("premiered").or_else(|| n.text_of("aired")).or_else(|| n.text_of("releasedate"))
        .filter(|d| d.len() >= 10 && d[..4].chars().all(|c| c.is_ascii_digit())).map(|d| d[..10].to_string());
    let year = n.text_of("year").and_then(|y| y.parse::<u32>().ok()).filter(|y| *y > 1800)
        .or_else(|| date.as_ref().and_then(|d| d[..4].parse().ok()));
    if let Some(y) = year.filter(|_| kind != ItemKind::Episode) { m.insert("year".into(), json!(y)); }
    if let Some(d) = date { x.insert("originally_available".into(), json!(d)); }
    let genres = n.texts("genre");
    if !genres.is_empty() { m.insert("genres".into(), json!(genres)); }
    // <ratings><rating name="imdb" max="10" default="true"><value>8.1</value></rating></ratings>, or <rating>8.1</rating>.
    let rated: Vec<&Node> = n.get("ratings").map(|r| r.all("rating").collect()).unwrap_or_default();
    let pick = rated.iter().find(|r| r.attr("default") == Some("true")).or(rated.first());
    let rating = pick.and_then(|r| {
        let v: f64 = r.text_of("value")?.replace(',', ".").parse().ok()?;
        let max: f64 = r.attr("max").and_then(|m| m.parse().ok()).filter(|m| *m > 0.0).unwrap_or(10.0);
        Some(v * 10.0 / max)
    }).or_else(|| n.text_of("rating").and_then(|r| r.replace(',', ".").parse().ok()));
    if let Some(r) = rating.filter(|r| *r > 0.0 && *r <= 10.0) { m.insert("rating".into(), json!((r * 10.0).round() / 10.0)); }
    if let Some(c) = n.text_of("mpaa").or_else(|| n.text_of("certification")) {
        // "Rated PG-13", "US:PG-13", "Germany:FSK 12".
        let c = c.rsplit(':').next().unwrap_or(&c).trim().trim_start_matches("Rated ").to_string();
        if !c.is_empty() { m.insert("content_rating".into(), json!(c)); }
    }
    if let Some(s) = n.texts("studio").first() { m.insert("studio".into(), json!(s)); }
    if let Some(t) = n.text_of("originaltitle") { x.insert("original_title".into(), json!(t)); }
    if let Some(r) = n.text_of("runtime").and_then(|r| r.split_whitespace().next()?.parse::<u64>().ok()).filter(|r| *r > 0) {
        x.insert("runtime_minutes".into(), json!(r));
    }
    let list = |k: &str, v: Vec<String>, x: &mut Map<String, Value>| { if !v.is_empty() { x.insert(k.into(), json!(v)); } };
    list("countries", n.texts("country"), &mut x);
    list("directors", n.texts("director"), &mut x);
    list("writers", n.texts("credits"), &mut x);
    list("labels", n.texts("tag"), &mut x);
    // <set><name>Dune Collection</name></set> (Kodi 17 and later) or <set>Dune Collection</set>.
    if let Some(s) = n.get("set").and_then(|s| s.text_of("name").or_else(|| Some(s.text.trim().to_string()).filter(|t| !t.is_empty()))) {
        x.insert("collections".into(), json!([s]));
    }
    let mut actors: Vec<(u32, Value)> = n.all("actor").enumerate().filter_map(|(i, a)| {
        let name = a.text_of("name")?;
        let mut c = json!({"name": name, "role": a.text_of("role").unwrap_or_default()});
        if let Some(t) = a.text_of("thumb").filter(|t| t.starts_with("http://") || t.starts_with("https://")) { c["photo"] = json!(t); }
        Some((a.text_of("order").and_then(|o| o.parse().ok()).unwrap_or(1000 + i as u32), c))
    }).collect();
    actors.sort_by_key(|a| a.0);
    if !actors.is_empty() { x.insert("cast".into(), json!(actors.into_iter().map(|a| a.1).collect::<Vec<_>>())); }
    // The ids: <uniqueid type="tmdb">603</uniqueid>, and the older <imdbid>, <tmdbid>, <tvdbid>, <id>.
    let mut ids = Map::new();
    for u in n.all("uniqueid") {
        let t = u.attr("type").unwrap_or("").to_ascii_lowercase();
        let v = u.text.trim();
        if matches!(t.as_str(), "imdb" | "tmdb" | "tvdb") && !v.is_empty() { ids.entry(t).or_insert(json!(v)); }
    }
    for (tag, t) in [("imdbid", "imdb"), ("tmdbid", "tmdb"), ("tvdbid", "tvdb")] {
        if let Some(v) = n.text_of(tag) { ids.entry(t).or_insert(json!(v)); }
    }
    if let Some(v) = n.text_of("id") {
        let t = if v.starts_with("tt") { "imdb" } else if kind == ItemKind::Show { "tvdb" } else { "tmdb" };
        if v.chars().skip(if t == "imdb" { 2 } else { 0 }).all(|c| c.is_ascii_digit()) { ids.entry(t).or_insert(json!(v)); }
    }
    if !ids.is_empty() && kind != ItemKind::Episode { x.insert("nfo_ids".into(), Value::Object(ids)); }
    if kind == ItemKind::Episode {
        // An episode keeps only what belongs to it.
        m.retain(|k, _| matches!(k.as_str(), "title" | "summary" | "rating"));
        x.retain(|k, _| matches!(k.as_str(), "originally_available" | "directors" | "writers"));
    }
    if !x.is_empty() { m.insert("extra".into(), Value::Object(x)); }
    Value::Object(m)
}

/// Puts what an NFO says on an item (fields locked by hand stay). Actors the item already had keep
/// their photos.
pub fn apply(it: &mut Item, meta: &Value) {
    let mut meta = meta.clone();
    if let (Some(new), Some(old)) = (meta["extra"]["cast"].as_array_mut(), it.extra.get("cast").and_then(|c| c.as_array())) {
        for c in new.iter_mut() {
            let Some(o) = old.iter().find(|o| o["name"].as_str().is_some_and(|n| Some(n.to_lowercase()) == c["name"].as_str().map(str::to_lowercase))) else { continue };
            for k in ["photo", "thumb", "key", "person_id"] {
                if !o[k].is_null() && (c[k].is_null() || k != "photo") { c[k] = o[k].clone(); }
            }
        }
    }
    if let Some(c) = meta["extra"]["cast"].as_array_mut() {
        for a in c.iter_mut().filter(|a| a["key"].is_null()) { a["key"] = json!(crate::server::person_key(a)); }
    }
    crate::server::apply_metadata(it, &meta, false);
}

/// Where an item's NFO is written: `<file>.nfo` for a movie and an episode, `tvshow.nfo` in a show's
/// own folder.
pub fn path_for(db: &Db, it: &Item) -> Option<PathBuf> {
    match it.kind {
        ItemKind::Movie | ItemKind::Episode => {
            if it.file_of().is_some() { return None; }
            Some(Path::new(&it.file.as_ref()?.path).with_extension("nfo"))
        }
        ItemKind::Show => {
            let section = db.sections.iter().find(|s| s.id == it.section_id)?;
            let leaf = db.leaves(it.id).into_iter().find_map(|l| db.items.get(&l)?.file.as_ref().map(|f| PathBuf::from(&f.path)))?;
            let root = section.paths.iter().map(PathBuf::from).filter(|r| leaf.starts_with(r)).max_by_key(|r| r.as_os_str().len())?;
            let rel = leaf.strip_prefix(&root).ok()?;
            if rel.components().count() < 2 { return None; }
            Some(root.join(rel.components().next()?.as_os_str()).join("tvshow.nfo"))
        }
        _ => None,
    }
}

/// An item's details as an NFO file in Kodi's form. Episodes of a file with several are written
/// one after the other into the first one's file.
pub fn write(db: &Db, it: &Item) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    out.push_str(&format!("<!-- {} -->\n", mark(&db.machine_id)));
    let mut eps = vec![it];
    if it.kind == ItemKind::Episode {
        eps.extend(db.items.values().filter(|m| m.file_of() == Some(it.id)));
        eps.sort_by_key(|e| e.index);
    }
    for e in eps { out.push_str(&block(db, e)); }
    out
}

fn block(db: &Db, it: &Item) -> String {
    let tag = match it.kind { ItemKind::Show => "tvshow", ItemKind::Episode => "episodedetails", _ => "movie" };
    let mut b = format!("<{tag}>\n");
    fn line(b: &mut String, k: &str, v: &str) { if !v.trim().is_empty() { b.push_str(&format!("  <{k}>{}</{k}>\n", escape(v.trim()))); } }
    let s = |k: &str| it.extra.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let list = |k: &str| -> Vec<String> { it.extra.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
    line(&mut b, "title", &it.title);
    line(&mut b, "originaltitle", &s("original_title"));
    if it.kind != ItemKind::Episode && it.sort_title != crate::data::db::sort_title(&it.title) { line(&mut b, "sorttitle", &it.sort_title); }
    if it.kind == ItemKind::Episode {
        let season = it.parent_id.and_then(|p| db.items.get(&p)).and_then(|s| s.index);
        line(&mut b, "season", &season.map(|s| s.to_string()).unwrap_or_default());
        line(&mut b, "episode", &it.index.map(|e| e.to_string()).unwrap_or_default());
    }
    if let Some(y) = it.year.filter(|_| it.kind != ItemKind::Episode) { line(&mut b, "year", &y.to_string()); }
    line(&mut b, if it.kind == ItemKind::Episode { "aired" } else { "premiered" }, &s("originally_available"));
    line(&mut b, "plot", &it.summary);
    line(&mut b, "tagline", &it.tagline);
    if let Some(r) = it.extra.get("runtime_minutes").and_then(|v| v.as_u64()) { line(&mut b, "runtime", &r.to_string()); }
    line(&mut b, "mpaa", &it.content_rating);
    for g in &it.genres { line(&mut b, "genre", g); }
    for c in list("countries") { line(&mut b, "country", &c); }
    line(&mut b, "studio", &it.studio);
    for c in list("collections").iter().take(1) { b.push_str(&format!("  <set>\n    <name>{}</name>\n  </set>\n", escape(c))); }
    for t in list("labels") { line(&mut b, "tag", &t); }
    for d in list("directors") { line(&mut b, "director", &d); }
    for w in list("writers") { line(&mut b, "credits", &w); }
    if let Some(r) = it.rating {
        b.push_str(&format!("  <ratings>\n    <rating name=\"default\" max=\"10\" default=\"true\">\n      <value>{r:.1}</value>\n    </rating>\n  </ratings>\n"));
    }
    let ids = it.extra.get("ids").cloned().or_else(|| it.extra.get("nfo_ids").cloned()).unwrap_or(Value::Null);
    let main = it.extra.get("metadata_source").and_then(|v| v.as_str()).unwrap_or("");
    for t in ["imdb", "tmdb", "tvdb"] {
        let v = match &ids[t] { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => continue };
        let default = if t == main { " default=\"true\"" } else { "" };
        b.push_str(&format!("  <uniqueid type=\"{t}\"{default}>{}</uniqueid>\n", escape(&v)));
    }
    for (i, c) in it.extra.get("cast").and_then(|v| v.as_array()).cloned().unwrap_or_default().iter().enumerate() {
        let Some(name) = c["name"].as_str() else { continue };
        b.push_str(&format!("  <actor>\n    <name>{}</name>\n", escape(name)));
        if let Some(r) = c["role"].as_str().filter(|r| !r.is_empty()) { b.push_str(&format!("    <role>{}</role>\n", escape(r))); }
        if let Some(p) = c["photo"].as_str().filter(|p| p.starts_with("http")) { b.push_str(&format!("    <thumb>{}</thumb>\n", escape(p))); }
        b.push_str(&format!("    <order>{i}</order>\n  </actor>\n"));
    }
    b.push_str(&format!("</{tag}>\n"));
    b
}

/// Whether an NFO file may be written over: it is not there, or this server wrote it.
pub fn may_write(path: &Path, machine_id: &str) -> bool {
    match std::fs::read(path) {
        Ok(b) => parse(&String::from_utf8_lossy(&b)).1.iter().any(|c| *c == mark(machine_id)),
        Err(_) => true,
    }
}

/// Reads an NFO file from the disk (a file in another encoding is read as far as it is UTF-8).
pub fn read_file(path: &Path, kind: ItemKind, episode: Option<u32>, machine_id: &str) -> Option<Value> {
    let b = std::fs::read(path).ok()?;
    read(&String::from_utf8_lossy(&b), kind, episode, machine_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kodi_movie_file_is_read_with_people_ids_and_a_link_after_it() {
        let text = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<!-- created by tinyMediaManager -->
<movie>
  <title>Der Pate</title>
  <originaltitle>The Godfather</originaltitle>
  <sorttitle>Pate 1</sorttitle>
  <year>1972</year>
  <ratings>
    <rating name="themoviedb" max="10"><value>8.7</value></rating>
    <rating name="imdb" max="10" default="true"><value>9.2</value><votes>2000000</votes></rating>
  </ratings>
  <outline>Short.</outline>
  <plot><![CDATA[Die Geschichte der <Familie> Corleone & mehr.]]></plot>
  <tagline>An offer &amp; more</tagline>
  <runtime>175</runtime>
  <mpaa>Germany:FSK 16</mpaa>
  <uniqueid type="imdb" default="true">tt0068646</uniqueid>
  <uniqueid type="tmdb">238</uniqueid>
  <genre>Drama</genre>
  <genre>Crime / Drama</genre>
  <country>USA</country>
  <set><name>The Godfather Collection</name><overview></overview></set>
  <tag>Mafia</tag>
  <credits>Mario Puzo</credits>
  <director>Francis Ford Coppola</director>
  <premiered>1972-03-14</premiered>
  <studio>Paramount</studio>
  <actor><name>Al Pacino</name><role>Michael</role><order>1</order><thumb>https://image.tmdb.org/al.jpg</thumb></actor>
  <actor><name>Marlon Brando</name><role>Vito</role><order>0</order><thumb>/local/brando.jpg</thumb></actor>
  <fileinfo><streamdetails><video><codec>h264</codec></video></streamdetails></fileinfo>
</movie>
https://www.themoviedb.org/movie/238"#;
        let m = read(text, ItemKind::Movie, None, "me").unwrap();
        assert_eq!(m["title"], "Der Pate");
        assert_eq!(m["sort_title"], "Pate 1");
        assert_eq!(m["year"], 1972);
        assert_eq!(m["rating"], 9.2);
        assert_eq!(m["summary"], "Die Geschichte der <Familie> Corleone & mehr.");
        assert_eq!(m["tagline"], "An offer & more");
        assert_eq!(m["content_rating"], "FSK 16");
        assert_eq!(m["genres"], json!(["Drama", "Crime"]));
        assert_eq!(m["studio"], "Paramount");
        let x = &m["extra"];
        assert_eq!(x["original_title"], "The Godfather");
        assert_eq!(x["originally_available"], "1972-03-14");
        assert_eq!(x["runtime_minutes"], 175);
        assert_eq!(x["countries"], json!(["USA"]));
        assert_eq!(x["collections"], json!(["The Godfather Collection"]));
        assert_eq!(x["labels"], json!(["Mafia"]));
        assert_eq!(x["writers"], json!(["Mario Puzo"]));
        assert_eq!(x["directors"], json!(["Francis Ford Coppola"]));
        assert_eq!(x["nfo_ids"], json!({"imdb": "tt0068646", "tmdb": "238"}));
        assert_eq!(x["cast"], json!([{"name": "Marlon Brando", "role": "Vito"}, {"name": "Al Pacino", "role": "Michael", "photo": "https://image.tmdb.org/al.jpg"}]));
        // Not a movie file for a show, and not one this server wrote.
        assert!(read(text, ItemKind::Show, None, "me").is_none());
        assert!(read("<!-- written by Lichtspiel me -->\n<movie><title>X</title></movie>", ItemKind::Movie, None, "me").is_none());
        assert_eq!(read("<!-- written by Lichtspiel other -->\n<movie><title>X</title></movie>", ItemKind::Movie, None, "me").unwrap()["title"], "X");
    }

    #[test]
    fn older_files_shows_and_episodes() {
        let m = read("<movie><title>Heat</title><rating>8,3</rating><id>tt0113277</id><mpaa>Rated R</mpaa><set>Heat Set</set><year>1995</year></movie>", ItemKind::Movie, None, "me").unwrap();
        assert_eq!((m["rating"].as_f64(), m["content_rating"].as_str()), (Some(8.3), Some("R")));
        assert_eq!(m["extra"]["nfo_ids"], json!({"imdb": "tt0113277"}));
        assert_eq!(m["extra"]["collections"], json!(["Heat Set"]));
        let s = read("<tvshow><title>Lost</title><id>73739</id><premiered>2004-09-22</premiered><ratings><rating max=\"100\"><value>83</value></rating></ratings></tvshow>", ItemKind::Show, None, "me").unwrap();
        assert_eq!((s["extra"]["nfo_ids"]["tvdb"].as_str(), s["year"].as_u64(), s["rating"].as_f64()), (Some("73739"), Some(2004), Some(8.3)));
        let two = "<episodedetails><title>One</title><season>1</season><episode>4</episode><plot>A</plot><aired>2005-01-01</aired><genre>X</genre><uniqueid type=\"tvdb\">1</uniqueid></episodedetails>\n<episodedetails><title>Two</title><episode>5</episode></episodedetails>";
        let e = read(two, ItemKind::Episode, Some(5), "me").unwrap();
        assert_eq!(e, json!({"title": "Two"}));
        let e = read(two, ItemKind::Episode, Some(4), "me").unwrap();
        assert_eq!(e, json!({"title": "One", "summary": "A", "extra": {"originally_available": "2005-01-01"}}), "an episode keeps only its own details");
        // Broken files: an element left open, nothing at all.
        assert_eq!(read("<movie><title>Open", ItemKind::Movie, None, "me").unwrap()["title"], "Open");
        assert!(read("not xml", ItemKind::Movie, None, "me").is_none());
        assert_eq!(unescape("a &lt;b&gt; &#252; &#xFC; &unknown; & c"), "a <b> ü ü &unknown; & c");
    }

    #[test]
    fn what_is_written_is_read_back_the_same_by_another_server() {
        let mut db = Db::default();
        db.machine_id = "m1".into();
        let it: Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat & Dust", "sort_title": "heat & dust", "year": 1995,
            "summary": "Two <men>.", "tagline": "", "genres": ["Crime", "Drama"], "rating": 8.3, "content_rating": "R", "studio": "Warner",
            "added_at": 0, "updated_at": 0, "extra": {"original_title": "Heat", "originally_available": "1995-12-15", "runtime_minutes": 170,
            "countries": ["USA"], "collections": ["Mann"], "labels": ["Favourite"], "directors": ["Michael Mann"], "writers": ["Michael Mann"],
            "ids": {"imdb": "tt0113277", "tmdb": 949}, "metadata_source": "tmdb",
            "cast": [{"name": "Al Pacino", "role": "Hanna", "photo": "https://x/al.jpg", "thumb": "/library/people/a/thumb"}, {"name": "Robert De Niro", "role": ""}]}})).unwrap();
        let text = write(&db, &it);
        assert!(text.contains("<uniqueid type=\"tmdb\" default=\"true\">949</uniqueid>"), "{text}");
        assert!(read(&text, ItemKind::Movie, None, "m1").is_none(), "this server does not read its own file back");
        let m = read(&text, ItemKind::Movie, None, "m2").unwrap();
        let mut back = it.clone();
        back.title.clear();
        back.summary.clear();
        back.extra.clear();
        apply(&mut back, &m);
        assert_eq!((back.title.as_str(), back.summary.as_str(), back.year, back.rating, back.genres.clone()), ("Heat & Dust", "Two <men>.", Some(1995), Some(8.3), vec!["Crime".to_string(), "Drama".to_string()]));
        for k in ["original_title", "originally_available", "runtime_minutes", "countries", "collections", "labels", "directors", "writers"] {
            assert_eq!(back.extra.get(k), it.extra.get(k), "{k}");
        }
        assert_eq!(back.extra["nfo_ids"], json!({"imdb": "tt0113277", "tmdb": "949"}));
        assert_eq!(back.extra["cast"][0]["photo"], "https://x/al.jpg");
        assert_eq!(back.extra["cast"][1]["name"], "Robert De Niro");
        assert!(back.extra["cast"][1]["key"].as_str().is_some_and(|k| !k.is_empty()));
    }

    #[test]
    fn actors_the_title_had_keep_their_photos() {
        let mut it: Item = serde_json::from_value(json!({"id": 1, "section_id": 1, "kind": "movie", "title": "Heat", "added_at": 0, "updated_at": 0,
            "extra": {"cast": [{"name": "Al Pacino", "role": "Lt. Hanna", "photo": "https://tmdb/al.jpg", "thumb": "/library/people/tmdb-1158/thumb", "key": "tmdb-1158", "person_id": "tmdb-1158"}]}})).unwrap();
        apply(&mut it, &json!({"extra": {"cast": [{"name": "al pacino", "role": "Vincent Hanna"}]}}));
        assert_eq!(it.extra["cast"][0], json!({"name": "al pacino", "role": "Vincent Hanna", "photo": "https://tmdb/al.jpg", "thumb": "/library/people/tmdb-1158/thumb", "key": "tmdb-1158", "person_id": "tmdb-1158"}));
    }
}
