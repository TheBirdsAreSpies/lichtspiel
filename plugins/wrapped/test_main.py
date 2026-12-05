"""Tests for the Wrapped plugin: python3 -I -m unittest discover -s plugins/wrapped"""
import datetime
import io
import json
import os
import shutil
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main  # noqa: E402

YEAR = datetime.date.today().year


def at(month, day, hour, minute=0, year=YEAR):
    return int(time.mktime(datetime.datetime(year, month, day, hour, minute).timetuple()))


def movie(i, title, genres, minutes=120):
    return {"id": i, "type": "movie", "title": title, "year": 1995, "duration_ms": minutes * 60000, "genres": genres}


def episode(i, show, sid, season, ep, minutes=45):
    return {"id": i, "type": "episode", "title": "x", "season": season, "episode": ep, "duration_ms": minutes * 60000, "genres": [],
            "show": {"id": sid, "title": show, "genres": ["Drama", "Mystery"]}}


class WrappedTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.dir, True)
        for name, value in (("STATE", os.path.join(self.dir, "state.json")), ("LOCK", os.path.join(self.dir, ".lock"))):
            p = mock.patch.object(main, name, value)
            p.start()
            self.addCleanup(p.stop)

    def watch(self, item, when, user="anna", **extra):
        return main.note(dict({"user": user, "item": item}, **extra), now=when)

    def panel(self, lang="en", user="anna", year=None, action="panel"):
        body = {"lang": lang}
        if year:
            body["args"] = {"year": year}
        stdin = io.TextIOWrapper(io.BytesIO(json.dumps({"event": "api.call", "settings": {"binge_gap_hours": 3},
                                                        "data": {"action": action, "user": user, "body": body}}).encode()))
        out = io.StringIO()
        with mock.patch.object(sys, "stdin", stdin), redirect_stdout(out):
            main.main()
        return json.loads(out.getvalue().strip().splitlines()[-1])

    def year(self):
        self.watch(movie(1, "Heat", ["Crime", "Drama"]), at(1, 3, 20))
        self.watch(movie(2, "Up", ["Animation"], 96), at(2, 10, 18))
        # A binge: 5 episodes of Lost on one evening, then one more the next week.
        for k in range(5):
            self.watch(episode(10 + k, "Lost", 7, 1, k + 1), at(3, 7, 18) + k * 50 * 60)
        self.watch(episode(15, "Lost", 7, 1, 6), at(3, 14, 20))
        # Dark: 3 over two evenings (more than 3 hours apart: two runs).
        self.watch(episode(20, "Dark", 8, 1, 1), at(4, 1, 20))
        self.watch(episode(21, "Dark", 8, 1, 2), at(4, 1, 21))
        self.watch(episode(22, "Dark", 8, 1, 3), at(4, 2, 21))

    def test_the_year(self):
        self.year()
        p = self.panel()
        self.assertEqual(p["title"], "Your %d" % YEAR)
        items = {i["title"]: i for i in p["items"]}
        first = p["items"][0]
        # 120 + 96 + 9 × 45 = 621 minutes ≈ 10 hours
        self.assertEqual(first["title"], "10 hours")
        self.assertEqual(first["subtitle"], "watched · 2 movies, 9 episodes of 2 shows")
        self.assertEqual(items["Favourite genres"]["subtitle"], "Drama, Mystery, Crime")
        self.assertEqual(items["Most watched show"]["subtitle"], "Lost · 6 episodes")
        self.assertEqual((items["Most watched show"]["image"], items["Most watched show"]["href"]), ("/library/metadata/7/thumb", "#/item/7"))
        self.assertEqual(items["Also watched a lot"]["subtitle"], "Dark (3)")
        self.assertEqual(items["Longest binge"]["subtitle"], "Lost · 5 episodes in a row on 7 March")
        self.assertEqual(items["Busiest month"]["subtitle"], "March · 5 hours")
        # Every entry has a picture: one of the titles it is about.
        self.assertIn(first["image"], ["/library/metadata/%d/thumb" % i for i in (1, 2, 7, 8)])
        self.assertEqual(items["Busiest month"]["image"], "/library/metadata/7/thumb")
        self.assertIn(items["Favourite genres"]["image"], ["/library/metadata/%d/thumb" % i for i in (1, 7, 8)])
        self.assertEqual(items["Also watched a lot"]["image"], "/library/metadata/8/thumb")
        self.assertTrue(all(i["image"] for i in p["items"]))
        self.assertEqual(items["First of the year"]["subtitle"], "Heat (1995) · 3 January")
        self.assertEqual(items["Latest"]["subtitle"], "Dark · S01E03 · 2 April")

    def test_in_german(self):
        self.year()
        items = {i["title"]: i for i in self.panel("de")["items"]}
        self.assertEqual(items["Längster Marathon"]["subtitle"], "Lost · 5 Folgen am Stück am 7. März")
        self.assertEqual(items["Stärkster Monat"]["subtitle"], "März · 5 Stunden")

    def test_what_does_not_count(self):
        self.assertFalse(self.watch(movie(1, "Heat", []), at(1, 3, 20), manual=True))
        self.assertFalse(self.watch({"id": 3, "type": "track", "title": "Song"}, at(1, 3, 20)))
        # The same title reported twice by two players counts once.
        self.assertTrue(self.watch(movie(1, "Heat", []), at(1, 3, 20)))
        self.watch(movie(1, "Heat", []), at(1, 3, 20, 2))
        self.assertEqual(len(main.load()["people"]["anna"]["seen"]), 1)
        # Others see only their own year.
        p = self.panel(user="bob")
        self.assertIn("Nothing finished", p["text"])
        self.assertNotIn("items", p)

    def test_earlier_years(self):
        self.watch(movie(1, "Heat", ["Crime"]), at(6, 1, 20, year=YEAR - 1))
        self.watch(movie(2, "Up", ["Animation"]), at(1, 2, 20))
        p = self.panel()
        self.assertEqual([b["label"] for b in p["buttons"]], [str(YEAR), str(YEAR - 1)])
        r = self.panel(year=YEAR - 1, action="year")["panel"]
        self.assertEqual(r["title"], "Your %d" % (YEAR - 1))
        self.assertEqual(r["items"][0]["subtitle"], "watched · 1 movie")
        # Years long gone are dropped.
        self.watch(movie(3, "Old", []), at(1, 1, 20, year=YEAR - 10))
        self.watch(movie(4, "New", []), at(1, 5, 20))
        self.assertNotIn("Old", [e["title"] for e in main.load()["people"]["anna"]["seen"]])


    def test_from_the_servers_history(self):
        # What the server knows: a Plex import from last year, a play here, one marked by hand, and one
        # reported twice. Notes of the plugin itself are not used then.
        self.watch(movie(9, "Only in notes", []), at(1, 1, 20))
        plays = [{"at": at(5, 1, 20, year=YEAR - 1), "manual": False, "item": movie(1, "Heat", ["Crime"])},
                 {"at": at(2, 3, 20), "manual": False, "item": episode(10, "Lost", 7, 1, 1)},
                 {"at": at(2, 3, 20, 3), "manual": False, "item": episode(10, "Lost", 7, 1, 1)},
                 {"at": at(2, 4, 20), "manual": True, "item": movie(2, "Up", [])},
                 {"at": at(2, 5, 20), "manual": False, "item": {"id": 3, "type": "track", "title": "Song"}}]
        asked = []

        class Answer(io.BytesIO):
            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

        def urlopen(req, timeout=None, context=None):
            asked.append(req.full_url)
            return Answer(json.dumps({"plays": plays}).encode())
        with mock.patch.object(main.urllib.request, "urlopen", urlopen):
            p = main.panel("en", {}, "anna", server={"history": "http://127.0.0.1:1/api/plugins/wrapped/history?key=k"})
            last = main.panel("en", {}, "anna", YEAR - 1, server={"history": "http://127.0.0.1:1/api/plugins/wrapped/history?key=k"})
        self.assertIn("key=k&user=anna&since=0", asked[0])
        self.assertEqual(p["items"][0]["subtitle"], "watched · 1 episode of 1 show")
        self.assertEqual([b["label"] for b in p["buttons"]], [str(YEAR), str(YEAR - 1)])
        self.assertEqual(last["items"][0]["subtitle"], "watched · 1 movie")
        # The server cannot be asked: the plugin's own notes.
        def down(*a, **k):
            raise OSError("refused")
        with mock.patch.object(main.urllib.request, "urlopen", down):
            p = main.panel("en", {}, "anna", server={"history": "http://127.0.0.1:1/x?key=k"})
        self.assertEqual(p["items"][0]["subtitle"], "watched · 1 movie")


