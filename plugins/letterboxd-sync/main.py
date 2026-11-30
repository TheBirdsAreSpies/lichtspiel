"""Letterboxd sync plugin.

Each person signs in with their Letterboxd account in their panel. Then:

- a movie they finish here goes into their Letterboxd diary with today's date (a rewatch when
  Letterboxd already has it as watched), with their rating when there is one;
- a rating given here is set on Letterboxd; given within a few days after the diary entry, it goes
  into that entry;
- a movie marked as watched by hand is marked as watched there (no diary entry);
- "Send all ratings" sends every rating they gave here once.

Letterboxd has no open API, so the plugin signs in like the website does and uses the site's own
requests (`/api/v0/…` with the session's cookies and CSRF token). The sign-in needs `cloudscraper`
(Cloudflare turns away a plain Python client); the Docker image has it in /opt/lichtspiel/python.
Cloudflare still holds requests back now and then: what could not be sent stays in a queue and is
tried again on the next event, once a day and with "Send now", waiting longer after each refusal.

Kept in the plugin's folder: state.json (each person's sign-in — user name, password, cookies —,
their queue and what was sent) and films.json (TMDB/IMDb id → the Letterboxd film, for everyone).
"""
import contextlib
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
STATE = os.path.join(HERE, "state.json")
FILMS = os.path.join(HERE, "films.json")
LOCK = os.path.join(HERE, ".state.lock")
SENDING = os.path.join(HERE, ".sending.lock")
PYLIB = os.environ.get("LICHTSPIEL_PYTHON_LIBS") or "/opt/lichtspiel/python"

BASE = "https://letterboxd.com"
API = BASE + "/api/v0"
TIMEOUT = 30
PAUSE = 1.0              # between two requests to Letterboxd
WORK_SECONDS = 60        # sending in one run (the plugin may run 150 s)
RELOG_DAYS = 3           # a rating this soon after the diary entry goes into the entry
KEEP_LOGGED_DAYS = 30
MAX_TRIES = 5
BACKOFF = 30 * 60        # after Cloudflare said no: 30 min, doubled each time …
BACKOFF_MAX = 12 * 3600  # … up to 12 hours

