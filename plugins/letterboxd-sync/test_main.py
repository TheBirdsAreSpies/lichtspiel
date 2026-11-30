"""Tests for the Letterboxd sync plugin: python3 -I -m unittest discover -s plugins/letterboxd-sync

Letterboxd is played by FakeLetterboxd, reached through FakeSession (what cloudscraper's session does)."""
import json
import os
import shutil
import sys
import tempfile
import time
import unittest
import urllib.parse
import urllib.request
from contextlib import redirect_stderr
from io import StringIO
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main  # noqa: E402

CHALLENGE = "<!DOCTYPE html><html><head><title>Just a moment...</title></head></html>"


class Cookie:
    def __init__(self, name, value, domain="letterboxd.com", path="/", expires=None, secure=True):
        self.name, self.value, self.domain, self.path, self.expires, self.secure = name, value, domain, path, expires, secure


class Jar:
    def __init__(self):
        self.all = {}

    def get(self, name, default=None):
        return self.all[name].value if name in self.all else default

    def set(self, name, value, **kw):
        self.all[name] = Cookie(name, value, **kw)

    def __iter__(self):
        return iter(list(self.all.values()))


class Resp:
    def __init__(self, code=200, body=None, url="", text=None):
        self.status_code, self.url = code, url
        self.text = text if text is not None else ("" if body is None else json.dumps(body))

    def json(self):
        return json.loads(self.text)


class FakeLetterboxd:
    def __init__(self):
        self.password = "secret"
        self.code = ""                 # the two-step code it wants, when set
        self.films = {"603": ("the-matrix", "2bg8", "film:51518"), "27205": ("inception", "1skk", "film:25910")}
        self.challenge = 0             # how many requests in a row Cloudflare stops
        self.session_ok = True         # False: the session's cookie is not taken (signed out)
        self.watched = {}              # lid → True
        self.ratings = {}              # lid → stars
        self.entries = {}              # entry id → body
        self.seen = []                 # (method, path, body)
        self.lookups = 0
        self.patch_entry_code = 200

    def handle(self, s, method, url, data=None, headers=None):
        path = urllib.parse.urlsplit(url).path
        self.seen.append((method, path, data))
        if self.challenge:
            self.challenge -= 1
            return Resp(403, text=CHALLENGE)
        if path == "/sign-in/":
            s.cookies.set("com.xk72.webparts.csrf", "tok")
            return Resp(200, text='<form><input type="hidden" name="__csrf" value="tok" /></form>')
        if path == "/user/login.do":
            if data.get("__csrf") != "tok" or data.get("password") != self.password:
                return Resp(200, {"result": "error", "messages": ["Your credentials don&#039;t match. <b>Please try again.</b>"]})
            if self.code and data.get("authenticationCode") != self.code:
                return Resp(200, {"result": "error", "messages": ["Enter the code."]})
            s.cookies.set("letterboxd.user.CURRENT", "sess")
            s.cookies.set("letterboxd.signed.in.as", "Anna%20B")
            self.session_ok = True
            return Resp(200, {"result": "success", "csrf": "tok"})
        if path.startswith("/tmdb/"):
            self.lookups += 1
            film = self.films.get(path.split("/")[2])
            return Resp(200, url="https://letterboxd.com/film/%s/" % film[0], text="<html/>") if film else Resp(404, text="Not found")
        if path.endswith("/json/") and path.startswith("/film/"):
            film = next(f for f in self.films.values() if f[0] == path.split("/")[2])
            return Resp(200, {"result": True, "lid": film[1], "uid": film[2], "name": film[0]})
        signed = s.cookies.get("letterboxd.user.CURRENT") == "sess" and self.session_ok
        if not signed:
            return Resp(401, text="")
        writes = method != "GET"
        if writes and (headers or {}).get("X-CSRF-TOKEN", (data or {}).get("__csrf") if isinstance(data, dict) else None) != "tok":
            return Resp(403, {"error": "csrf"})
        body = json.loads(data) if isinstance(data, str) else data
        self.seen[-1] = (method, path, body)
        if path.startswith("/api/v0/production/") and path.endswith("/me"):
            lid = path.split("/")[4]
            out = {"watched": self.watched.get(lid, False), "liked": False}
            if lid in self.ratings:
                out["rating"] = self.ratings[lid]
            return Resp(200, out)
        if path == "/api/v0/production-log-entries":
            eid = "e%d" % (len(self.entries) + 1)
            self.entries[eid] = body
            self.watched[body["productionId"]] = True
            if body.get("rating"):
                self.ratings[body["productionId"]] = body["rating"]
            return Resp(200, {"logEntry": {"id": eid}, "relationship": {}})
        if path.startswith("/api/v0/production-log-entry/"):
            if self.patch_entry_code != 200:
                return Resp(self.patch_entry_code, {"error": "no"})
            self.entries[path.rsplit("/", 1)[1]] = body
            return Resp(200, {})
        if path.startswith("/api/v0/me/rate/"):
            lid = path.rsplit("/", 1)[1]
            if body["rating"] is None:
                self.ratings.pop(lid, None)
            else:
                self.ratings[lid] = body["rating"]
                self.watched[lid] = True
            return Resp(200, text="")
        if path.startswith("/s/film:") and path.endswith("/watch/"):
            lid = next(f[1] for f in self.films.values() if f[2] == path.split("/")[2])
            self.watched[lid] = body["watched"] == "true"
            return Resp(200, {"result": True})
        return Resp(404, text="?")


