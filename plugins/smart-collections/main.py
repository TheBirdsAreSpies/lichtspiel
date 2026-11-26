"""Smart collections plugin (like Kometa's collections).

Once a day and when an admin asks, fills collections in the movie and TV libraries from lists:

- "imdb-top-250": IMDb's Top 250 (IMDb blocks programs, so its copy on Letterboxd, kept up to date
  by Letterboxd: letterboxd.com/dave/list/imdb-top-250),
- "oscar-best-picture": the winners of the Academy Award for Best Picture (Wikidata),
- "tmdb-popular" / "tmdb-top-rated": TMDB's 100 most popular / best rated movies, and
  "tmdb-tv-popular" / "tmdb-tv-top-rated" the same for TV shows (these need the TMDB key from Settings → Movie and show details),
- any public TMDB list by its address, movies and TV shows mixed (needs the TMDB key too),
- any public Letterboxd list or watchlist, by its address (or its boxd.it short link).

A TV show is found by the show's ids (each episode in the library names its show); TMDB numbers
movies and TV shows apart, so each title of a list says which of the two it is ("kind").

Only titles in the library go in. The server puts them in each collection and takes out titles the
plugin put there before that are no longer on the list; collections given by hand stay. A list
taken out of the settings empties its collection once. Letterboxd films are looked up once (their
TMDB and IMDb ids) and kept in cache.json; the last run is in state.json, both in the plugin's folder.
A title of a list you have under another name (even as an episode) can be given by hand, or hidden,
under "Show missing"; that is kept in choices.json, and the lists are matched again at once.
Wikidata's answer is kept there too: asked again after a week, and used as it is while Wikidata
does not answer (it may limit programs to one request a minute when it is busy).

"Update now" can take minutes (a long Letterboxd list looked up for the first time), longer than a
reverse proxy waits for an answer. So the click starts the run as a process of its own and answers at
once; the panel then asks for its progress ("progress") until it is done. The finished run's
collections wait in pending.json for the next call ("progress" or "panel"), which hands them to the
server; a page closed in between loses nothing.
"""
import contextlib
import html
import json
import os
import re
import ssl
import subprocess
import sys
import time
import unicodedata
import urllib.error
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
STATE = os.path.join(HERE, "state.json")
CACHE = os.path.join(HERE, "cache.json")
LOCK = os.path.join(HERE, ".collections.lock")
PROGRESS = os.path.join(HERE, "progress.json")   # while an update started by a click runs
PENDING = os.path.join(HERE, "pending.json")     # its result, until a call hands it to the server
CHOICES = os.path.join(HERE, "choices.json")     # titles of lists you have under another name, or hid
INDEX = os.path.join(HERE, "index.json")         # the library as the panel searches it, for a few minutes
INDEX_FRESH = 600               # s: a search and a pick use the library read this long ago
MISSING_KEPT = 2000             # the films of a list you do not have, kept to be shown
SEARCH_SHOWN = 50               # titles of the library shown for a search
STALE = 1200                   # a run not heard from for 20 minutes has stopped
UA = "Lichtspiel-smart-collections/1.0"
TIMEOUT = 30
LETTERBOXD_PAGES = 20          # at most 2,000 films a list
NEW_LOOKUPS = 400              # Letterboxd film pages looked up a run (the rest the next day)
PAUSE = 0.3
WIKIDATA_DAYS = 7               # Wikidata's answer is asked again after a week

PRESETS = {
    "imdb-top-250": ("letterboxd", "https://letterboxd.com/dave/list/imdb-top-250/"),
    "oscar-best-picture": ("wikidata", "Q102427"),
    "tmdb-popular": ("tmdb", "/movie/popular"),
    "tmdb-top-rated": ("tmdb", "/movie/top_rated"),
    "tmdb-tv-popular": ("tmdb", "/tv/popular"),
    "tmdb-tv-top-rated": ("tmdb", "/tv/top_rated"),
}