WORDS = {
    "Letterboxd sync": "Letterboxd-Sync",
    "Sign in with your Letterboxd account: a movie you finish here goes into your Letterboxd diary with the date and your rating, a rating you give here is set on Letterboxd, and a movie you mark as watched is marked there too.":
        "Melde dich mit deinem Letterboxd-Konto an: Ein Film, den du hier fertig schaust, kommt mit Datum und deiner Bewertung in dein Letterboxd-Tagebuch, eine Bewertung hier wird auf Letterboxd gesetzt, und ein Film, den du als gesehen markierst, wird dort auch markiert.",
    "Your Letterboxd user name or email address": "Dein Letterboxd-Benutzername oder deine E-Mail-Adresse",
    "Next": "Weiter",
    "Your Letterboxd password": "Dein Letterboxd-Passwort",
    "The password of {user} on Letterboxd. It is kept on this server, so the plugin can sign in again by itself.":
        "Das Passwort von {user} auf Letterboxd. Es wird auf diesem Server gespeichert, damit sich das Plugin selbst wieder anmelden kann.",
    "Sign in": "Anmelden",
    "Back": "Zurück",
    "With a two-step code": "Mit Bestätigungscode",
    "The code from your authenticator app": "Der Code aus deiner Authenticator-App",
    "Letterboxd asks for the code of your two-step sign-in.": "Letterboxd fragt nach dem Code deiner Zwei-Faktor-Anmeldung.",
    "Signed in as {name}.": "Angemeldet als {name}.",
    "Connected as {name}.": "Verbunden als {name}.",
    "Signed out on Letterboxd: sign in again.": "Bei Letterboxd abgemeldet: Melde dich noch einmal an.",
    "Diary entries": "Tagebucheinträge",
    "A movie you finish goes into your diary.": "Ein Film, den du fertig schaust, kommt in dein Tagebuch.",
    "Marked as watched by hand": "Von Hand als gesehen markiert",
    "Is marked as watched on Letterboxd too (no diary entry).": "Wird auch auf Letterboxd als gesehen markiert (ohne Tagebucheintrag).",
    "on": "an",
    "off": "aus",
    "Switch on": "Einschalten",
    "Switch off": "Ausschalten",
    "Waiting to be sent": "Wartet auf das Senden",
    "{n} changes": "{n} Änderungen",
    "Letterboxd held the requests back; trying again from {when}.": "Letterboxd hat die Anfragen zurückgehalten; neuer Versuch ab {when}.",
    "Last sent": "Zuletzt gesendet",
    "Send now": "Jetzt senden",
    "Send all ratings": "Alle Bewertungen senden",
    "Send every movie rating you gave here to Letterboxd? Ratings that differ there are replaced. It goes slowly, a few movies at a time.":
        "Alle Filmbewertungen, die du hier vergeben hast, an Letterboxd senden? Abweichende Bewertungen dort werden ersetzt. Das geht langsam, ein paar Filme nach dem anderen.",
    "Disconnect": "Trennen",
    "Disconnect from Letterboxd? The plugin forgets your password and what is still waiting.": "Von Letterboxd trennen? Das Plugin vergisst dein Passwort und was noch wartet.",
    "Disconnected.": "Getrennt.",
    "Sending: {n} left …": "Sende: noch {n} …",
    "Letterboxd holds the requests back for now; the rest goes later by itself.": "Letterboxd hält die Anfragen gerade zurück; der Rest geht später von selbst.",
    "Everything is sent.": "Alles gesendet.",
    "{n} ratings are waiting to be sent.": "{n} Bewertungen warten auf das Senden.",
    "All your ratings are on Letterboxd already.": "Alle deine Bewertungen sind schon auf Letterboxd.",
    "This plugin needs a server that lets plugins read the library.": "Dieses Plugin braucht einen Server, der Plugins die Mediathek lesen lässt.",
    "The library could not be read: {e}": "Die Mediathek konnte nicht gelesen werden: {e}",
    "Letterboxd could not be reached: {e}": "Letterboxd ist nicht erreichbar: {e}",
    "Letterboxd is holding sign-ins back right now (Cloudflare). Try again in a while.": "Letterboxd hält Anmeldungen gerade zurück (Cloudflare). Versuch es in einer Weile noch einmal.",
    "The sign-in did not work: {e}": "Die Anmeldung hat nicht geklappt: {e}",
    "The server lacks cloudscraper, which signing in to Letterboxd needs.": "Dem Server fehlt cloudscraper, das für die Anmeldung bei Letterboxd nötig ist.",
    "diary": "Tagebuch",
    "rating": "Bewertung",
    "watched": "gesehen",
    "not on Letterboxd": "nicht auf Letterboxd",
    "failed": "fehlgeschlagen",
}


def tr(lang, text, **kw):
    if (lang or "").startswith("de"):
        text = WORDS.get(text, text)
    return text.format(**kw) if kw else text


def log(text):
    print(text, file=sys.stderr)


class Blocked(Exception):
    """Cloudflare (or Letterboxd) asked to come back later."""


class SignedOut(Exception):
    """Letterboxd does not take the session (any more)."""


class LbError(Exception):
    def __init__(self, text, code=0):
        super().__init__(text)
        self.code = code


class SignInFailed(Exception):
    pass


# ---------------------------------------------------------------- what it keeps

def lock_dir(path, wait, stale):
    end = time.time() + wait
    while True:
        try:
            os.mkdir(path)
            return True
        except FileExistsError:
            try:  # left behind by a run that was stopped
                if time.time() - os.path.getmtime(path) > stale:
                    os.rmdir(path)
                    continue
            except OSError:
                pass
            if time.time() >= end:
                return False
            time.sleep(0.05)


def unlock_dir(path):
    try:
        os.rmdir(path)
    except OSError:
        pass


@contextlib.contextmanager
def locked():
    if not lock_dir(LOCK, 20, 90):
        raise LbError("busy, try again in a moment")
    try:
        yield
    finally:
        unlock_dir(LOCK)


def read_json(path, default):
    try:
        with open(path, encoding="utf-8") as f:
            v = json.load(f)
        return v if isinstance(v, type(default)) else default
    except (OSError, ValueError):
        return default


def write_json(path, value):
    tmp = path + ".%d.tmp" % os.getpid()
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, indent=1)
    try:
        os.chmod(tmp, 0o600)  # it holds passwords
    except OSError:
        pass
    os.replace(tmp, path)


def load():
    return read_json(STATE, {})


def person(state, user):
    p = state.setdefault("people", {}).setdefault(user, {})
    p.setdefault("queue", [])
    p.setdefault("logged", {})
    p.setdefault("sent", {})
    p.setdefault("options", {})
    return p