LB = None


class FakeSession:
    def __init__(self, ua=None):
        self.headers = {"User-Agent": ua or "FakeChrome/1"}
        self.cookies = Jar()

    def request(self, method, url, headers=None, timeout=None, data=None):
        return LB.handle(self, method, url, data, headers)

    def get(self, url, **kw):
        return self.request("GET", url, **kw)

    def post(self, url, **kw):
        return self.request("POST", url, **kw)


MATRIX = {"id": 7, "type": "movie", "title": "The Matrix", "year": 1999, "ids": {"tmdb": "603", "imdb": "tt0133093"}}
INCEPTION = {"id": 8, "type": "movie", "title": "Inception", "year": 2010, "ids": {"tmdb": 27205}}
UNKNOWN = {"id": 9, "type": "movie", "title": "Home video", "year": 2001, "ids": {"tmdb": "999999"}}


class Base(unittest.TestCase):
    def setUp(self):
        global LB
        LB = FakeLetterboxd()
        self.dir = tempfile.mkdtemp()
        self.patches = [mock.patch.object(main, name, os.path.join(self.dir, f)) for name, f in
                        (("STATE", "state.json"), ("FILMS", "films.json"), ("LOCK", ".lock"), ("SENDING", ".sending"))]
        self.patches.append(mock.patch.object(main, "PAUSE", 0))
        self.patches.append(mock.patch.object(main.time, "sleep", lambda s: None))
        for p in self.patches:
            p.start()
        self.err = StringIO()
        self.quiet = redirect_stderr(self.err)
        self.quiet.__enter__()

    def tearDown(self):
        self.quiet.__exit__(None, None, None)
        for p in self.patches:
            p.stop()
        shutil.rmtree(self.dir, ignore_errors=True)

    def ask(self, action, user="anna", **body):
        body.setdefault("lang", "en")
        return main.answer_call({"action": action, "user": user, "body": body}, {}, make=FakeSession)

    def connect(self, user="anna"):
        self.assertEqual(self.ask("sign_in", user, query="secret", args={"user": "anna@example.org"}).get("message"), "Signed in as Anna B.")

    def person(self, user="anna"):
        return main.person(main.load(), user)

    def writes(self):
        return [(m, p, b) for m, p, b in LB.seen if m != "GET"]


class SignIn(Base):
    def test_user_name_then_a_hidden_password_then_connected(self):
        first = self.ask("panel")
        self.assertEqual(first["input"]["action"], "set_user")
        self.assertNotIn("secret", first["input"])
        second = self.ask("set_user", query="  anna@example.org ")["panel"]  # not bare: the page would load the first panel again
        self.assertEqual((second["input"]["action"], second["input"]["secret"], second["input"]["args"]), ("sign_in", True, {"user": "anna@example.org"}))
        self.connect()
        acc = self.person()["account"]
        self.assertEqual((acc["user"], acc["password"], acc["name"]), ("anna@example.org", "secret", "Anna B"))
        self.assertIn("letterboxd.user.CURRENT", [c["name"] for c in acc["cookies"]])
        shown = self.ask("panel")
        self.assertEqual((shown["status"], shown["text"]), ("on", "Connected as Anna B."))
        self.assertEqual([b["action"] for b in shown["buttons"]], ["all_ratings", "disconnect"])
        if os.name != "nt":
            self.assertEqual(os.stat(main.STATE).st_mode & 0o777, 0o600, "it holds a password")

    def test_a_wrong_password_says_why_and_offers_a_two_step_code(self):
        LB.code = "123456"
        out = self.ask("sign_in", query="wrong", args={"user": "anna"})
        self.assertEqual(out["error"], "The sign-in did not work: Your credentials don&#039;t match. Please try again.")
        self.assertEqual(out["panel"]["buttons"][0]["action"], "ask_code")
        self.assertNotIn("account", self.person())
        self.ask("sign_in", query="secret", args={"user": "anna"})  # right password, the code is missing
        self.assertEqual(self.ask("ask_code")["panel"]["input"]["action"], "sign_in_code")
        self.assertIn("error", self.ask("sign_in_code", query="000000"))
        self.assertEqual(self.ask("sign_in_code", query="123456")["message"], "Signed in as Anna B.")
        self.assertNotIn("pending", self.person())

    def test_cloudflare_at_the_sign_in_is_tried_once_more(self):
        LB.challenge = 1
        self.connect()
        LB.challenge = 10
        out = self.ask("sign_in", user="bob", query="secret", args={"user": "bob"})
        self.assertIn("Cloudflare", out["error"])
        self.assertNotIn("account", self.person("bob"))

    def test_german(self):
        self.assertEqual(self.ask("panel", lang="de")["input"]["label"], "Weiter")

    def test_disconnect_forgets_the_password_and_the_queue(self):
        self.connect()
        LB.challenge = 5
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 8}, make=FakeSession)
        self.assertEqual(len(self.person()["queue"]), 1)
        self.ask("disconnect")
        self.assertNotIn("account", self.person())
        self.assertEqual(self.person()["queue"], [])
        self.assertEqual(self.ask("panel")["input"]["action"], "set_user")


