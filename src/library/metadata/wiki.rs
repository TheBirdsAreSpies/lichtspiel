//! Wikidata and Wikipedia for movies without a TMDB key: search, plot, cast, crew, genres and posters.

use super::*;

fn film_word(lang: &str) -> &'static str {
    match lang {
        "es" => "película",
        "pt" => "filme",
        "ja" => "映画",
        "de" => "Film",
        _ => "film",
    }
}

/// Section titles that hold the plot in each language's Wikipedia.
fn plot_headings(lang: &str) -> &'static [&'static str] {
    match lang {
        "de" => &["Handlung", "Inhalt"],
        "fr" => &["Synopsis", "Résumé", "Intrigue"],
        "es" => &["Sinopsis", "Argumento", "Trama"],
        "it" => &["Trama"],
        "nl" => &["Verhaal", "Plot", "Synopsis"],
        "pl" => &["Fabuła", "Opis fabuły"],
        "pt" => &["Enredo", "Sinopse", "Trama"],
        "sv" => &["Handling", "Handlingen"],
        "ja" => &["あらすじ", "ストーリー"],
        _ => &["Plot", "Synopsis", "Premise", "Plot summary"],
    }
}

pub(super) fn wiki_api(lang: &str, query: &str) -> Result<Value, String> {
    get_json(&format!("https://{lang}.wikipedia.org/w/api.php?format=json&formatversion=2&{query}"), None)
}

pub(super) fn wd_entities(ids: &[String], lang: &str, props: &str) -> Result<Value, String> {
    let mut all = serde_json::Map::new();
    for chunk in ids.chunks(50) {
        let v = get_json(&format!(
            "https://www.wikidata.org/w/api.php?action=wbgetentities&format=json&ids={}&props={props}&languages={lang}|en",
            chunk.join("|")
        ), None)?;
        if let Some(Value::Object(m)) = v.get("entities") {
            for (k, e) in m {
                all.insert(k.clone(), e.clone());
            }
        }
    }
    Ok(Value::Object(all))
}

pub(super) fn label(e: &Value, lang: &str) -> String {
    e["labels"][lang]["value"].as_str().or(e["labels"]["en"]["value"].as_str()).unwrap_or("").to_string()
}

fn claim_ids(e: &Value, prop: &str) -> Vec<String> {
    e["claims"][prop].as_array().map(|a| a.iter().filter_map(|c| c["mainsnak"]["datavalue"]["value"]["id"].as_str().map(String::from)).collect()).unwrap_or_default()
}

pub(super) fn claim_str(e: &Value, prop: &str) -> Option<String> {
    e["claims"][prop].as_array()?.iter().find_map(|c| c["mainsnak"]["datavalue"]["value"].as_str().map(String::from))
}

fn claim_year(e: &Value) -> Option<u32> {
    e["claims"]["P577"].as_array()?.iter().filter_map(|c| c["mainsnak"]["datavalue"]["value"]["time"].as_str().and_then(year_of)).min()
}

/// A film-like Wikidata item: has a publication date and a director or cast.
fn is_film(e: &Value) -> bool {
    let films = ["Q11424", "Q202866", "Q24869", "Q506240", "Q229390", "Q93204", "Q17123180", "Q20650540", "Q226730", "Q24862", "Q1257444", "Q130232"];
    claim_ids(e, "P31").iter().any(|q| films.contains(&q.as_str()))
        || (e["claims"]["P577"].is_array() && (e["claims"]["P57"].is_array() || e["claims"]["P161"].is_array()))
}