def change(user, fn):
    """Changes one person's part under the lock; gives what `fn` gives."""
    with locked():
        state = load()
        out = fn(person(state, user))
        write_json(STATE, state)
        return out


def option(p, name):
    return p["options"].get(name, True)


# ---------------------------------------------------------------- Letterboxd over HTTP

def new_session(ua=None):
    """A cloudscraper session (it gets through Cloudflare where urllib does not)."""
    if os.path.isdir(PYLIB) and PYLIB not in sys.path:
        sys.path.append(PYLIB)
    try:
        import cloudscraper  # noqa: PLC0415
    except ImportError as e:
        raise LbError("no cloudscraper") from e
    s = cloudscraper.create_scraper(browser={"browser": "chrome", "platform": "windows", "mobile": False})
    if ua:
        s.headers["User-Agent"] = ua
    s.headers["Accept-Language"] = "en-US,en;q=0.9"
    return s


def challenged(r):
    if r.status_code == 429:
        return True
    return r.status_code in (403, 503) and "Just a moment" in (r.text or "")[:4000]


def cookies_of(s):
    return [{"name": c.name, "value": c.value, "domain": c.domain, "path": c.path, "expires": c.expires, "secure": bool(c.secure)}
            for c in s.cookies]


def restore(acc, make=None):
    s = (make or new_session)(acc.get("ua"))
    for c in acc.get("cookies") or []:
        s.cookies.set(c["name"], c["value"], domain=c.get("domain") or "letterboxd.com", path=c.get("path") or "/",
                      expires=c.get("expires"), secure=c.get("secure", True))
    return s


def csrf(s):
    return s.cookies.get("com.xk72.webparts.csrf") or ""


def sign_in(s, user, password, code=""):
    """Signs the session in; gives the Letterboxd user name. Raises Blocked or SignInFailed."""
    r = s.get(BASE + "/sign-in/", timeout=TIMEOUT)
    if challenged(r):
        raise Blocked("sign-in page")
    token = csrf(s)
    if not token:
        m = re.search(r'name="__csrf"\s+value="([^"]+)"', r.text or "")
        token = m.group(1) if m else ""
    time.sleep(PAUSE)
    r = s.post(BASE + "/user/login.do", timeout=TIMEOUT,
               data={"__csrf": token, "authenticationCode": code or "", "username": user, "password": password, "remember": "true"},
               headers={"Accept": "application/json, text/javascript, */*; q=0.01", "X-Requested-With": "XMLHttpRequest",
                        "Origin": BASE, "Referer": BASE + "/sign-in/"})
    if challenged(r):
        raise Blocked("sign-in")
    try:
        answer = r.json()
    except ValueError as e:
        raise SignInFailed("answered %d" % r.status_code) from e
    if answer.get("result") != "success":
        raise SignInFailed("; ".join(re.sub(r"<[^>]+>", "", str(m)) for m in answer.get("messages") or []) or "no reason given")
    if not s.cookies.get("letterboxd.user.CURRENT"):
        raise SignInFailed("the sign-in did not stick")
    return urllib.parse.unquote(s.cookies.get("letterboxd.signed.in.as") or "") or user


def call(s, method, path, body=None, form=None):
    """One request to Letterboxd as the signed-in person; gives the JSON answer ({} when empty)."""
    url = path if path.startswith("http") else (API + path if path.startswith("/") and not path.startswith("/s/") else BASE + path)
    headers = {"Accept": "application/json", "Referer": BASE + "/", "Origin": BASE, "X-Requested-With": "XMLHttpRequest"}
    kw = {}
    if body is not None:
        headers["Content-Type"] = "application/json; charset=UTF-8"
        headers["X-CSRF-TOKEN"] = csrf(s)
        kw["data"] = json.dumps(body)
    elif form is not None:
        kw["data"] = dict(form, __csrf=csrf(s))
    elif method != "GET":
        headers["X-CSRF-TOKEN"] = csrf(s)
    r = s.request(method, url, headers=headers, timeout=TIMEOUT, **kw)
    if challenged(r):
        raise Blocked("%s %s" % (method, path))
    if r.status_code == 401:
        raise SignedOut(path)
    if r.status_code >= 400:
        raise LbError("%s %s answered %d" % (method, path, r.status_code), r.status_code)
    try:
        return r.json() if (r.text or "").strip() else {}
    except ValueError:
        return {}


