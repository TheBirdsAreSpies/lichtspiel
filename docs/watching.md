# Watching

When a video counts as watched, credits and intro detection, theme music and deep analysis. Back to the [README](../README.md).

## When something counts as watched

A video counts as watched at **whichever comes first: 90 % or the start of
the end credits**. The credits are found in two ways:

1. a **chapter** in the file called "Credits", "End Credits", "Abspann", "Générique" …;
2. otherwise the server **looks at the picture** of the last part of the video (the last 30 %,
   1 to 15 minutes): end credits are a dark screen with a little bright text, for at least
   20 seconds. Only key frames are read, so a file takes seconds, not minutes. (Credits shown over moving
   pictures can be missed.)

Credits detection runs by itself: with **Settings → Scheduled tasks → Generate credits video markers** on "as a
scheduled task and when media is added" (the default) new files are checked within a minute;
on "as a scheduled task" once a day, started inside the maintenance window. To run it now, press **Detect credits** next to a library
on the **Libraries** page, or **Credits… → Detect credits again** on a movie or episode (API:
`POST /library/sections/{id}/credits`, `POST /library/metadata/{id}/credits`). The button of a
library takes only the videos not looked at yet; that of one movie, show or episode looks at all of
it again, and so does **⋯ → Detect credits again (all videos)** for a whole library (API: `?all=1`). Started by hand, it also lifts the pause an automatic run cancelled with ✕ leaves. A file that fails more than 3 times is not retried automatically, and libraries with
"Enable credits detection" off are skipped. You can always type the time yourself under
**Credits…** (e.g. `1:52:30`). Without a credits time, 90 % is used. **Settings → Mark videos
as watched** offers other choices.

## Theme music

A movie's or show's page plays its theme music quietly, over and over until you leave the page or start
playing (or just once: **Settings → Web → Theme music repeats**), and fades it out when you leave.
The music comes from a `theme.mp3` in its folder (also `theme-1.mp3`, or .m4a, .flac, .ogg, .wav,
.aac) next to the video, or for a show also one folder above a season folder. A show without such a
file gets its music from its own episodes: inside the maintenance window the server cuts the intro of
one episode (the first with a found intro of 10 s to 3 min, specials last) and keeps it as
`data/themes/{show}.m4a`. It is cut again only when that intro changes. Switch this off under
**Settings → Scheduled tasks → Theme music from show intros**. Turn the playing off under
**Settings → Web → Play theme music**. Browsers may need one click on the page first. While it plays,
the speaker button in the top bar mutes it; muted stays for the next pages in this browser until you
unmute it there.

The app plays it too: on a movie's or show's page, and on a season's or episode's page its
show's, so it goes on from the show down to an episode. It fades out when a video starts (and does not
start again on that page afterwards), on any other kind of page and when the app goes to the
background. **Settings → Playback → Theme music** turns it off or plays it only once, on that device.
While it plays, the speaker at the top of the page mutes it, also for the next pages, until you unmute it.

## Skip intro (TV shows)

The server finds a show's intro by **listening**: it reads the sound of the first 10 minutes
of every episode in a season and compares the episodes with each other. The stretch of sound
(longer than 20 seconds) that most episodes share is the intro, even when it starts at a
different time in each episode because of a cold open. While it plays, the player shows
**Skip intro**, which jumps to its end; the seek bar marks it in blue. Like **Skip credits**,
the button shows for 10 seconds when the intro begins, also when the other controls have faded
out; then it goes with them, and moving the mouse or tapping brings it back while the intro runs.

It needs at least two episodes of a season, and runs by itself like credits detection
(**Settings → Scheduled tasks → Generate intro video markers**, default "as a scheduled task and when media is
added"). To run it now, press **Detect intros** next to a TV library on the **Libraries** page
(API: `POST /library/sections/{id}/intros`, `POST /library/metadata/{id}/intros` for one show,
season or episode). The library's button takes only the seasons with an episode not looked at yet
(the same ones the activity panel lists as waiting), so it also starts an automatic run that was
cancelled with ✕; a show's or season's menu listens to all of it again, and **⋯ → Detect intros
again (all seasons)** the whole library (API: `?all=1`). When the waiting seasons
don't get their turn, the activity panel says why: paused (an automatic run was cancelled; the
server log says so too), waiting for details being downloaded, or for another running job. Each TV library has **Enable intro detection** to switch it off. When fewer
than half of a season's episodes share an intro, the season gets none. An
intro can also be set by hand with `PUT /library/metadata/{id}/markers` and
`{"intro": [start ms, end ms]}`.

### Skip recap ("Previously on")

Intro detection also finds **recaps**, the clips from earlier episodes at the start of an
episode. It compares the first 5 minutes of an episode in pieces of about 3 seconds with the
whole sound of the one or two episodes before it (for the first episode of a season: the last
one of the season before; specials are left out). When pieces from at least three places of the
earlier episodes, 12 seconds or more in all, follow each other closely, that stretch is the recap.
The earlier episodes' intro and credits don't count, so the shared intro is never taken for one.
While it plays, the player shows **Skip recap** (the same button as Skip intro), and the seek bar
marks it like the intro.

For this the server reads each episode's whole sound once (kept in `cache/intro` like the
intro prints), so the first run over a large library takes a while; it runs with intro detection
and is switched on and off with it. To be quicker it reads several episodes at a time, of DTS sound
only the core, and an automatic run first tries two episodes of a season of more than four: when
neither has a recap (and no episode of the season had one), the season counts as done, as a show
either has "previously on" or not. Detecting intros again for one show or season (its menu) looks
at every episode.

