# Install and run

On a Synology with Container Manager, on any other Docker host, with automatic deploys from Gitea, or on Windows for trying it out. To reach the server from outside your home, see [remote-access.md](remote-access.md). Back to the [README](../README.md).

## Install on the Synology (Container Manager)

You need DSM 7.2 or newer with **Container Manager** installed (Package Center).

1. In **File Station**, create the folder `docker/lichtspiel` (it holds the server's
   database, settings and plugins). Your videos can stay where they are, e.g. in the shared
   folder `video` with sub-folders `Movies` and `TV Shows`.
2. Copy this whole `app` folder to the NAS, e.g. to `docker/lichtspiel-build`.
3. Open `docker-compose.yml` and check the two paths after `:-` in the first two `volumes:` lines:
   - `/volume1/docker/lichtspiel` → where the server keeps its data
   - `/volume1/video` → your videos (mounted read-only as `/media`)
   If you have no Intel graphics (or your model has none), delete the `devices:` lines.
   For hardware transcoding the server also needs the group of the graphics chip: put
   `LICHTSPIEL_GPU_GROUP=<number>` in a `.env` file next to `docker-compose.yml`, with the number
   from `ls -n /dev/dri` (the group of `renderD128`).
4. Container Manager → **Project** → **Create** → name `lichtspiel`, path
   `docker/lichtspiel-build`, "Use existing docker-compose.yml" → Next → Done.
   The first build takes 10–20 minutes on a NAS (it compiles the server).
5. Open `http://<your-nas-ip>:8484` in a browser. The first visit asks you to create the
   owner account.
6. **Libraries → Add library**: name "Movies", type Movies, folder `/media/Movies`; then
   "TV Shows", type TV shows, folder `/media/TV Shows`. The scan starts immediately and the
   details (plot, cast, posters) are downloaded in the background.
7. **Settings → Server → "Scan my library periodically"**: tick it so new files show up by
   themselves (it is off by default; the interval is hourly).
8. **Settings → Transcoder → Hardware acceleration** is **Automatic** by default: if the
   graphics chip works (most Synology "+" models with an Intel CPU) it is used, otherwise
   the processor. The panel says which one is in use. If video converted by the graphics
   chip looks blocky, tick **"Graphics chip: convert by quality instead of bitrate"**.
   HDR video (HDR10, HLG) that has to be converted is tone mapped to normal colours, so it does
   not look grey; switch it off with **"Convert HDR video to normal colours"** (it needs an
   ffmpeg with the `zscale` and `tonemap` filters). Dolby Vision profile 5 is not handled.

The Docker image was built and tested on an Intel/AMD (x86-64) computer: the full self-test
passes inside it, including converting video and downloading movie details. It was not
tried on a real Synology, so the graphics-chip conversion there is untested.

### Ready-made image instead of building

Each release is also published as an image for Intel/AMD and ARM:
`ghcr.io/thebirdsarespies/lichtspiel` (tags `latest`, a version like `0.2.0`, or `0.2` for its
fixes). It saves the 10–20 minutes of building. Put `LICHTSPIEL_IMAGE=ghcr.io/thebirdsarespies/lichtspiel:latest`
in the `.env` file next to `docker-compose.yml` (steps 2–3 stay the same), then over SSH in that folder:

```
docker compose pull
docker compose up -d --no-build
```

The same two lines update it to the newest release. Without `--no-build` Docker builds from the
source instead.

## Any other Docker host

Lichtspiel is an ordinary Docker image, so it runs on any machine with Docker and Docker Compose:
a Linux server, Unraid, TrueNAS, a QNAP, a Raspberry Pi 4/5 (64-bit) and so on. Only the defaults in
`docker-compose.yml` are made for a Synology (`/volume1/…`, user `1026:100`, group `101`); change
them in a `.env` file next to it instead of editing the file:

```
LICHTSPIEL_IMAGE=ghcr.io/thebirdsarespies/lichtspiel:latest   # leave out to build from the source
LICHTSPIEL_CONFIG=/srv/lichtspiel        # database, settings, plugins; the user below must own it
LICHTSPIEL_MEDIA=/srv/videos             # your videos, mounted read-only as /media
LICHTSPIEL_USER=1000:1000                # uid:gid the server runs as (`id` shows yours)
LICHTSPIEL_VIDEO_GROUP=1000              # a group that may read the videos (`ls -n` on the folder)
LICHTSPIEL_GPU_GROUP=105                 # the group of /dev/dri/renderD128 (`ls -n /dev/dri`)
LICHTSPIEL_PORT=8484
```