WORDS = {
    "Smart collections": "Smarte Sammlungen",
    "Only admins can see the smart collections.": "Nur Admins sehen die smarten Sammlungen.",
    "No lists set up. Add some under Plugins → Smart collections → settings.": "Keine Listen eingerichtet. Füge welche unter Plugins → Smarte Sammlungen → Einstellungen hinzu.",
    "Not updated yet.": "Noch nicht aktualisiert.",
    "Updated {when}.": "Aktualisiert am {when}.",
    "Update now": "Jetzt aktualisieren",
    "{n} of {m} in your libraries": "{n} von {m} in deinen Mediatheken",
    "Updated: {n} collections.": "Aktualisiert: {n} Sammlungen.",
    "The library could not be read: {e}": "Die Mediathek konnte nicht gelesen werden: {e}",
    "This plugin needs a server that lets plugins read the library.": "Dieses Plugin braucht einen Server, der Plugins die Mediathek lesen lässt.",
    "error": "Fehler",
    "needs a TMDB key (Settings → Movie and show details)": "braucht einen TMDB-Key (Einstellungen → Film- und Seriendetails)",
    "unknown source": "unbekannte Quelle",
    "Updating the collections …": "Die Sammlungen werden aktualisiert …",
    "Updating: list {i} of {n} ({name}) …": "Wird aktualisiert: Liste {i} von {n} ({name}) …",
    "An update is running.": "Eine Aktualisierung läuft.",
    "The update could not be started: {e}": "Die Aktualisierung konnte nicht gestartet werden: {e}",
    "The update stopped: {e}": "Die Aktualisierung ist abgebrochen: {e}",
    "Show missing": "Fehlende zeigen",
    "{name}: missing": "{name}: fehlt dir",
    "{n} titles of this list are not in your libraries.": "{n} Titel dieser Liste sind nicht in deinen Mediatheken.",
    "Nothing is missing.": "Es fehlt nichts.",
    "The first {n} are shown.": "Die ersten {n} werden gezeigt.",
    "Back": "Zurück",
    "Save as playlist": "Als Playlist speichern",
    "Saving …": "Wird gespeichert …",
    "From the smart collections": "Aus den smarten Sammlungen",
    "Smart collection: {name}": "Smarte Sammlung: {name}",
    "Update the collections first.": "Aktualisiere zuerst die Sammlungen.",
    "None of this list's titles are in your libraries.": "Keiner der Titel dieser Liste ist in deinen Mediatheken.",
    "This list could not be read at the last update.": "Diese Liste konnte bei der letzten Aktualisierung nicht gelesen werden.",
    "I have it …": "Habe ich …",
    "Hide": "Ausblenden",
    "Undo": "Rückgängig",
    "hidden": "ausgeblendet",
    "is {label}": "ist {label}",
    "Which of your titles is “{title}”?": "Welcher deiner Titel ist „{title}“?",
    "Search your libraries, episodes too, and pick it. It then counts as this title in every list and plays in its place in the list's playlist (an episode goes in the playlist only, not in the collection).":
        "Such in deinen Mediatheken, auch nach Episoden, und wähl ihn aus. Er zählt dann in jeder Liste als dieser Titel und läuft an seiner Stelle in der Playlist der Liste (eine Episode kommt nur in die Playlist, nicht in die Sammlung).",
    "Title, or show and episode (e.g. Stranger Things S05E08)": "Titel, oder Serie und Episode (z. B. Stranger Things S05E08)",
    "Search": "Suchen",
    "Assign": "Zuordnen",
    "Wish for it": "Wünschen",
    "Nothing found.": "Nichts gefunden.",
    "movie": "Film",
    "TV show": "Serie",
    "episode": "Episode",
    "“{title}” is {label} now.": "„{title}“ ist jetzt {label}.",
    "“{title}” is hidden now.": "„{title}“ ist jetzt ausgeblendet.",
    "“{title}” counts as missing again.": "„{title}“ zählt wieder als fehlend.",
    "This title is no longer in your libraries.": "Dieser Titel ist nicht mehr in deinen Mediatheken.",
    "An update is running: this counts from the next one on.": "Eine Aktualisierung läuft: das gilt ab der nächsten.",
}


def tr(lang, text, **kw):
    if (lang or "").startswith("de"):
        text = WORDS.get(text, text)
    return text.format(**kw) if kw else text


def norm(text):
    text = unicodedata.normalize("NFKD", str(text or "")).encode("ascii", "ignore").decode().lower()
    text = re.sub(r"[^a-z0-9]+", " ", text).strip()
    return re.sub(r"^(the|a|an|der|die|das) ", "", text)


# ---------------------------------------------------------------- the web

def get(url, accept="text/html", headers=None):
    h = {"User-Agent": UA, "Accept": accept}
    h.update(headers or {})
    ctx = None
    host = urllib.parse.urlparse(url).hostname
    if url.startswith("https://") and host in ("127.0.0.1", "localhost", "::1"):
        # The server's own certificate may be made for its public name, not for 127.0.0.1.
        ctx = ssl.create_default_context()
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
    for attempt in range(3):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=h), timeout=TIMEOUT, context=ctx) as r:
                return r.read().decode("utf-8", "replace")
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            if e.code in (429, 503) and attempt < 2:
                time.sleep(wait_for(e, attempt))
                continue
            raise


def wait_for(e, attempt):
    """Seconds to wait before asking again: what the site asks for in Retry-After (at most 2 minutes)."""
    try:
        asked = int((e.headers or {}).get("Retry-After") or 0)
    except (TypeError, ValueError):
        asked = 0
    return min(max(asked, 5 * (attempt + 1)), 120)


def fetch_library(server):
    address = (server or {}).get("library")
    if not address:
        raise LookupError("no library address")
    # Only what each title is (no files, streams or posters): a fraction of the whole listing. An older
    # server ignores it and sends everything.
    return json.loads(get(address + ("&" if "?" in address else "?") + "brief=1", "application/json"))


# ---------------------------------------------------------------- the lists
# Each gives a list of titles: {"tmdb", "imdb", "title", "year"} (any of them may be missing), and
# "kind": "show" for a TV show (no kind: a movie).

def letterboxd_films(url, cache, budget):
    """The films of a Letterboxd list (all its pages), with ids from each film's page (cached)."""
    base = url.split("?")[0].rstrip("/")
    base = re.sub(r"/page/\d+$", "", base)
    films = []
    for page in range(1, LETTERBOXD_PAGES + 1):
        text = get(base + "/" if page == 1 else "%s/page/%d/" % (base, page))
        if not text:
            break
        items = parse_letterboxd_page(text)
        if not items:
            break
        films.extend(items)
        if 'class="next"' not in text and "/page/%d/" % (page + 1) not in text:
            break
        time.sleep(PAUSE)
    for f in films:
        known = cache.get(f["slug"])
        if known is None and budget[0] > 0:
            budget[0] -= 1
            known = letterboxd_ids(f["slug"])
            cache[f["slug"]] = known
            time.sleep(PAUSE)
        if known:
            f.update({k: v for k, v in known.items() if v})
    return films