pub(super) fn wiki_search(settings: &Settings, title: &str, year: Option<u32>) -> Result<Vec<Candidate>, String> {
    let lang = lang_of(settings);
    let mut q = format!("{title} {}", film_word(&lang));
    if let Some(y) = year {
        q = format!("{title} {y} {}", film_word(&lang));
    }
    let s = wiki_api(&lang, &format!("action=query&list=search&srlimit=8&srprop=&srsearch={}", enc(&q)))?;
    let titles: Vec<String> = s["query"]["search"].as_array().map(|a| a.iter().filter_map(|r| r["title"].as_str().map(String::from)).collect()).unwrap_or_default();
    if titles.is_empty() {
        return Ok(vec![]);
    }
    let pp = wiki_api(&lang, &format!("action=query&prop=pageprops&ppprop=wikibase_item&redirects=1&titles={}", enc(&titles.join("|"))))?;
    let mut order: Vec<(String, String)> = vec![]; // (wikipedia title, Q-id) in search order
    if let Some(pages) = pp["query"]["pages"].as_array() {
        for t in &titles {
            if let Some(p) = pages.iter().find(|p| p["title"].as_str() == Some(t)) {
                if let Some(q) = p["pageprops"]["wikibase_item"].as_str() {
                    order.push((t.clone(), q.into()));
                }
            }
        }
    }
    let ids: Vec<String> = order.iter().map(|o| o.1.clone()).collect();
    let ents = wd_entities(&ids, &lang, "claims|labels|descriptions")?;
    let mut out = vec![];
    for (n, (wtitle, q)) in order.iter().enumerate() {
        let e = &ents[q];
        if !is_film(e) {
            continue;
        }
        let name = label(e, &lang);
        let y = claim_year(e);
        // The article title without " (2019 film)" also counts as a name.
        let plain = wtitle.split(" (").next().unwrap_or(wtitle);
        let sc = score(title, year, &name, y).max(score(title, year, plain, y)) - n as f64 * 0.01;
        let desc = e["descriptions"][&lang]["value"].as_str().or(e["descriptions"]["en"]["value"].as_str()).unwrap_or("").to_string();
        out.push(Candidate { source: "wikidata".into(), id: q.clone(), title: name, year: y, summary: desc, thumb: None, score: sc });
    }
    Ok(out)
}

/// The plot section of a Wikipedia article (plain text), else its lead.
fn wiki_plot(lang: &str, article: &str) -> Option<String> {
    let v = wiki_api(lang, &format!("action=query&prop=extracts&explaintext=1&redirects=1&titles={}", enc(article))).ok()?;
    let text = v["query"]["pages"][0]["extract"].as_str()?.to_string();
    let mut plot = None;
    for h in plot_headings(lang) {
        for marker in [format!("\n== {h} ==\n"), format!("\n==  {h}  ==\n")] {
            if let Some(i) = text.find(&marker) {
                let rest = &text[i + marker.len()..];
                let end = rest.find("\n== ").unwrap_or(rest.len());
                let body: String = rest[..end].lines().filter(|l| !l.starts_with("===")).collect::<Vec<_>>().join("\n");
                if body.trim().len() > 80 {
                    plot = Some(body.trim().to_string());
                    break;
                }
            }
        }
        if plot.is_some() {
            break;
        }
    }
    let plot = plot.or_else(|| text.split("\n== ").next().map(|s| s.trim().to_string()))?;
    Some(shorten(&plot, 1800))
}

/// Cut at a sentence end before `max` characters.
pub(super) fn shorten(s: &str, max: usize) -> String {
    let s = s.replace("\n\n", "\n");
    if s.chars().count() <= max {
        return s;
    }
    let cut: String = s.chars().take(max).collect();
    match cut.rfind(". ") {
        Some(i) if i > max / 2 => cut[..=i].to_string(),
        _ => format!("{}…", cut.trim_end()),
    }
}

/// The article's main picture, when it looks like a poster: not a logo or
/// drawing, and taller than wide (the German article on a film often shows
/// the film's logo instead).
fn wiki_poster(lang: &str, article: &str) -> Option<String> {
    let v = wiki_api(lang, &format!("action=query&prop=pageimages&piprop=original|name&pilicense=any&redirects=1&titles={}", enc(article))).ok()?;
    let p = &v["query"]["pages"][0];
    let src = p["original"]["source"].as_str()?;
    let name = p["pageimage"].as_str().unwrap_or(src);
    let (w, h) = (p["original"]["width"].as_f64().unwrap_or(0.0), p["original"]["height"].as_f64().unwrap_or(0.0));
    (!is_logo(name) && !is_logo(src) && h >= w * 1.15).then(|| src.to_string())
}

