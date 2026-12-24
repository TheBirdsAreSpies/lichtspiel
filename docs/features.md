# Features

Everything Lichtspiel does, in detail. The short overview is in the [README](../README.md).

- **Movies and TV shows kept apart** — each library is either Movies, TV Shows or Other
  videos. TV shows are grouped show → season → episode automatically from file names like
  `Show Name/Season 1/Show Name - S01E02.mkv`, `1x02` or `Episode 2`.
- **Music** — a library can also be Music: artists → albums → songs. Albums know whether they
  are live albums, singles, EPs or compilations, and albums and songs can be filtered by that,
  by artist and by album. New albums get a row on the home page, the search finds songs and
  albums by their artist, and an artist or album plays or shuffles as a whole. **Lyrics** follow
  the song in the player (the **Y** key), from an `.lrc` file next to it or the song's tags.
  Playlists take songs, and smart playlists have rules for artist, album and track number.
  Artists get a picture, a biography and genres, albums their cover and first release date online
  (MusicBrainz, Cover Art Archive, Wikipedia; switchable, see [metadata.md](metadata.md)).
- **Finding files** — new, changed and removed files are noticed by themselves (checked every
  60 seconds, a file only once it has been copied completely), or scanned on a timer (each
  library can have its own interval), or with **Scan library files**, also for one folder only.
  The top bar shows how far a scan is and names the videos found so far. Several files of the
  same movie or episode become **versions** of one title (choose one on its page; started from a
  poster, the banner or the dice, the web app and the app ask which one plays, except where the web
  app keeps a choice made on the title's page); titles can
  also be put together by hand (**Merge into one…** for picked posters) and split again. Names
  like "Affe im Menschen, Der" are read as "Der Affe im Menschen", and a `.lichtspielignore` file
  leaves files out. Details: [libraries.md](libraries.md), [metadata.md](metadata.md#naming-files-the-plex-way).
- **Details from the internet** — plot, cast, pictures, ratings (IMDb, Rotten Tomatoes,
  Metacritic, TMDB) and trailers, from TMDB with a key, else from Wikidata / Wikipedia and
  TVmaze; plots from IMDb with an OMDb key; the language per server or per library, and per
  library which sources are asked and in what order; what is
  downloaded (cast, actor photos, person details, pictures, episodes, ratings) under **Settings →
  Metadata agents**. **Fix match…** searches by title and year (also with other spellings of
  umlauts and accents) or by IMDb / TMDB id, **Unmatch** takes a match away, and `{imdb-…}`,
  `{tmdb-…}`, `{tvdb-…}` in a name match exactly. Pictures next to the videos (posters,
  `fanart.jpg`, `clearlogo.png`, `season01-poster.jpg`, `…-thumb.jpg`, as tinyMediaManager and Kodi
  leave them) are read at every scan and come before the online ones; both can be switched off.
  **.nfo files** (Kodi, Jellyfin, tinyMediaManager) are read as well: their details, cast and
  episodes come before the online ones and their id decides the match; with *Write .nfo files* (or
  **Write .nfo files now**) the server writes its details into them, so they move with the files.
  In a read-only media folder they go into the data folder instead. Pictures and .nfo files can each also
  lie in a folder of their own (under *Advanced*).
  Details: [metadata.md](metadata.md).
- **Edit details** (owner; the pencil on a poster, or for several picked titles at once) — tabs
  for title, sort title, original title, dates, summary, credits and countries; tags (genres,
  labels, collections); pictures (poster, background, logo, square poster: upload or an
  address; poster, background and logo also **Choose from TMDB** out of all TMDB has, the details'
  language first; a picture chosen by hand stays, also over one next to the file); **Markers** (intro and credits by hand); and advanced settings per title (its details
  language, credits detection). Fields changed by hand are locked against the next download.
- **Title pages** — a banner picture, the plot folded to six lines with **More** / **Less**, the scores with the sites' marks, your rating in half
  stars, the cast (each actor's page has the biography, birth, more photos, which open large, and
  the filmography as a list or grid, marking what is in your libraries; a title you do not have opens on TMDB, IMDb or Letterboxd), every audio track with
  language, codec and channels, readable file info, a **chapters** row with pictures, extras and
  trailers, links to IMDb, TMDB, Letterboxd, Wikipedia …, the edition (`{edition-…}`, also under
  the poster) and for a movie the other films of its **series**; at the end of a film the next
  unwatched one of the series is offered. A film series becomes a collection once enough of it is
  there (**Settings → Library settings**). A show's page has its seasons as tabs with the episodes
  as cards (the chosen tab clicked again, a right click on a tab or a held finger opens the season's
  menu: watched, edit, download …, and "Open season" for the season's own page; each tab says how
  many episodes there are, `5/24` when begun and `✓ 24` when all are watched); in the Vue web app
  **Settings → Account → Seasons of a show** shows the seasons as posters instead; an episode whose
  file is gone is marked. A chosen tab puts its season's cover in the poster's place (a click on it
  opens the season, "×" brings back the show's), and under the poster "Current — S1 · E3" names the
  episode up next and links to it.
  With **Settings → Account → Split long seasons** (off at first) a season of more than 40 episodes is
  shown in parts (1–25, 26–50 …) and opens on the one with the next episode to watch.
- **Skip intro, Skip recap, Skip credits, What happened so far** — intros are found by
  comparing the sound of a season's episodes, recaps by comparing an episode's start with the
  episodes before it, end credits from the chapters or by looking at the picture; a video counts
  as watched at the credits. Details, with **theme music** on a title's page, the **subtitle
  timing** and **deep analysis**: [watching.md](watching.md).
- **Plays every video container** — mkv, avi, mp4, ts, m2ts, wmv, flv, vob, webm, mov and
  about 40 more. Files a browser can play are sent as they are (with seeking); everything else
  is converted on the fly (H.264/AAC) by ffmpeg, as a progressive MP4 or as HLS. Quality
  choices from Original down to 320p, playback speed (0.5× to 2×, also with the < and > keys),
  audio track choice, subtitles (embedded and `.srt` /
  `.vtt` / `.ass` side files), hardware conversion (Intel Quick Sync / VAAPI on Synology,
  NVIDIA NVENC).
- **The player** has its own controls: one seek bar for the whole video (also while converting
  and for movies split over files) with what is loaded, a yellow mark where the credits start
  and a **picture preview** when you point at it; back 10 s / forward 30 s, volume, the time
  played or left, when it ends (also while paused, moving on with the clock) and the time of day
  at the top right; a **subtitle menu** (with sizes; the language picked last
  comes back by itself) and **⚙** for quality, speed, audio track and *Play the next episode by
  itself* and a **sleep timer** (pause after 15 to 120 minutes, the sound fading out over the last
  20 s, or stop at the end of this episode or movie, at its credits when they are known; any input
  while it fades switches it off; it lasts over the episodes that follow, in the app too) and
  **Night mode** (loud parts quieter, voices clearer: a compressor in the browser or in the app's
  player, so it works on any video, also played directly, and changes at once; it is remembered
  and follows the account); picture in picture (the video goes to a small window in the corner and the
  page before comes back, so one can look around while it plays; ✕ on the window stops, "back to tab"
  brings the big player back; in the Android app the system's small window, by its button or by leaving the app while a video plays, and closing it pauses; where there is no small window, leaving the app or the device going to sleep (a TV switched off) pauses too; in the app on Windows and macOS its button or P makes the app's window small, in the corner and on top of the others: drag it anywhere, double click or its button brings the big player back, ✕ stops) and full screen (double click). During the credits it offers
  **Skip credits** / **Next episode**; at the end the next episode (or what is queued) starts
  after a 10-second countdown. Keyboard: Space/K, ←/→ (Shift: 1 min), ↑/↓, M, F, P, C, N, 0–9,
  < > — **?** lists them all. Media keys and the lock screen work too. `#/play/<id>?t=90` is a
  link that starts playing. After three episodes in a row without any input it asks **Are you
  still watching?**.
- **Sound and subtitles** — a preferred audio and subtitle language, subtitles for the hard of
  hearing (SDH) preferred or avoided, forced subtitles with audio in your language, a subtitle
  mode (by hand, with foreign audio, always), size, colour, background and position (**Settings →
  Web**, kept with the account). Picture-based subtitles (Blu-ray, DVD) are burned into the
  video. **Level the volume** brings quiet and loud videos to a similar loudness (the server
  measures them in the maintenance window), voices are lifted when surround sound is mixed down to
  stereo, and HDR video is tone mapped to normal colours when it is converted.
- **Pre-roll and trailers** — pre-roll videos play before every movie (one at random, all in
  order, or always the first; they can be skipped). **▶ Trailer** plays a trailer file or an
  online one from YouTube (also English ones, and red band ones if allowed: **Settings → Extras**);
  the online one plays in a window over the page, in the web apps and in the app (Windows, Android,
  macOS, iOS; on Linux it opens the browser).
- **Chromecast** — in Chrome and Edge the player has a cast button when a Chromecast (or a TV
  with Chromecast built in) is on the network. The TV goes on from the same place with Google's
  standard player; the browser becomes its remote control: play / pause, the seek bar, ±10 / 30 s,
  volume, subtitles (text ones; picture-based ones are burned in), audio track, quality, skip
  intro / credits and the next episode. The TV gets the file as it is when it plays it (MP4 or
  WebM with H.264, VP8/VP9 or AV1 and AAC, MP3, Opus, Vorbis or FLAC), otherwise the converted
  stream, at most 1080p with "Original". Stopping the cast continues in the browser; closing the
  player stops the TV. Needs the page on an **https://** address with a certificate the TV
  trusts (or opened as localhost on the server, then the TV gets the home network address), as
  Chrome only offers casting there. The speed, night mode and volume levelling stay in the
  browser. The dashboard shows the TV as "Chromecast — <its name>".
  **In the app** (Windows, Android, macOS, iPhone, iPad) the player has the same cast button once a
  Chromecast is found on the home network (Bonjour, `_googlecast._tcp`), without https: the app
  speaks the Cast protocol itself (`clients/lichtspiel/lib/cast.dart`), so it works the same on every
  platform. The player becomes a remote control (play / pause, the seek bar, ±10 / 30 s, the volume,
  a text subtitle, the next episode, **Stop casting**); the TV stays on for the next episode, and
  when it is lost or another phone takes it over, the title goes on in the app.
- **Play on …** — start a movie or an episode from the phone on another device that runs the app,
  such as the app on a Fire TV: **Play on …** on a title's page in the app, or in the "⋯" menu in
  the web app (a show or season: its first unwatched episode). Every app is such a player while it
  is open and in front; it waits for orders at the server (`GET /api/players/wait`), so it works in
  the home network and from outside alike, without Bonjour. The list shows the device's name from
  its settings (on a Fire TV "Fabians Fire TV"), and only your own devices; a home profile also
  sees those of the other home profiles. The device opens the player there and resumes where its
  account left off; whatever was open on it is closed. The phone then becomes its **remote control**:
  title, the seek bar, play / pause, ±10 / 30 s, the volume, the next episode and stop. It is also
  under **More → Remote control** in the app and in the user menu of the web app, for whatever plays on
  a device (also started there with its own remote); the list says what each one plays. The player
  reports its state to the server (`POST /api/players/state`), every second while a remote control is
  open, otherwise every 15 seconds; the orders reach it through the same wait as "Play on …".
- **Playlists** — your own (hand-picked, drag order), **smart playlists** (rules such as
  "genre is Comedy AND year ≥ 2000 AND not watched, newest first, max 50") and six **default
  playlists** the server keeps up to date (Continue Watching, Recently Added Movies, Recently
  Added Episodes, Unwatched Movies (in random order, new every hour), Favorites, Top Rated: movies and whole shows rated 8 or higher, not single episodes). Any playlist can be a row on the home page (**Show on home**), and so can a **collection**: **Show on home** in the bar of an opened collection (in the app also: long press on it under Collections) makes it a pinned smart playlist of your own, in the order of the years. Playlists can be filtered (kind,
  owner, title, size, shared, pinned) and sorted (title, last changed, size, length …; on the web the
  kind, owner and order chosen are kept per browser, in the app per device); the
  contents of any playlist can be filtered and sorted again (in the Vue app and the app with the library's
  filter panel, its values and counts taken from the playlist). Both the playlists and the contents
  of one can be shown as a list or as posters (kept per browser). In the Vue app a playlist loads like a
  library: every title has its place at once (the scroll bar is right from the start) and the titles fill in
  where you look; ▶ on a row plays on with everything after it. In the Vue app the kind (All, Movies,
  Episodes) is chosen with tabs before the filter menu, which then offers that kind's filters.
  In the Vue app the titles of a playlist can be selected as in a library (the circle on a poster or
  before a row, Ctrl or Shift with a click); the bar at the bottom plays them, marks them and so on,
  and in a normal playlist of your own takes them out (**Remove from playlist**).
  On the home page titles are selected the same way in its rows (all three apps); Shift takes those between
  in one row, *Select all* the row selected in last.
  The **queue** (Add to queue in a "⋯" menu or for picked posters) can be looked at, reordered and
  cleared; **Smart shuffle** keeps the same show or artist from coming twice in a row.
- **Browsing a library** — sort by many fields in either direction (articles like "The" or "Der"
  ignored if you like, the sorted-by value shown under the posters), a **letter bar** to jump
  (straight there: the list has every title's place from the start and loads only the pages in sight, in the Vue app and the app alike),
  a **poster size** slider, watched posters dimmed (which kinds get the watched mark, whether they
  are darkened and whether they turn black and white: **Settings → Watched indicator**, in the app **Settings → Appearance**), the state of each library page remembered, and going back returns to the
  same place. Picking several posters (the circle on a poster, Ctrl-click or a long press) gives a
  bar to play, shuffle, queue, mark watched, add to the watchlist or a playlist, edit, refresh,
  analyze or merge them (the episode cards of a show's or season's page pick the same way); **Add to …** is a dialog with a search. Huge libraries scroll smoothly,
  the next posters are fetched ahead, and the arrow keys move from poster to poster and row to row
  like on a TV. Scrolling down leaves only the filters at the top: the library's name and its tabs
  scroll away, the name stays small in the bar and leads back up. Phones get a bar at the bottom and a compact library bar.
- **Command palette and keyboard shortcuts** (web app) — **Ctrl+K** (⌘K on a Mac, or "Command
  palette" in the menu behind your name; the empty search box shows the key too) opens a box to type in: every page (home, the libraries,
  playlists, statistics, plugin pages, settings, for the owner the server pages), switches for the
  look (watched posters in black and white or darkened, light/dark/OLED, the accent colour) and,
  from two letters on, matching titles from the search; ↑/↓ choose and Enter runs it. Outside a
  text field: **/** goes to the search box, **g h** / **g w** / **g p** / **g s** to home,
  watchlist, playlists and settings, and **?** lists the keys. The player keeps its own keys.
- **Library filters** — filters on every library page (29 for movies,
  14 for shows, 18 for episodes): genre, year, decade, age rating, collection, director, actor,
  writer, producer, country, studio / network, resolution (16k … SD),
  HDR, Dolby Vision, HDR10+, Dolby Atmos, unwatched, in progress, unmatched, video / audio /
  subtitle format, audio channels, audio and subtitle language, edition, label, folder and
  duplicates. They sit in one **Filter ▾** menu on a library page: each
  opens its values with how many items have them, yes/no filters switch on and off, and the
  values and counts follow the filters that are on: with **Unwatched** on, **Director** lists only
  the directors with something unwatched, counted that way (a filter that is on keeps its own other
  values, to switch to one of them). The same in the watchlist and in playlists. The
  active ones show as chips (click one to remove it). Labels and folder are
  only for the owner and duplicates sits apart at the end as the advanced filter. Labels, collections and edition can be set
  under **Edit details**.
- **Library pages** — each library has **Library**, **Collections**, **Playlists** and
  **Categories** tabs (in the app: buttons in the bar). A collection tile shows how much of it you have
  seen (a tick when all, else a bar), a title's page links the collections it is in. **Hide watched** on Collections (kept per account) counts only what you have
  not seen, puts fully seen collections last and opens a collection with the **Unwatched** filter on
  (its chip takes it off again). A movie page shows rows of other editions of the same
  film, related movies, **More by** the director and **More with** each of the first two actors
  (shows: related shows and More with).
- **Search** (the search box, also in the app and for AI assistants) — finds titles by any part of them
  (the original title too: "Intouchables" finds "Ziemlich beste Freunde"),
  and also with other spellings: umlauts as "ae" (or the other way round), without accents or
  punctuation ("amelie", "mission impossible"), and the words in any order ("hobbit reise"). Only when
  nothing else matches, a typo is forgiven: one letter wrong, missing or too many in words of five
  letters or more ("Compliace"). It also finds genres, a year, studios and the people of a movie or show
  (from three letters), and songs and albums by their artist. A title with its year ("coup 2014",
  "coup (2014)") finds only that year's one, while a year in the title still counts ("Blade Runner 2049").
  Words can be mixed: each has to match the title, a genre, the year, the studio or a person ("nolan 2010",
  "hanks drama", "matrix keanu"). An episode is found by its show and number ("simpsons s02e05",
  "rick morty 3x7"). Titles that start with what you typed come first. The results are grouped by kind (movies, shows,
  episodes, collections …) when there are several. In the app the search is a page of its own, from a
  button in each main screen's bar (on a tablet or computer at the top of the rail, and Ctrl+F).
  In the web apps emptying the box (its ×) goes back to the page the search was typed on.
- **Random night** — the 🎲 button next to the sorting on a library page picks one title at
  random from what the active filters leave (e.g. unwatched comedies from the 90s) and shows it
  with its description: play it, open it, or throw again. In the app it is the dice in the
  library's bar.
- **Something short** — **⏱ Something short** on the home page (on the Continue Watching row, else
  on the Watchlist row): say how much time there is (20, 30, 45, 60, 90 minutes or your own) and
  get what fits into it, from what you are watching (a title begun counts with the time left,
  the next episode of your shows) and from your watchlist (a show there gives its next unseen
  episode). The app has it on the same row (**Etwas Kurzes**). `GET /api/short?minutes=40`.
  A library has it too (**⏱** beside the dice, in the app the timer beside it): what in that library is not watched yet and fits,
  in random order (a TV show library: its episodes). In the app it keeps to the filters set in the library
  (in a TV show library only while it lists episodes: its other filters are for the shows), and the
  posters are as big as fits, so a TV shows them whole. The app keeps each library's sorting and filters
  on the device, as the web apps do in the browser.
  A playlist has it as well (**⏱ Something short** beside Shuffle; in the app **Etwas Kurzes** in its bar): what in the playlist is not
  watched yet and fits, in random order. The app's playlist also shows as posters (the button
  beside the title filter, kept on the device) and loads a page at a time as it is scrolled.
- **The "⋯" menu** on every poster and on a title's page: **Watch together** (tick people
  registered here, who get the invitation in the app, or send a link; whoever plays, pauses or
  jumps moves everyone), Share, Add to queue, Add to (playlist or collection),
  mark watched, and for the owner Refresh metadata, Analyze (read the files again), Fix match,
  **Optimize** (a saved MP4 copy that plays directly instead of being converted), Grant access;
  then Download…, View play history, Report a problem (the owner sees them under
  **Reported problems**) and Media info.
- **Watchlist** — **+ Watchlist** on a title's page, *Add to watchlist* in any poster's "⋯"
  menu, or for several picked posters at once. The **Watchlist** page (left menu) sorts by when
  you added them, title, year or rating, has the filters of a library (also years and the advanced
  ones), and the home page shows it as a row. A movie or episode leaves the list once you have watched it, a show once every episode is watched. Smart playlists
  can use it too (*On your watchlist*). Picking several posters on the page takes them off together.
  Kept per person.
- **Activity** — under the scores on a title's page, the initials of who watched it, is watching it
  (how far), rated it or put it on their watchlist, with a line such as *Activity from you and Lizzie*
  (a show or season counts its episodes). A click opens the list of it all, newest first, each episode
  a link. You always see your own; other people's only if they share it (**Settings → Your account →
  Show others what I watch**, on by default); an admin sees everyone's. Ratings remember when they were
  given from now on; older ones say *some time ago* (web, Vue, app; `GET /api/items/{id}/activity`).
- **Downloads** — **Download…** on a title's page, in any poster's "⋯" menu (movies,
  episodes, seasons, whole shows) or for several picked posters. Pick a quality: *Original*
  hands out the file as it is, right away; 1080p 8 Mbps down to 320p converts it on the server to
  an MP4 (H.264, stereo AAC) that plays everywhere — one after the other in the background, a
  movie in several parts joined into one file. A file that already fits the quality is sent as
  it is. The **Downloads** page (left menu, with a count while something converts) shows each
  one with its progress, size and a **Save** button, tries failed ones again and clears finished
  ones; admins can see everyone's. Converted copies are deleted 7 days after they were made
  (*Settings → Keep converted downloads*). Under **Users & invites** each person can be allowed
  to download or not (*May download*; on by default); without it the plain
  file download is refused too. Converting also needs *May convert*.
- **Notifications** (Vue, app) — a bell at the top (in the app on the start page) with how many are new:
  new episodes of shows you watched an episode of or have on your watchlist (several of one show within a
  day are one: "3 new episodes of Dark"), a converted download that is ready, a title you wished for that
  arrived (wish list plugin) and what other plugins report (`notify` in their answer, see
  [plugins](plugins.md)). A click goes to the episode, the show or the downloads and marks it read; *Mark all
  as read* and *Clear all*. Only what each person may see; the newest 100 for 90 days. Switchable in the
  server settings (*Notifications*, on by default). A weekly mail of what is new is the *New on Lichtspiel*
  plugin.
- **On the go** (app) — **On the go…** in a show's "⋯" menu keeps its next 1–10 unwatched episodes
  (specials left out) on the device, in a quality of your choice. While the app runs it syncs now and then
  (and when it comes back to the front): what was watched — here or anywhere else — is deleted, and the
  next ones are loaded over Wi-Fi (or mobile data, if allowed on the page). The server turns each into a
  download (converted first when needed); the app fetches the file and removes the download from the
  server again. **More → On the go** lists what is on the device; those episodes play from there, also
  without a connection, and what was watched offline is passed on to the server with the next sync. An
  episode on the device also plays from there when the server answers (saving the bandwidth). Needs
  *May download*; switchable in the server settings (*Episodes for on the go*, on by default).
- **Statistics** (everyone: in the web app's left menu, where it can be unpinned like a library, and in
  the app under **Mehr → Statistik**): your own viewing
  over 30 or 90 days, a year or everything: time watched, movies, episodes, days with viewing and
  the busiest one, your favourite time, a chart per day, week or month (movies and episodes
  stacked), **times of day** as a grid of weekdays by hours, and the most watched shows, movies
  and genres, as viewings or hours. Besides: each count **compared with the same time before**
  (▲ +12 % vs. the year before), the **longest streak** of days in a row (and the one going now),
  the average per day and per viewing, the **longest marathon** (viewings one after the other, at
  most half an hour apart), the most watched **actors** (the first ten billed) and **directors and
  creators** (each with in how many movies and shows; a click on those lists them), **decades** and **countries** (a day's worth
  or more of hours also in days when the pointer rests on it, held in the app), what was **watched more than once**, the **shows**
  finished, still going and given up (nothing of them for four months) with how far along the
  ones going are, and **the library**: how many of its movies and episodes were ever watched, the
  shows watched to the end and the movies there longest without anyone watching them. An admin sees everyone's (or picks one person), **who watches
  how much**, and the **load on the server by time of day** (processor per hour, with the average
  streams and conversions, from the last 30 days). Counted like the dashboard's play history
  (`GET /api/stats/plays`): viewings imported from Plex or taken over by Plex sync count as
  viewings too, with the title's length as watch time (watched to the end there), also those newer
  than the first play here; one marked as watched by hand counts without watch time.
- **Dashboard** (admins, the pulse button at the top — grey when quiet, yellow with the number
  of streams while something plays): what is playing right now — who, on which device
  ("Plex for Samsung — TV 2020", "Chrome · Windows"), local or remote with the address and
  bandwidth, picture and sound as source → output ("1080p (HEVC Main) → 720p (H.264) —
  Transcode (hw)", "German (AC3 5.1) → AAC Stereo — Transcode") and the position. **Stop** ends
  a playback with an optional message: converted streams end at once, the web player closes and
  shows the message. A tile shows the free space of the fullest disk among the libraries' and the
  data folder's (red below the limit under **Settings → Library**, the others in its tooltip);
  every 30 minutes a disk with less free space than that (5 % unless changed, 0 = off) is
  reported to plugins once as `disk.low`. Below: tiles and charts for bandwidth (local and remote), processor and
  memory (all, Lichtspiel or the system) and streams over real time, the last 12 / 24 hours,
  7 / 30 / 90 days, the last year or everything (minute and hour averages are kept in
  `stats.json` in the data folder), a list of users with who is active (seen in the last
  5 minutes), and the **play history** as a chart per day (per week for a year): plays or hours,
  movies and episodes stacked, for everyone or one person, with the most played titles, top users
  and the latest plays. Every play of a minute or more counts, with the time really watched
  (pauses don't count); marked watched by hand counts as a whole play. Processor and memory are
  read on Linux (Synology) and Windows.
- **The left menu is yours**: "⋯" next to *Libraries* → **Edit the menu** to sort it (drag, or
  the arrows) and to unpin libraries or Playlists; unpinned ones wait under **More** (in the app on a tablet or computer: **More → Edit the menu** for the rail at the side). Kept per
  person on the server. Each entry has an icon (a library's by its kind), and the **☰** at the
  left of the top bar folds the menu to just the icons (their names in the tooltips; kept in that browser).
- **A library's "⋯" menu** (in the left menu, on its page and under Libraries): **Scan library
  files**, **Grant access**, **Manage library** → Edit (name, language, credits detection and
  folders in one window), Refresh all metadata, **Empty trash**, Analyze, Delete; and Unpin.
- **Trash**: with *Empty trash automatically after every scan* off (Settings), files gone from
  disk stay as *Unavailable* — watched state and details kept — until the trash is emptied, with a bin over their picture; a show's
  poster and page count them apart, and the duplicates page leaves them out. A
  library folder that cannot be read (a share not mounted) never empties anything.
- **Swapping a file**: a movie or episode whose file is replaced by another one (a better
  version, another name) stays the same title: watched state, ratings, playlists and details
  stay. The new file counts as the same movie when it has the same title and year, or is the
  only other movie in the old file's own folder (named as the file: `Heat (1995)/…`; in a folder
  of several movies, another movie is never taken for it); an episode when it has the same season and
  number. This works with the old file deleted first or the new one copied in first, and a title
  already in the trash takes the new file over at the next scan.
- **Deleting files**: with *Allow media deletion* on (the default), admins — and people ticked
  *May delete files* under Users & invites — get **Delete** in a poster's "⋯" menu. It deletes the
  movie's or episode's files (a season or show: all its episodes) from disk; only files inside the
  library's folders are touched.
- **Cleaning up duplicates**: with *Clean up duplicates* on (Settings → Library, the default; it needs
  *Allow media deletion*), admins get **Clean up duplicates** in a library's "⋯" menu and in the command palette
  as *Duplicates* (in the app: a button of each library under Libraries). The page lists every movie or episode that is in
  a library more than once — the same title and year, the same episode of a season, or a title with
  versions merged into it — and sets its copies side by side: picture (resolution, HDR / Dolby Vision,
  colour depth, codec), sound tracks, subtitle languages, size and bitrate, the file, when it was added,
  who watched it and in how many playlists it is. The best copy is marked (picture first, then sound,
  subtitles and bitrate). **Keep this one** asks, then deletes the other copies' files; their watched
  state (the viewings add up), ratings, favourites, watchlist places, history and playlist places go to
  the copy kept, and versions merged into a copy that goes are merged into it. **Keep the best
  everywhere** does that for every title at once. **Keep them all** says they are no duplicates (a 3D cut
  …): they leave the page and the *Duplicates* filter until another copy comes. Episodes that share a file
  with other episodes are not deleted from here. API: `GET /api/duplicates`, `POST /api/duplicates/resolve`,
  `POST /api/duplicates/keep`.
- **Profile pictures** (Vue, app) — each person can have an emoji or a picture of their own (JPEG, PNG,
  WebP or GIF, at most 2 MB; the app makes a big photo smaller first) instead of the first letter of their
  name: on the sign-in screen's home profiles, in the menu at the top and under **Users & invites**. Chosen
  under the name at the top → **Profile picture…** (app: **More**), or by an admin for anyone by clicking the
  picture under Users & invites; a profile in kids mode gets it from an admin. Without a sign-in only a home
  profile's picture is handed out, in the local network (for the sign-in screen).
- **Kids mode** — under **Users & invites** an admin sets a profile (not an admin) to *Kids mode*. It then gets a
  simpler app: bigger posters (web), a menu with just the libraries (and the channels), a home page with
  Continue Watching, the watchlist and what is new (no coming soon, no other rows), no settings, statistics,
  playlists, downloads or movie night, and its menu only switches the user. The server keeps to it too: no
  downloading or deleting, and the account (password, profile, two-step sign-in) stays as the admin set it.
  Works well with an age limit and screen time. Switchable in the server settings (*Kids mode*, on by
  default; downloads stay off for such profiles either way).
- **Movie night** (Vue, app) — choosing a movie together on the couch. Someone signed in opens **Movie
  night** in the menu (app: **More**), chooses what to pick from — **movies, shows or both**, only unwatched
  ones (a show: one not started yet), a library, a genre from the list of those there are (with how many
  titles each), an **age rating** at most (0, 6, 12 or 16, for children on the couch: titles without a
  rating are left out then; the host's own age limit always holds), **when it was released** (this year, a
  decade, before 1980, or typed from … to …; a show: when it began), at most so many minutes (quick choices 90/105/120/150 or typed; a show: per episode), 10–40
  titles — sees how many titles there are to choose from, and starts it. The others scan the QR code with
  their phone or open the link and take part in their browser with **just a name — no account**; the QR code
  folds away once someone has joined or after the first card (it opens again with *Invite others*, app: the QR button at the top).
  Everyone swipes through the same titles in the same order, thumbs up or down (or ← and →); **Back** (⌫)
  takes the last thumb back, **Skip** (↓) puts a title off until the end. The cards are all the same height,
  so the buttons stay in place; **More** under them unfolds the whole plot, the director (a show: its
  creators), the rating and the cast with their roles, and stays open for the next titles. Who joined and how far they are shows for all. As soon as everyone likes one
  title it is a match, and the host plays it (a show opens on its page, to pick the episode). With no match
  once all are through, the three most liked are shown, to play one of them. Guests see only the night's
  titles (what the host may see) and their posters, nothing else of the server. Who closes the page is shown as
  away after a minute and a half and no longer waited for; back again, they take part with their thumbs as before.
  A night lives in memory for six hours at most, with up to 12 people; it ends earlier when the host ends it or
  nobody has been there for a quarter of an hour. Switchable in the server settings
  (*Movie night*, on by default). API: `GET /api/night` (the choices), `POST /api/night`, then
  `GET /api/night/{code}`, `…/join`, `…/vote` (`undo: true` takes a thumb back) without a sign-in.
- **Guest links** (Vue, app) — one movie or episode for someone **without an account**. An admin opens *Guest
  link…* in a title's “⋯” menu and chooses how long it works (1, 3, 7 or 30 days), how often it may be started
  (once, 2 or 5 times, no limit) and a note who it is for; the dialog shows the link with a QR code and lists
  all links there are, to copy or end. Whoever has the link sees the title with its poster and plot and plays
  it in the browser, with a small player of its own (sound, subtitles, quality, full screen). Starting it
  counts; the viewing then lasts 12 hours, and loading the page again in that browser goes on where it was
  without counting anew. The link opens nothing but this title: no library, no download, and nobody's watched
  state changes. A guest counts as a person without admin rights for the limits outside the home network; on
  the dashboard a converted stream runs under the name of the admin who made the link. For watching from
  outside, the server needs a public address (Server settings → *Address used in invite links*; see
  [remote-access.md](remote-access.md)). Links ended, used up or past their day answer the same: no longer
  valid. Switchable in the server settings (*Guest links*, on by default; off, none works).
  **Guests in a “Watch together” room:** whoever is in a room can also ask guests in (*Invite guests* in its
  dialog; in the web player under *Invite more*). They open the link or scan the QR code, type in a name and
  watch along in the browser, at the same place as everyone; their names show in the room. They only follow,
  unless *Guests may also play, pause and jump* is ticked. The link is good for that room only: for its title,
  or for an episode's whole show, so guests go along to the next episode; while the room plays something else
  they wait. It ends with the room. Up to 8 guests, each with a stream of their own. Who may ask guests in is
  chosen in the server settings: *Everyone may invite guests to watch together* (on by default, to what they
  may see themselves; never profiles in kids mode), or, off, only admins. API:
  `GET`/`POST /api/shares`, `DELETE /api/shares/{code}`; without a sign-in `GET /api/share/{code}`. For rooms:
  `/api/together/{code}/guest`; without a sign-in `GET /api/guest-room/{code}`.
- **Own channels** — programmes that run on their own, like television (*Channels* in the menu; in the app under
  *Sender*). An admin makes one from a **show** (its episodes, without the specials), a **collection** or a
  **genre** (their movies and the episodes of their shows, from all libraries or one), in order (episodes as
  they come, movies by year) or **shuffled** (a new order each time round, the same for everyone).
  **Suggestions** offers channels from what the library has most of — the biggest genres, collections of three
  movies or more, the shows with the most episodes — all ticked, made with one click. The programme is counted
  from when the channel was made: whoever switches on joins what is on at that moment, at its place, and the
  player goes on with what follows. **Break after each movie** (3, 5 or 10 minutes, off by default, set per channel)
  leaves time to stretch: the player counts down to the next title, and the break stands in the programme, so everyone
  comes back to the same beginning. Switching it on or off moves the channel's programme once. Each card shows what is on now (with a bar and its times) and next;
  *Programme* lists the next twelve hours. **TV guide** shows all channels under one another with the time along
  the top, twelve hours ahead: a click on what is on now switches on, one on a later title opens its page. Each person gets the programme of what they may see (age limits,
  libraries); a channel with nothing for them is not shown. Nothing runs on the server while nobody watches:
  where a channel stands is worked out from the clock when it is asked. Watching on a channel counts for the
  statistics and screen time, but leaves no resume point (`channel=1` in the progress reports). It marks nothing
  watched unless *Channels mark watched* is on (off by default): then a title that played on a channel to its end,
  switched on at most three minutes after it began, is marked watched. Switched off under Settings → General
  with *Own channels*. API: `GET /api/channels?hours=`,
  `GET /api/channels/{id}?hours=`, `GET /api/channels/suggestions`, `GET /api/channels/sources`,
  `POST /api/channels`, `PATCH`/`DELETE /api/channels/{id}`.
- **The home page** — opens with a banner of what to watch (in the app too: swipe for the next; nothing you have seen
  already, except what you are in the middle of), then rows: Continue Watching, the
  watchlist, Coming soon, recently added (new episodes shown as their show if you like),
  the movies you watched last, the rows below and more. **Customize home** hides and reorders the rows, turns the banner off
  and chooses what it shows (continue watching and what is new, only what is new, the watchlist, or titles not seen yet at
  random from the libraries), per person; the app follows the same choice. New titles come in while the page is open
  (in the Vue web app and the app: for the owner as soon as the server has them, for everyone every three minutes and
  when the tab or the app is looked at again; on a TV once the remote is not on a poster);
  the posters there slide aside for them. A library does the same near its top, with nothing selected and not in random
  order; further down it waits until you are back up. A title can be taken off Continue Watching without marking it watched (it comes back
  when watched again); how many weeks and items it covers, and whether season premieres join
  (a new season brings a show back however long ago you watched it, but only when you had seen it up to that season and
  its first episode came out inside those weeks and after you stopped: by its air date where known, so a scan that adds
  an old season does not bring back a show you left years ago),
  are under **Settings → Library settings**. Less than a minute of a title (a look in, a wrong click) leaves no resume
  point and does not put it in Continue Watching. Each movie or TV library also has a **Recommended** (in the app: the ✨ in its bar)
  page with rows of its own.
- **Because you watched …** — the home page has a row of titles like the movie or show you watched
  last, and a movie or TV library's **Recommended** page has two (for the last two). Only titles
  you have not begun, the most alike first (genres, collection, director, actors, year as for
  related movies), and what the others in the household rated moves a title up (10 of 10) or
  down (0 of 10). A movie library's Recommended page also shows **Forgotten gems**: movies rated
  7.5 or more that somebody watched once, but nobody in the last year.
- **Rows for the time of year** — the home page adds a row of movies while the season lasts:
  **Spooky Evenings for Halloween** (1 Oct – 2 Nov: horror and anything with Halloween in it),
  **Cosy Christmas Evenings** (1–26 Dec), **Into the New Year Together** (27 Dec – 1 Jan) and
  **An Evening for Two** (Valentine's Day, 7–14 Feb). Titles
  that name the day come first, then fitting genres by rating. A library's **Recommended** page
  has the row too, with that library's titles; in a TV library a show's episode joins when its
  own title fits (only the show's best one, after the shows that name the day). `GET /hubs?date=12-24` shows the rows of another day.
- **Coming soon and calendar** — the home page (web app and app) has a **Coming soon** row (after the
  watchlist; in the web app it can be hidden or moved under *Customize home*) with the next episode of each show in the
  libraries for the next 30 days, and **Calendar ›** lists everything for the next 90 days by day.
  The server looks a running show up once a day and an ended one once a month, at TMDB when a key
  is set, else at TVmaze (no key needed); it keeps what it found in `upcoming.json`. With the
  **Wish list** plugin on, what Radarr expects (cinema, digital and disc releases) and Sonarr's
  coming episodes join in, every three hours — without Radarr / Sonarr the release dates of the
  wished movies and the coming episodes of the wished shows, from TMDB. With a TMDB key in the plugin the
  coming movies of its `release_country` join in as well (cinema and digital releases, the best known
  `upcoming_movies` first, 40 unless changed; 0 = only the wished ones), and the calendar has a
  **Wish for it** button on each of them; a movie that is in the library already is left out. Coming shows too: new ones on
  their first episode and running ones on the first episode of a new season (the best known `upcoming_shows`, 20 unless
  changed; talk shows, news, reality and soaps left out; shows in the library left out), to be wished for the same way. Everyone sees the shows of their own libraries;
  titles from Radarr and Sonarr are not shown to people with an age limit. `GET /api/upcoming`.
- **Users and invites** — create an invite link (valid 7 days by default, single use),
  choose which libraries the person may see and whether the server may convert video for
  them, then send them the link. They pick their own name and password. Each user has their
  own watched state, resume points, ratings, favourites and playlists. Under **Users & invites**
  an admin can give a person an **age limit** (parental controls: up to 0, 6, 12, 16 or 18;
  titles above it are hidden everywhere, episodes take the rating of their show, and *Hide
  unrated* also hides titles without one) and make them a **home profile** (shown on the
  sign-in screen of browsers in the home network, a tap and an optional PIN sign in; switched on
  under Settings with *Profiles on the sign-in screen*). For a person who is not an admin it can
  also set **screen time** (*Change* under parental controls, in the app on their card): minutes
  a day, other minutes on Saturdays and Sundays, and a bedtime from … until (`"20:00"`–`"07:00"`,
  the server's local time). What counts is what was played today (the play statistics, and what
  plays now). When the time is up or it is bedtime nothing starts (the decision and the streams
  answer 403 with `screenTime: true`) and the player stops at its next progress report with "Time
  is up"; five minutes and one minute before, the player says how much is left (`minutesLeft` in
  the report's answer). `PATCH /api/users/{id}` with `screen_time: {minutes, weekend_minutes,
  bedtime, until}` (null takes it away). Switched off under Settings → General with *Screen time*,
  the times stay set but nothing is checked. A TV or another device without a
  keyboard signs in **with a code**: it shows a code and a QR code, and a signed-in phone confirms
  it (`#/link`).
- **E-mail** — with a mail server under **Settings → General → E-mail** (`smtp_host`,
  `smtp_port`, `smtp_security`: `"starttls"`, `"ssl"` or `"none"`, `smtp_user`, `smtp_password`,
  `smtp_from`; **Save and send a test mail** checks it) the server mails invites itself (*Send by
  e-mail*; if the mail does not go out the link is still shown), and the sign-in page offers
  **Forgot your password?**: a link to the e-mail address of the account (set under
  **Settings → Account**) that works for one hour and once, and signs out every device. The answer
  is the same whether or not the name exists, and the link always uses the address set for invite
  links (or the home network address), never the one the request came with. Plugins with
  `"sends_mail": true` in their plugin.json get the same server as `server.smtp`.
- **Your account** — a full name (shown to others instead of the user name), **two-step
  sign-in** with an authenticator app (set up with a QR code; an admin can switch it off for
  someone, and `--reset-2fa NAME` on the command line when the only admin lost the phone),
  *Sign in automatically* or be signed out when the browser closes, and **Devices**: every
  browser, app and script signed in, with when and from where, each one can be signed out.
  Tokens for scripts are made and rotated on the **API** page. The watchlist is also an **RSS
  feed** with a private address (**Settings → Watchlist feed**). Admins can also add people
  directly, without an invite (name and password chosen by the admin).
- **Appearance** — light, dark or OLED (pure black), following the device by default, and an
  accent colour (rose, amber, blue, green, red, violet), changed on the spot from the user menu at
  the top; 12- or 24-hour time; *Remember the last page*; *Animations* (posters coming in one after
  the other when a page opens) on or off, and how long they take (100–1000 ms, a slider; off as
  well when the device asks for less motion). These and the player's settings are kept
  with the account, so they follow you to another browser. Admins can search all settings (and
  plugins) from the box on the settings page.
- **Outside the home network** — a limit on how many videos one person plays at once from
  outside and on the bitrate there (converted to stay below it), paused playback ended after a
  while, networks counted as home (a VPN), networks that need no sign-in, trusted reverse
  proxies, one network card only, and apps on the home network finding the server by themselves
  (GDM). HTTPS with a certificate, an http → https port and a relay for when no port can be
  forwarded: [remote-access.md](remote-access.md).
- **Converting** (**Settings → Transcoder**) — shows whether ffmpeg is there and which hardware
  encoders work; hardware acceleration automatic, off, VAAPI, Quick Sync or NVIDIA, with a choice
  of graphics device; quality or speed first; separate limits for conversions on the graphics chip
  and on the processor; folders for live conversions and converted downloads; and a switch that
  turns conversion off. A **transcode helper** (another computer with a strong graphics chip,
  `lichtspiel --transcode-helper`) can do the conversions for playback instead of the server:
  [install.md](install.md#a-transcode-helper-on-another-computer). Per browser: a default quality, *play smaller videos in original quality*
  and *direct play* on or off. **Optimized versions** made with **Optimize** are listed under
  **Maintenance**, where they can be deleted.
- **Maintenance** — scheduled tasks run only inside a maintenance window (**Settings → Scheduled
  tasks**): a backup of the library file every 3 days (to a folder of your choice, as many kept as
  you like; back up now and restore under **Maintenance**), optimizing the library file and
  clearing old cache files every week, measuring loudness, deep analysis, theme music, subtitle
  timing, seek-bar and chapter pictures made ahead of time (loudness, pictures and subtitle timing,
  like credits and intros: never, as a scheduled task, or also right away when media is added), reading all libraries again (every
  3 days, or every 1 to 30 days) and downloading the online details again (like Plex's periodic refresh: titles out in the
  last year and shows still running weekly, all others every 90 days, at most 200 a night, all three
  to be chosen; the longest waiting first, one that failed after the others; what was
  changed or chosen by hand stays). With TMDB the title's **logo** comes along (in the details'
  language, else English or without words) and shows instead of the name on the title page, in the
  spotlight and in the player's top bar (a show's logo also for its episodes and seasons). **Maintenance** also has the server log (kept in `server.log`, to read and download), a
  report to download for troubleshooting and a copy of the library file. The activity bar at the
  top shows what runs in the background; a click lists the running job, what waits and what is
  planned, and the running job can be cancelled. **Reported problems** lists what people reported
  from a title's menu.
- **Plex** — **Sync with Plex** keeps watched state, resume points and ratings in step with a
  running Plex server (both ways, or one way), and takes over Plex's matches and its intro and
  credits markers where this server has none, and each person's Plex playlists; their watchlist goes along too. **Import from your old server** brings over the
  libraries, watched state, play history, resume points, ratings, markers, edited details, cast
  and playlists from its database. Details: [libraries.md](libraries.md).
- **The app** — Lichtspiel for Windows, Android (also Fire TV), macOS, iPhone and iPad (Flutter,
  English and German), with nearly everything of the web app: browsing with filters, the player with all its
  settings, watchlist, playlists, downloads, watch together, statistics, the calendar, plugins'
  panels and the admin pages. It finds servers on the home network, keeps its token in the
  system's keychain, signs in with a code (also as a QR code) and has the same themes and accent
  colours; on a phone the main screens are in a bar at the bottom and a long press on a poster
  opens its menu. The server hands out the Android app at `/app.apk` (fetched from the newest
  GitHub release; Settings → Devices shows the address and a QR code), so a phone or a Fire TV gets
  it without a link to GitHub ([install.md](install.md#the-app-on-your-devices)). On a TV the
  remote works the player as in Plex: ◀ / ▶ jump back 10 s / on 30 s; held down (or ⏪ / ⏩) they
  scan at ×2, and each further press goes ×4, ×8, ×16 (the other arrow slower, then backwards),
  with a still of the place; OK or play goes on from there, Back returns to where the scan began.
  OK, ▲ or ▼ bring up the player's controls, laid out as Plex's: the title's logo, the clock and when it ends at
  the top, below it the seek bar (there OK pauses), ▲ from it the subtitles, the sound and the settings, ▼ the
  chapters with their pictures and, under them, the episodes that follow. Back hides them, as do six seconds
  without a key while the video plays. While "Skip intro" (or recap, credits) shows, OK presses it.
  On the home page ▲ / ▼ go row by row (to the nearest poster across, never into the menu at the side); OK on an entry of that menu takes the remote into its page (a
  library: its first poster). The menu shows only its icons there and opens with its names while the remote
  is in it, and a library has six big posters in a row under its places as tabs (Recommended · Library ·
  Collections · Categories · Playlists) instead of a title bar, as Plex on a Fire TV. The tabs and the
  bar under them (with the filters that are on) scroll away with the posters, and each poster takes
  only the room of its two lines, so more rows fit on the screen.
  ▶ from the posters' right edge reaches the letters at the side (▲ / ▼ along them, OK jumps there,
  ◀ back to the posters), and on the Fire TV's home screen the app has its own banner (logo and name).
  On a title's page and the statistics ▲ / ▼ go to the nearest button above or below and scroll over
  what has nothing to focus (text, charts), never into the menu at the side.
  The remote's ☰ opens the menu at the side (on the open page's entry); pressed again it goes back into the page.
  Start looks as Plex's there: no bar; its top shows the title the remote is on, big,
  over its backdrop (fading into the page, which takes on the picture's colours): its logo, for an episode
  its title, the year (an episode's date), length, genres, age rating, two lines of the plot and the first of
  the cast, with the clock in the corner. The posters below are bigger and without their lines, and the row
  with the remote always lies right under the top (the rows above it go out of sight). With the banner on
  (Settings → Home page, or "Customize home" in the web app) it turns at the very top above the rows and the
  app starts with the remote on its buttons; down in the rows the title at the top takes its place, and ▲
  back to the banner brings it down again. **Settings → Home page → Title the remote is on at the top**
  (on the TV itself, kept on that device) turns the title at the top off: Start is then as on a phone. The search is in the
  menu at the side, and Start loads anew each time it is opened again from the menu.
  Without the banner the app starts with the remote on the first row's first poster (not in the menu). A poster in focus shows only its frame (the buttons over it are for a mouse); OK held down opens its
  menu: play, pick several, edit details and the rest. Everything else the remote is on (a button, a menu
  entry, a chip) has a frame in the accent colour around it, which slides along to the next; in the menu at
  the side the open page's entry is in the accent colour, so it is not taken for where the remote is.
  What the remote moves to is scrolled into sight with room to the screen's edges (which many TVs cut
  off) and never under the bar at the top of a title's page.
  A show's or season's poster plays its episode up next (▶ over it in the app and both web apps, or
  "Next episode" in the app's menu): the first not watched to the end, specials last; all watched, the first again.
  A text field reached with the remote keeps the keyboard closed until OK, and ▲ / ▼ leave it again.
  Under the seek bar (phones, TVs) the time played stands left and the time still to go right ("-37:01").
  On Android the player has a media session, so on a Fire TV Alexa works it too ("Alexa, pause",
  "… play", "… rewind 30 minutes", "… start over", "… next"; "… previous" in an episode's first
  10 seconds goes to the one before, later to its start), as do Android's own media controls.
  Seeking by voice needs the permission `com.amazon.permission.media.session.voicecommandcontrol`
  in the manifest (without it only the media keys arrive); Alexa counts "fast forward 30 minutes"
  from the session's position and calls `onSeekTo`. A place to jump to ("go to minute 40") Fire OS
  does not hand to a media session at all, only to Amazon's video skills;
  what arrives shows in `adb logcat -s lichtspiel-media`. See
  [clients/lichtspiel/README.md](../clients/lichtspiel/README.md). The server
  itself has an optional desktop status window (`--console`).
- **Plugins (mods)** — drop a folder into the `plugins` folder; plugins can fill in movie
  details, react to events (new item, playback, invites …) and add their own API calls. A plugin with
  a panel shows it under **Settings → Account** or as a page of its own in the left menu
  (`"placement"`: `"settings"`, `"sidebar"` or `"both"` in plugin.json; admins choose otherwise
  under **Settings → Manage → Plugins**, and everyone can unpin it from their own menu). Fifteen
  are included: an `.nfo` file reader (no longer needed: the server reads them itself), a webhook / Discord notifier, the **Wish list**,
  **Subtitles**, the **Library doctor**, **Clean-up suggestions**, **Smart collections**, **Letterboxd import**, **Letterboxd sync**, **Anime details**, **Smart home**,
  **New on Lichtspiel**, **Telegram / Pushover**, **SIMKL / MyAnimeList** and **Lichtspiel Wrapped**.
  **Lichtspiel Wrapped** shows each person their year on its page in the left menu: hours watched,
  movies and episodes, favourite genres, most watched shows, the longest binge (episodes of one
  show, each within `binge_gap_hours` of the last, default 3), the busiest month and day, and the
  first and latest title; earlier years are a click away (every year in the server's history, so also those
brought in from Plex; without that history the plugin's own notes of the last four years). It counts every movie and
  episode in the server's play history, also those brought in from Plex (the import, and Plex sync
  when Plex knows when it was watched) and those from before it was switched on; titles marked as
  watched by hand do not count. Plugins that read the library get that history per person from
  `server.history` (`?user=name&since=unix seconds`).
  **SIMKL / MyAnimeList** puts what someone finished (also when marked as watched by hand) into
  their SIMKL history and, for anime, their MyAnimeList list (episodes watched; completed after the
  last one; a rewatch leaves a finished entry alone). Everyone connects their own accounts under
  **Settings → Account**: SIMKL with a code typed in at simkl.com/pin, MyAnimeList through its
  sign-in page, after which they paste the address it sent them to. An admin creates the apps
  and enters their ids: SIMKL at <https://simkl.com/settings/developer/> (`simkl_client_id`),
  MyAnimeList at <https://myanimelist.net/apiconfig>, type "other" (`mal_client_id`,
  `mal_redirect_url` as entered there, `mal_client_secret` only if it shows one). MyAnimeList
  needs titles with a MyAnimeList id, which **Anime details** adds; later seasons are found
  through MyAnimeList's sequels, and episodes counted on from the start of a show (101 …) are
  counted into the right season.
  **Letterboxd sync** goes the other way: each person signs in with their Letterboxd account
  (user name or email, then the password, and a two-step code if they use one) under **Settings →
  Account**. A movie they finish goes into their Letterboxd diary with the date — a rewatch when
  Letterboxd has it as watched already — and their rating; a rating given within three days after
  goes into that entry, a later one is set on the film. A movie marked as watched by hand is marked
  as watched there, without a diary entry (both can be switched off). **Send all ratings** sends
  every movie rating they gave here, a few at a time. Letterboxd has no open API, so the plugin signs
  in like the website (with `cloudscraper`, which the Docker image brings) and keeps the password to
  sign in again by itself. Cloudflare sometimes holds the requests back: what waits is shown in the
  panel and goes later (on the next change, once a day, or with **Send now**), waiting longer after
  each refusal. Movies are found on Letterboxd by their TMDB or IMDb id; episodes are left out.
  **Telegram / Pushover** sends the events chosen in `events` to Telegram chats and Pushover, in
  their own message format: new titles (one message per scan, movies by name and episodes by show;
  a single title with its poster and link), playback started, stopped or finished (with the
  player and poster), problems reported, downloads ready, invites, new users, scans and server
  starts; and, whatever `events` says, a warning when a disk is nearly full (`disk_warnings`:
  false turns it off). Telegram needs a bot made with @BotFather (`telegram_bot_token`); an admin connects
  chats and groups under **Settings → Account** with a link and a code (in a group: `/start@bot
  <code>`), sees them there, removes them and sends a test message. Pushover needs the app's token
  (`pushover_token`) and the user or group keys (`pushover_users`). Messages are in `language`
  (`"de"`, `"en"`; empty = the language of the admin who opened the panel last).
  **New on Lichtspiel** collects the movies and episodes added and sends everyone who wants it one
  message a week (`every`: `"week"` or `"day"`; `weekday`, default `"friday"`; a day missed while
  the server was off is made up for) with the posters: an e-mail, and/or a Telegram message with
  the posters as an album. Episodes are grouped by show (`3 new episodes · S01E01–E02, S01E04`),
  titles link to their page when the address used in invite links is set, and `skip_libraries`
  leaves libraries out by name. Under **Settings → Account** each person enters their e-mail
  address, connects Telegram (a link to the bot and a code, sent there with Start) and can ask for
  a preview; admins can also send it to everyone at once. E-mail goes through the server's mail
  server (Settings → General); the plugin's own `smtp_…` settings are only for a different one.
  Telegram needs the token of a bot made with @BotFather (`telegram_bot_token`).
  **Smart home** switches Home Assistant scenes when playback starts, pauses and stops (dim the
  lights, lights back on). It needs the Home Assistant address (`home_assistant_url`) and a
  long-lived access token (`home_assistant_token`; your profile in Home Assistant → Security), and
  one rule per room in `rules`: `{"name": "Living room", "players": ["Samsung"], "users": [],
  "types": ["movie", "episode"], "play": "scene.movie", "pause": "scene.pause", "stop":
  "scene.lights_on"}`. `players` are parts of the player's name (empty = every player), `users`
  names people and `types` the kinds of title (empty = all). An action is a scene, script or
  automation (`scene.…`, `script.…`, `automation.…`), a Home Assistant webhook (`webhook:<id>`) or
  any `http(s)://` address, which gets the event as JSON (`event`, `user`, `player`, `type`,
  `title`, `show`, `year`, `progress`). Under **Settings → Account** everyone can switch it off for
  themselves; admins also see the players seen lately with the rules they fall under, and can try
  each action.
  **Anime details** finds anime on AniList (no key needed) and adds the AniList score, links to
  AniList and MyAnimeList and the animation studio (`studio`; instead of the TV channel). If the
  settings say so it also takes AniList's title (`title`: `"romaji"`, `"english"` or `"native"`;
  empty keeps the title), its summary in English (`summary`: `"missing"` = only when there is
  none, `"always"`, `"never"`) and its genres (`genres`). Anime are the titles in the libraries
  named in `libraries`; with none named, titles whose original title is Japanese and that are
  animated.
  The **Library doctor** looks through the library after each scan that changed something, once
  a day and on **Check now** (the button turns while it checks, and then says what it found), and shows admins on its page in the left menu what may need a hand:
  titles that are there twice (versions merged on purpose do not count), videos below a width
  (`min_width`, default 1280 = HD; 0 = do not check), videos with no audio in the chosen
  languages (`languages`, default `["de"]`; it notes subtitles in them) or whose audio has no
  language at all, files whose streams could not be read, movies without a year, episodes
  without season or number, and titles for which no details were found online. Each entry links
  to its title and can be ignored; `skip_libraries` leaves libraries out by name (an anime
  library in Japanese …).
  **Smart collections** fills collections in the movie and TV libraries from lists (on a library's
  **Collections** they come first, under **From lists**, and show also below the smallest size), once a day and on
  **Update now** (admins, under **Settings → Account**, with how many of each list you have; the
  update runs on in the background and shows which list it is on, and leaving the page loses nothing;
  **Show missing** lists the titles of a list you don't have, each linked to its Letterboxd, IMDb or TMDB page,
  with **I have it …** to search your libraries (episodes too) for your title of it — a show's finale shown in
  cinemas as a film that you have as the episode — which then counts in every list and plays in its place in the playlist
  (an episode in the playlist only, not in the collection; **Assign** picks it), **Hide** for one you don't want, and
  **Wish for it** (with the **Wish list** plugin on, for a title with a TMDB id) to wish for it there; the first two can be undone there;
  **Save as playlist** makes the titles you have (a TV show with all its episodes) into a playlist "Smart collection: …" of the admin who clicks, in the list's order,
  each title once, filled anew when saved again):
  `imdb-top-250` (IMDb's Top 250 through its copy on Letterboxd, as IMDb blocks programs),
  `oscar-best-picture` (Wikidata), `tmdb-popular` and `tmdb-top-rated` (100 movies each),
  `tmdb-tv-popular` and `tmdb-tv-top-rated` (100 TV shows each) and any public TMDB list by its address,
  movies and TV shows mixed (the TMDB ones with the TMDB key from **Settings → Movie and show details**), and any public Letterboxd list or watchlist by its
  address (or its boxd.it share link) — the lists are a table in the plugin's settings (a name and a source per line, the
  sources offered to pick), `libraries` by name
  (empty = every movie and TV library). Titles are found by TMDB or IMDb id, else by title and year
  (a TV show by the show's ids, not its episodes'; TMDB numbers movies and shows apart, so a movie
  never stands in for a show with the same number); only
  titles you have go in. A collection the plugin filled keeps up with its list (titles that leave
  the list leave it), a title put in it by hand stays, and downloading details again does not
  remove it. A list taken out of the settings empties its collection. A list that cannot be read
  leaves its collection as it is; Wikidata is asked once a week, and while it does not answer
  (it may let programs ask only once a minute) its last answer is used.
  **Letterboxd import**: each person downloads their data on letterboxd.com (Settings → Import &
  Export → Export your data), uploads the ZIP in their panel under **Settings → Account** (in the
  web page) and brings in, each on a click, what they watched (with the dates from their diary
  and how often), their ratings (½–5 stars become 1–10; a rating they already gave stays), their
  watchlist and each of their lists — onto their watchlist or as a playlist "Letterboxd: …" (filled
  anew when brought in again). A list exported on its own joins the upload. Films are found by
  their TMDB or IMDb id, looked up once on Letterboxd while the page shows how far it is (a film
  found by its title and year needs none); each shows how many of it are in the libraries.
  **Clean-up suggestions** helps when the disk fills up: once a day and on **Look through now** it
  shows admins on its page in the left menu three lists, each with its total size: titles nobody
  watched for `unwatched_months` (default 12) that have been there at least as long, titles
  everyone has seen (the user names in `people`, or everyone) and nobody played in the last 30
  days, and the 50 biggest titles for their running time (gigabytes per hour). A show counts as
  one title with all its episodes; versions merged into a title and libraries in `skip_libraries`
  are left out. Nothing goes by itself: each title links to its page, can be kept off the lists,
  and has a **Delete** button (after asking) when **Allow media deletion** is on and the admin may
  delete — the files go as with **Delete** on the title's page.
  The **Wish list** gives everyone a page in the left menu: search for a movie or show,
  wish for it, and see how the wishes stand (wished, downloading with its percentage, downloaded,
  here). A wish goes straight to Radarr (movies) or Sonarr (shows), which look for it; a title
  wished by several people goes there once. Without them (or for shows when only Radarr is set
  up, and the other way round) the titles are searched at TMDB and a wish only lands on the list — a list of requests for
  the admins, who get the title some other way. When the title arrives in the library the wish is
  marked as here, and leaves the list 30 days later. What the library has already shows as
  **already here** in the search and cannot be wished for (an open wish for it counts as here). Admins see every wish and who made it and
  can remove one. Settings: the TMDB key from **Settings → Movie and show details** (for searching without Radarr / Sonarr) with
  `release_country` (whose release dates and coming movies, e.g. `DE`; default `US`), `upcoming_movies`
  (how many coming movies of that country the calendar shows to wish for, 40; 0 = none), and/or `radarr_url` and
  `radarr_api_key` and/or `sonarr_url` and `sonarr_api_key` (Settings → General in Radarr / Sonarr), optionally the quality profile and root
  folder by name (`radarr_quality_profile`, `radarr_root_folder`, … — empty takes the first), at
  most `max_open_wishes` open wishes per person (default 10, 0 = no limit), and `only_admins`.
  **Subtitles**
  downloads missing subtitles for new movies and episodes from OpenSubtitles. They go to the
  server's data folder, `<data>/subtitles/` with the video's folder below it (for
  `/media/Movies/Heat (1995)/Heat (1995).mkv`:
  `<data>/subtitles/media/Movies/Heat (1995)/Heat (1995).de.srt`), so the media folder may stay
  read-only; with `"next_to_video": true` they go next to the video instead. Subtitles needs a
  free API key from <https://www.opensubtitles.com/consumers> in its settings (`api_key`;
  `username` and `password` of an OpenSubtitles account give more downloads a day) and the
  languages (`languages`, default `["de", "en"]`). Languages the video
  already has are skipped; once the daily download limit is reached it waits until the next
  day. `POST /api/plugins/subtitles/call/test` checks the key. Downloaded subtitles are
  synchronized with the sound right away (see [watching.md](watching.md#subtitle-timing)).
- **Trakt** — built in. An admin creates a Trakt app (<https://trakt.tv/oauth/applications/new>, redirect
  URI `urn:ietf:wg:oauth:2.0:oob`) and enters its Client ID and Client Secret under **Settings → Your
  account → Trakt**. Then everyone connects their own Trakt account there (a code to type in at
  trakt.tv/activate). While a movie or episode plays, Trakt shows "watching now" (paused when paused);
  once it is watched it goes into the Trakt history, and so does anything marked as watched by hand.
  **Sync now** (and, when switched on, an automatic sync every hour or so) brings watched titles,
  ratings and the watchlist together in both directions. Nothing is ever removed on either side; when
  a rating differs, the side that changed it since the last sync wins. Titles are matched by IMDb / TMDB
  / TVDB ids, so the details download should be on. The logins and settings are kept in
  `data/trakt.json` (the `/config` volume in Docker), so they survive image updates.
- **English and German** — the web app follows the browser's language; anyone can switch it
  under **Settings → Your account** (kept per browser). Language packs live in `web/lang/`
  (`de.js`); to add another, copy it, translate the texts, and list it in `web-vue/vite.config.ts`
  (`LANGS`) and `web-vue/src/i18n.ts`. The app follows the device's language and has the same
  choice under **Settings → Account → Appearance**; the choice is kept with the account, so the web
  app and the app agree. Its packs live in `clients/lichtspiel/lib/lang/` (`de.dart`); a new one is
  listed in `I18n.names` and `_packs` in `lib/i18n.dart`.
- **A full API** — every feature in the web page is an HTTP + JSON call. The list is built
  in: open `http://<server>:8484/api/docs` or the **API** page in the web app.
- **AI assistants (MCP)** — `/mcp` is an MCP server, so Claude or another assistant can search
  the libraries, read details, mark things watched, keep the watchlist and build playlists,
  always with the rights of the person whose token it uses. Setup: [api.md](api.md#ai-assistants-mcp).