def parse_letterboxd_page(text):
    """The films on one page of a list: [{"slug", "title", "year"}] in order."""
    out, seen = [], set()
    for m in re.finditer(r'<div[^>]*data-item-slug="([^"]+)"[^>]*>', text):
        tag = m.group(0)
        slug = m.group(1)
        if slug in seen:
            continue
        seen.add(slug)
        name = re.search(r'data-item-name="([^"]*)"', tag)
        title, year = html.unescape(name.group(1)) if name else slug, None
        y = re.match(r"^(.*) \((\d{4})\)$", title)
        if y:
            title, year = y.group(1), int(y.group(2))
        out.append({"slug": slug, "title": title, "year": year})
    return out


def letterboxd_ids(slug):
    """A Letterboxd film's TMDB and IMDb ids, from its page."""
    text = get("https://letterboxd.com/film/%s/" % urllib.parse.quote(slug)) or ""
    tmdb = re.search(r'data-tmdb-id="(\d+)"', text)
    imdb = re.search(r"imdb\.com/title/(tt\d+)", text)
    return {"tmdb": int(tmdb.group(1)) if tmdb else None, "imdb": imdb.group(1) if imdb else None}


def wikidata_award(award, cache=None):
    """Films that won an award (Wikidata item), with their IMDb and TMDB ids. The answer is kept in
    `cache` for WIKIDATA_DAYS; when Wikidata does not answer, the last one is used however old."""
    cache = {} if cache is None else cache
    key = "wikidata:" + award
    kept = cache.get(key) if isinstance(cache.get(key), dict) else None
    # An answer from before the films had titles (version 1) is asked again, but used while Wikidata is busy.
    if kept and kept.get("v") == 2 and time.time() - kept.get("at", 0) < WIKIDATA_DAYS * 86400:
        return kept["films"]
    try:
        films = ask_wikidata(award)
    except (OSError, ValueError):
        if kept:
            return kept["films"]
        raise
    cache[key] = {"at": int(time.time()), "v": 2, "films": films}
    return films


def ask_wikidata(award):
    """The films with the award, once each: IMDb and TMDB ids, title (English, or the one for all languages) and year."""
    q = ("SELECT ?film (SAMPLE(?i) AS ?imdb) (SAMPLE(?t) AS ?tmdb) (SAMPLE(?l) AS ?title) (MIN(?d) AS ?date) WHERE { "
         "?film wdt:P31 wd:Q11424; wdt:P166 wd:%s . OPTIONAL { ?film wdt:P345 ?i } OPTIONAL { ?film wdt:P4947 ?t } "
         'OPTIONAL { ?film rdfs:label ?l FILTER(LANG(?l) IN ("en", "mul")) } OPTIONAL { ?film wdt:P577 ?d } } GROUP BY ?film' % award)
    text = get("https://query.wikidata.org/sparql?" + urllib.parse.urlencode({"query": q}), "application/sparql-results+json")
    out = []
    for b in json.loads(text or "{}").get("results", {}).get("bindings", []):
        val = lambda k: (b.get(k) or {}).get("value")  # noqa: E731
        tmdb, date = val("tmdb"), val("date") or ""
        out.append({"imdb": val("imdb"), "tmdb": int(tmdb) if tmdb and tmdb.isdigit() else None,
                    "title": val("title"), "year": int(date[:4]) if date[:4].isdigit() else None})
    return out


def tmdb_get(path, page, key):
    """One page of TMDB's API, with the key as it was given: a read token (eyJ…) or an API key."""
    if key.startswith("eyJ"):
        text = get("https://api.themoviedb.org/3%s?page=%d" % (path, page), "application/json", {"Authorization": "Bearer " + key})
    else:
        text = get("https://api.themoviedb.org/3%s?page=%d&api_key=%s" % (path, page, urllib.parse.quote(key)), "application/json")
    return json.loads(text or "{}")


def tmdb_title(m, show):
    """A movie or TV show of TMDB's answers (a show has a name and a first air date instead)."""
    date = m.get("first_air_date" if show else "release_date") or ""
    out = {"tmdb": m.get("id"), "title": m.get("name" if show else "title"), "year": int(date[:4]) if date[:4].isdigit() else None}
    if show:
        out["kind"] = "show"
    return out


def tmdb_list(path, key):
    """One of TMDB's charts (5 pages, 100 titles): movies, or TV shows for a /tv/ address."""
    show = path.startswith("/tv/")
    return [tmdb_title(m, show) for page in range(1, 6) for m in tmdb_get(path, page, key).get("results") or []]


def tmdb_user_list(list_id, key):
    """A public TMDB list, movies and TV shows mixed, in its order (people are left out)."""
    out = []
    for page in range(1, LETTERBOXD_PAGES + 1):
        data = tmdb_get("/list/%s" % list_id, page, key)
        for m in data.get("items") or data.get("results") or []:
            if m.get("media_type") in ("movie", "tv"):
                out.append(tmdb_title(m, m["media_type"] == "tv"))
        if page >= (data.get("total_pages") or 1):
            break
    return out


LETTERBOXD_LIST = r"^https://(www\.)?letterboxd\.com/[^/]+/(list/[^/]+|watchlist)/?"
TMDB_LIST = r"^https://(www\.)?themoviedb\.org/list/(\d+)"


def unshorten(url):
    """Where a boxd.it short link leads (Letterboxd's share links), or None."""
    if not re.match(r"^https?://boxd\.it/[A-Za-z0-9]+/?$", url):
        return None
    req = urllib.request.Request(url, headers={"User-Agent": UA}, method="HEAD")
    with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
        return r.geturl()


