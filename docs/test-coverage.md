# Test coverage

Where the tests stand and what they do not reach yet. Measured on 2026-12-06 (Windows, ffmpeg on
the PATH, so no server test skipped itself). How to measure again is at the end. Checks that only
real hardware can do are in [todo.md](todo.md#checks-on-real-hardware).

## Overview

| Part | Tests | Line coverage | Measured with |
| --- | --- | --- | --- |
| Server (Rust, `src/`) | 476 passed, 5 ignored (timings) | **87.6 %** (25 254 / 28 817) | `cargo llvm-cov` |
| Vue web app (`web-vue/`) | 575 in 53 files | **93.0 %** (5 872 / 6 314), branches 79.9 % | Vitest, v8 |
| App (Flutter, `clients/lichtspiel`) | 260 in 44 files | **55.4 %** (5 481 / 9 896) | `flutter test --coverage` |
| Plugins (Python, `plugins/`) | 235 in 15 plugins | 63–97 % per plugin | stdlib `trace` (see below) |
| Classic web app (`web/`) | none (lint and type check only) | – | – |

The app is the gap: the server and the Vue app are well covered, the Flutter app only about half.

## Server (Rust)

87.6 % of lines, 84.8 % of functions, 86.0 % of regions. The files with the most lines not run:

| File | Lines | Not run | Coverage | What is missing |
| --- | ---: | ---: | ---: | --- |
| `admin/selftest.rs` | 910 | 910 | 0 % | `--self-test` is only run by hand, never by `cargo test` or CI |
| `library/query.rs` | 1 031 | 182 | 82 % | filters and sorts no test asks for |
| `main.rs` | 181 | 166 | 8 % | start-up and command line (only reachable by starting the binary) |
| `server/matching.rs` | 1 289 | 159 | 88 % | |
| `server/background.rs` | 927 | 137 | 85 % | the endless loops around the rounds (the rounds themselves are tested) |
| `api/handlers/streaming.rs` | 644 | 115 | 82 % | streaming errors and ranges |
| `server/mod.rs` | 526 | 99 | 81 % | start-up of the server |
| `playback/transcode.rs` | 644 | 92 | 86 % | hardware encoders (VAAPI/QSV/NVENC) |
| `server/jobs.rs` | 1 022 | 88 | 91 % | |
| `library/scanner/scan.rs` | 454 | 83 | 82 % | |
| `api/actions.rs` | 656 | 73 | 89 % | |
| `connect/trakt.rs` | 728 | 67 | 91 % | |
| `playback/helper.rs` | 492 | 60 | 88 % | the transcode helper |
| `connect/app_release.rs` | 292 | 60 | 79 % | |

Lowest by share (files over 50 lines): `api/routes/connect.rs` 78 %, `connect/app_release.rs` 79 %,
`server/mod.rs` 81 %, `library/scanner/scan.rs` 82 %, `api/handlers/streaming.rs` 82 %,
`library/query.rs` 82 %, `data/db/library.rs` 83 %, `library/metadata/scores.rs` 83 %.

Ignored on purpose (timings, run with `--ignored`): `admin/plugins.rs` `stand_in_plugin`,
`data/store.rs` `save_cost`, `library/query.rs` `unwatched_filter_cost`, `library/scanner/tests.rs`
`rescan_lock_cost` and `folder_signature_on_50k_files`.

Without `selftest.rs` and `main.rs` the server is at about 90 %.

## Vue web app

93.0 % of lines, 89.3 % of statements, 81.9 % of functions, 79.9 % of branches. Every file is over
60 %. The most lines not run:

| File | Lines | Not run | Coverage |
| --- | ---: | ---: | ---: |
| `views/ItemView.vue` | 329 | 34 | 90 % |
| `components/ItemMenu.vue` | 210 | 31 | 85 % |
| `views/PlayerView.vue` | 641 | 26 | 96 % |
| `views/StatsView.vue` | 181 | 19 | 90 % |
| `views/LibrariesView.vue` | 154 | 19 | 88 % |
| `components/PlexSyncPanel.vue` | 100 | 17 | 83 % |
| `views/PlaylistView.vue` | 147 | 14 | 90 % |
| `components/PlayOnDialog.vue` | 76 | 14 | 82 % |
| `router.ts` | 47 | 12 | 74 % |

Lowest by share: `downloads.ts` 64 %, `router.ts` 74 %, `paged.ts` 81 %, `PlayOnDialog.vue` 82 %.
Branches (80 %) are the weakest measure here: error paths and empty states.

## App (Flutter)

55.4 % of lines. Every file in `lib/` is loaded by some test, but large screens are barely run:

| File | Lines | Not run | Coverage |
| --- | ---: | ---: | ---: |
| `screens/player.dart` | 1 192 | 1 175 | 1 % |
| `screens/playlists.dart` | 458 | 405 | 12 % |
| `screens/library.dart` | 722 | 402 | 44 % |
| `screens/detail.dart` | 735 | 341 | 54 % |
| `screens/settings.dart` | 435 | 287 | 34 % |
| `remote.dart` | 209 | 173 | 17 % |
| `screens/shell.dart` | 305 | 164 | 46 % |
| `screens/downloads.dart` | 182 | 151 | 17 % |
| `screens/edit.dart` | 352 | 126 | 64 % |
| `update.dart` | 137 | 109 | 20 % |
| `widgets/poster.dart` | 210 | 107 | 49 % |
| `screens/plugins.dart` | 361 | 96 | 73 % |
| `screens/users.dart` | 224 | 80 | 64 % |
| `screens/login.dart` | 120 | 72 | 40 % |
| `widgets/pick.dart` | 119 | 67 | 44 % |

Not run at all: `widgets/page_tint.dart`, `pip.dart`, `widgets/online_video.dart`,
`media_session.dart`, `widgets/player_clock.dart` (each 20–60 lines; mostly platform channels and
the player around mpv).

`test/player_test.dart` tests the player's logic, not the screen itself: the screen needs
media_kit, which does not run in `flutter test`. Getting it covered means putting the player behind
an interface a test can replace.

## Plugins (Python)

All 15 plugins have tests, and all pass. Coverage of each plugin's `main.py`:

| Plugin | Lines | Run | Coverage |
| --- | ---: | ---: | ---: |
| `nfo-reader` | 73 | 46 | **63 %** |
| `webhook-notify` | 64 | 50 | **78 %** |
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

The `coverage` package is not installed, so this was measured with the standard library's `trace`
(lines a test runs against the lines Python can run); it is close to, not the same as, `coverage.py`.

## Classic web app

`web/` (about 7 600 lines in `app.js`, `pages.js`, `player.js`, `dashboard.js`, `library.js`, …) has
no tests; `npm run check` lints and type-checks it. The Vue app at `/vue/` covers the same pages and
is tested.

## What is open, most useful first

1. **App player** (`screens/player.dart`, 1 %): the largest untested piece and the one users touch
   most. Needs the mpv player behind an interface, then widget tests for controls, tracks, the next
   episode and the error listener (see the first known problem in [todo.md](todo.md#known-problems)).
2. **App screens** `playlists.dart` (12 %), `downloads.dart` (17 %), `settings.dart` (34 %),
   `library.dart` (44 %), `login.dart` (40 %): plain widget tests against the fake API the other
   tests already use.
3. **App helpers** `remote.dart` (17 %) and `update.dart` (20 %).
4. **Server self-test** (`admin/selftest.rs`, 0 %): run `--self-test` in CI, or one test that calls
   it, so the 910 lines count and break the build when they fail.
5. **Server** `api/handlers/streaming.rs`, `library/query.rs`, `library/scanner/scan.rs`,
   `api/routes/connect.rs`: their error paths and rarely used filters.
6. **Plugins** `nfo-reader` (63 %) and `webhook-notify` (78 %).
7. **Vue** branches: `router.ts`, `downloads.ts`, `paged.ts`, `ItemMenu.vue`, `PlayOnDialog.vue`.

Not reachable by tests at all, only by hand: hardware encoders, Chromecast and casting from the app,
PiP and the media session on the phones, the relay. These are the
[checks on real hardware](todo.md#checks-on-real-hardware).

## Measuring again

| Part | Command |
| --- | --- |
| Server | `cargo llvm-cov --no-default-features --summary-only` (`--html` for a page per file) |
| Vue | `npx vitest run --coverage` in `web-vue` (`@vitest/coverage-v8` is installed) |
| App | `flutter test --coverage` in `clients/lichtspiel`, writes `coverage/lcov.info` (ignored by git) |
| Plugins | `pip install coverage`, then `python3 -m coverage run -m unittest discover -s plugins/<name>` and `python3 -m coverage report` |
