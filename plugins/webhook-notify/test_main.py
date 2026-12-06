"""Tests for the webhook plugin: python3 -I -m unittest discover -s plugins/webhook-notify"""
import io
import json
import os
import sys
import threading
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main  # noqa: E402

SEEN = []  # (method, path, body) of every request the fake endpoint got


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        SEEN.append((self.command, self.path, body))
        if self.path == "/hang":
            time.sleep(5)
        if self.path == "/redir":
            self.send_response(302)
            self.send_header("Location", "/ok")
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Length", "100")
        self.end_headers()
        if self.path == "/drip":  # an answer that trickles out, one byte a second
            for _ in range(100):
                self.wfile.write(b"x")
                self.wfile.flush()
                time.sleep(1)
        else:
            self.wfile.write(b"x" * 100)

    do_GET = do_POST = answer


class SendTest(unittest.TestCase):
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

    def test_address_without_scheme_is_skipped_and_the_others_still_get_it(self):
        err = io.StringIO()
        with redirect_stderr(err):
            sent = main.send(["example.com/hook", self.base + "/ok"], {"text": "hi"})
        self.assertEqual(sent, 1)
        self.assertEqual([p for _, p, _ in SEEN], ["/ok"])
        self.assertIn("example.com/hook", err.getvalue())

    def test_slow_addresses_do_not_hold_up_the_others_or_the_deadline(self):
        start = time.monotonic()
        with redirect_stderr(io.StringIO()), mock.patch.object(main, "DEADLINE", 2):
            sent = main.send([self.base + "/hang", self.base + "/hang", self.base + "/drip", self.base + "/ok"], {"text": "hi"})
        self.assertLess(time.monotonic() - start, 3.5)
        self.assertEqual(sent, 1)
        self.assertIn("/ok", [p for _, p, _ in SEEN])

    def test_deadline_stays_under_the_plugin_time_limit(self):
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "plugin.json")) as f:
            limit = json.load(f)["timeout_seconds"]
        self.assertLessEqual(main.DEADLINE, limit - 2)

    def test_a_redirect_is_not_counted_as_sent(self):
        err = io.StringIO()
        with redirect_stderr(err):
            sent = main.send([self.base + "/redir"], {"text": "hi"})
        self.assertEqual(sent, 0)
        self.assertEqual([(m, p) for m, p, _ in SEEN], [("POST", "/redir")])
        self.assertIn("/ok", err.getvalue())


class PrivacyTest(unittest.TestCase):
    def run_main(self, msg):
        got = {}
        out = io.StringIO()
        with mock.patch.object(main, "send", lambda urls, body: got.setdefault("body", body) and 1), \
                mock.patch("sys.stdin", io.StringIO(json.dumps(msg))), redirect_stdout(out):
            main.main()
        return got["body"]

    def test_invite_link_and_code_are_not_sent(self):
        data = {"by": "admin", "email": "a@b.c", "url": "https://x/invite/SECRET", "code": "SECRET", "note": "hi"}
        body = self.run_main({"event": "user.invited", "data": data, "settings": {"urls": ["http://h"], "events": ["user.invited"]}})
        self.assertNotIn("SECRET", json.dumps(body))
        self.assertNotIn("a@b.c", json.dumps(body))
        self.assertEqual(body["data"]["by"], "admin")

    def test_discord_message_does_not_name_the_invited_email(self):
        data = {"by": "admin", "email": "a@b.c", "url": "https://x/invite/SECRET"}
        body = self.run_main({"event": "user.invited", "data": data,
                              "settings": {"urls": ["http://h"], "events": ["user.invited"], "discord_style": True}})
        self.assertNotIn("a@b.c", json.dumps(body))
        self.assertNotIn("SECRET", json.dumps(body))

    def test_only_an_admin_can_send_the_test_message(self):
        sent = []
        for admin in (False, True):
            out = io.StringIO()
            with mock.patch.object(main, "send", lambda urls, body: sent.append(body) or 1),                     mock.patch("sys.stdin", io.StringIO(json.dumps({"event": "api.call", "data": {"action": "test", "admin": admin},
                                                                   "settings": {"urls": ["http://h"]}}))), redirect_stdout(out):
                main.main()
            if not admin:
                self.assertIn("error", json.loads(out.getvalue()))
                self.assertEqual(sent, [])
        self.assertEqual(len(sent), 1)