Then, in that folder:

```
mkdir -p /srv/lichtspiel && sudo chown 1000:1000 /srv/lichtspiel
docker compose pull && docker compose up -d --no-build   # or `docker compose up -d --build`
```

and open `http://<host>:8484`. Without an Intel/AMD graphics chip (no `/dev/dri`, e.g. a Raspberry
Pi) delete the `devices:` lines, otherwise the container does not start; videos are then converted
on the processor. Steps 5–8 of the Synology install (owner account, libraries, scanning, hardware
acceleration) are the same everywhere.

### Automatic build and deploy (Gitea)

`.gitea/workflows/deploy.yml` builds and starts a new version on the Synology after every push to
`main`: tests (`docker build --target test .`), the image, the container is replaced, then a health
check. If the new version does not become healthy, the previous one is started again and the run
fails (you get Gitea's usual mail). Run it by hand under *Actions → Build and deploy → Run workflow*.

It needs a Gitea runner (`act_runner`) with the label `nas` on the Synology that can use its
Docker (the same runner that deploys other projects there). The workflow uses these settings (Gitea: repository →
Settings → Actions → Variables); all are optional:

| Variable | Default | |
|---|---|---|
| `LICHTSPIEL_CONFIG` | `/volume1/docker/lichtspiel` | folder for the database and settings (`/config`) |
| `LICHTSPIEL_MEDIA` | `/volume1/video` | folder with the videos, mounted read-only as `/media` |
| `LICHTSPIEL_PORT` | `8484` | port on the Synology |
| `LICHTSPIEL_USER` | `1026:100` | the user the server runs as (uid:gid); it must own the config folder |
| `LICHTSPIEL_OLD_SERVER` | none | the old Plex server's data folder for the import, read-only as `/oldserver` |

The container itself is described only in `docker-compose.yml`: the workflow starts it from there with
`docker compose up` and fills in these variables. Everything else (the graphics chip under `devices:`,
the groups under `group_add:`, host networking) is changed in that file, and then applies to a manual
install and to the deploy alike. The group of the graphics chip is looked up by the workflow itself.
`LICHTSPIEL_DOCKER_ARGS` and `LICHTSPIEL_MEDIA_GROUPS` from earlier versions are no longer used; the
run warns while they are still set.

The container is called `lichtspiel` (Compose project `lichtspiel`); the workflow removes one with
that name and creates it again, with the data folder untouched. If you started Lichtspiel before as a
Container Manager project, delete that project (not the folder) so the two do not fight over the
name and the port. The runner needs `docker compose` or `docker-compose`; Container Manager brings it.
The first run takes 10–20 minutes (it compiles everything); later runs reuse the compiled
dependencies and take a few minutes.

## Run it on Windows (for trying it out)

1. Install **ffmpeg** (e.g. `winget install ffmpeg`) so `ffmpeg` and `ffprobe` are on the PATH,
   or set their full paths in Settings.
2. `cargo build --release` in this folder, then run `target\release\lichtspiel-server.exe`.
3. Open `http://localhost:8484`.

Data goes to a `data` folder next to where you start it. Options:

| Option | Environment variable | Meaning |
|---|---|---|
| `--data <folder>` | `LICHTSPIEL_DATA` | where the database, plugins and cache live |
| `--port <n>` | `LICHTSPIEL_PORT` | port (default 8484, or the one saved in Settings) |
| `--bind <address>` | `LICHTSPIEL_BIND` | network address to listen on (default all) |
| `--console` | | also open the optional desktop status window |
| `--no-browser` | | don't open the browser on the first start |
| `--tls-cert <file>`, `--tls-key <file>` | `LICHTSPIEL_TLS_CERT`, `LICHTSPIEL_TLS_KEY` | serve HTTPS with this certificate and key |
| `--relay` | | run as the relay instead (see "Reaching it from outside") |
| `--self-test <file.json>` | | builds test videos, runs every feature, writes a report |
| `--screenshot <file.png>` | | draws the status window and saves a picture |
| | `LICHTSPIEL_APP_REPO` | the GitHub repository the Android app at `/app.apk` comes from (`owner/name`, default `TheBirdsAreSpies/lichtspiel`); `off` fetches nothing and hands out only an APK put into `<data>/app/` |

## The app on your devices

Every GitHub release ([Releases](https://github.com/TheBirdsAreSpies/lichtspiel/releases)) has the
app for each system: `lichtspiel-X.Y.Z-android.apk`, `-windows.zip`, `-macos.zip` and
`-ios-unsigned.ipa`. The Gitea release of the same tag has the APK too, which is handy on the home
network. None of them is in a store, so each system wants one extra step the first time. After
signing in, type the server's address (e.g. `192.168.1.20:8484`) if it is not found by itself.

**The Android app from your own server:** `http://<server>:8484/app.apk` (no sign-in) is always the
newest one. The server fetches the APK of the newest GitHub release itself, keeps it in
`<data>/app/`, and looks for a newer one at most every 6 hours; when GitHub cannot be reached it
keeps handing out the one it has. Settings → Devices → **The app** in the web app shows that address
with a QR code for the phone. An APK put into `<data>/app/` by hand
(`lichtspiel-X.Y.Z-android.apk`, e.g. one built yourself) works too: the highest version wins.

### Android phone or tablet

1. Open `http://<server>:8484/app.apk` on the device (or scan the QR code under Settings → Devices in
   the web app), or tap the `.apk` on the release page.
2. Android asks whether the browser may install apps: allow it ("Install unknown apps"), go back,
   and tap **Install**. Play Protect may call it an unknown app: **Install anyway**.

### Fire TV

The Fire TV cannot open a GitHub page by itself, so it needs a small helper app. Its Silk browser
does not download files at all ("Download currently not possible"), not even `/app.apk`.

1. **Turn on the developer options:** Settings → My Fire TV → About, then press the select button on
   the device name seven times ("You are now a developer"). Older models already show
   **Developer options** under My Fire TV.
2. Install **Downloader** (by AFTVnews) from the Amazon Appstore (search "Downloader").
3. Settings → My Fire TV → Developer options → **Install unknown apps** → turn on Downloader (on older
   models: **Apps from Unknown Sources** → on).
4. In Downloader type the server's address with `/app.apk`, e.g. `http://192.168.1.20:8484/app.apk`
   (the web app shows it under Settings → Devices). It stays the same for every version, so save it
   as a favourite in Downloader for the next update. Downloader fetches it and asks to **Install**.
   Afterwards delete the APK when it offers to.
5. Lichtspiel is then under **Apps** (the three squares on the home screen); hold the select button on
   it → Move to put it in front.
6. **Signing in:** ▲/▼ move between the fields; the keyboard opens only when you press the select
   button on one, and ▲/▼ leave it again. Without typing a password: go down to **Sign in with a
   code**, and the TV shows a code and a QR code; type the code on a phone or computer that is
   signed in already (the web app's `/#/link`, or scan the QR code), and the TV signs in by itself.

From a computer it also works with `adb` (Android platform tools): Developer options → **ADB
debugging** on, the Fire TV's address is under About → Network, then
`adb connect 192.168.1.30` and `adb install -r lichtspiel-X.Y.Z-android.apk` (the file from
`http://<server>:8484/app.apk` or the release page).

**Updating** (phone and Fire TV): the app updates itself. A few seconds after it starts it asks
the server (`/api/app`) which APK it hands out; when that one is newer, it offers it ("A new version
of the app": **Update**, Later, or skip this version). **Update** loads the APK from the server with a
progress bar and opens Android's installer; the first time, Android sends you to *Install unknown
apps → Lichtspiel* to switch it on, and the update goes on by itself when you come back with Back.
Settings → Account → **The app** shows the version and looks again: the server then asks GitHub at once
(not only every six hours), and the app waits until it has fetched a newer APK, so it is offered the first time. The app knows its version only
in release builds (one built yourself is never asked at start). Installing the new APK over the old
one by hand, as above, works too; settings and downloads stay. On Windows, macOS and iOS the app
offers the newest GitHub release's page instead. That only works while the releases are signed with the same key. If Android says
"App not installed" or "conflicts with an existing package", the old one has a different signature:
uninstall it first (this removes the app's downloads) and install the new one.

### iPhone and iPad (AltStore or Sideloadly, from Windows)

The IPA is unsigned: a tool on the computer signs it with your Apple ID while installing it. A free
Apple ID is enough, with Apple's limits: the app runs for **7 days** and then has to be signed again
(the app's data stays), and at most three such apps can be on a device. A paid developer account
(99 €/year) makes it a year. Both tools need **iTunes and iCloud from Apple's website**, not the
versions from the Microsoft Store.

Once on the iPhone/iPad (iOS 16 or later): Settings → Privacy & Security → **Developer Mode** → on, and
restart. The switch only shows up after the first sideloaded app has been installed, so do this when
iOS refuses to open the app.

**AltStore** (renews the app by itself):

1. Install AltServer from [altstore.io](https://altstore.io) on the Windows PC; it sits in the tray.
2. Connect the iPhone by USB, tap **Trust** on it. In iTunes, tick "Sync with this iPhone over
   Wi-Fi" for the device (that is how AltServer finds it later without the cable).
3. AltServer in the tray → **Install AltStore** → your device, and sign in with your Apple ID.
4. On the iPhone: Settings → General → VPN & Device Management → your Apple ID → **Trust**.
5. Download `lichtspiel-X.Y.Z-ios-unsigned.ipa` on the iPhone (Safari, then it lands in Files), open
   AltStore → My Apps → **+** and pick it.

AltStore renews the apps in the background when the PC with AltServer is on and in the same Wi-Fi;
My Apps → **Refresh All** does it at once. An update: install the new IPA the same way.

**Sideloadly** (simpler, but renewing is up to you):

1. Install Sideloadly from [sideloadly.io](https://sideloadly.io), connect the iPhone by USB and
   tap **Trust**.
2. Drag the IPA into Sideloadly, type your Apple ID, **Start** (it may ask for the two-factor code).
3. On the iPhone trust the Apple ID as in step 4 above.

After 7 days the app no longer opens: do the same again (the data stays). Sideloadly can also
renew automatically over Wi-Fi while it runs ("Auto refresh" in its options).

On iPhone and iPad the app does not find servers by itself (that needs a permission from Apple it
does not have yet): type the address.

## A transcode helper on another computer

A NAS without a strong graphics chip can leave converting to another computer at home, for example a
Windows PC with an NVIDIA card. That computer runs the same Lichtspiel program as a **transcode
helper**: the server sends it each conversion for playback, the helper reads the video from the
server over the network (no shared folders or drive letters needed), converts it with its own ffmpeg
and graphics chip and sends the result back. Only conversions go there; a video that is only
repackaged (direct stream) stays on the server, as does everything else (scans, preview pictures,
intro and credits detection).

1. On the helper computer, install a current **ffmpeg** (`winget install Gyan.FFmpeg`). An old one
   (such as the 4.2 that comes with ImageMagick) may not be able to use a new graphics card.
2. Copy `lichtspiel-server.exe` there and start it, with a secret of your own:

   ```
   lichtspiel-server.exe --transcode-helper --helper-secret "a long secret"
   ```

   It listens on port 8486 (`--helper-listen 0.0.0.0:8486`), finds the graphics chip by itself
   (`--hw auto|none|vaapi|qsv|nvenc`, `--hw-device 1` for the second card) and prints the address to
   enter. Allow the port in the Windows firewall for the home network. `--ffmpeg C:\path\to\ffmpeg.exe`
   if ffmpeg is not on the PATH. Check with `ffmpeg -version` in a new window which one Windows
   finds: the system PATH comes before the user's, so an old ffmpeg there (ImageMagick, another
   program) wins over the new one. Move the new ffmpeg's folder to the top of the system PATH, or
   give it with `--ffmpeg`. The same works on Linux and macOS (`LICHTSPIEL_HELPER_SECRET` …
   as environment variables).
3. On the server: **Settings → Transcoder → Transcode helper**, enter its address
   (`http://192.168.1.50:8486`) and the secret. The page then says whether the helper answers and
   what it converts with; the dashboard marks streams converted there.

When the helper is off or can't be reached, the server converts itself again (it asks again after
10 seconds). The helper reads the video at the address its requests come from and the server's
port; if that does not work (Docker with another port mapping, a reverse proxy), enter the address
under **Address of this server for the helper**. Keep the helper in the home network only: whoever
knows the secret can make it run ffmpeg. Use the same Lichtspiel version on both; the settings page
warns when they differ.
