# To do

What is still open: checks on real hardware, known problems, and ideas. When something is done,
take it off this list (the commit and [features.md](features.md) say what was built). Build, test
and conventions are in [development.md](development.md).

## Checks on real hardware

- [ ] **NAS:** the dashboard shows "hw" for a converted video (Jellyfin's ffmpeg,
  `jellyfin-ffmpeg7`, since 2026-11-20), and a converted video plays. If it fails, going back is
  one commit (the old `apt-get install` line in the `Dockerfile`).
- [ ] **Transcode helper:** the Windows PC (RTX 3070, a current ffmpeg) as helper for the NAS: the
  settings page says "reachable, converting with nvenc", a converted video plays in the browser
  (HLS) and in an app (MP4 stream), the dashboard says "on the transcode helper", and with the
  helper switched off the NAS converts again. Tried so far on the PC alone: the helper converts with
  NVENC (ffmpeg 9.1), not yet together with the NAS.
- [ ] **Relay:** Lichtspiel on the relay computer is updated, and remote access still works.
- [ ] **macOS app:** an `https://` address that only speaks http falls back to http on the home
  network, and does **not** fall back when the server is reached from outside.
- [ ] **macOS Release build:** no `get-task-allow` any more:
  `codesign -d --entitlements :- Lichtspiel.app`.
- [ ] **Browser:** ticket renewal during a playback of more than 6 hours.
- [ ] **Chromecast:** a movie played as it is and a converted one with a seek, subtitles on the TV
  (moved for the converted stream), pause / volume from the browser, and the next episode at the end.
- [ ] **Chromecast in the app** (since 2026-11-26, only tried against a pretend TV in
  `test/cast_test.dart`): the cast button shows up on Windows, Android and iPhone (iOS asks for the
  local network), a movie and an episode play on the TV with a seek and a subtitle, the next
  episode follows, **Stop casting** goes on in the app at the same place.
- [ ] **App player:** with a quality other than "Original", a failed HLS segment does not bring up
  the error screen (see the first known problem).

## Known problems

- **Minor player errors bring up the error screen** (app). media_kit passes many mpv log lines on as
  errors, and some are recoverable: one failed HLS segment (a `tcp:` line) could show
  "Wiedergabe fehlgeschlagen" although mpv would carry on. Since 2026-11-21 an error during
  playback is ignored when the position moves on by at least 1.5 s within 3 s
  (`clients/lichtspiel/lib/screens/player.dart`, the error listener). Not yet tried with a real
  failed segment.
- **dart:io can't close a socket stuck in a TLS handshake** (`clients/lichtspiel/lib/api.dart`, a
  `shortcut:` comment). One leaked socket per failed try; nothing simple in dart:io today, revisit
  when it gains a handshake timeout.
- **Flutter after 3.47.9 deprecates `package:flutter/material.dart`** (app) for
  `package:material_ui/material_ui.dart`: `flutter analyze` then reports every file that imports it
  (37 on 2026-11-22) and fails. GitHub CI is held at 3.47.9 (`flutter-version` in
  `.github/workflows/ci.yml`). Before updating Flutter: switch the imports to `material_ui` (add it to
  `pubspec.yaml`), then raise the version in `ci.yml`.

## Ideas

Collected on 2026-11-22.

### Server

- **Convert ahead:** for a title that only plays converted (Chromecast, on the road), the server
  makes a fitting version in the maintenance window, so the NAS has nothing to do while playing
  (by hand this is **Optimize** in a title's "⋯" menu).
- **Quality check:** the Library doctor reports movies in low resolution or without a German audio
  track; with Radarr it could ask for a better version.

### Metadata: what Jellyfin does better

Collected on 2026-12-06.

- **More pictures next to the videos:** today only the poster is read (`find_poster` in
  `src/library/scanner/sidecars.rs`). Also read backgrounds (`fanart.jpg`, `backdrop.jpg`), logos
  (`logo.png`, `clearlogo.png`), season posters (`season01-poster.jpg`, `Season 1/poster.jpg`) and
  episode pictures (`<episode>-thumb.jpg`), as tinyMediaManager and Kodi leave them. Pictures
  chosen by hand stay.
- **NFO files built in, read and written:** the `nfo-reader` plugin only reads title, plot, year,
  genres, rating, age rating and studio. Read the rest too (cast, ids for matching, episode
  details), and write `.nfo` files on request, so the details move with the files to Kodi or a
  new install.
- **Sources per library:** switch each details source (Wikidata / Wikipedia, TMDB, TVmaze, OMDb,
  plugins) on or off and set their order, per library.
- **Music details online:** today only the files' tags are read. Artist pictures and biographies,
  album covers and release dates from MusicBrainz / Cover Art Archive (or TheAudioDB).

### App: what the Vue web app has and the app not yet

Collected on 2026-11-26; less important, most of it is set up once in the browser.

- **Picture in picture** for the player on iOS (Android has the system's small window, Windows and macOS
  the app's own window made small and kept on top; mpv has no system small window on iOS).
- **Edit several titles at once** (Vue's `BulkEdit.vue`; the app selects several but edits one).
- **Own settings:** Trakt's own panel (connect, sync, `/api/trakt/*`), webhooks with a test call.
- **Admin:** Plex sync, import from the old server, a folder picker when adding a library
  (`/api/browse`), refreshing IMDb ratings, a test mail, uploading a plugin, the activity panel with
  cancelling a job (`/api/activity`, `/api/job/cancel`), the API documentation page.
- **Sign-in:** first setup of a new server, forgot / reset password, confirming another device's
  sign-in code (`/api/link/confirm`).

### From earlier

- **Smart collections:** Trakt lists, Kometa's poster overlays, and home rows for collections.
- **Letterboxd import in the app:** the app shows the panel, but the export file can only be
  uploaded in the web page.

### Parked

- **Cinema trailers** before a movie — undecided, see the options discussed on 2026-11-05.
- **Photos, live TV and DVR** — not needed for now; the plan is in
  [plans/photos-and-live-tv.md](plans/photos-and-live-tv.md).
