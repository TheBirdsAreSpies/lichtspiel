# To do

What is still open: checks on real hardware, known problems, and ideas. When something is done,
take it off this list (the commit and [features.md](features.md) say what was built). Build, test
and conventions are in [development.md](development.md).

## Checks on real hardware

- [ ] **Transcode helper:** the Windows PC (RTX 3070, a current ffmpeg) as helper for the NAS: the
  settings page says "reachable, converting with nvenc", a converted video plays in the browser
  (HLS) and in an app (MP4 stream), the dashboard says "on the transcode helper", and with the
  helper switched off the NAS converts again. Tried so far on the PC alone: the helper converts with
  NVENC (ffmpeg 9.1), not yet together with the NAS.
- [ ] **macOS app:** an `https://` address that only speaks http falls back to http on the home
  network, and does **not** fall back when the server is reached from outside.
- [ ] **macOS Release build:** no `get-task-allow` any more:
  `codesign -d --entitlements :- Lichtspiel.app`.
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

### Metadata: what Jellyfin does better

Collected on 2026-12-06. Each comes with a switch for the owner in the server settings.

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

### Parked

- **Cinema trailers** before a movie — undecided, see the options discussed on 2026-11-05.
- **Photos, live TV and DVR** — not needed for now; the plan is in
  [plans/photos-and-live-tv.md](plans/photos-and-live-tv.md).