## The episode before and after

An episode's page has the episode before and after it at the right of the line above its title,
in both web apps (in the app: in the bar at the top): **‹** and **›** (the episode's name on the button),
and **≡** between them lists the season's episodes, the shown one ticked. They go across
seasons (the last episode of a season leads to the first of the next); specials (season 0) lead only
to other specials. Episodes whose file is missing and the other episodes of the same file (S01E04E05)
are skipped.

The same place has, on every title's page, a button for the title's **background**, which steps
through three looks: the picture dimmed behind the whole page, still while the page scrolls (as in
Plex); the picture at the top only, scrolling with the page and fading into it; or no picture but its
colours, one in each corner, darkened (lightened in the light theme) behind the whole page, as Plex
does with its picture off (from the poster if the title has no background picture). The choice holds
for every movie and show (kept in the browser for both web apps, in the app on the device). It also has, where there
is a cast, a slider for the size of its pictures (kept in the browser for both web apps, in the app
on the device; on a phone the app leaves it out).

## What happened so far

Back to a show after a break of **14 days or more** (nothing of it watched in that time), the
next episode's page has **What happened so far** next to Play, in the web app and the app. It
plays the last 3 minutes of the episode before up to its credits (or its end), then goes straight
on to the episode, where you left it if you had begun it. **On to the episode ▸** jumps there at
once. Nothing of this counts for the episode before: no progress, no viewing, no history. It needs
that episode to be watched; for the first episode of a season it is the last one of the season
before (specials are left out). In the item details it is the field `catchUp`: `{"id", "from",
"to"}` in ms, with `parentIndex`, `index` and `title` of that episode.

## Sound and subtitles for a movie or show

A movie's or episode's page has **Audio** and **Subtitles** under its buttons, showing what it will
play with; a click chooses another track (in both web apps and the app). The choice holds for the
whole movie or show: every episode starts with it. It is kept by language ("German", "English,
forced", "German, SDH"), so an episode whose tracks are in another order still gets the right one;
an episode without that language plays as if nothing was chosen. Switching the sound or subtitles in
the player is kept the same way. The choice is saved on the server for each person, so it is the same
on every device and app. Without one, Settings → Playback decides as before (preferred audio language,
the subtitle language picked last, the subtitle mode). Tracks without a language cannot be kept.

For the API: `PUT /api/items/{id}/tracks` `{"audio": "de", "subtitle": "off" | "en" | "en:forced" |
"en:sdh"}` (an episode's or season's id means its show), and a movie's or episode's details have
`trackPick: {"audio", "subtitle"}` once something was chosen.

## Subtitle timing

A subtitle file made for another release is often a few seconds off, or drifts because it was made
for 25 instead of 23.976 frames per second. The server fixes that by **listening**: it finds the
stretches where someone speaks and moves (and if needed stretches) the subtitle's lines onto them.
It only applies a result it is sure of; the file itself is never changed, the server sends the
lines moved, to the web app and the app alike.

- **By itself:** every subtitle file next to a video (or in `<data>/subtitles/`) is listened to
  once, one video per minute inside the maintenance window (with "as a scheduled task and when media is
  added" those of new videos right away), and a file the **Subtitles** plugin downloads right away. A file less than 0.2 s off is left alone, and so is one whose timing was
  set before. Choose when, or "never", under **Settings → Scheduled tasks → Synchronize subtitle files with
  the sound**. The log says which files were moved and by how much.
- **By hand (admins):** in the player's subtitle menu, *Synchronize with the sound*, *Earlier /
  Later by 0.5 s* and *Reset timing* (API: `POST /library/parts/{id}/subtitles/{n}/sync`,
  `PUT …/timing`).

The same works for a text subtitle inside the video file (not for picture subtitles such as PGS); the app then
gets it from the server instead of from the file.

A timing belongs to its file: when another subtitle file is added or one taken away, it stays with
the file it was set for.

## Deep analysis

The bitrate of a file is only its average: a busy scene can need far more for a while, and a
player with only a little video stored ahead of it then stops to wait. **Deep analysis**
(*Ausführliche Analyse*) reads every packet of the file, without decoding anything, and plays them
back on paper. For eight connection speeds, from 5 to 500 Mbit/s, it finds the lowest speed at which
the player's store never runs empty. The player's store holds 7.2 seconds of the connection, and
playback starts after 5 seconds of filling it.

It only matters when a stream has a speed limit (a quality chosen in the player, or the limit for
people outside the home network). A video is sent as it is when the measured speed plus 5 % fits the
limit. A video that was not analyzed is taken to need twice its bitrate, so it is converted sooner.
On the home network without a limit it changes nothing.

Run it with **Deep analysis** in the menu of a video or a library, or turn on **Settings → Scheduled
tasks → Run deep analysis** (off by default): one video at a time inside the
maintenance window, the latest changed first, and again when a file changes. It reads every file
completely, so a large library keeps the disks busy for a long time. **Media info** shows the result
under *Connection speed needed*, next to all details of the picture, sound and subtitles (level, frame rate,
colours, bitrate of each track …), of every part and version, read from the files when it is opened. Plain **Analyze** only reads the file's header, which takes
seconds.

