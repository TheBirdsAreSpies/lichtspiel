# Test coverage

Where the tests stand and what they do not reach yet. Measured on 2026-12-06 (Windows, ffmpeg on
the PATH, so no server test skipped itself). How to measure again is at the end. Checks that only
real hardware can do are in [todo.md](todo.md#checks-on-real-hardware).

## Overview

| Part | Tests | Line coverage | Measured with |
| --- | --- | --- | --- |
| Server (Rust, `src/`) | 507 passed, 5 ignored (timings); `--self-test` in CI | **89.4 %** (26 342 / 29 449) | `cargo llvm-cov` |
| Vue web app (`web-vue/`) | 611 in 57 files | **94.1 %** (5 962 / 6 335), branches 83.0 % | Vitest, v8 |
| App (Flutter, `clients/lichtspiel`) | 605 in 80 files | **96.6 %** (9 616 / 9 953) | `flutter test --coverage` |
| Plugins (Python, `plugins/`) | 247 in 15 plugins | 79–98 % per plugin | stdlib `trace` (see below) |
| Classic web app (`web/`) | none (lint and type check only) | – | – |

## Server (Rust)

89.4 % of lines (measured again 2026-12-07). The files with the most lines not run:

| File | Lines | Not run | Coverage | What is missing |
| --- | ---: | ---: | ---: | --- |
| `admin/selftest.rs` | 921 | 914 | 1 % | run by `--self-test` (a job of its own in GitHub's CI), not by `cargo test` |
| `main.rs` | 181 | 166 | 8 % | start-up and command line (only reachable by starting the binary) |
| `server/background.rs` | 966 | 137 | 86 % | the endless loops around the rounds (the rounds themselves are tested) |
| `server/matching.rs` | 1 356 | 117 | 91 % | the worker that looks titles up one after another, rare turns of a match online |
| `api/handlers/streaming.rs` | 730 | 103 | 86 % | starting ffmpeg and the transcode helper for real |
| `server/mod.rs` | 526 | 98 | 81 % | start-up of the server |
| `playback/transcode.rs` | 644 | 92 | 86 % | hardware encoders (VAAPI/QSV/NVENC) |
| `server/jobs.rs` | 1 022 | 72 | 93 % | |
| `library/scanner/scan.rs` | 454 | 70 | 85 % | an extra moving to another movie while both stay, a gone file in a folder that cannot be reached |
| `playback/helper.rs` | 492 | 60 | 88 % | the transcode helper |
| `library/query.rs` | 1 221 | 59 | 95 % | the leaf index for shows |
| `connect/trakt.rs` | 775 | 46 | 94 % | the loop that starts a sync every few minutes |

Lowest by share (files over 50 lines): `server/mod.rs` 81 % (start-up), `library/scanner/scan.rs` 85 %,
`api/routes/public.rs` 85 %, `server/background.rs` 86 %. `data/db/library.rs` is at 100 %,
`library/metadata/scores.rs` at 93 % (the IMDb ratings file goes through the fake internet like every other
download). `api/actions.rs` is at 98 % (optimizing runs with the real ffmpeg; the tests with a stand-in
ffmpeg only run on Unix), `api/related.rs` at 98 % and `admin/maintenance.rs` at 96 %. `connect/app_release.rs` is at 94 % (handing
out the app; a look in the background is left out, as it runs in a thread of its own, past the fake GitHub).

Ignored on purpose (timings, run with `--ignored`): `admin/plugins.rs` `stand_in_plugin`,
`data/store.rs` `save_cost`, `library/query.rs` `unwatched_filter_cost`, `library/scanner/tests.rs`
`rescan_lock_cost` and `folder_signature_on_50k_files`.

Without `selftest.rs` and `main.rs` the server is at about 91 %. The self-test (`--self-test`) starts a
real server with made-up videos and uses every feature through the HTTP API; GitHub's CI runs it as the
job "Server self-test" and keeps its report and pictures. The NAS deploy does not run it (it would add a
minute to every deploy).

## Vue web app

94.1 % of lines, 90.9 % of statements, 84.4 % of functions, 83.0 % of branches. Every file is over
70 %. The most lines not run:

| File | Lines | Not run | Coverage |
| --- | ---: | ---: | ---: |
| `views/PlayerView.vue` | 641 | 26 | 96 % |
| `components/ItemMenu.vue` | 211 | 21 | 90 % |
| `views/ItemView.vue` | 326 | 19 | 94 % |
| `views/LibrariesView.vue` | 154 | 19 | 88 % |
| `components/PlexSyncPanel.vue` | 100 | 17 | 83 % |
| `views/PlaylistView.vue` | 147 | 14 | 90 % |
| `router.ts` | 47 | 12 | 74 % |

`router.ts` only misses the pages' lazy imports (its branches are at 98 %). Branches (83 %) are the
weakest measure here: `PlexSyncPanel.vue` (72 %), `App.vue` (74 %) and `LibrariesView.vue` (77 %) are
the lowest; `StatsView.vue` and `DashboardView.vue` are at 88 % since `stats-more.test.ts` and
`dashboard-more.test.ts`.

## App (Flutter)

96.6 % of lines (measured 2026-12-07). Every file in `lib/` is loaded by some test. The most lines not run:

| File | Lines | Not run | Coverage |
| --- | ---: | ---: | ---: |
| `screens/player.dart` | 1 210 | 77 | 94 % |
| `pip.dart` | 53 | 41 | 23 % |
| `widgets/online_video.dart` | 34 | 34 | 0 % |
| `cast.dart` | 219 | 22 | 90 % |
| `screens/detail.dart` | 725 | 16 | 98 % |
| `screens/edit.dart` | 354 | 13 | 96 % |
| `screens/dashboard.dart` | 389 | 13 | 97 % |
| `screens/smart.dart` | 193 | 11 | 94 % |
| `screens/login.dart` | 121 | 11 | 91 % |
| `widgets/tv_field.dart` | 93 | 11 | 88 % |

`widgets/page_tint.dart` and `screens/home.dart` are at 100 %, `discovery.dart` at 97 % (only the socket's
error handler is left) (`page_tint_test.dart`, `home_test.dart`, `discovery_search_test.dart`). The tint reads real pictures from a small HTTP server on the
loopback (`NetworkImage` goes through `dart:io`, which flutter_test answers with a 400: the test sets
`HttpOverrides.global` to null and lets the pictures load in `tester.runAsync`). The search for servers is
sent to a UDP socket of the test's own (`searchAt`); that socket sends its answers again when `send` gives 0
(sent quickly one after another, a packet can be refused).

`update.dart`, `screens/person.dart`, `screens/playlists.dart` and `screens/shell.dart` are at 100 %, `main.dart`
at 89 % (`update_more_test.dart`, `person_more_test.dart`, `playlists_extra_test.dart`, `main_more_test.dart`).
What `main.dart` leaves is `main()` itself (media_kit and the platform's start). The offer of a newer app at
the start is tested with `AppUpdate.debugVersion` in place of the version the build was given
(`LICHTSPIEL_VERSION`).

`screens/libraries.dart`, `screens/settings.dart` and `screens/stats.dart` are at 100 %, `screens/library.dart`
at 99 % and `cast.dart` at 90 % (`libraries_more_test.dart`, `settings_more_test.dart`,
`stats_screen_test.dart`, `library_extra_test.dart`, `cast_more_test.dart`). What `cast.dart` leaves is the
search for Chromecasts (`CastFinder`): its mDNS platform channel never answers in a test, so it waits forever.

`screens/downloads.dart` is at 100 %, `widgets/spotlight.dart`, `remote.dart` and `screens/detail.dart` at
98–99 % (`downloads_more_test.dart`, `spotlight_widget_test.dart`, `remote_more_test.dart`,
`playlists_more_test.dart`, `detail_play_test.dart`). Saving a file into the Downloads folder is tested
against a folder of the test's own (`downloadDir`); `getDownloadsDirectory` refuses on anything but a Mac.
A title's page needs the theme music off in its tests (`themeMusic: false`), else it opens a real media_kit
player.

`screens/plugins.dart` and `screens/calendar.dart` are at 100 %, `screens/shell.dart` at 99 % and
`theme_music.dart` at 97 % (`plugins_more_test.dart`, `calendar_screen_test.dart`, `shell_more_test.dart`,
`theme_music_test.dart`). The theme music runs over the stand-in for mpv
(`ThemeMusic.makePlayer`); a TV's menu at the side is tested with `onTv` set, the shell put in after the
app's first frame as after signing in (else the route's focus moves after the remote was sent into the page).

`edit.dart`, `users.dart`, `watchlist.dart`, `widgets/poster.dart` and `widgets/pick.dart` are at 95–100 %
(`edit_more_test.dart`, `users_more_test.dart`, `watchlist_test.dart`, `poster_test.dart`,
`pick_more_test.dart`). `i18n_complete_test.dart` checks that every text written out in a `tr()` call
has its German text (a short list of texts that read the same in German is in the test).

Not run at all, or hardly: `widgets/online_video.dart` (0 %) and `pip.dart` (23 %): platform channels and the
picture around mpv.

The player screen is tested over a stand-in for mpv (`test/support/mpv.dart`): the test sets
`PlayerScreen.makePlayer` to a media_kit `Player` over a fake `PlatformPlayer`, and
`PlayerScreen.debugNoVideo` leaves out the `Video` widget (it needs a real texture) and media_kit's
own controls, keeping the app's buttons and keys, the mouse over the picture, the chapter marks and the
seek bar's tip. `player_screen_test.dart` covers playing and going on; `player_more_test.dart` the settings menu (quality, speed, sound, subtitles and their timing,
chapters, night mode, sleep timer), the keys and a TV remote's scanning, pre-rolls, "Previously on",
watching together, a song's words and casting to the pretend Chromecast in `test/support/tv.dart`
(over a real local connection, driven with `tester.runAsync`; `FakeTv.refuse` makes it refuse a video);
`player_desktop_test.dart` the mouse on a computer (the seek bar's time, chapter and still, the chapter marks,
the sleep timer switched off). flutter_test pretends to be Android, so that file runs as Windows
(`TargetPlatformVariant.only(TargetPlatform.windows)`). What stays untested is the picture itself: media_kit's
controls over a real video (with the time under the bar on phones), PiP and its small window's buttons, and
the subtitle styling. Watching together waits three seconds of real time after joining before it tells the
room anything, which the tests leave out.

Two traps in these tests: cancelling a media_kit stream finishes in the root zone, which the test's
clock does not run (`tester.runAsync` lets it); and what the pretend TV says arrives in the zone it was
connected in, so it is connected inside `FakeServer.run`.

## Plugins (Python)

All 15 plugins have tests, and all pass. Coverage of each plugin's `main.py`:

| Plugin | Lines | Run | Coverage |
| --- | ---: | ---: | ---: |
| `webhook-notify` | 39 | 31 | 79 % |
| `cleanup` | 305 | 247 | 81 % |
| `letterboxd-sync` | 637 | 534 | 84 % |
| `subtitles` | 248 | 213 | 86 % |
| `smart-collections` | 690 | 600 | 87 % |
| `anime-details` | 181 | 159 | 88 % |
| `push-notify` | 458 | 402 | 88 % |
| `wishlist` | 707 | 620 | 88 % |
| `library-doctor` | 399 | 360 | 90 % |
| `new-digest` | 619 | 568 | 92 % |
| `wrapped` | 274 | 256 | 93 % |
| `scrobble-more` | 383 | 356 | 93 % |
| `smart-home` | 256 | 240 | 94 % |
| `letterboxd-import` | 412 | 399 | 97 % |
| `nfo-reader` | 61 | 60 | 98 % |

The `coverage` package is not installed, so this was measured with the standard library's `trace`
(lines a test runs against the lines Python can run); it is close to, not the same as, `coverage.py`.
`trace` does not follow threads: the lines `webhook-notify` misses are the sending threads, which its
tests run against a local endpoint.

## Classic web app

`web/` (about 7 600 lines in `app.js`, `pages.js`, `player.js`, `dashboard.js`, `library.js`, …) has
no tests; `npm run check` lints and type-checks it. The Vue app at `/` covers the same pages and is
tested.

## What is open, most useful first

1. **App** `screens/login.dart` (91 %), `screens/home.dart` (90 %), `widgets/tv_field.dart` (88 %) and
   `discovery.dart` (74 %), as widget tests against the fake server in `test/support/server.dart`.
2. **App player**, the rest (88 %): the controls over a video and PiP need a device.
3. **Server** start-up (`main.rs`, `server/mod.rs`) and `connect/app_release.rs`.
4. **Vue** branches: `PlexSyncPanel.vue` (72 %), `App.vue` (74 %), `LibrariesView.vue` (77 %).

Not reachable by tests at all, only by hand: hardware encoders, a real Chromecast,
PiP and the media session on the phones, the relay. These are the
[checks on real hardware](todo.md#checks-on-real-hardware).

## Measuring again

| Part | Command |
| --- | --- |
| Server | `cargo llvm-cov --no-default-features --summary-only` (`--html` for a page per file) |
| Server self-test | `cargo run --release --no-default-features -- --self-test selftest/results.json` |
| Vue | `npx vitest run --coverage` in `web-vue` (`@vitest/coverage-v8` is installed) |
| App | `flutter test --coverage` in `clients/lichtspiel`, writes `coverage/lcov.info` (ignored by git) |
| Plugins | `pip install coverage`, then `python3 -m coverage run -m unittest discover -s plugins/<name>` and `python3 -m coverage report` |