def films_of(source, settings, cache, budget):
    source = str(source or "").strip()
    kind, arg = PRESETS.get(source, (None, None))
    if kind is None:
        source = unshorten(source) or source
    if kind is None and re.match(LETTERBOXD_LIST, source):
        kind, arg = "letterboxd", source
    tmdb = re.match(TMDB_LIST, source) if kind is None else None
    if tmdb:
        kind, arg = "tmdb-list", tmdb.group(2)
    if kind == "letterboxd":
        return letterboxd_films(arg, cache, budget)
    if kind == "wikidata":
        return wikidata_award(arg, cache)
    if kind in ("tmdb", "tmdb-list"):
        key = str(settings.get("tmdb_api_key") or "").strip()
        if not key:
            raise ValueError("needs a TMDB key (Settings → Movie and show details)")
        return tmdb_list(arg, key) if kind == "tmdb" else tmdb_user_list(arg, key)
    raise ValueError("unknown source")


# ---------------------------------------------------------------- matching

def named(title):
    """A title of the library as the panel names it: "Heat (1995)"."""
    return "%s (%s)" % (title.get("title") or "?", title["year"]) if title.get("year") else str(title.get("title") or "?")


def library_index(listing, settings):
    """The movies and TV shows of the chosen libraries, findable by TMDB id, IMDb id and title with
    year. TMDB ids and titles are kept per kind ("movie" or "show"): TMDB numbers the two apart.
    The fourth part has every movie, show and episode by its id ({"type", "label"}): what a title of a
    list can be given as by hand (see choices)."""
    wanted = {norm(x) for x in (settings.get("libraries") or []) if str(x).strip()}
    sections = {s.get("id"): s for s in listing.get("sections") or []}
    ok = {sid: s.get("kind") for sid, s in sections.items() if s.get("kind") in ("movie", "show") and (not wanted or norm(s.get("name")) in wanted)}
    by_tmdb, by_imdb, by_name, known = {}, {}, {}, {}
    seen = set()
    for it in listing.get("items") or []:
        if it.get("version_of") or it.get("section_id") not in ok:
            continue
        # The listing has the episodes, each naming its show: a show goes in once, as itself.
        if it.get("type") == "movie" and ok[it["section_id"]] == "movie":
            kind, title = "movie", it
            known[it["id"]] = {"type": "movie", "label": named(it)}
        elif it.get("type") == "episode" and ok[it["section_id"]] == "show" and isinstance(it.get("show"), dict) and it["show"].get("id"):
            kind, title = "show", it["show"]
            se = "S%02dE%02d" % (it["season"], it["episode"]) if isinstance(it.get("season"), int) and isinstance(it.get("episode"), int) else ""
            known[it["id"]] = {"type": "episode", "label": " – ".join(x for x in (str(title.get("title") or "?"), se, str(it.get("title") or "")) if x)}
            known.setdefault(title["id"], {"type": "show", "label": named(title)})
        else:
            continue
        if title["id"] in seen:
            continue
        seen.add(title["id"])
        ids = title.get("ids") or {}
        if str(ids.get("tmdb") or "").isdigit():
            by_tmdb.setdefault((kind, int(ids["tmdb"])), []).append(title["id"])
        if ids.get("imdb"):
            by_imdb.setdefault(str(ids["imdb"]), []).append(title["id"])
        by_name.setdefault((kind, norm(title.get("title")), title.get("year")), []).append(title["id"])
    # Searched by its words: normalised once here, not for every search.
    for k in known.values():
        k["n"] = " " + norm(k["label"])
    return by_tmdb, by_imdb, by_name, known


def index_of(server, settings, fresh=False):
    """library_index of the library, kept in index.json for a few minutes, so a search, a pick and
    the matching after it read the library once instead of each time. `fresh` reads it anew."""
    libs = sorted(norm(x) for x in settings.get("libraries") or [] if str(x).strip())
    if not fresh:
        c = read_json(INDEX, None)
        if isinstance(c, dict) and c.get("libraries") == libs and 0 <= time.time() - c.get("at", 0) < INDEX_FRESH:
            try:
                def keyed(pairs):
                    return {tuple(json.loads(k)) if k.startswith("[") else k: v for k, v in pairs.items()}
                return keyed(c["tmdb"]), c["imdb"], keyed(c["name"]), {int(k): v for k, v in c["known"].items()}
            except (KeyError, TypeError, ValueError, AttributeError):
                pass
    index = library_index(fetch_library(server), settings)
    by_tmdb, by_imdb, by_name, known = index
    with contextlib.suppress(OSError, TypeError, ValueError):
        write_json(INDEX, {"at": time.time(), "libraries": libs, "tmdb": {json.dumps(list(k)): v for k, v in by_tmdb.items()},
                           "imdb": by_imdb, "name": {json.dumps(list(k)): v for k, v in by_name.items()}, "known": known})
    return index


def index_age():
    """How long ago index.json was made (s), or None."""
    c = read_json(INDEX, None)
    return time.time() - c.get("at", 0) if isinstance(c, dict) else None


def titles_of(film, index):
    """The library ids of one title of a list (it may be there as several titles: in two libraries …)."""
    by_tmdb, by_imdb, by_name = index[:3]
    kind = film.get("kind") or "movie"
    return by_tmdb.get((kind, film.get("tmdb"))) or by_imdb.get(film.get("imdb")) or by_name.get((kind, norm(film.get("title")), film.get("year"))) or []