def find_film(s, item, films):
    """The Letterboxd film ({"lid", "uid", "slug"}) of a movie here, or None. Looked up once by its TMDB
    or IMDb id (Letterboxd's /tmdb/<id>/ leads to the film) and kept in `films`."""
    ids = item.get("ids") or {}
    keys = []
    if str(ids.get("tmdb") or "").isdigit():
        keys.append(("tmdb:%s" % ids["tmdb"], "/tmdb/%s/" % ids["tmdb"]))
    if re.fullmatch(r"tt\d+", str(ids.get("imdb") or "")):
        keys.append(("imdb:%s" % ids["imdb"], "/imdb/%s/" % ids["imdb"]))
    for key, path in keys:
        known = films.get(key)
        if known and known.get("lid"):
            return known
        if known and time.time() - known.get("missing", 0) < 7 * 86400:
            continue
        r = s.get(BASE + path, timeout=TIMEOUT)
        if challenged(r):
            raise Blocked(path)
        m = re.search(r"letterboxd\.com/film/([^/?#]+)/", r.url or "")
        if r.status_code == 404 or not m:
            films[key] = {"missing": int(time.time())}
            continue
        time.sleep(PAUSE)
        info = call(s, "GET", BASE + "/film/%s/json/" % m.group(1))
        if not info.get("lid") or not info.get("uid"):
            films[key] = {"missing": int(time.time())}
            continue
        films[key] = {"lid": info["lid"], "uid": info["uid"], "slug": m.group(1)}
        return films[key]
    return None


def stars(rating):
    """Lichtspiel's 0–10 → Letterboxd's ½–5 stars (None takes the rating away)."""
    if rating is None or rating <= 0:
        return None
    return min(5.0, max(0.5, round(float(rating)) / 2))


# ---------------------------------------------------------------- the queue

def movie_of(item):
    return {"id": item.get("id"), "title": item.get("title") or "?", "year": item.get("year"), "ids": item.get("ids") or {}}


def add(p, entry):
    """Puts a change in the queue; a rating finds its way into a waiting or recent diary entry."""
    q, iid = p["queue"], str(entry["item"]["id"])
    if entry["kind"] == "log":
        if any(e["kind"] == "log" and str(e["item"]["id"]) == iid and e.get("date") == entry["date"] for e in q):
            return
        known = p.get("ratings", {}).get(iid)
        if known:
            entry.setdefault("rating", known)
        # A rating waiting on its own goes into the entry instead.
        for e in [e for e in q if e["kind"] == "rate" and str(e["item"]["id"]) == iid]:
            entry["rating"] = e.get("rating")
            q.remove(e)
    elif entry["kind"] == "rate":
        p.setdefault("ratings", {})[iid] = entry.get("rating")
        waiting = [e for e in q if e["kind"] in ("log", "relog") and str(e["item"]["id"]) == iid]
        if waiting:
            waiting[-1]["rating"] = entry.get("rating")
            return
        logged = p["logged"].get(iid)
        if logged and time.time() - logged.get("at", 0) < RELOG_DAYS * 86400:
            entry = dict(entry, kind="relog")
        q[:] = [e for e in q if not (e["kind"] == "rate" and str(e["item"]["id"]) == iid)]
    elif entry["kind"] == "watch":
        if any(e["kind"] in ("watch", "log") and str(e["item"]["id"]) == iid for e in q):
            return
    entry.setdefault("added", int(time.time()))
    q.append(entry)


def what(entry, lang):
    item = entry["item"]
    name = item["title"] + (" (%s)" % item["year"] if item.get("year") else "")
    kind = {"log": "diary", "relog": "diary", "rate": "rating", "watch": "watched"}[entry["kind"]]
    return "%s · %s" % (name, tr(lang, kind))


