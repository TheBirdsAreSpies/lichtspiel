"""Tests for the smart home plugin: python3 -I -m unittest discover -s plugins/smart-home"""
import io
import json
import os
import shutil
import sys
import tempfile
import threading
import unittest
from contextlib import redirect_stderr, redirect_stdout
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main  # noqa: E402

SEEN = []  # (path, auth header, body) of every request the fake Home Assistant got


class FakeHA(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"null")
        SEEN.append((self.path, self.headers.get("Authorization"), body))
        code = 401 if self.path.endswith("/scene/turn_on") and self.headers.get("Authorization") != "Bearer tok" else 200
        self.send_response(code)
        self.send_header("Content-Length", "2")
        self.end_headers()
        self.wfile.write(b"[]")


class SmartHomeTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.srv = ThreadingHTTPServer(("127.0.0.1", 0), FakeHA)
        threading.Thread(target=cls.srv.serve_forever, daemon=True).start()
        cls.base = "http://127.0.0.1:%d" % cls.srv.server_port

    @classmethod
    def tearDownClass(cls):
        cls.srv.shutdown()

    def setUp(self):
        SEEN.clear()
        self.dir = tempfile.mkdtemp()
        for name, value in (("STATE", os.path.join(self.dir, "state.json")), ("LOCK", os.path.join(self.dir, ".lock"))):
            p = mock.patch.object(main, name, value)
            p.start()
            self.addCleanup(p.stop)
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.settings = {"home_assistant_url": self.base + "/", "home_assistant_token": "tok", "rules": [
            {"name": "Living room", "players": ["Samsung"], "types": ["movie", "episode"],
             "play": "scene.movie", "pause": "script.pause_lights", "stop": "webhook:lights on"},
            {"name": "Anna", "users": ["anna"], "play": self.base + "/hook"},
        ]}

    def run_main(self, event, data, settings=None):
        stdin = io.TextIOWrapper(io.BytesIO(json.dumps({"event": event, "data": data, "settings": settings or self.settings}).encode()))
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(sys, "stdin", stdin), redirect_stdout(out), redirect_stderr(err):
            main.main()
        return json.loads(out.getvalue().strip().splitlines()[-1])

    def play(self, event, state="playing", user="bob", device="Plex for Samsung — TV 2020", kind="movie"):
        return self.run_main(event, {"id": 1, "user": user, "state": state, "player": {"device": device},
                                     "item": {"type": kind, "title": "Heat", "year": 1995}})

    def test_start_pause_stop_in_the_living_room(self):
        self.assertEqual(self.play("playback.started")["ran"], ["Living room"])
        self.play("playback.progress", state="paused")
        self.play("playback.progress", state="playing")
        self.play("playback.stopped", state="stopped")
        paths = [p for p, _, _ in SEEN]
        self.assertEqual(paths, ["/api/services/scene/turn_on", "/api/services/script/turn_on", "/api/services/scene/turn_on", "/api/webhook/lights%20on"])
        self.assertEqual(SEEN[0][1], "Bearer tok")
        self.assertEqual(SEEN[0][2], {"entity_id": "scene.movie"})
        # The webhook gets the event, without the token.
        self.assertIsNone(SEEN[3][1])
        self.assertEqual(SEEN[3][2]["event"], "stop")
        self.assertEqual(SEEN[3][2]["title"], "Heat")

    def test_other_players_people_and_kinds_are_left_alone(self):
        self.assertEqual(self.play("playback.started", device="Chrome on Windows")["ran"], [])
        self.assertEqual(self.play("playback.started", kind="track")["ran"], [])
        self.assertEqual(SEEN, [])
        # A rule for a person works on every player.
        self.assertEqual(self.play("playback.started", user="Anna", device="Chrome on Windows")["ran"], ["Anna"])
        self.assertEqual(SEEN[0][0], "/hook")

    def test_a_person_can_switch_it_off_for_themselves(self):
        r = self.run_main("api.call", {"action": "toggle", "user": "bob", "body": {"lang": "de"}})
        self.assertEqual(r["message"], "Für dich ausgeschaltet.")
        self.assertIn("Für mich einschalten", [b["label"] for b in r["panel"]["buttons"]])
        self.assertIn("skipped", self.play("playback.started"))
        self.assertEqual(SEEN, [])
        self.run_main("api.call", {"action": "toggle", "user": "bob", "body": {}})
        self.assertEqual(self.play("playback.started")["ran"], ["Living room"])

    def test_the_admin_sees_the_players_and_can_try_actions(self):
        self.play("playback.started", device="Chrome on Windows")
        self.play("playback.started")
        p = self.run_main("api.call", {"action": "panel", "user": "admin", "admin": True, "body": {}})
        self.assertEqual([i["title"] for i in p["items"]], ["Plex for Samsung — TV 2020", "Chrome on Windows"])
        self.assertEqual(p["items"][0]["status"], "in rule “Living room, Anna”")
        self.assertEqual(p["items"][1]["status"], "in rule “Anna”")  # Anna's rule has no players: all fit
        tests = [b for b in p["buttons"] if b["action"] == "test"]
        self.assertEqual(len(tests), 4)
        SEEN.clear()
        r = self.run_main("api.call", {"action": "test", "user": "admin", "admin": True, "body": {"args": tests[0]["args"]}})
        self.assertEqual(r, {"message": "It went through."})
        self.assertEqual(SEEN[0][2], {"entity_id": "scene.movie"})
        # Not for everyone, and nothing for others to see.
        self.assertIn("error", self.run_main("api.call", {"action": "test", "user": "bob", "body": {"args": tests[0]["args"]}}))
        self.assertNotIn("items", self.run_main("api.call", {"action": "panel", "user": "bob", "body": {}}))

    def test_a_wrong_token_or_action_is_logged_not_fatal(self):
        s = dict(self.settings, home_assistant_token="wrong")
        self.assertEqual(self.run_main("playback.started", {"user": "bob", "state": "playing", "player": {"device": "Samsung"}, "item": {"type": "movie"}}, s)["ran"], [])
        s = dict(self.settings, rules=[{"play": "light.kitchen"}])
        self.assertEqual(self.run_main("playback.started", {"user": "bob", "player": {}, "item": {}}, s)["ran"], [])

    def test_not_set_up(self):
        p = self.run_main("api.call", {"action": "panel", "user": "bob", "body": {}}, {"rules": []})
        self.assertIn("not set up", p["text"])