class MessageTest(unittest.TestCase):
    def run_main(self, msg):
        """(what was sent to which addresses, what the plugin answered the server)."""
        sent = []
        out = io.StringIO()
        with mock.patch.object(main, "send", lambda urls, body: sent.append((list(urls), body)) or len(urls)),                 mock.patch("sys.stdin", io.StringIO(json.dumps(msg))), redirect_stdout(out):
            main.main()
        return sent, json.loads(out.getvalue())

    def test_an_event_not_chosen_in_the_settings_is_skipped(self):
        sent, answer = self.run_main({"event": "playback.started", "data": {"user": "lizzie"}, "settings": {"urls": ["http://h"], "events": ["library.item.added"]}})
        self.assertEqual(sent, [])
        self.assertEqual(answer, {"skipped": "playback.started"})
        sent, answer = self.run_main({"event": "playback.started", "data": {}, "settings": {"urls": ["http://h"]}})
        self.assertEqual(sent, [])

    def test_each_event_is_told_in_words_with_its_data(self):
        cases = [
            ("library.item.added", {"title": "Heat"}, "New in the library: Heat"),
            ("playback.started", {"user": "lizzie", "id": 5}, "lizzie started watching item 5"),
            ("playback.watched", {"user": "lizzie", "id": 5}, "lizzie finished item 5"),
            ("user.joined", {"username": "bo"}, "bo joined the server"),
            ("library.scan.finished", {"added": 3, "removed": 0}, "Scan finished: 3 added, 0 removed"),
            # What the data lacks is a "?", an event without words its name.
            ("library.item.added", {}, "New in the library: ?"),
            ("disk.low", {"free_percent": 4}, "disk.low"),
        ]
        for event, data, text in cases:
            sent, answer = self.run_main({"event": event, "data": data, "settings": {"urls": ["http://h"], "events": [event]}})
            self.assertEqual(answer, {"ok": True, "sent": 1, "text": text}, event)
            self.assertEqual(sent, [(["http://h"], {"event": event, "text": text, "data": data})])

    def test_addresses_written_as_one_text_are_split_at_the_commas(self):
        sent, answer = self.run_main({"event": "user.joined", "data": {"username": "bo"},
                                      "settings": {"urls": " http://a/hook , ,https://b/hook", "events": ["user.joined"], "discord_style": True}})
        self.assertEqual(sent, [(["http://a/hook", "https://b/hook"], {"content": "bo joined the server"})])
        self.assertEqual(answer["sent"], 2)

    def test_the_admin_test_message(self):
        sent, answer = self.run_main({"event": "api.call", "data": {"action": "test", "admin": True}, "settings": {"urls": ["http://h"]}})
        self.assertEqual(answer["text"], "Test message from Lichtspiel")
        self.assertEqual(len(sent), 1)

    def test_data_that_cannot_be_put_into_the_words_gives_the_event_name(self):
        sent, answer = self.run_main({"event": "library.scan.finished", "data": {"added": {"nested": 1}, "removed": 2},
                                      "settings": {"urls": [], "events": ["library.scan.finished"]}})
        self.assertTrue(answer["text"].startswith("Scan finished"))
        with mock.patch.dict(main.WORDS, {"user.joined": "{username:>{width}}"}):
            sent, answer = self.run_main({"event": "user.joined", "data": {"username": "bo"}, "settings": {"urls": [], "events": ["user.joined"]}})
        self.assertEqual(answer["text"], "user.joined")


if __name__ == "__main__":
    unittest.main()