def send_one(s, p, entry, films):
    """Sends one change; gives what Letterboxd now has for it to note in `p`."""
    film = find_film(s, entry["item"], films)
    iid = str(entry["item"]["id"])
    if not film:
        if entry.get("rating"):
            p["sent"][iid] = entry["rating"]  # "Send all ratings" does not ask again
        return "missing"
    if entry["kind"] == "watch":
        call(s, "POST", "/s/%s/watch/" % film["uid"], form={"watched": "true"})
        return "done"
    if entry["kind"] == "rate":
        call(s, "PATCH", "/me/rate/%s" % film["lid"], body={"rating": stars(entry.get("rating"))})
        p["sent"][iid] = entry.get("rating")
        return "done"
    if entry["kind"] == "relog":
        logged = p["logged"].get(iid)
        if logged:
            body = {"diaryDetails": {"diaryDate": logged["date"], "rewatch": logged.get("rewatch", False)}, "review": None,
                    "tags": [], "rating": stars(entry.get("rating")), "like": logged.get("like", False)}
            try:
                call(s, "PATCH", "/production-log-entry/%s" % logged["entry"], body=body)
                p["sent"][iid] = entry.get("rating")
                return "done"
            except LbError as e:  # deleted on Letterboxd, or not taken: the rating goes to the film then
                log("Letterboxd: diary entry %s: %s" % (logged["entry"], e))
                time.sleep(PAUSE)
        call(s, "PATCH", "/me/rate/%s" % film["lid"], body={"rating": stars(entry.get("rating"))})
        p["sent"][iid] = entry.get("rating")
        return "done"
    # A diary entry: a rewatch when Letterboxd has it as watched; its rating there when none is known here.
    me = call(s, "GET", "/production/%s/me" % film["lid"])
    time.sleep(PAUSE)
    rewatch = bool(me.get("watched"))
    rating = stars(entry.get("rating")) if entry.get("rating") else me.get("rating")
    body = {"productionId": film["lid"], "diaryDetails": {"diaryDate": entry["date"], "rewatch": rewatch}, "tags": [], "like": bool(me.get("liked"))}
    if rating:
        body["rating"] = rating
    answer = call(s, "POST", "/production-log-entries", body=body)
    made = (answer.get("logEntry") or {}).get("id")
    if made:
        p["logged"][iid] = {"entry": made, "lid": film["lid"], "date": entry["date"], "rewatch": rewatch,
                            "like": bool(me.get("liked")), "at": int(time.time())}
    if entry.get("rating"):
        p["sent"][iid] = entry.get("rating")
    return "done"


def session_for(user, make=None):
    """A signed-in session for this person (signing in again with the kept password when needed), or None."""
    acc = person(load(), user).get("account")
    if not acc:
        return None
    s = restore(acc, make)
    if not s.cookies.get("letterboxd.user.CURRENT"):
        s = relogin(user, acc, make)
    return s


def relogin(user, acc, make=None):
    s = (make or new_session)(None)
    try:
        name = sign_in(s, acc["user"], acc["password"])
    except SignInFailed as e:
        change(user, lambda p: p["account"].update(signed_out=str(e)) if p.get("account") else None)
        raise SignedOut(str(e)) from e
    keep = {"cookies": cookies_of(s), "ua": s.headers.get("User-Agent"), "name": name}
    change(user, lambda p: (p["account"].update(keep), p["account"].pop("signed_out", None)) if p.get("account") else None)
    return s


def send(user, lang="en", seconds=WORK_SECONDS, make=None):
    """Sends what waits for this person, for about `seconds`. Gives "done", "more", "blocked",
    "signed out", "busy" or "idle"."""
    p = person(load(), user)
    if not p.get("account") or p["account"].get("signed_out"):
        return "signed out" if p.get("account") else "idle"
    if not p["queue"]:
        return "done"
    if time.time() < p.get("blocked_until", 0):
        return "blocked"
    if not lock_dir(SENDING + "-" + re.sub(r"[^A-Za-z0-9]", "_", user), 0, 300):
        return "busy"
    try:
        return _send(user, lang, seconds, make)
    finally:
        unlock_dir(SENDING + "-" + re.sub(r"[^A-Za-z0-9]", "_", user))


def _send(user, lang, seconds, make):
    start = time.time()
    films = read_json(FILMS, {})
    try:
        s = session_for(user, make)
    except Blocked:
        return _blocked(user)
    except SignedOut:
        return "signed out"
    except Exception as e:  # noqa: BLE001 — no network, no cloudscraper …
        log("Letterboxd (%s): %s" % (user, e))
        return "blocked"
    if s is None:
        return "idle"
    again = True
    while time.time() - start < seconds:
        p = person(load(), user)
        if not p["queue"]:
            break
        entry = p["queue"][0]
        try:
            result = send_one(s, p, entry, films)
        except Blocked:
            write_json(FILMS, films)
            return _blocked(user)
        except SignedOut:
            if not again:
                return "signed out"
            again = False
            try:
                s = relogin(user, p["account"], make)
            except Blocked:
                return _blocked(user)
            except SignedOut:
                return "signed out"
            continue
        except OSError as e:  # no network: like a refusal, it waits and goes later
            log("Letterboxd (%s): %s" % (user, e))
            write_json(FILMS, films)
            return _blocked(user)
        except (LbError, ValueError) as e:
            result = "failed"
            log("Letterboxd (%s): %s: %s" % (user, what(entry, "en"), e))

        def note(q, entry=entry, result=result, sent=p["sent"], logged=p["logged"]):
            same = [e for e in q["queue"] if e.get("added") == entry.get("added") and e["kind"] == entry["kind"] and e["item"]["id"] == entry["item"]["id"]]
            q["sent"], q["logged"] = sent, logged
            if result == "failed" and same and same[0].get("tries", 0) + 1 < MAX_TRIES:
                same[0]["tries"] = same[0].get("tries", 0) + 1
                q["queue"].remove(same[0])
                q["queue"].append(same[0])  # the others first
            else:
                for e in same:
                    q["queue"].remove(e)
            q["last"] = {"what": what(entry, lang), "result": result, "at": int(time.time())}
            q["blocks"] = 0
            if q.get("account"):
                q["account"]["cookies"] = cookies_of(s)
        change(user, note)
        write_json(FILMS, films)
        time.sleep(PAUSE)
    return "more" if person(load(), user)["queue"] else "done"