class Sending(Base):
    def setUp(self):
        super().setUp()
        self.connect()
        LB.seen.clear()

    def test_a_finished_movie_goes_into_the_diary_and_a_rating_afterwards_into_that_entry(self):
        out = main.on_watched({"user": "anna", "item": MATRIX, "time": 1}, make=FakeSession)
        self.assertEqual(out["sent"], "done")
        self.assertEqual(LB.entries["e1"], {"productionId": "2bg8", "diaryDetails": {"diaryDate": time.strftime("%Y-%m-%d"), "rewatch": False},
                                            "tags": [], "like": False})
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 9}, make=FakeSession)
        self.assertEqual(LB.entries["e1"]["rating"], 4.5)
        self.assertEqual(LB.entries["e1"]["diaryDetails"]["diaryDate"], time.strftime("%Y-%m-%d"))
        self.assertEqual(len(LB.entries), 1, "no second entry")
        self.assertEqual(self.person()["queue"], [])
        self.assertEqual(self.person()["last"]["what"], "The Matrix (1999) · diary")

    def test_a_rewatch_keeps_the_rating_letterboxd_has(self):
        LB.watched["2bg8"], LB.ratings["2bg8"] = True, 3.5
        main.on_watched({"user": "anna", "item": MATRIX}, make=FakeSession)
        self.assertEqual((LB.entries["e1"]["diaryDetails"]["rewatch"], LB.entries["e1"]["rating"]), (True, 3.5))

    def test_a_rating_known_here_goes_into_the_entry(self):
        LB.challenge = 3  # held back: the rating waits …
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 7}, make=FakeSession)
        self.person()  # … and joins the diary entry that comes after it
        main.change("anna", lambda p: p.pop("blocked_until"))
        LB.challenge = 0
        main.on_watched({"user": "anna", "item": MATRIX}, make=FakeSession)
        self.assertEqual(LB.entries["e1"]["rating"], 3.5)
        self.assertFalse([w for w in self.writes() if w[1].startswith("/api/v0/me/rate/")], "the rating went with the entry")

    def test_a_rating_on_its_own_is_set_and_taken_away(self):
        main.on_rated({"user": "anna", "item": INCEPTION, "rating": 6.6}, make=FakeSession)
        self.assertEqual(LB.ratings["1skk"], 3.5)
        main.on_rated({"user": "anna", "item": INCEPTION, "rating": None}, make=FakeSession)
        self.assertNotIn("1skk", LB.ratings)
        self.assertEqual(self.writes()[-1], ("PATCH", "/api/v0/me/rate/1skk", {"rating": None}))

    def test_a_diary_entry_deleted_on_letterboxd_gets_the_rating_on_the_film(self):
        main.on_watched({"user": "anna", "item": MATRIX}, make=FakeSession)
        LB.patch_entry_code = 404
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 10}, make=FakeSession)
        self.assertEqual(LB.ratings["2bg8"], 5.0)

    def test_marked_as_watched_by_hand(self):
        main.on_watched({"user": "anna", "item": INCEPTION, "manual": True}, make=FakeSession)
        self.assertEqual(self.writes(), [("POST", "/s/film:25910/watch/", {"watched": "true", "__csrf": "tok"})])
        self.assertEqual(LB.entries, {})
        self.ask("option", args={"name": "manual", "on": False})
        LB.seen.clear()
        self.assertEqual(main.on_watched({"user": "anna", "item": MATRIX, "manual": True}, make=FakeSession), {"skipped": "switched off"})
        self.assertEqual(LB.seen, [])

    def test_no_diary_when_switched_off_and_nothing_for_episodes_or_others(self):
        self.ask("option", args={"name": "diary", "on": False})
        LB.seen.clear()
        main.on_watched({"user": "anna", "item": MATRIX}, make=FakeSession)
        main.on_watched({"user": "anna", "item": {"id": 3, "type": "episode", "title": "Pilot"}}, make=FakeSession)
        self.assertEqual(main.on_rated({"user": "carl", "item": MATRIX, "rating": 5}, make=FakeSession), {"skipped": "not connected"})
        self.assertEqual(LB.seen, [])

    def test_cloudflare_holds_it_back_and_it_goes_later(self):
        LB.challenge = 1
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 8}, make=FakeSession)
        p = self.person()
        self.assertEqual(len(p["queue"]), 1)
        self.assertGreater(p["blocked_until"], time.time() + 25 * 60)
        LB.seen.clear()
        self.assertEqual(main.send_everyone(make=FakeSession), {"ok": True, "sent": {"anna": "blocked"}})
        self.assertEqual(LB.seen, [], "waits until then")
        self.assertIn("Letterboxd held the requests back", self.ask("panel")["items"][2]["subtitle"])
        out = self.ask("send")  # asked for: tries now
        self.assertEqual(out["message"], "Everything is sent.")
        self.assertEqual(LB.ratings["2bg8"], 4.0)
        self.assertEqual(self.person()["blocks"], 0)

    def test_signed_out_signs_in_again_with_the_kept_password(self):
        LB.session_ok = False
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 8}, make=FakeSession)
        self.assertEqual(LB.ratings["2bg8"], 4.0)
        self.assertIn("/user/login.do", [p for _, p, _ in LB.seen])
        LB.session_ok, LB.password = False, "changed"
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 2}, make=FakeSession)
        self.assertEqual(LB.ratings["2bg8"], 4.0)
        shown = self.ask("panel")
        self.assertEqual(shown["input"]["action"], "sign_in")
        self.assertTrue(shown["text"].startswith("Signed out on Letterboxd: sign in again."))
        LB.password = "changed"
        self.ask("sign_in", query="changed", args={"user": "anna@example.org"})
        self.assertEqual(self.ask("send")["message"], "Everything is sent.")
        self.assertEqual(LB.ratings["2bg8"], 1.0)

    def test_a_film_letterboxd_does_not_have_is_dropped_and_not_looked_up_again(self):
        main.on_rated({"user": "anna", "item": UNKNOWN, "rating": 8}, make=FakeSession)
        self.assertEqual((self.person()["queue"], self.person()["last"]["result"]), ([], "missing"))
        self.assertEqual(self.ask("panel")["items"][-1]["status"], "not on Letterboxd")
        main.on_rated({"user": "anna", "item": UNKNOWN, "rating": 6}, make=FakeSession)
        self.assertEqual(LB.lookups, 1)
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 8}, make=FakeSession)
        main.on_rated({"user": "anna", "item": MATRIX, "rating": 6}, make=FakeSession)
        self.assertEqual(LB.lookups, 2, "found films are kept too")

    def test_send_all_ratings_from_the_library(self):
        listing = {"items": [dict(MATRIX, rated_by={"anna": 8.0, "bob": 2.0}), dict(INCEPTION, rated_by={"bob": 9.0}),
                             dict(UNKNOWN, rated_by={"anna": 4.0}), dict(MATRIX, id=70, version_of=7, rated_by={"anna": 8.0}),
                             {"id": 3, "type": "episode", "title": "Pilot", "rated_by": {"anna": 10}}]}
        path = os.path.join(self.dir, "library.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(listing, f)
        server = {"library": "file:" + urllib.request.pathname2url(path)}
        with mock.patch.object(main, "new_session", FakeSession):
            out = main.answer_call({"action": "all_ratings", "user": "anna", "body": {"lang": "en"}}, server)
        self.assertEqual(out["message"], "2 ratings are waiting to be sent.")
        self.assertEqual(LB.ratings, {"2bg8": 4.0})
        with mock.patch.object(main, "new_session", FakeSession):
            again = main.answer_call({"action": "all_ratings", "user": "anna", "body": {"lang": "en"}}, server)
        self.assertEqual(again["message"], "All your ratings are on Letterboxd already.")
        self.assertIn("error", main.answer_call({"action": "all_ratings", "user": "anna", "body": {}}, {}))


class Stars(unittest.TestCase):
    def test_ten_points_are_five_stars_in_halves(self):
        self.assertEqual([main.stars(r) for r in (None, 0, 0.4, 1, 2, 5, 6.6, 7, 9.5, 10, 12)],
                         [None, None, 0.5, 0.5, 1.0, 2.5, 3.5, 3.5, 5.0, 5.0, 5.0])


if __name__ == "__main__":
    unittest.main()