def match(films, index):
    """The library ids of the films."""
    out = []
    for f in films:
        for i in titles_of(f, index):
            if i not in out:
                out.append(i)
    return out


# ---------------------------------------------------------------- titles given by hand
# A title of a list you have under another name (the finale of a show, shown in cinemas as a film, that you
# have as its episode …) is given its title of the library by hand; one you do not want is hidden. These
# choices hold for every list, by the title's ids: {key: {"title", "ids": [library id]} or {"title", "hidden": true}}.

def keys_of(film):
    """The keys a title of a list is known by, the surest first (a Letterboxd film gets its TMDB id
    only once it was looked up, so its page's name counts too)."""
    kind = film.get("kind") or "movie"
    out = []
    if film.get("tmdb"):
        out.append("tmdb:%s:%s" % (kind, film["tmdb"]))
    if film.get("imdb"):
        out.append("imdb:%s" % film["imdb"])
    if film.get("slug"):
        out.append("letterboxd:%s" % film["slug"])
    if film.get("title"):
        out.append("title:%s:%s:%s" % (kind, norm(film["title"]), film.get("year") or ""))
    return out


def choice_of(film, choices):
    return next((choices[k] for k in keys_of(film) if isinstance(choices.get(k), dict)), None)


def compact(film):
    """What is kept of a title of a list in state.json, to match it again without asking the list."""
    return {k: film[k] for k in ("tmdb", "imdb", "slug", "title", "year", "kind") if film.get(k)}


def report_of(name, source, films, index, choices):
    """One list's part of state.json: its collection's ids, its playlist, and what you do not have."""
    known = index[3]
    ids, playlist, missing, chosen, hidden = [], [], [], [], 0
    for f in films:
        got = titles_of(f, index)
        c = None if got else choice_of(f, choices)
        if c and c.get("ids"):
            got = [i for i in c["ids"] if i in known]
        if got:
            # An episode plays in the playlist, but a collection holds movies and shows.
            for i in got:
                if i not in ids and known.get(i, {}).get("type") != "episode":
                    ids.append(i)
            # The playlist takes one title of each film, so a film in two libraries plays once.
            if got[0] not in playlist:
                playlist.append(got[0])
        elif c and c.get("hidden"):
            hidden += 1
        else:
            missing.append(f)
        if c and (got or c.get("hidden")):
            chosen.append(dict(described(f), key=keys_of(f)[0], **({"label": known[got[0]]["label"]} if got else {"hidden": True})))
    # Films of the list you have, not titles: a film there twice counts once.
    return {"name": name, "source": source, "found": len(films) - len(missing) - hidden, "total": len(films) - hidden,
            "missing": [dict(described(f), key=(keys_of(f) or [""])[0], **wish_of(f)) for f in missing[:MISSING_KEPT]], "chosen": chosen,
            "ids": ids, "playlist": playlist, "films": [compact(f) for f in films]}


def wish_of(film):
    """How the wish list plugin knows a title of a list, to wish for it: its "wish" action's args
    (a movie by its TMDB id, a show as "tmdb:<id>", as in the calendar). Nothing without a TMDB id."""
    if not str(film.get("tmdb") or "").isdigit():
        return {}
    show = film.get("kind") == "show"
    return {"wish": {"kind": "show" if show else "movie", "id": "tmdb:%s" % film["tmdb"] if show else int(film["tmdb"])}}


def described(film):
    """A title of a list you do not have, as the panel shows it: its title, year and a page about it."""
    if film.get("slug"):
        link = "https://letterboxd.com/film/%s/" % urllib.parse.quote(film["slug"])
    elif film.get("imdb"):
        link = "https://www.imdb.com/title/%s/" % urllib.parse.quote(str(film["imdb"]))
    elif film.get("tmdb"):
        link = "https://www.themoviedb.org/%s/%s" % ("tv" if film.get("kind") == "show" else "movie", film["tmdb"])
    else:
        link = None
    return {"title": film.get("title") or film.get("imdb") or "?", "year": film.get("year"), "link": link}


def lists_of(settings):
    out = []
    for e in settings.get("lists") or []:
        if isinstance(e, dict) and str(e.get("name") or "").strip() and str(e.get("source") or "").strip():
            out.append((str(e["name"]).strip(), str(e["source"]).strip()))
    return out


def run(server, settings, progress=None):
    """Looks every list up and gives the server's answer {"collections": {name: [ids]}} and the state.
    `progress(i, n, name)` is told before each list."""
    index = index_of(server, settings, fresh=True)
    cache = read_json(CACHE, {})
    budget = [NEW_LOOKUPS]
    old = read_json(STATE, {})
    collections, report = {}, []
    lists = lists_of(settings)
    for i, (name, source) in enumerate(lists, 1):
        if progress:
            progress(i, len(lists), name)
        try:
            films = films_of(source, settings, cache, budget)
            r = report_of(name, source, films, index, read_json(CHOICES, {}))
            collections[name] = r["ids"]
            report.append(r)
        except Exception as e:  # noqa: BLE001 — shown in the panel, the other lists go on
            # Not reachable: the collection is left as it is.
            report.append({"name": name, "source": source, "error": str(e)})
    # Lists taken out of the settings: their collections are emptied once.
    for name in old.get("managed") or []:
        if name not in collections and not any(r["name"] == name for r in report):
            collections[name] = []
    write_json(CACHE, cache)
    managed = sorted({r["name"] for r in report})
    write_json(STATE, {"at": int(time.time()), "managed": managed, "lists": report})
    return {"collections": collections}, report