def _blocked(user):
    def note(p):
        n = p.get("blocks", 0)
        p["blocked_until"] = int(time.time()) + min(BACKOFF_MAX, BACKOFF * 2 ** n)
        p["blocks"] = n + 1
    change(user, note)
    return "blocked"


def prune(p):
    old = time.time() - KEEP_LOGGED_DAYS * 86400
    p["logged"] = {k: v for k, v in p["logged"].items() if v.get("at", 0) > old}


# ---------------------------------------------------------------- events

def today():
    return time.strftime("%Y-%m-%d")


def on_watched(data, make=None):
    user, item = data.get("user") or "", data.get("item") or {}
    if item.get("type") != "movie" or not user:
        return {"skipped": "not a movie"}
    p = person(load(), user)
    if not p.get("account"):
        return {"skipped": "not connected"}
    manual = data.get("manual") is True
    if not option(p, "manual" if manual else "diary"):
        return {"skipped": "switched off"}
    entry = {"kind": "watch" if manual else "log", "item": movie_of(item), "date": today()}
    change(user, lambda q: (add(q, entry), prune(q)))
    return {"ok": True, "sent": send(user, make=make)}


def on_rated(data, make=None):
    user, item = data.get("user") or "", data.get("item") or {}
    if item.get("type") != "movie" or not user:
        return {"skipped": "not a movie"}
    if not person(load(), user).get("account"):
        return {"skipped": "not connected"}
    rating = data.get("rating")
    rating = float(rating) if isinstance(rating, (int, float)) and rating > 0 else None
    change(user, lambda q: add(q, {"kind": "rate", "item": movie_of(item), "rating": rating}))
    return {"ok": True, "sent": send(user, make=make)}