/// A Wikimedia Commons picture `file` scaled to `width` pixels.
pub(super) fn commons(file: &str, width: u32) -> String {
    format!("https://commons.wikimedia.org/wiki/Special:FilePath/{}?width={width}", enc(file))
}

/// Portrait pictures (Wikidata "image", P18, on Wikimedia Commons) of people,
/// by Wikidata id. One query for everyone; if that service is down, each
/// person's entry is read instead.
pub fn wd_photos(ids: &[String]) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    if ids.is_empty() {
        return out;
    }
    let values = ids.iter().map(|i| format!("wd:{i}")).collect::<Vec<_>>().join(" ");
    let q = format!("SELECT ?p ?img WHERE {{ VALUES ?p {{ {values} }} ?p wdt:P18 ?img }}");
    if let Ok(v) = get_json(&format!("https://query.wikidata.org/sparql?format=json&query={}", enc(&q)), None) {
        for b in v["results"]["bindings"].as_array().into_iter().flatten() {
            let (Some(p), Some(img)) = (b["p"]["value"].as_str(), b["img"]["value"].as_str()) else { continue };
            let id = p.rsplit('/').next().unwrap_or("").to_string();
            out.entry(id).or_insert_with(|| format!("{}?width=300", img.replacen("http://", "https://", 1)));
        }
        return out;
    }
    if let Ok(ents) = wd_entities(ids, "en", "claims") {
        for id in ids {
            if let Some(f) = claim_str(&ents[id.as_str()], "P18") {
                out.insert(id.clone(), commons(&f, 300));
            }
        }
    }
    out
}



/// Wikidata genre names are often "drama film", "Buddy-Film" or "Buddy-Cop-Film":
/// keep them short ("Drama", "Buddy", "Buddy-Cop"), with a capital first letter.
pub fn clean_genre(g: &str) -> String {
    let mut g = g.trim().to_string();
    for suffix in [" film", "-film", " movie", "-movie"] {
        let l = g.to_lowercase();
        if l.ends_with(suffix) && g.len() > suffix.len() + 1 {
            g.truncate(g.len() - suffix.len());
            break;
        }
    }
    let g = g.trim_matches(|c: char| c == '-' || c.is_whitespace());
    let mut it = g.chars();
    match it.next() {
        Some(c) => c.to_uppercase().collect::<String>() + it.as_str(),
        None => String::new(),
    }
}