def rematch(server, settings, index=None):
    """After a title was given by hand or hidden: the lists of the last run matched again (with the
    library as it is now, not asking the lists), and their collections for the server. None while
    another run is busy (that one, or the next, takes the choice in)."""
    if running():
        return None
    try:
        os.mkdir(LOCK)
    except FileExistsError:
        return None
    try:
        state = read_json(STATE, {})
        index = index or index_of(server, settings)
        choices = read_json(CHOICES, {})
        # A finished run not yet handed over: its collections (a list taken out is emptied) go along.
        p = take_pending() or {}
        collections = dict(p.get("collections") or {})
        lists = []
        for r in state.get("lists") or []:
            if isinstance(r.get("films"), list) and not r.get("error"):
                r = report_of(r["name"], r.get("source"), r["films"], index, choices)
                collections[r["name"]] = r["ids"]
            lists.append(r)
        state["lists"] = lists
        write_json(STATE, state)
        return collections
    finally:
        with contextlib.suppress(OSError):
            os.rmdir(LOCK)


# ---------------------------------------------------------------- an update in the background

def running():
    """The progress of an update started by a click, while it runs ({"at", "i", "n", "name"}), else None."""
    p = read_json(PROGRESS, None)
    if isinstance(p, dict) and time.time() - p.get("at", 0) < STALE:
        return p
    return None


def start_update(settings, server):
    """Starts `main.py --update` as a process of its own, which outlives this call."""
    write_json(PROGRESS, {"at": int(time.time()), "i": 0, "n": len(lists_of(settings)), "name": ""})
    kw = {"creationflags": 0x00000008 | 0x00000200} if os.name == "nt" else {"start_new_session": True}  # detached
    try:
        p = subprocess.Popen([sys.executable, os.path.abspath(__file__), "--update"], cwd=HERE, stdin=subprocess.PIPE,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, **kw)
        # The settings and the server's addresses (with the key to the library) go in on stdin, not on disk.
        p.stdin.write(json.dumps({"settings": settings, "server": server}).encode("utf-8"))
        p.stdin.close()
    except OSError:
        with contextlib.suppress(OSError):
            os.remove(PROGRESS)
        raise


def update_in_background(settings, server):
    """The run started by start_update: its result goes to pending.json."""
    def progress(i, n, name):
        write_json(PROGRESS, {"at": int(time.time()), "i": i, "n": n, "name": name})
        with contextlib.suppress(OSError):
            os.utime(LOCK)     # a long run is not taken for a stale one
    try:
        with locked():
            out, report = run(server, settings, progress)
        write_json(PENDING, {"collections": out["collections"], "updated": len([r for r in report if not r.get("error")])})
    except Exception as e:  # noqa: BLE001 — shown to the admin when the panel asks
        write_json(PENDING, {"error": str(e) if not isinstance(e, LookupError) else "LookupError"})
    finally:
        with contextlib.suppress(OSError):
            os.remove(PROGRESS)


def take_pending():
    """The finished update's result, taken out of pending.json (it is handed to the server once)."""
    p = read_json(PENDING, None)
    if p is not None:
        with contextlib.suppress(OSError):
            os.remove(PENDING)
    return p if isinstance(p, dict) else None


# ---------------------------------------------------------------- files

def read_json(path, default):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return default


def write_json(path, value):
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(value, f)
    os.replace(tmp, path)


@contextlib.contextmanager
def locked():
    """One run at a time (the daily one and a click must not overlap)."""
    for _ in range(600):
        try:
            os.mkdir(LOCK)
            break
        except FileExistsError:
            try:
                if time.time() - os.path.getmtime(LOCK) > 1200:
                    os.rmdir(LOCK)
                    continue
            except OSError:
                pass
            time.sleep(1)
    try:
        yield
    finally:
        with contextlib.suppress(OSError):
            os.rmdir(LOCK)


# ---------------------------------------------------------------- the panel

def when(ts, lang):
    return time.strftime("%d.%m.%Y, %H:%M" if (lang or "").startswith("de") else "%Y-%m-%d %H:%M", time.localtime(ts))


def panel(lang, settings, message=None):
    state = read_json(STATE, {})
    lists = lists_of(settings)
    buttons = [{"label": tr(lang, "Update now"), "action": "update", "primary": True}] if lists else []
    if not lists:
        return {"title": tr(lang, "Smart collections"), "text": tr(lang, "No lists set up. Add some under Plugins → Smart collections → settings."), "buttons": []}
    done = {r["name"]: r for r in state.get("lists") or []}
    items = []
    for name, source in lists:
        r = done.get(name)
        if r is None:
            status = tr(lang, "Not updated yet.")
        elif r.get("error"):
            status = tr(lang, "error") + ": " + tr(lang, r["error"])
        else:
            status = tr(lang, "{n} of {m} in your libraries", n=r["found"], m=r["total"])
        item = {"title": name, "subtitle": source, "status": status, "status_kind": "default" if r and not r.get("error") else None}
        if r and not r.get("error"):
            item["buttons"] = ([{"label": tr(lang, "Show missing"), "action": "missing", "args": {"name": name}}] if r.get("missing") or r.get("chosen") else []) + \
                ([{"label": tr(lang, "Save as playlist"), "action": "playlist", "args": {"name": name}, "working": tr(lang, "Saving …")}] if r.get("ids") else [])
        items.append(item)
    text = tr(lang, "Updated {when}.", when=when(state["at"], lang)) if state.get("at") else tr(lang, "Not updated yet.")
    if message:
        text = message + " " + text
    if running():
        text = tr(lang, "An update is running.") + " " + text
    return {"title": tr(lang, "Smart collections"), "text": text, "items": items, "buttons": buttons}


