"""Tests for the wish list plugin: python3 -I -m unittest discover -s plugins/wishlist"""
import io
import json
import os
import shutil
import sys
import tempfile
import threading
import time
import unittest
import urllib.parse
from contextlib import redirect_stderr, redirect_stdout
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main  # noqa: E402

SEEN = []  # (app, method, path, query, body, api key)

MATRIX = {"title": "The Matrix", "year": 1999, "tmdbId": 603, "imdbId": "tt0133093", "overview": "A hacker learns the truth.",
          "images": [{"coverType": "poster", "remoteUrl": "https://image.tmdb.org/t/p/original/matrix.jpg"}]}
HEAT = {"title": "Heat", "year": 1995, "tmdbId": 949, "id": 5, "hasFile": True}
DARK = {"title": "Dark", "year": 2017, "tvdbId": 334824, "images": [{"coverType": "poster", "remoteUrl": "http://insecure/x.jpg"}]}

TMDB_DUNE = {"id": 438631, "title": "Dune: Part Three", "release_date": "2026-12-18", "overview": "Paul again.", "poster_path": "/dune.jpg"}
TMDB_ZOO = {"id": 1084242, "title": "Zoomania 2", "release_date": "2026-11-26", "overview": "", "poster_path": "/zoo.jpg"}
TMDB_NEW_SHOW = {"id": 500, "name": "Neue Serie", "first_air_date": "2026-12-10", "overview": "", "poster_path": "/new.jpg"}
TMDB_RUNNING = {"id": 600, "name": "Laufende Serie", "first_air_date": "2020-01-01", "overview": "", "poster_path": None}
TMDB_SEVERANCE ={"id": 95396, "name": "Severance", "first_air_date": "2022-02-17", "overview": "Work.", "poster_path": None}


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def reply(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def answer(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        u = urllib.parse.urlsplit(self.path)
        q = dict(urllib.parse.parse_qsl(u.query))
        if u.path.startswith("/tmdb/"):
            return self.tmdb(u.path[len("/tmdb"):], q)
        if u.path == "/library":
            return self.reply(200, {"sections": [], "items": STATE.get("library", [])})
        app, path = u.path.split("/api/v3")
        app = app.strip("/")
        body = json.loads(raw or b"null")
        SEEN.append((app, self.command, path, q, body, self.headers.get("X-Api-Key")))
        st = STATE[app]
        if st.get("down"):
            return self.reply(500, {"message": "broken"})
        if path == "/movie/lookup":
            return self.reply(200, [MATRIX, HEAT] if "matrix" in q["term"].lower() or "heat" in q["term"].lower() else [])
        if path == "/movie/lookup/tmdb":
            return self.reply(200, {"603": MATRIX, "949": HEAT}.get(q["tmdbId"], {}))
        if path == "/series/lookup":
            return self.reply(200, [DARK] if "dark" in q["term"].lower() or q["term"] == "tvdb:334824" else [])
        if path == "/qualityprofile":
            return self.reply(200, [{"id": 1, "name": "Any"}, {"id": 4, "name": "HD-1080p"}])
        if path == "/rootfolder":
            return self.reply(200, [{"id": 1, "path": "/movies"}, {"id": 2, "path": "/kids"}])
        if path == "/languageprofile":
            return self.reply(404, {"message": "gone in v4"})
        if path in ("/movie", "/series") and self.command == "POST":
            return self.reply(201, dict(body, id=77))
        if path == "/calendar" and app == "radarr":
            return self.reply(200, [
                dict(MATRIX, inCinemas="2026-11-10T00:00:00Z", digitalRelease="2026-12-01T00:00:00Z", physicalRelease="2027-03-01T00:00:00Z"),
                dict(HEAT, digitalRelease="2026-12-02T00:00:00Z")])
        if path == "/calendar" and app == "sonarr":
            return self.reply(200, [
                {"seasonNumber": 4, "episodeNumber": 1, "title": "Anfang", "airDate": "2026-11-26", "hasFile": False, "series": DARK},
                {"seasonNumber": 3, "episodeNumber": 9, "title": "Alt", "airDate": "2026-11-21", "hasFile": True, "series": DARK}])
        if path == "/queue":
            return self.reply(200, {"records": st.get("queue", [])})
        if path.startswith("/movie/"):
            return self.reply(200, {"id": 77, "hasFile": st.get("has_file", False)})
        if path.startswith("/series/"):
            return self.reply(200, {"id": 77, "statistics": {"episodeFileCount": st.get("files", 0), "episodeCount": 18}})
        self.reply(404, {})

    def tmdb(self, path, q):
        SEEN.append(("tmdb", self.command, path, q, None, q.get("api_key") or self.headers.get("Authorization")))
        if STATE.get("tmdb_down"):
            return self.reply(401, {"status_message": "Invalid API key"})
        if path == "/search/movie":
            return self.reply(200, {"results": [TMDB_DUNE] if "dune" in q["query"].lower() else []})
        if path == "/search/tv":
            return self.reply(200, {"results": [TMDB_SEVERANCE] if "severance" in q["query"].lower() else []})
        if path == "/movie/438631":
            return self.reply(200, dict(TMDB_DUNE, imdb_id="tt1160419"))
        if path == "/tv/95396":
            return self.reply(200, dict(TMDB_SEVERANCE, external_ids={"tvdb_id": 371980, "imdb_id": "tt11280740"},
                                        next_episode_to_air={"season_number": 3, "episode_number": 1}))
        if path == "/movie/438631/release_dates":
            return self.reply(200, {"results": [
                {"iso_3166_1": "US", "release_dates": [{"type": 3, "release_date": "2026-11-01T00:00:00.000Z"}]},
                {"iso_3166_1": "DE", "release_dates": [{"type": 3, "release_date": "2026-11-28T00:00:00.000Z"},
                                                       {"type": 2, "release_date": "2026-11-25T00:00:00.000Z"},
                                                       {"type": 4, "release_date": "2027-01-15T00:00:00.000Z"},
                                                       {"type": 5, "release_date": "2027-06-01T00:00:00.000Z"}]}]})
        if path == "/discover/movie":
            return self.reply(200, {"total_pages": 1, "results": [TMDB_DUNE, TMDB_ZOO]})
        if path == "/movie/1084242/release_dates":
            return self.reply(200, {"results": [
                {"iso_3166_1": "DE", "release_dates": [{"type": 3, "release_date": "2026-11-27T00:00:00.000Z"},
                                                       {"type": 5, "release_date": "2027-02-01T00:00:00.000Z"}]}]})
        if path == "/discover/tv":
            if "first_air_date.gte" in q:
                return self.reply(200, {"results": [TMDB_NEW_SHOW]})
            return self.reply(200, {"results": [TMDB_RUNNING, TMDB_SEVERANCE]})
        if path == "/tv/600":
            return self.reply(200, dict(TMDB_RUNNING, next_episode_to_air={"season_number": 4, "episode_number": 1, "name": "Zurück", "air_date": "2027-01-08"}))
        if path == "/tv/95396/season/3":
            return self.reply(200, {"episodes": [{"episode_number": 1, "name": "Neu", "air_date": "2026-12-05"},
                                                 {"episode_number": 2, "name": "Später", "air_date": "2027-05-01"}]})
        self.reply(404, {"status_message": "not found"})

    do_GET = do_POST = answer


STATE = {"radarr": {}, "sonarr": {}}


class WishTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.srv = ThreadingHTTPServer(("127.0.0.1", 0), Fake)
        cls.srv.daemon_threads = True
        threading.Thread(target=cls.srv.serve_forever, daemon=True).start()
        cls.base = "http://127.0.0.1:%d" % cls.srv.server_address[1]

    @classmethod
    def tearDownClass(cls):
        cls.srv.shutdown()
        cls.srv.server_close()

    def setUp(self):
        SEEN.clear()
        STATE.clear()
        STATE.update(radarr={}, sonarr={})
        self.dir = tempfile.mkdtemp()
        self.patches = [mock.patch.object(main, "STATE", os.path.join(self.dir, "wishes.json")),
                        mock.patch.object(main, "TMDB", self.base + "/tmdb"),
                        mock.patch.object(main, "LOCK", os.path.join(self.dir, ".lock"))]
        for p in self.patches:
            p.start()
        self.settings = {"radarr_url": self.base + "/radarr", "radarr_api_key": "rk", "radarr_quality_profile": "HD-1080p",
                         "sonarr_url": self.base + "/sonarr/", "sonarr_api_key": "sk", "max_open_wishes": 10}

    def tearDown(self):
        for p in self.patches:
            p.stop()
        shutil.rmtree(self.dir, ignore_errors=True)

    def run_plugin(self, event, data, settings=None):
        out, err = io.StringIO(), io.StringIO()
        stdin = io.StringIO(json.dumps({"event": event, "data": data, "settings": self.settings if settings is None else settings,
                                        "server": {"library": self.base + "/library"}}))
        with mock.patch("sys.stdin", stdin), redirect_stdout(out), redirect_stderr(err):
            main.main()
        return json.loads(out.getvalue().strip().splitlines()[-1])

    def call(self, action, user="anna", admin=False, settings=None, **body):
        body.setdefault("lang", "de")
        return self.run_plugin("api.call", {"action": action, "body": body, "user": user, "admin": admin}, settings)

    def wishes(self):
        with open(main.STATE, encoding="utf-8") as f:
            return json.load(f)["wishes"]

    def test_without_radarr_or_sonarr_the_panel_says_how_to_set_it_up(self):
        p = self.call("panel", settings={})
        self.assertIn("noch nicht eingerichtet", p["text"])
        self.assertNotIn("input", p)

    def test_the_panel_has_a_search_and_finds_movies_and_shows(self):
        p = self.call("panel")
        self.assertEqual(p["input"]["action"], "search")
        r = self.call("search", query="Matrix")["panel"]
        titles = [i["title"] for i in r["items"]]
        self.assertEqual(titles[0], "The Matrix")
        self.assertIn("Heat", titles)
        matrix = r["items"][0]
        self.assertEqual(matrix["buttons"][0]["args"], {"kind": "movie", "id": 603})
        self.assertEqual(matrix["image"], "https://image.tmdb.org/t/p/original/matrix.jpg")
        heat = [i for i in r["items"] if i["title"] == "Heat"][0]
        self.assertEqual((heat["status"], heat["buttons"]), ("schon da", []))  # Radarr has its file
        r = self.call("search", query="Dark")["panel"]
        self.assertEqual(r["items"][0]["image"], "")  # no http pictures
        self.assertTrue(all(s[5] in ("rk", "sk") for s in SEEN))

    def test_a_wish_goes_to_radarr_with_the_chosen_profile(self):
        r = self.call("wish", args={"kind": "movie", "id": 603})
        self.assertIn("Radarr sucht", r["message"])
        post = [s for s in SEEN if s[1] == "POST"][0]
        self.assertEqual((post[0], post[2]), ("radarr", "/movie"))
        self.assertEqual((post[4]["qualityProfileId"], post[4]["rootFolderPath"], post[4]["tmdbId"]), (4, "/movies", 603))
        self.assertTrue(post[4]["addOptions"]["searchForMovie"])
        w = self.wishes()[0]
        self.assertEqual((w["title"], w["by"], w["arr_id"], w["status"]), ("The Matrix", ["anna"], 77, "wished"))
        self.assertEqual(r["panel"]["items"][0]["title"], "The Matrix")
        # Someone else wishes it too: no second copy in Radarr.
        SEEN.clear()
        self.call("wish", user="ben", args={"kind": "movie", "id": 603})
        self.assertFalse([s for s in SEEN if s[1] == "POST"])
        self.assertEqual(self.wishes()[0]["by"], ["anna", "ben"])
        self.assertIn("schon gewünscht", self.call("wish", user="ben", args={"kind": "movie", "id": 603})["message"])

    def test_a_show_goes_to_sonarr(self):
        self.call("wish", args={"kind": "show", "id": 334824})
        post = [s for s in SEEN if s[1] == "POST"][0]
        self.assertEqual((post[0], post[2], post[4]["qualityProfileId"]), ("sonarr", "/series", 1))
        self.assertTrue(post[4]["addOptions"]["searchForMissingEpisodes"])
        self.assertNotIn("languageProfileId", post[4])

    def test_everyone_sees_their_own_wishes_and_an_admin_sees_all(self):
        self.call("wish", user="anna", args={"kind": "movie", "id": 603})
        self.call("wish", user="ben", args={"kind": "show", "id": 334824})
        anna = self.call("panel", user="anna")
        self.assertEqual([i["title"] for i in anna["items"]], ["The Matrix"])
        self.assertEqual([b["action"] for b in anna["items"][0]["buttons"]], ["withdraw"])
        admin = self.call("panel", user="boss", admin=True)
        self.assertEqual(sorted(i["title"] for i in admin["items"]), ["Dark", "The Matrix"])
        self.assertIn("gewünscht von anna", [i for i in admin["items"] if i["title"] == "The Matrix"][0]["subtitle"])

    def test_withdrawing_and_removing(self):
        self.call("wish", user="anna", args={"kind": "movie", "id": 603})
        self.call("wish", user="ben", args={"kind": "movie", "id": 603})
        self.call("withdraw", user="anna", args={"key": "movie:603"})
        self.assertEqual(self.wishes()[0]["by"], ["ben"])
        self.assertIn("error", self.call("remove", user="ben", args={"key": "movie:603"}))  # not an admin
        self.call("remove", user="boss", admin=True, args={"key": "movie:603"})
        self.assertEqual(self.wishes(), [])

    def test_open_wishes_are_limited(self):
        self.settings["max_open_wishes"] = 1
        self.call("wish", args={"kind": "movie", "id": 603})
        r = self.call("wish", args={"kind": "show", "id": 334824})
        self.assertIn("1 offene Wünsche", r["error"])
        self.assertIn("message", self.call("wish", user="boss", admin=True, args={"kind": "show", "id": 334824}))

    def test_only_admins_when_set(self):
        self.settings["only_admins"] = True
        p = self.call("panel")
        self.assertNotIn("input", p)
        self.assertIn("error", self.call("wish", args={"kind": "movie", "id": 603}))
        self.assertIn("input", self.call("panel", user="boss", admin=True))

    def test_the_panel_shows_downloads_and_what_radarr_has(self):
        self.call("wish", args={"kind": "movie", "id": 603})
        STATE["radarr"]["queue"] = [{"movieId": 77, "size": 1000, "sizeleft": 250}]
        item = self.call("panel")["items"][0]
        self.assertEqual(item["status"], "wird geladen, 75 %")
        STATE["radarr"].update(queue=[], has_file=True)
        self.assertEqual(self.call("panel")["items"][0]["status"], "heruntergeladen")

    def test_a_new_title_in_the_library_fulfils_the_wish(self):
        self.call("wish", args={"kind": "movie", "id": 603})
        self.call("wish", args={"kind": "show", "id": 334824})
        r = self.run_plugin("library.item.added", {"id": 9, "item": {"type": "movie", "title": "Matrix, The", "year": 1999, "ids": {}}})
        self.assertEqual(r["here"], [])  # the name is compared as it is ("Matrix, The" is fixed by the scanner)
        r = self.run_plugin("library.item.added", {"id": 9, "item": {"type": "movie", "title": "The Matrix", "year": 1999, "ids": {}}})
        self.assertEqual(r["here"], ["The Matrix"])
        self.assertEqual(r["notify"], [{"users": ["anna"], "kind": "wish", "id": 9}])  # the bell of who wished it
        r = self.run_plugin("library.item.added", {"id": 10, "item": {"type": "episode", "title": "Secrets", "ids": {},
                                                                     "show": {"title": "Dark", "year": None, "ids": {"tvdb": 334824}}}})
        self.assertEqual(r["here"], ["Dark"])
        items = self.call("panel")["items"]
        self.assertEqual({i["status"] for i in items}, {"in der Mediathek"})
        self.assertEqual({i["status_kind"] for i in items}, {"default"})

    def test_the_panel_reads_the_whole_library_only_for_open_wishes_and_not_every_time(self):
        with mock.patch.object(main, "fetch_library", return_value={"items": []}) as fetch:
            self.call("panel")
            self.assertEqual(fetch.call_count, 0)  # no wishes
            self.call("wish", args={"kind": "movie", "id": 603})
            fetch.reset_mock()
            self.call("panel")
            self.call("panel")
            self.assertEqual(fetch.call_count, 1)
            os.utime(main.STATE + ".looked", (1, 1))  # long ago
            self.call("panel")
            self.assertEqual(fetch.call_count, 2)

    def test_a_radarr_that_is_off_is_not_waited_for_each_time(self):
        self.call("wish", args={"kind": "movie", "id": 603})
        with mock.patch.object(main, "arr", side_effect=main.ArrError("refused")) as arr:
            self.call("panel")
            self.assertEqual(arr.call_count, 1)
            self.assertEqual(self.call("panel")["items"][0]["title"], "The Matrix")
            self.assertEqual(arr.call_count, 1)

    def test_what_the_library_has_cannot_be_wished_for(self):
        only = {"tmdb_api_key": "tk"}
        self.call("wish", args={"kind": "show", "id": "tmdb:95396"}, settings=only)
        STATE["library"] = [
            {"id": 1, "type": "movie", "title": "Dune: Part Three", "year": 2026, "ids": {"tmdb": "438631"}},
            {"id": 2, "type": "episode", "title": "Gut", "ids": {}, "show": {"title": "Severance", "year": 2022, "ids": {}}}]
        r = self.call("search", query="Dune", settings=only)["panel"]
        self.assertEqual((r["items"][0]["status"], r["items"][0]["buttons"]), ("schon da", []))
        r = self.call("search", query="Severance", settings=only)["panel"]  # by its title
        self.assertEqual((r["items"][0]["status"], r["items"][0]["buttons"]), ("schon da", []))
        self.assertIn("schon in der Mediathek", self.call("wish", args={"kind": "movie", "id": 438631}, settings=only)["error"])
        # The open wish for the show came some other way: here.
        self.assertEqual([i["status"] for i in self.call("panel", settings=only)["items"]], ["in der Mediathek"])
        # Without a library answer it works as before.
        STATE["library"] = []
        self.assertIn("message", self.call("wish", args={"kind": "movie", "id": 438631}, settings=only))

    def test_wishes_that_arrived_long_ago_leave_the_list(self):
        self.call("wish", args={"kind": "movie", "id": 603})
        self.run_plugin("library.item.added", {"item": {"type": "movie", "title": "The Matrix", "year": 1999}})
        w = self.wishes()
        w[0]["here_at"] = time.time() - 31 * 86400
        main.save(w)
        self.assertEqual(self.run_plugin("schedule.daily", {"date": "x"})["pruned"], 1)
        self.assertEqual(self.wishes(), [])

    def test_the_calendar_lists_what_radarr_and_sonarr_still_expect(self):
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"})
        self.assertEqual(out["entries"], [
            {"type": "movie", "title": "The Matrix", "year": 1999, "date": "2026-12-01", "poster": "https://image.tmdb.org/t/p/original/matrix.jpg", "note": "digital release"},
            {"type": "episode", "title": "Dark", "year": 2017, "season": 4, "episode": 1, "name": "Anfang", "date": "2026-11-26", "poster": ""}])
        self.assertIn(("sonarr", "GET", "/calendar", {"start": "2026-11-21", "end": "2027-02-19", "includeSeries": "true"}, None, "sk"), SEEN)
        self.assertEqual(self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, settings={})["entries"], [])

    def test_radarr_down_gives_a_message(self):
        STATE["radarr"]["down"] = True
        self.assertIn("error", self.call("search", query="Matrix"))
        self.assertIn("Radarr", self.call("wish", args={"kind": "movie", "id": 603})["error"])
        self.assertFalse(os.path.exists(main.STATE) and self.wishes())

    def test_with_only_a_tmdb_key_titles_are_searched_there_and_wished_onto_the_list(self):
        only = {"tmdb_api_key": "tk", "release_country": "de"}
        p = self.call("panel", settings=only)
        self.assertIn("Die Admins sehen deine Wünsche", p["text"])
        r = self.call("search", query="Dune", settings=only)["panel"]
        dune = r["items"][0]
        self.assertEqual((dune["title"], dune["image"]), ("Dune: Part Three", "https://image.tmdb.org/t/p/w342/dune.jpg"))
        self.assertEqual(dune["buttons"][0]["args"], {"kind": "movie", "id": 438631})
        self.assertIn(("tmdb", "GET", "/search/movie", {"query": "Dune", "language": "de", "api_key": "tk"}, None, "tk"), SEEN)
        show = self.call("search", query="Severance", settings=only)["panel"]["items"][0]
        self.assertEqual((show["image"], show["buttons"][0]["args"]), ("", {"kind": "show", "id": "tmdb:95396"}))
        self.assertIn("Admins sehen es", self.call("wish", args={"kind": "movie", "id": 438631}, settings=only)["message"])
        self.call("wish", args={"kind": "show", "id": "tmdb:95396"}, settings=only)
        self.assertFalse([s for s in SEEN if s[0] in ("radarr", "sonarr")])
        dune_w, sev_w = self.wishes()
        self.assertEqual((dune_w["key"], dune_w["tmdb"], dune_w["imdb"], dune_w["status"], dune_w.get("arr_id")),
                         ("movie:438631", 438631, "tt1160419", "wished", None))
        self.assertEqual((sev_w["key"], sev_w["tvdb"], sev_w["year"]), ("show:tmdb:95396", 371980, 2022))
        admin = self.call("panel", user="boss", admin=True, settings=only)
        self.assertEqual(sorted(i["title"] for i in admin["items"]), ["Dune: Part Three", "Severance"])
        # The show arrives in the library: found by its TheTVDB id.
        r = self.run_plugin("library.item.added", {"item": {"type": "show", "title": "Severance (2022)", "ids": {"tvdb": 371980}}}, only)
        self.assertEqual(r["here"], ["Severance"])

    def test_the_calendar_has_the_release_dates_of_wishes_from_tmdb(self):
        only = {"tmdb_api_key": "tk", "release_country": "DE"}
        self.call("wish", args={"kind": "movie", "id": 438631}, settings=only)
        self.call("wish", args={"kind": "show", "id": "tmdb:95396"}, settings=only)
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)
        poster = "https://image.tmdb.org/t/p/w342/dune.jpg"
        wish = {"wish": {"kind": "movie", "id": 438631}, "wished_by": ["anna"]}
        self.assertEqual(out["entries"][:3], [
            dict({"type": "movie", "title": "Dune: Part Three", "year": 2026, "date": "2026-11-25", "poster": poster, "note": "in cinemas"}, **wish),
            dict({"type": "movie", "title": "Dune: Part Three", "year": 2026, "date": "2027-01-15", "poster": poster, "note": "digital release"}, **wish),
            {"type": "episode", "title": "Severance", "year": 2022, "season": 3, "episode": 1, "name": "Neu", "date": "2026-12-05", "poster": "",
             "wish": {"kind": "show", "id": "tmdb:95396"}, "wished_by": ["anna"]}])
        # Once here, it is not coming any more (nor among the coming movies of the country).
        self.run_plugin("library.item.added", {"item": {"type": "movie", "title": "Dune: Part Three", "year": 2026, "ids": {"tmdb": 438631}}}, only)
        self.assertEqual([e["title"] for e in self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)["entries"]], ["Severance", "Zoomania 2", "Neue Serie", "Laufende Serie"])

    def test_the_calendar_has_the_coming_movies_of_the_country_to_wish_for(self):
        only = {"tmdb_api_key": "tk", "release_country": "de", "upcoming_movies": 40, "upcoming_shows": 0}
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)
        found = [e for e in out["entries"] if e["title"] == "Zoomania 2"]
        self.assertEqual(found, [{"type": "movie", "title": "Zoomania 2", "year": 2026, "date": "2026-11-27", "poster": "https://image.tmdb.org/t/p/w342/zoo.jpg",
                                  "note": "in cinemas", "wish": {"kind": "movie", "id": 1084242}, "wished_by": []}])
        discover = [s for s in SEEN if s[2] == "/discover/movie"][0][3]
        self.assertEqual((discover["region"], discover["language"], discover["release_date.gte"], discover["release_date.lte"]), ("DE", "de-DE", "2026-11-21", "2027-02-19"))
        # Wished from the calendar: the entry says who, and the server is told to ask again.
        r = self.call("wish", args={"kind": "movie", "id": 438631}, settings=only)
        self.assertTrue(r["calendar_changed"])
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)
        self.assertEqual({e["title"]: e["wished_by"] for e in out["entries"]}, {"Dune: Part Three": ["anna"], "Zoomania 2": []})
        # 0: only the wished ones.
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, dict(only, upcoming_movies=0))
        self.assertEqual({e["title"] for e in out["entries"]}, {"Dune: Part Three"})

    def test_the_calendar_has_the_coming_shows_to_wish_for(self):
        only = {"tmdb_api_key": "tk", "release_country": "DE", "upcoming_movies": 0}
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)
        self.assertEqual(out["entries"], [
            {"type": "episode", "title": "Neue Serie", "year": 2026, "season": 1, "episode": 1, "name": "", "date": "2026-12-10",
             "poster": "https://image.tmdb.org/t/p/w342/new.jpg", "wish": {"kind": "show", "id": "tmdb:500"}, "wished_by": []},
            # A new season of a running show; Severance's next episode is not the first of a season here.
            {"type": "episode", "title": "Laufende Serie", "year": 2020, "season": 4, "episode": 1, "name": "Zurück", "date": "2027-01-08",
             "poster": "", "wish": {"kind": "show", "id": "tmdb:600"}, "wished_by": []}])
        tv = [s[3] for s in SEEN if s[2] == "/discover/tv"]
        self.assertEqual(tv[0]["without_genres"], "10763|10764|10766|10767")
        # Wished from the calendar: then it comes as a wish (with who), not twice.
        self.call("wish", args={"kind": "show", "id": "tmdb:600"}, settings=only)
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)
        self.assertEqual([e["title"] for e in out["entries"]], ["Neue Serie"])
        # A show the library has already is left out; 0: none.
        STATE["library"] = [{"type": "episode", "title": "Pilot", "show": {"title": "Neue Serie", "year": 2026, "ids": {"tmdb": 500}}}]
        self.assertEqual(self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, only)["entries"], [])
        STATE.pop("library")
        self.assertEqual(self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, dict(only, upcoming_shows=0))["entries"], [])

    def test_radarr_for_movies_and_tmdb_for_shows(self):
        mixed = {"radarr_url": self.base + "/radarr", "radarr_api_key": "rk", "tmdb_api_key": "eyJtoken", "upcoming_shows": 0}
        self.assertIn("Radarr sucht nach Filmen", self.call("panel", settings=mixed)["text"])
        self.assertIn("Radarr sucht", self.call("wish", args={"kind": "movie", "id": 603}, settings=mixed)["message"])
        self.assertIn("Admins sehen es", self.call("wish", args={"kind": "show", "id": "tmdb:95396"}, settings=mixed)["message"])
        self.assertTrue([s for s in SEEN if s[0] == "tmdb" and s[5] == "Bearer eyJtoken"])
        self.assertFalse([s for s in SEEN if s[0] == "tmdb" and "api_key" in s[3]])
        # Radarr's calendar for the movie, TMDB's for the show.
        out = self.run_plugin("calendar", {"start": "2026-11-21", "end": "2027-02-19"}, mixed)
        self.assertEqual([(e["type"], e["title"]) for e in out["entries"]], [("movie", "The Matrix"), ("episode", "Severance")])

    def test_a_wrong_tmdb_key_gives_a_message(self):
        STATE["tmdb_down"] = True
        r = self.call("search", query="Nothing", settings={"tmdb_api_key": "bad"})
        self.assertIn("Invalid API key", r.get("error", ""))

    def test_the_english_panel(self):
        self.assertEqual(self.call("panel", lang="en")["title"], "Wish list")


if __name__ == "__main__":
    unittest.main()
