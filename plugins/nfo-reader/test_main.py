"""Tests for the NFO reader: python3 -I -m unittest discover -s plugins/nfo-reader"""
import io
import json
import os
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main  # noqa: E402


class NfoTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, rel, text):
        path = os.path.join(self.dir, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        return path

    def test_kodi_nfo_with_a_link_after_the_xml_is_read(self):
        path = self.write("movie.nfo", "<movie><title>Kodi</title><plot>good plot</plot><year>2001</year></movie>\n"
                                       "https://www.themoviedb.org/movie/603\n")
        self.assertEqual(main.read_nfo(path), {"title": "Kodi", "summary": "good plot", "year": 2001})

    def test_plain_nfo_still_works(self):
        path = self.write("movie.nfo", "<?xml version='1.0'?>\n<movie><title>Plain</title></movie>\n")
        self.assertEqual(main.read_nfo(path), {"title": "Plain"})

    def test_declared_encoding_is_used(self):
        path = os.path.join(self.dir, "movie.nfo")
        with open(path, "wb") as f:
            f.write("<?xml version='1.0' encoding='ISO-8859-1'?>\n<movie><title>Müller</title></movie>\n".encode("latin-1"))
        self.assertEqual(main.read_nfo(path), {"title": "Müller"})

    def test_utf16_nfo_is_read(self):
        path = os.path.join(self.dir, "movie.nfo")
        with open(path, "wb") as f:
            f.write("<?xml version='1.0' encoding='UTF-16'?>\n<movie><title>Ä Film</title></movie>\n".encode("utf-16"))
        self.assertEqual(main.read_nfo(path), {"title": "Ä Film"})

    def test_only_a_link_gives_nothing(self):
        self.assertIsNone(main.read_nfo(self.write("movie.nfo", "https://www.imdb.com/title/tt0133093/\n")))

    def test_episode_without_season_folder_looks_in_its_own_show_folder_first(self):
        ep = os.path.join(self.dir, "Show", "Show S01E01.mkv")
        got = main.candidates({"kind": "episode", "file": {"path": ep}})
        show = os.path.join(self.dir, "Show", "tvshow.nfo")
        root = os.path.join(self.dir, "tvshow.nfo")
        self.assertIn(show, got)
        self.assertLess(got.index(show), got.index(root) if root in got else len(got))

    def test_episode_in_season_folder_finds_tvshow_nfo_one_level_up(self):
        ep = os.path.join(self.dir, "Show", "Season 01", "Show S01E01.mkv")
        got = main.candidates({"kind": "episode", "file": {"path": ep}})
        self.assertIn(os.path.join(self.dir, "Show", "tvshow.nfo"), got)

    def run_main(self, item, settings=None, event="metadata.lookup"):
        """What the plugin answers the server for [item] (None: nothing)."""
        msg = json.dumps({"event": event, "data": item, "settings": settings or {}, "server": {}})
        out = io.StringIO()
        with mock.patch("sys.stdin", io.StringIO(msg)), mock.patch("sys.stdout", out):
            main.main()
        return json.loads(out.getvalue()) if out.getvalue().strip() else None

    def test_every_field_kodi_writes_is_read(self):
        path = self.write("movie.nfo", """<movie>
  <title> Heat </title><outline>Short.</outline><tagline>A Los Angeles crime saga</tagline>
  <premiered>1995-12-15</premiered><genre>Crime</genre><genre> </genre><genre>Drama</genre>
  <ratings><rating name="imdb"><value>8.31</value></rating></ratings>
  <mpaa>Rated R</mpaa><studio>Warner Bros.</studio>
</movie>""")
        self.assertEqual(main.read_nfo(path), {
            "title": "Heat", "summary": "Short.", "tagline": "A Los Angeles crime saga", "year": 1995,
            "genres": ["Crime", "Drama"], "rating": 8.3, "content_rating": "R", "studio": "Warner Bros.",
        })

    def test_the_plot_wins_over_the_outline_and_a_rating_that_is_no_number_is_left_out(self):
        path = self.write("movie.nfo", "<movie><plot>Long.</plot><outline>Short.</outline><rating>gut</rating><year>neunzehn</year></movie>")
        self.assertEqual(main.read_nfo(path), {"summary": "Long."})

    def test_a_movie_takes_its_own_nfo_without_the_title_unless_asked(self):
        video = self.write("Heat (1995)/Heat (1995).mkv", "")
        self.write("Heat (1995)/Heat (1995).nfo", "<movie><title>Heat</title><plot>Cops.</plot></movie>")
        self.write("Heat (1995)/movie.nfo", "<movie><plot>Not this one.</plot></movie>")
        item = {"kind": "movie", "file": {"path": video}}
        self.assertEqual(self.run_main(item), {"metadata": {"summary": "Cops."}})
        self.assertEqual(self.run_main(item, {"overwrite_title": True}), {"metadata": {"title": "Heat", "summary": "Cops."}})

    def test_movie_nfo_is_taken_when_the_file_has_none_of_its_own(self):
        video = self.write("Heat/Heat.mkv", "")
        self.write("Heat/movie.nfo", "<movie><plot>Cops.</plot></movie>")
        self.assertEqual(self.run_main({"kind": "movie", "file": {"path": video}}), {"metadata": {"summary": "Cops."}})

    def test_an_episode_borrows_only_genres_age_rating_and_studio_from_its_show(self):
        video = self.write("Dark/Season 01/Dark S01E01.mkv", "")
        self.write("Dark/tvshow.nfo", "<tvshow><title>Dark</title><plot>About the show.</plot><genre>Mystery</genre>"
                                      "<mpaa>FSK 16</mpaa><studio>Netflix</studio><rating>8.7</rating></tvshow>")
        got = self.run_main({"kind": "episode", "file": {"path": video}}, {"overwrite_title": True})
        self.assertEqual(got, {"metadata": {"genres": ["Mystery"], "content_rating": "FSK 16", "studio": "Netflix"}})

    def test_a_file_with_several_episodes_does_not_take_its_nfo(self):
        video = self.write("Show/Show S01E01-E02.mkv", "")
        self.write("Show/Show S01E01-E02.nfo", "<episodedetails><plot>The first one only.</plot></episodedetails>")
        self.assertIsNone(self.run_main({"kind": "episode", "file": {"path": video}, "extra": {"file_of": 7}}))

    def test_nothing_is_said_without_an_nfo_a_file_or_for_another_event(self):
        video = self.write("Heat/Heat.mkv", "")
        self.assertIsNone(self.run_main({"kind": "movie", "file": {"path": video}}))
        self.assertIsNone(self.run_main({"kind": "movie"}))
        self.write("Heat/Heat.nfo", "<movie><plot>Cops.</plot></movie>")
        self.assertIsNone(self.run_main({"kind": "movie", "file": {"path": video}}, event="playback.started"))
        # An nfo with only the title, which is kept: an answer without anything in it.
        self.write("Heat/Heat.nfo", "<movie><title>Heat</title></movie>")
        self.assertEqual(self.run_main({"kind": "movie", "file": {"path": video}}), {"metadata": {}})


if __name__ == "__main__":
    unittest.main()