pub(super) fn wiki_fetch(settings: &Settings, q: &str) -> Result<Details, String> {
    let lang = lang_of(settings);
    let ents = wd_entities(&[q.to_string()], &lang, "claims|labels|descriptions|sitelinks")?;
    let e = ents.get(q).cloned().ok_or("Wikidata has no such entry")?;
    let local_article = e["sitelinks"][format!("{lang}wiki")]["title"].as_str().map(String::from);
    let en_article = e["sitelinks"]["enwiki"]["title"].as_str().map(String::from);
    // Names of everyone and everything the item points to, in one go.
    let rating_prop = if lang == "de" { "P1981" } else { "P1657" };
    let mut refs: Vec<String> = vec![];
    for p in ["P57", "P58", "P161", "P136", "P272", "P162", "P495", rating_prop] {
        refs.extend(claim_ids(&e, p));
    }
    // Character names are qualifiers (P453) on cast members.
    let cast_claims = e["claims"]["P161"].as_array().cloned().unwrap_or_default();
    for c in &cast_claims {
        if let Some(qs) = c["qualifiers"]["P453"].as_array() {
            refs.extend(qs.iter().filter_map(|q| q["datavalue"]["value"]["id"].as_str().map(String::from)));
        }
    }
    refs.sort();
    refs.dedup();
    let names = if refs.is_empty() { json!({}) } else { wd_entities(&refs, &lang, "labels")? };
    let lbl = |id: &str| label(&names[id], &lang);
    let list = |p: &str, max: usize| -> Vec<String> { claim_ids(&e, p).iter().map(|i| lbl(i)).filter(|s| !s.is_empty()).take(max).collect() };
    let cast_ids: Vec<String> = cast_claims.iter().take(20).filter_map(|c| c["mainsnak"]["datavalue"]["value"]["id"].as_str().map(String::from)).collect();
    let photos = wd_photos(&cast_ids);
    let cast: Vec<Value> = cast_claims.iter().take(20).filter_map(|c| {
        let id = c["mainsnak"]["datavalue"]["value"]["id"].as_str()?;
        let role = c["qualifiers"]["P453"][0]["datavalue"]["value"]["id"].as_str().map(|r| lbl(r)).unwrap_or_default();
        Some(json!({"name": lbl(id), "role": role, "photo": photos.get(id), "person_id": format!("wd-{id}")}))
    }).filter(|c| c["name"] != "").collect();
    let genres: Vec<String> = list("P136", 6).iter().map(|g| clean_genre(g)).filter(|g| !g.is_empty()).collect();
    let (plot, poster) = {
        let mut plot = None;
        // Wikidata's "film poster" (P3383) is a real poster; the articles' pictures next.
        let mut poster = claim_str(&e, "P3383").filter(|f| !f.to_lowercase().contains("logo")).map(|f| commons(&f, 600));
        for (l, art) in [(lang.as_str(), local_article.as_deref()), ("en", en_article.as_deref())] {
            let Some(art) = art else { continue };
            if plot.is_none() {
                plot = wiki_plot(l, art);
            }
            if poster.is_none() {
                poster = wiki_poster(l, art);
            }
        }
        if poster.is_none() {
            poster = claim_str(&e, "P18").filter(|f| !is_logo(f)).map(|f| commons(&f, 600));
        }
        (plot, poster)
    };
    let mut ids = json!({"wikidata": q});
    if let Some(i) = claim_str(&e, "P345") { ids["imdb"] = json!(i); }
    if let Some(i) = claim_str(&e, "P4947") { ids["tmdb"] = json!(i); }
    if let Some(a) = local_article.as_ref().or(en_article.as_ref()) {
        let l = if local_article.is_some() { lang.as_str() } else { "en" };
        ids["wikipedia"] = json!(format!("https://{l}.wikipedia.org/wiki/{}", enc(&a.replace(' ', "_"))));
    }
    let mut meta = json!({
        "title": label(&e, &lang),
        "summary": plot.unwrap_or_default(),
        "genres": genres,
        "studio": list("P272", 1).first().cloned().unwrap_or_default(),
        "content_rating": claim_ids(&e, rating_prop).first().map(|r| lbl(r)).unwrap_or_default(),
        "extra": {"cast": cast, "directors": list("P57", 4), "writers": list("P58", 6), "producers": list("P162", 6), "countries": list("P495", 3), "ids": ids, "metadata_source": "wikidata", "metadata_id": q,
            "metadata_language": if local_article.is_some() { lang.as_str() } else { "en" }},
    });
    if let Some(y) = claim_year(&e) { meta["year"] = json!(y); }
    meta["extra"]["ratings"] = scores_from_entity(&e);
    // Wikidata's "YouTube video ID" (P1651) on a film is usually its trailer.
    if let Some(k) = claim_str(&e, "P1651").filter(|k| !k.is_empty()) {
        meta["extra"]["trailers"] = json!([{"name": "Trailer", "type": "Trailer", "site": "YouTube", "key": k, "language": null, "official": false, "source": "wikidata"}]);
    }
    Ok(Details { meta, poster_url: poster, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(c: Value) -> Value {
        json!({"labels": {"de": {"value": "Der Pate"}, "en": {"value": "The Godfather"}}, "claims": c})
    }
    fn ids(prop: &[&str]) -> Value {
        json!(prop.iter().map(|q| json!({"mainsnak": {"datavalue": {"value": {"id": q}}}})).collect::<Vec<_>>())
    }
    fn times(t: &[&str]) -> Value {
        json!(t.iter().map(|x| json!({"mainsnak": {"datavalue": {"value": {"time": x}}}})).collect::<Vec<_>>())
    }

    #[test]
    fn a_wikidata_item_is_a_film_by_its_kind_or_by_a_date_with_a_director_or_cast() {
        assert!(is_film(&claims(json!({"P31": ids(&["Q5", "Q11424"])}))), "an instance of film");
        assert!(is_film(&claims(json!({"P577": times(&["+1972-03-15T00:00:00Z"]), "P57": ids(&["Q56094"])}))), "a date and a director");
        assert!(is_film(&claims(json!({"P577": times(&["+1972"]), "P161": ids(&["Q36949"])}))), "a date and cast");
        assert!(!is_film(&claims(json!({"P577": times(&["+1972"])}))), "a date alone (a book, an album)");
        assert!(!is_film(&claims(json!({"P31": ids(&["Q7725634"]), "P57": ids(&["Q1"])}))), "a novel with a director but no date");
        assert!(!is_film(&json!({})));
    }

    #[test]
    fn wikidata_values_are_read_with_the_language_falling_back_to_english() {
        let e = claims(json!({"P577": times(&["+1974-12-20T00:00:00Z", "+1972-03-15T00:00:00Z", "+1700-01-01T00:00:00Z"]),
            "P345": [{"mainsnak": {"datavalue": {"value": "tt0068646"}}}], "P1651": [{"mainsnak": {"snaktype": "novalue"}}]}));
        assert_eq!(claim_year(&e), Some(1972), "the first release; a date before films is none");
        assert_eq!(claim_year(&claims(json!({}))), None);
        assert_eq!(claim_str(&e, "P345").as_deref(), Some("tt0068646"));
        assert_eq!(claim_str(&e, "P1651"), None);
        assert_eq!(claim_ids(&claims(json!({"P136": ids(&["Q130232", "Q959790"])})), "P136"), ["Q130232", "Q959790"]);
        assert_eq!((label(&e, "de"), label(&e, "fr")), ("Der Pate".to_string(), "The Godfather".to_string()));
        assert_eq!(label(&json!({}), "de"), "");
        assert_eq!((film_word("de"), film_word("es"), film_word("xx")), ("Film", "película", "film"));
        assert_eq!(plot_headings("de")[0], "Handlung");
        assert!(plot_headings("xx").contains(&"Plot"));
    }

    #[test]
    fn a_long_plot_is_cut_at_a_sentence_end() {
        assert_eq!(shorten("Kurz.\n\nNoch kürzer.", 100), "Kurz.\nNoch kürzer.");
        assert_eq!(shorten("Eins zwei drei vier. Fünf sechs sieben acht", 25), "Eins zwei drei vier.");
        // No sentence end in the second half: cut with "…".
        assert_eq!(shorten("Eins. Zwei drei vier fünf sechs sieben", 25), "Eins. Zwei drei vier fünf…");
    }

    // ----------------------------------------- against a stand-in for Wikipedia and Wikidata (fake_internet)

    use crate::library::metadata::fake_internet::{self, Answer};

    fn strs(v: &[&str]) -> Value {
        json!(v.iter().map(|x| json!({"mainsnak": {"datavalue": {"value": x}}})).collect::<Vec<_>>())
    }

    /// Wikidata entities by their id, each only with a German label.
    fn named(pairs: &[(&str, &str)]) -> Value {
        Value::Object(pairs.iter().map(|(id, name)| (id.to_string(), json!({"labels": {"de": {"value": name}}}))).collect())
    }

    fn german() -> Settings {
        Settings { metadata_language: "de".into(), ..Default::default() }
    }

    /// Searching asks Wikipedia in the library's language (with the year and the word for film), finds the
    /// Wikidata items of the articles and keeps only the films; nothing found asks nothing more.
    #[test]
    fn a_search_finds_films_on_wikipedia_and_reads_them_on_wikidata() {
        let net = fake_internet::serve(|p| {
            let wp = p.starts_with("de.wikipedia.org/w/api.php?format=json&formatversion=2&action=query");
            if wp && p.contains("list=search") {
                let found = if p.contains("srsearch=Nichts") { json!([]) } else { json!([{"title": "Der Pate (Roman)"}, {"title": "Der Pate"}, {"title": "Pate"}]) };
                return fake_internet::json(json!({"query": {"search": found}}));
            }
            if wp && p.contains("prop=pageprops") {
                return fake_internet::json(json!({"query": {"pages": [{"title": "Der Pate", "pageprops": {"wikibase_item": "Q47703"}},
                    {"title": "Der Pate (Roman)", "pageprops": {"wikibase_item": "Q1196"}}, {"title": "Pate"}]}}));
            }
            if p.starts_with("www.wikidata.org/w/api.php?action=wbgetentities") {
                return fake_internet::json(json!({"entities": {
                    "Q47703": {"labels": {"de": {"value": "Der Pate"}}, "descriptions": {"en": {"value": "1972 film by Francis Ford Coppola"}},
                        "claims": {"P31": ids(&["Q11424"]), "P577": times(&["+1972-03-15T00:00:00Z"])}},
                    "Q1196": {"labels": {"de": {"value": "Der Pate"}}, "claims": {"P31": ids(&["Q7725634"]), "P577": times(&["+1969-03-10T00:00:00Z"])}}}}));
            }
            None
        });
        let found = wiki_search(&german(), "Der Pate", Some(1972)).unwrap();
        let asked = net.asked.lock().unwrap().len();
        let none = wiki_search(&german(), "Nichts", None).unwrap();
        let asked_for_none = net.asked.lock().unwrap().len() - asked;
        let first = net.asked.lock().unwrap()[0].clone();
        assert_eq!(found.len(), 1, "the novel is no film: {found:?}");
        let c = &found[0];
        assert_eq!((c.source.as_str(), c.id.as_str(), c.title.as_str(), c.year, c.summary.as_str()),
            ("wikidata", "Q47703", "Der Pate", Some(1972), "1972 film by Francis Ford Coppola"));
        assert!(c.score > 0.9 && acceptable(c), "{}", c.score);
        assert!(first.contains("srsearch=Der%20Pate%201972%20Film"), "{first}");
        assert_eq!(asked, 3);
        assert!(none.is_empty());
        assert_eq!(asked_for_none, 1);
    }

    fn godfather() -> Value {
        let cast = json!([
            {"mainsnak": {"datavalue": {"value": {"id": "Q36949"}}}, "qualifiers": {"P453": [{"datavalue": {"value": {"id": "Q1047429"}}}]}},
            {"mainsnak": {"datavalue": {"value": {"id": "Q4547"}}}},
            {"mainsnak": {"datavalue": {"value": {"id": "Q999"}}}}]);
        json!({"labels": {"de": {"value": "Der Pate"}, "en": {"value": "The Godfather"}},
            "sitelinks": {"dewiki": {"title": "Der Pate"}, "enwiki": {"title": "The Godfather"}},
            "claims": {"P577": times(&["+1972-03-15T00:00:00Z"]), "P57": ids(&["Q56094"]), "P58": ids(&["Q56094", "Q312556"]), "P161": cast,
                "P136": ids(&["Q10", "Q11"]), "P272": ids(&["Q159846"]), "P162": ids(&["Q5"]), "P495": ids(&["Q30"]), "P1981": ids(&["Q20"]),
                "P345": strs(&["tt0068646"]), "P4947": strs(&["238"]), "P1651": strs(&["sY1S34973zA"]), "P3383": strs(&["Godfather logo.jpg"])}})
    }

    fn wiki_answer(p: &str) -> Option<Answer> {
        let entities = |e: Value| fake_internet::json(json!({"entities": e}));
        if p.starts_with("www.wikidata.org/w/api.php?action=wbgetentities") {
            if p.contains("props=labels&") {
                return entities(named(&[("Q56094", "Francis Ford Coppola"), ("Q312556", "Mario Puzo"), ("Q36949", "Marlon Brando"), ("Q4547", "Al Pacino"),
                    ("Q1047429", "Vito Corleone"), ("Q10", "Gangster-Film"), ("Q11", "drama film"), ("Q159846", "Paramount Pictures"), ("Q5", "Albert S. Ruddy"),
                    ("Q30", "Vereinigte Staaten"), ("Q20", "FSK 16")]));
            }
            if p.contains("ids=Q47703&") { return entities(json!({"Q47703": godfather()})); }
            if p.contains("ids=Q2&") {
                return entities(json!({"Q2": {"labels": {"en": {"value": "The Room"}}, "sitelinks": {"enwiki": {"title": "The Room"}},
                    "claims": {"P18": strs(&["Poster.jpg"])}}}));
            }
            return entities(json!({}));
        }
        if p.starts_with("query.wikidata.org/sparql") {
            return fake_internet::json(json!({"results": {"bindings": [
                {"p": {"value": "http://www.wikidata.org/entity/Q36949"}, "img": {"value": "http://commons.wikimedia.org/wiki/Special:FilePath/Brando.jpg"}}]}}));
        }
        let page = |v: Value| fake_internet::json(json!({"query": {"pages": [v]}}));
        match (p.split('/').next().unwrap_or(""), p.contains("prop=extracts"), p.contains("prop=pageimages")) {
            ("de.wikipedia.org", true, _) => page(json!({"extract": "Der Pate ist ein Film.\n\n== Handlung ==\nVito Corleone ist das Oberhaupt einer New Yorker Mafiafamilie. \
                Als er einen Drogenhandel ablehnt, wird er niedergeschossen.\n\n=== Die Hochzeit ===\nMichael übernimmt.\n== Kritik ==\nGut."})),
            ("de.wikipedia.org", _, true) => page(json!({"pageimage": "Der Pate Logo.svg", "original": {"source": "https://upload.wikimedia.org/logo.svg", "width": 800, "height": 300}})),
            ("en.wikipedia.org", true, _) => page(json!({"extract": "The Room is a film.\n== Reception ==\nBad."})),
            ("en.wikipedia.org", _, true) if p.contains("The%20Godfather") =>
                page(json!({"pageimage": "Godfather ver1.jpg", "original": {"source": "https://upload.wikimedia.org/godfather.jpg", "width": 400, "height": 600}})),
            ("en.wikipedia.org", _, true) => page(json!({"title": "The Room"})),
            _ => None,
        }
    }

    /// A film's details from Wikidata, with the names of everyone it points to, the plot section of the German
    /// article (without its sub-headings), a poster from the articles that is no logo, the cast's photos and
    /// the ids, the age rating and the trailer.
    #[test]
    fn a_film_is_read_from_wikidata_and_its_articles() {
        let net = fake_internet::serve(wiki_answer);
        let d = wiki_fetch(&german(), "Q47703").unwrap();
        let asked = net.asked.lock().unwrap().clone();
        let m = &d.meta;
        assert_eq!((&m["title"], &m["year"], &m["studio"], &m["content_rating"]), (&json!("Der Pate"), &json!(1972), &json!("Paramount Pictures"), &json!("FSK 16")));
        assert_eq!(m["summary"], json!("Vito Corleone ist das Oberhaupt einer New Yorker Mafiafamilie. Als er einen Drogenhandel ablehnt, wird er niedergeschossen.\nMichael übernimmt."));
        assert_eq!(m["genres"], json!(["Gangster", "Drama"]));
        let x = &m["extra"];
        assert_eq!(x["cast"], json!([
            {"name": "Marlon Brando", "role": "Vito Corleone", "photo": "https://commons.wikimedia.org/wiki/Special:FilePath/Brando.jpg?width=300", "person_id": "wd-Q36949"},
            {"name": "Al Pacino", "role": "", "photo": null, "person_id": "wd-Q4547"}]), "someone without a name is left out");
        assert_eq!((&x["directors"], &x["writers"], &x["producers"], &x["countries"]),
            (&json!(["Francis Ford Coppola"]), &json!(["Francis Ford Coppola", "Mario Puzo"]), &json!(["Albert S. Ruddy"]), &json!(["Vereinigte Staaten"])));
        assert_eq!(x["ids"], json!({"wikidata": "Q47703", "imdb": "tt0068646", "tmdb": "238", "wikipedia": "https://de.wikipedia.org/wiki/Der_Pate"}));
        assert_eq!((&x["metadata_source"], &x["metadata_id"], &x["metadata_language"]), (&json!("wikidata"), &json!("Q47703"), &json!("de")));
        assert_eq!(x["trailers"][0]["key"], json!("sY1S34973zA"));
        assert_eq!(d.poster_url.as_deref(), Some("https://upload.wikimedia.org/godfather.jpg"), "not the logo of Wikidata or the German article");
        assert!(!asked.iter().any(|a| a.starts_with("en.wikipedia.org") && a.contains("prop=extracts")), "the English plot is not needed: {asked:?}");
    }

    /// Without a German article the English one is used (its lead when it has no plot section) and the
    /// details count as English; without a poster in the articles Wikidata's picture is taken. An unknown
    /// entry is said.
    #[test]
    fn a_film_without_a_german_article_falls_back_to_english() {
        let _net = fake_internet::serve(wiki_answer);
        let d = wiki_fetch(&german(), "Q2").unwrap();
        let gone = wiki_fetch(&german(), "Q404").unwrap_err();
        let x = &d.meta["extra"];
        assert_eq!((&d.meta["title"], &d.meta["summary"]), (&json!("The Room"), &json!("The Room is a film.")));
        assert_eq!((&x["metadata_language"], &x["ids"]["wikipedia"]), (&json!("en"), &json!("https://en.wikipedia.org/wiki/The_Room")));
        assert_eq!((&x["cast"], &x["directors"], &d.meta["genres"]), (&json!([]), &json!([]), &json!([])));
        assert_eq!(d.poster_url.as_deref(), Some("https://commons.wikimedia.org/wiki/Special:FilePath/Poster.jpg?width=600"));
        assert!(d.meta.get("year").is_none());
        assert_eq!(gone, "Wikidata has no such entry");
    }

    /// People's photos come from one Wikidata query; when that service does not answer, from each person's entry.
    #[test]
    fn photos_of_people_come_from_wikidata() {
        let net = fake_internet::serve(|p| {
            if !p.starts_with("www.wikidata.org/") { return None; }
            fake_internet::json(json!({"entities": {"Q36949": {"claims": {"P18": strs(&["Marlon Brando.jpg"])}}, "Q4547": {"claims": {}}}}))
        });
        let none = wd_photos(&[]);
        let asked_for_none = net.asked.lock().unwrap().len();
        let photos = wd_photos(&["Q36949".into(), "Q4547".into()]);
        assert!(none.is_empty());
        assert_eq!(asked_for_none, 0);
        assert_eq!(photos, std::collections::HashMap::from([("Q36949".to_string(), "https://commons.wikimedia.org/wiki/Special:FilePath/Marlon%20Brando.jpg?width=300".to_string())]));
    }
}