def missing_panel(lang, name):
    """The films of one list that are not in your libraries, each linked to its page."""
    r = next((r for r in read_json(STATE, {}).get("lists") or [] if r.get("name") == name), None)
    films = (r or {}).get("missing") or []
    left = (r or {}).get("total", 0) - (r or {}).get("found", 0)
    text = tr(lang, "{n} titles of this list are not in your libraries.", n=left) if left else tr(lang, "Nothing is missing.")
    if left > len(films):
        text += " " + tr(lang, "The first {n} are shown.", n=len(films))
    def entry(f):
        return {"title": named(f), **({"href": f["link"]} if f.get("link") else {})}

    def about(f):
        return {"name": name, "key": f.get("key"), "title": named(f)}
    # Each with a button to give it your title of it (or to hide it); a state from before has no keys.
    # The wish list plugin's "wish" (shown when that plugin is on), for one with a TMDB id.
    def wish(f):
        return [{"label": tr(lang, "Wish for it"), "plugin": "wishlist", "action": "wish", "args": f["wish"]}] if isinstance(f.get("wish"), dict) else []
    items = [dict(entry(f), **({"buttons": [{"label": tr(lang, "I have it …"), "action": "pick", "args": about(f)},
                                            {"label": tr(lang, "Hide"), "action": "hide", "args": about(f)}] + wish(f)} if f.get("key") else {}))
             for f in films]
    # Those given by hand, last: what they are, and a way back.
    items += [dict(entry(f), status=tr(lang, "hidden") if f.get("hidden") else tr(lang, "is {label}", label=f.get("label")), status_kind="default",
                   buttons=[{"label": tr(lang, "Undo"), "action": "forget", "args": about(f)}])
              for f in (r or {}).get("chosen") or []]
    return {"title": tr(lang, "{name}: missing", name=name), "text": text, "items": items,
            "buttons": [{"label": tr(lang, "Back"), "action": "panel"}]}


def pick_panel(lang, args, query, known):
    """Which title of the library a title of a list is: a search in the libraries, episodes too."""
    found = search(query, known) if query else []
    # (No link to the title's page: a tap beside the button would leave the search.)
    items = [{"title": known[i]["label"], "subtitle": tr(lang, {"movie": "movie", "show": "TV show"}.get(known[i]["type"], "episode")),
              "buttons": [{"label": tr(lang, "Assign"), "action": "assign", "args": dict(args, id=i)}]}
             for i in found[:SEARCH_SHOWN]]
    text = tr(lang, "Search your libraries, episodes too, and pick it. It then counts as this title in every list and plays in its place in the list's playlist (an episode goes in the playlist only, not in the collection).")
    if query and not found:
        text += " " + tr(lang, "Nothing found.")
    elif len(found) > SEARCH_SHOWN:
        text += " " + tr(lang, "The first {n} are shown.", n=SEARCH_SHOWN)
    return {"title": tr(lang, "Which of your titles is “{title}”?", title=args.get("title")), "text": text,
            "input": {"placeholder": tr(lang, "Title, or show and episode (e.g. Stranger Things S05E08)"), "action": "find",
                      "label": tr(lang, "Search"), "value": query, "args": args},
            "items": items, "buttons": [{"label": tr(lang, "Back"), "action": "missing", "args": {"name": args.get("name")}}]}


def search(query, known):
    """The library's titles with every word of the query in their names: movies and shows first, then episodes."""
    words = norm(query).split() or [""]
    hits = [i for i, k in known.items() if all(w in (k.get("n") or " " + norm(k["label"])) for w in words)]
    return sorted(hits, key=lambda i: (known[i]["type"] == "episode", known[i]["label"].lower()))


def choose(lang, settings, server, action, args):
    """A title given by hand ("assign"), hidden ("hide") or back to missing ("forget"); the lists
    are matched again at once. Gives the answer, with the collections for the server."""
    key, title = str(args.get("key") or ""), str(args.get("title") or "?")
    if not key:
        return {"error": "no key"}
    choices = read_json(CHOICES, {})
    # The library is read once (or taken from a search a moment ago) for the choice and the matching after it.
    index = index_of(server, settings)
    if action == "assign":
        i = args.get("id")
        if i not in index[3]:
            index = index_of(server, settings, fresh=True)   # added since the search
        known = index[3]
        if i not in known:
            return {"error": tr(lang, "This title is no longer in your libraries.")}
        choices[key] = {"title": title, "ids": [i]}
        said = tr(lang, "“{title}” is {label} now.", title=title, label=known[i]["label"])
    elif action == "hide":
        choices[key] = {"title": title, "hidden": True}
        said = tr(lang, "“{title}” is hidden now.", title=title)
    else:
        choices.pop(key, None)
        said = tr(lang, "“{title}” counts as missing again.", title=title)
    write_json(CHOICES, choices)
    collections = rematch(server, settings, index)
    if collections is None:
        said += " " + tr(lang, "An update is running: this counts from the next one on.")
    out = {"message": said, "panel": missing_panel(lang, str(args.get("name") or ""))}
    if collections is not None:
        out["collections"] = collections
    return out