class More(SmartHomeTest):
    def test_which_step_each_event_is(self):
        self.assertEqual(main.step_of("playback.started", {"state": "paused"}), "pause")
        self.assertEqual(main.step_of("playback.progress", {"state": "playing"}), "play")
        self.assertIsNone(main.step_of("playback.progress", {"state": "buffering"}))
        self.assertIsNone(main.step_of("playback.watched", {}))
        # Progress without a change of state does nothing, but the player is still remembered.
        self.assertEqual(self.play("playback.progress", state="buffering"), {"skipped": "playback.progress"})
        self.assertIn("Plex for Samsung — TV 2020", main.load()["players"])
        self.assertEqual(self.run_main("library.scan.finished", {}), {"skipped": "library.scan.finished"})

    def test_actions_that_cannot_run_are_logged(self):
        logged = []
        with mock.patch.object(main, "log", logged.append):
            self.assertFalse(main.run_action(self.settings, "", {}))
            self.assertFalse(main.run_action(self.settings, "light.kitchen", {}))
            self.assertFalse(main.run_action(self.settings, "scene", {}))
            self.assertFalse(main.run_action(dict(self.settings, home_assistant_token=""), "scene.movie", {}))
            self.assertFalse(main.run_action(dict(self.settings, home_assistant_url="ftp://ha"), "scene.movie", {}))
            self.assertFalse(main.run_action(self.settings, "http://127.0.0.1:1/x", {}))
        self.assertEqual(len(logged), 5)
        self.assertIn("token is missing", logged[2])
        self.assertIn("http:// or https://", logged[3])
        self.assertEqual(SEEN, [])
        # An address of its own works without Home Assistant.
        self.assertTrue(main.run_action({}, self.base + "/own", {"event": "play"}))
        self.assertEqual(SEEN[-1], ("/own", None, {"event": "play"}))

    def test_an_automation_is_triggered_and_a_webhook_id_is_escaped(self):
        self.assertTrue(main.run_action(self.settings, "automation.dim", {}))
        self.assertEqual(SEEN[-1], ("/api/services/automation/trigger", "Bearer tok", {"entity_id": "automation.dim"}))
        self.assertTrue(main.run_action(self.settings, "webhook: a/b?c", {"x": 1}))
        self.assertEqual(SEEN[-1][0], "/api/webhook/a%2Fb%3Fc")
        self.assertIsNone(SEEN[-1][1])  # a webhook gets no token

    def test_only_the_last_players_are_kept_newest_first(self):
        with mock.patch.object(main, "KEEP_PLAYERS", 3):
            for d in ("A", "B", "C", "D", "B"):
                self.play("playback.progress", state="x", device=d)
        self.assertEqual(list(main.load()["players"]), ["B", "D", "C"])

    def test_how_long_ago(self):
        now = main.time.time()
        self.assertEqual(main.ago("de", now - 5), "gerade eben")
        self.assertEqual(main.ago("de", now - 150), "vor 2 Min.")
        self.assertEqual(main.ago("en", now - 7300), "2 h ago")
        self.assertEqual(main.ago("en", now - 3 * 86400), "3 days ago")

    def test_trying_a_rule_that_does_not_exist(self):
        call = lambda args, admin=True: self.run_main("api.call", {"action": "test", "user": "admin", "admin": admin, "body": {"lang": "de", "args": args}})
        self.assertEqual(call({"rule": 5, "step": "play"}), {"error": "Diese Regel gibt es nicht."})
        self.assertEqual(call({"rule": 0, "step": "dance"}), {"error": "Diese Regel gibt es nicht."})
        self.assertEqual(call({"rule": "0", "step": "play"}), {"error": "Diese Regel gibt es nicht."})
        self.assertEqual(call({"rule": 1, "step": "stop"})["error"][:15], "Hat nicht gekla")  # the rule has no stop
        self.assertEqual(call({"rule": 0, "step": "play"}, admin=False), {"error": "Nur ein Admin kann die Aktionen testen."})
        self.assertEqual(self.run_main("api.call", {"action": "dance", "user": "a", "body": {}}), {"error": "Unknown action"})
        self.assertEqual(self.run_main("api.call", {"action": "toggle", "user": "", "body": {}}), {"error": "Unknown action"})


if __name__ == "__main__":
    unittest.main()