def send_everyone(make=None):
    out = {}
    for user, p in (load().get("people") or {}).items():
        if p.get("queue") and p.get("account"):
            out[user] = send(user, seconds=WORK_SECONDS // 2, make=make)
    return {"ok": True, "sent": out}


# ---------------------------------------------------------------- the panel

def when(ts, lang):
    return time.strftime("%d.%m.%Y %H:%M" if (lang or "").startswith("de") else "%Y-%m-%d %H:%M", time.localtime(ts))


def intro(lang):
    return tr(lang, "Sign in with your Letterboxd account: a movie you finish here goes into your Letterboxd diary with the date and your rating, a rating you give here is set on Letterboxd, and a movie you mark as watched is marked there too.")


def panel(lang, user):
    p = person(load(), user)
    title = tr(lang, "Letterboxd sync")
    acc = p.get("account")
    if not acc:
        return {"title": title, "text": intro(lang),
                "input": {"placeholder": tr(lang, "Your Letterboxd user name or email address"), "action": "set_user", "label": tr(lang, "Next")}}
    if acc.get("signed_out"):
        return password_panel(lang, acc["user"], tr(lang, "Signed out on Letterboxd: sign in again.") + " (%s)" % acc["signed_out"])
    items = []
    for key, name, text in (("diary", "Diary entries", "A movie you finish goes into your diary."),
                            ("manual", "Marked as watched by hand", "Is marked as watched on Letterboxd too (no diary entry).")):
        on = option(p, key)
        items.append({"title": tr(lang, name), "subtitle": tr(lang, text), "status": tr(lang, "on" if on else "off"), "status_kind": "default" if on else "",
                      "buttons": [{"label": tr(lang, "Switch off" if on else "Switch on"), "action": "option", "args": {"name": key, "on": not on}}]})
    if p["queue"]:
        sub = tr(lang, "Letterboxd held the requests back; trying again from {when}.", when=when(p["blocked_until"], lang)) if time.time() < p.get("blocked_until", 0) else ""
        items.append({"title": tr(lang, "Waiting to be sent"), "subtitle": sub, "status": tr(lang, "{n} changes", n=len(p["queue"]))})
    last = p.get("last")
    if last:
        result = {"done": "", "missing": tr(lang, "not on Letterboxd"), "failed": tr(lang, "failed")}.get(last.get("result"), "")
        items.append({"title": tr(lang, "Last sent"), "subtitle": last.get("what", ""), "status": result or when(last.get("at", 0), lang),
                      "status_kind": "" if result else "default"})
    buttons = []
    if p["queue"]:
        buttons.append({"label": tr(lang, "Send now"), "action": "send", "primary": True})
    buttons.append({"label": tr(lang, "Send all ratings"), "action": "all_ratings", "confirm": tr(lang, "Send every movie rating you gave here to Letterboxd? Ratings that differ there are replaced. It goes slowly, a few movies at a time.")})
    buttons.append({"label": tr(lang, "Disconnect"), "action": "disconnect", "danger": True,
                    "confirm": tr(lang, "Disconnect from Letterboxd? The plugin forgets your password and what is still waiting.")})
    return {"title": title, "status": "on", "text": tr(lang, "Connected as {name}.", name=acc.get("name") or acc["user"]), "items": items, "buttons": buttons}


def password_panel(lang, name, text=None):
    return {"title": tr(lang, "Letterboxd sync"),
            "text": text or tr(lang, "The password of {user} on Letterboxd. It is kept on this server, so the plugin can sign in again by itself.", user=name),
            "input": {"placeholder": tr(lang, "Your Letterboxd password"), "action": "sign_in", "label": tr(lang, "Sign in"), "secret": True, "args": {"user": name}},
            "buttons": [{"label": tr(lang, "Back"), "action": "forget_user"}]}


def code_panel(lang, name):
    return {"title": tr(lang, "Letterboxd sync"), "text": tr(lang, "Letterboxd asks for the code of your two-step sign-in."),
            "input": {"placeholder": tr(lang, "The code from your authenticator app"), "action": "sign_in_code", "label": tr(lang, "Sign in")},
            "buttons": [{"label": tr(lang, "Back"), "action": "forget_user"}]}


def do_sign_in(lang, user, name, password, code="", make=None):
    make = make or new_session
    try:
        s = make(None)
    except LbError:
        return {"error": tr(lang, "The server lacks cloudscraper, which signing in to Letterboxd needs.")}
    try:
        try:
            shown = sign_in(s, name, password, code)
        except Blocked:
            time.sleep(3)  # once more with a new session: often the second one gets through
            s = make(None)
            shown = sign_in(s, name, password, code)
    except Blocked:
        return {"error": tr(lang, "Letterboxd is holding sign-ins back right now (Cloudflare). Try again in a while."), "panel": password_panel(lang, name)}
    except SignInFailed as e:
        change(user, lambda p: p.update(pending={"user": name, "password": password, "at": int(time.time())}))
        out = {"error": tr(lang, "The sign-in did not work: {e}", e=e), "panel": password_panel(lang, name)}
        if not code:
            out["panel"]["buttons"].insert(0, {"label": tr(lang, "With a two-step code"), "action": "ask_code"})
        return out
    except (OSError, ValueError) as e:
        return {"error": tr(lang, "Letterboxd could not be reached: {e}", e=e)}

    def keep(p):
        p["account"] = {"user": name, "password": password, "name": shown, "cookies": cookies_of(s), "ua": s.headers.get("User-Agent"),
                        "at": int(time.time())}
        p.pop("pending", None)
        p.pop("blocked_until", None)
        p["blocks"] = 0
    change(user, keep)
    return {"message": tr(lang, "Signed in as {name}.", name=shown), "panel": panel(lang, user)}


def all_ratings(lang, user, server):
    address = (server or {}).get("library")
    if not address:
        return {"error": tr(lang, "This plugin needs a server that lets plugins read the library.")}
    try:
        with urllib.request.urlopen(urllib.request.Request(address, headers={"Accept": "application/json"}), timeout=60) as r:
            listing = json.loads(r.read().decode("utf-8"))
    except Exception as e:  # noqa: BLE001 — shown to the person
        return {"error": tr(lang, "The library could not be read: {e}", e=e)}
    movies = [it for it in listing.get("items") or [] if it.get("type") == "movie" and not it.get("version_of")
              and (it.get("rated_by") or {}).get(user)]

    def queue(p):
        n = 0
        for it in movies:
            r = float(it["rated_by"][user])
            if p["sent"].get(str(it["id"])) == r or any(e["kind"] in ("rate", "relog") and e["item"]["id"] == it["id"] for e in p["queue"]):
                continue
            p.setdefault("ratings", {})[str(it["id"])] = r
            p["queue"].append({"kind": "rate", "item": movie_of(it), "rating": r, "added": int(time.time()) + n})
            n += 1
        return n
    n = change(user, queue)
    if not n:
        return {"message": tr(lang, "All your ratings are on Letterboxd already."), "panel": panel(lang, user)}
    return dict(send_answer(lang, user, send(user, lang, seconds=20)), message=tr(lang, "{n} ratings are waiting to be sent.", n=n))


def send_answer(lang, user, result):
    left = len(person(load(), user)["queue"])
    if result == "more" or (result == "busy" and left):
        return {"wait": tr(lang, "Sending: {n} left …", n=left), "poll": {"action": "send", "seconds": 3}}
    if result == "blocked":
        return {"message": tr(lang, "Letterboxd holds the requests back for now; the rest goes later by itself."), "panel": panel(lang, user)}
    if result == "done":
        return {"message": tr(lang, "Everything is sent."), "panel": panel(lang, user)}
    return {"panel": panel(lang, user)}


def answer_call(data, server, make=None):
    body = data.get("body") if isinstance(data.get("body"), dict) else {}
    lang = body.get("lang") or "en"
    user = data.get("user") or ""
    if not user:
        return {"error": "Unknown user"}
    action = str(data.get("action") or "")
    args = body.get("args") if isinstance(body.get("args"), dict) else {}
    if action == "panel":
        return panel(lang, user)
    # Any other action answers with {"panel": …}: an answer without one has the page load the first panel again.
    if action == "set_user":
        name = str(body.get("query") or "").strip()
        return {"panel": password_panel(lang, name) if name else panel(lang, user)}
    if action == "sign_in":
        name, password = str(args.get("user") or "").strip(), str(body.get("query") or "")
        if not name or not password:
            return {"panel": panel(lang, user)}
        return do_sign_in(lang, user, name, password, make=make)
    if action == "ask_code":
        pending = person(load(), user).get("pending")
        return {"panel": code_panel(lang, pending["user"]) if pending else panel(lang, user)}
    if action == "sign_in_code":
        pending = person(load(), user).get("pending")
        if not pending or time.time() - pending.get("at", 0) > 600:
            return {"panel": panel(lang, user)}
        return do_sign_in(lang, user, pending["user"], pending["password"], str(body.get("query") or "").strip(), make=make)
    if action == "forget_user":
        change(user, lambda p: (p.pop("pending", None), p.pop("account", None) if (p.get("account") or {}).get("signed_out") else None))
        return {"panel": panel(lang, user)}
    if action == "option" and args.get("name") in ("diary", "manual"):
        change(user, lambda p: p["options"].update({args["name"]: bool(args.get("on"))}))
        return {"panel": panel(lang, user)}
    if action == "send":
        change(user, lambda p: p.pop("blocked_until", None))  # asked for: try now
        return send_answer(lang, user, send(user, lang, seconds=20, make=make))
    if action == "all_ratings":
        return all_ratings(lang, user, server)
    if action == "disconnect":
        def forget(p):
            for k in ("account", "pending", "queue", "blocked_until", "blocks", "last"):
                p.pop(k, None)
        change(user, forget)
        return {"message": tr(lang, "Disconnected."), "panel": panel(lang, user)}
    return {"error": "Unknown action"}


def main():
    # The server sends UTF-8, whatever the console code page is (Windows).
    msg = json.loads(getattr(sys.stdin, "buffer", sys.stdin).read())
    event = msg.get("event", "")
    data = msg.get("data") or {}
    try:
        if event == "playback.watched":
            out = on_watched(data)
        elif event == "item.rated":
            out = on_rated(data)
        elif event in ("schedule.daily", "server.started"):
            out = send_everyone()
        elif event == "api.call":
            out = answer_call(data, msg.get("server") or {})
        else:
            out = {"skipped": event}
    except LbError as e:
        out = {"error": str(e)}
    # Escaped (ü), so the answer survives any console code page (Windows).
    print(json.dumps(out))


if __name__ == "__main__":
    main()