def finished(lang):
    """A finished update's result: (its collections or None, what to tell the admin, whether that is an error)."""
    p = take_pending()
    if p is None:
        return None
    if "collections" in p:
        return p["collections"], tr(lang, "Updated: {n} collections.", n=p.get("updated", 0)), False
    if p.get("error") == "LookupError":
        return None, tr(lang, "This plugin needs a server that lets plugins read the library."), True
    return None, tr(lang, "The update stopped: {e}", e=p.get("error")), True


def playlist(lang, settings, name, done):
    """The titles of the list you have, in the list's order, as a playlist of whoever clicked
    (filled anew when saved again; it does not follow the list by itself). Its name has a prefix,
    so it never fills a playlist of yours that happens to have the list's name. `done` is a just
    finished update's result (see finished()), told along with the answer."""
    r = next((r for r in read_json(STATE, {}).get("lists") or [] if r.get("name") == name), None)
    said, failed = (done[1], done[2]) if done else (None, False)
    shown = panel(lang, settings, None if failed else said)
    if r is None:
        error = tr(lang, "Update the collections first.")
    elif r.get("error"):
        error = tr(lang, "This list could not be read at the last update.")
    elif not (r.get("playlist") or r.get("ids")):
        error = tr(lang, "None of this list's titles are in your libraries.")
    else:
        # A state from before the "playlist" field has only the ids.
        out = {"save_playlist": {"title": tr(lang, "Smart collection: {name}", name=name),
                                 "summary": tr(lang, "From the smart collections"), "ids": r.get("playlist") or r["ids"]},
               "panel": shown}
        if said:
            out["message"] = said
        return out
    return {"error": error + (" " + said if said else ""), "panel": shown}


def answer_call(data, settings, server):
    body = data.get("body") if isinstance(data.get("body"), dict) else {}
    lang = body.get("lang") or "en"
    if not data.get("admin"):
        return {"error": tr(lang, "Only admins can see the smart collections.")}
    action = data.get("action")
    if action not in ("panel", "update", "progress", "missing", "playlist", "pick", "find", "assign", "hide", "forget"):
        return {"error": "unknown action %s" % action}
    args = body.get("args") if isinstance(body.get("args"), dict) else {}
    if action == "missing":
        return {"panel": missing_panel(lang, str(args.get("name") or ""))}
    if action in ("pick", "find"):
        # The search starts with the list's title (without its year).
        query = str(body.get("query") or "").strip() if action == "find" else re.sub(r" \(\d{4}\)$", "", str(args.get("title") or ""))
        try:
            known = index_of(server, settings)[3]
            # Nothing found in a library read a while ago: it may have the title since.
            if query and not search(query, known) and (index_age() or 0) > 60:
                known = index_of(server, settings, fresh=True)[3]
        except LookupError:
            return {"error": tr(lang, "This plugin needs a server that lets plugins read the library.")}
        except (OSError, ValueError) as e:
            return {"error": tr(lang, "The library could not be read: {e}", e=e)}
        return {"panel": pick_panel(lang, {k: args.get(k) for k in ("name", "key", "title")}, query, known)}
    if action in ("assign", "hide", "forget"):
        try:
            return choose(lang, settings, server, action, args)
        except LookupError:
            return {"error": tr(lang, "This plugin needs a server that lets plugins read the library.")}
        except (OSError, ValueError) as e:
            return {"error": tr(lang, "The library could not be read: {e}", e=e)}
    done = finished(lang)
    if action == "playlist":
        out = playlist(lang, settings, str(args.get("name") or ""), done)
        if done and done[0] is not None:
            out["collections"] = done[0]
        return out
    if done:
        # The collections go to the server with whichever call comes first after the run.
        collections, said, failed = done
        if action == "panel":
            out = panel(lang, settings, said)
        else:
            out = {"error" if failed else "message": said, "panel": panel(lang, settings, None if failed else said)}
        if collections is not None:
            out["collections"] = collections
        return out
    if action == "panel":
        return panel(lang, settings)
    p = running()
    if p is None and action == "update":
        try:
            start_update(settings, server)
        except OSError as e:
            return {"error": tr(lang, "The update could not be started: {e}", e=e)}
        p = running()
    if p is None:
        return {"panel": panel(lang, settings)}
    wait = tr(lang, "Updating: list {i} of {n} ({name}) …", i=p["i"], n=p["n"], name=p["name"]) if p.get("i") else tr(lang, "Updating the collections …")
    return {"wait": wait, "poll": {"action": "progress", "seconds": 5}}


def with_server_tmdb(settings, server):
    """Without a TMDB key of its own the plugin uses the server's (Settings → Movie and show details)."""
    if str(settings.get("tmdb_api_key") or "").strip() or not str(server.get("tmdb_api_key") or "").strip():
        return settings
    return dict(settings, tmdb_api_key=str(server.get("tmdb_api_key")).strip())


def main():
    # The server sends UTF-8, whatever the console code page is (Windows).
    msg = json.loads(getattr(sys.stdin, "buffer", sys.stdin).read())
    server = msg.get("server") or {}
    settings = with_server_tmdb(msg.get("settings") or {}, server)
    if sys.argv[1:] == ["--update"]:
        update_in_background(settings, server)
        return
    event = msg.get("event", "")
    data = msg.get("data") or {}
    if event == "api.call":
        print(json.dumps(answer_call(data, settings, server)))
        return
    if event != "schedule.daily":
        print(json.dumps({"skipped": event}))
        return
    with locked():
        out, report = run(server, settings)
        take_pending()   # an earlier click's result is older than this one
    out["lists"] = [{k: r.get(k) for k in ("name", "found", "total", "error") if k in r} for r in report]
    print(json.dumps(out))


if __name__ == "__main__":
    main()