class More(WrappedTest):
    def test_hours_and_names(self):
        self.assertEqual(main.hours_text("en", 45), "45 minutes")
        self.assertEqual(main.hours_text("en", 89), "1 hour")
        self.assertEqual(main.hours_text("en", 270), "5 hours")  # 4.5 hours is 5
        self.assertEqual(main.first_name({"user": "anna", "user_name": "Anna Maria"}), "Anna")
        self.assertEqual(main.first_name({"user": "anna", "user_name": "anna"}), "")
        self.assertEqual(main.first_name({"user": "anna"}), "")
        self.assertEqual(main.label({"type": "episode", "season": 0, "episode": 2}), "? · S00E02")
        self.assertEqual(main.poster([{"type": "movie"}]), "")

    def test_a_binge_over_midnight_says_from(self):
        for k in range(3):
            self.watch(episode(10 + k, "Lost", 7, 1, k + 1), at(3, 7, 23) + k * 60 * 60)
        items = {i["title"]: i for i in self.panel()["items"]}
        self.assertEqual(items["Longest binge"]["subtitle"], "Lost · 3 episodes in a row from 7 March")

    def test_one_title_has_no_latest_and_no_favourite_day(self):
        self.watch(movie(1, "Heat", []), at(1, 3, 20))
        p = self.panel(lang="de")
        titles = [i["title"] for i in p["items"]]
        self.assertIn("Der erste im Jahr", titles)
        self.assertNotIn("Zuletzt", titles)
        self.assertNotIn("Lieblingstag", titles)
        self.assertNotIn("Lieblingsgenres", titles)
        self.assertTrue(p["text"].startswith("Gezählt seit"))

    def test_without_pictures_there_is_no_picture_column(self):
        self.watch(dict(movie(None, "Heat", []), id=None), at(1, 3, 20))
        p = self.panel()
        self.assertTrue(all("image" not in i for i in p["items"]))

    def test_unknown_actions_and_events(self):
        self.assertEqual(self.panel(action="dance"), {"error": "Unknown action"})
        self.assertEqual(self.panel(action="year"), {"error": "Unknown action"})  # no year given
        stdin = io.TextIOWrapper(io.BytesIO(json.dumps({"event": "media.play", "data": {}}).encode()))
        out = io.StringIO()
        with mock.patch.object(sys, "stdin", stdin), redirect_stdout(out):
            main.main()
        self.assertEqual(json.loads(out.getvalue()), {"skipped": "media.play"})
        self.assertFalse(main.note({"item": movie(1, "Heat", [])}))  # nobody

    def test_a_server_that_cannot_answer_falls_back_to_the_notes(self):
        self.watch(movie(1, "Heat", []), at(1, 3, 20))
        self.assertIsNone(main.server_seen({"history": "http://127.0.0.1:1/h"}, "anna"))
        self.assertIsNone(main.server_seen({}, "anna"))
        self.assertIsNone(main.server_seen({"history": "http://x/h"}, ""))
        p = main.panel("en", {}, "anna", server={"history": "http://127.0.0.1:1/h"})
        self.assertEqual(p["items"][0]["subtitle"], "watched · 1 movie")


if __name__ == "__main__":
    unittest.main()
