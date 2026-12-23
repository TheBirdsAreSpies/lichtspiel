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
- **iOS / macOS plugins without Swift Package Manager** (app): Flutter warns that a future version refuses
  them. Look here before raising the Flutter version in `.github/workflows/` (3.50.2). As of 2026-12-23:
  - media_kit_video 2.0.1 and media_kit_libs_ios_video 1.1.4 are the newest on pub.dev; the support is in
    media_kit's `main` since May 2026 but not published
    ([#1473](https://github.com/media-kit/media-kit/issues/1473)). Else: a fixed commit from GitHub, with
    playback tried on every platform.
  - flutter_inappwebview has it only in the beta (6.2.0-beta.3; 6.1.5 is the newest stable one). Changing
    means going over the patched Android copy in `clients/lichtspiel/third_party` again.

## Ideas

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
