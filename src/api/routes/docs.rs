//! The API documentation: every address with what it does (GET /api/docs), and the groups the API page shows.
//! Each address also has its details in docs_details.json: the query parameters, an example body and
//! answer (the answers are real ones of a test server with a small library), other addresses that do
//! the same, who may call it (none, user, admin) and whether the API page offers to try it.

/// (method, path, what it does).
pub const ROUTES: &[(&str, &str, &str)] = &[
    ("GET", "/api/status", "Server name, version and whether first-time setup is needed (no sign-in)"),
    ("POST", "/api/setup", "First start only: create the owner account {username, password}"),
    ("POST", "/api/login", "Sign in {username, password} → {token}; send the token as the X-Token header or Authorization: Bearer"),
    ("POST", "/api/logout", "Forget this token"),
    ("POST", "/api/link", "Ask for a sign-in code {device?, link?} → {id, code, expires_in, qr}; show the code on the device, no sign-in needed (with link, the web address of this app, qr is an SVG of link#/link/CODE)"),
    ("GET", "/api/link/{id}", "Poll a sign-in code → {status: pending} or {status: ok, token, user} once somebody confirmed it (410 when it expired)"),
    ("POST", "/api/link/confirm", "Signed in: confirm the code shown on a device {code} so that device signs in as you (eight wrong codes in five minutes lock you out)"),
    ("GET", "/api/home", "Home profiles to pick on the sign-in screen (only answered in the local network; no sign-in)"),
    ("POST", "/api/home/{id}/login", "Sign in as a home profile {pin} → {token} (local network only; five wrong PINs lock it for five minutes)"),
    ("GET", "/api/tokens", "Your tokens (devices and scripts) by short id; the token itself is never shown again"),
    ("POST", "/api/tokens", "Make an extra token for a script {device} → token (shown once)"),
    ("POST", "/api/tokens/rotate", "Swap the token you are using for a new one; the old one stops working. {all: true} also signs out every other device"),
    ("DELETE", "/api/tokens/{id}", "Revoke one of your tokens"),
    ("GET", "/api/ticket", "A short-lived ticket for addresses, used as ?ticket= instead of the token: ?item={id} for its video, subtitles, stills and theme (5-6 hours), ?path= for one file to save (a download, the log, the report, the library file), or none for pictures and pre-roll videos (1-1.5 hours) → {ticket, expires}"),
    ("GET", "/api/me", "Who is signed in"),
    ("POST", "/api/me/password", "Change your password {old, new}"),
    ("PUT", "/api/me/sidebar", "The left menu as you want it {order: [keys], hidden: [keys]}; a key is s<library id>, playlists or p:<plugin id>"),
    ("GET", "/api/docs", "This list"),
    ("GET", "/api/filters", "Fields, operators and sort keys for filters and smart playlists"),
    ("POST", "/mcp", "MCP server (Model Context Protocol, Streamable HTTP) for AI assistants: search, details, watched state, watchlist, playlists, and the whole API, with your rights; sign in with Authorization: Bearer <token>"),
    ("GET", "/identity", "Server id and version (no sign-in)"),
    ("GET", "/app.apk", "The Android app (also Fire TV) of the newest release, fetched from GitHub and kept by the server (no sign-in)"),
    ("GET", "/api/app", "Which Android app the server hands out at /app.apk, the newest on GitHub, and with sign-in its address at home and a QR code (no sign-in)"),
    ("GET", "/helper/source/{token}", "The video the transcode helper converts, with Range (a key per stream, no sign-in)"),
    ("GET", "/library/sections", "Libraries you may see (movies and TV shows are separate libraries)"),
    ("POST", "/library/sections", "Admin: add a library {name, type: movie|show|other, paths: [..], language}"),
    ("GET", "/library/sections/{id}", "One library"),
    ("PUT", "/library/sections/{id}", "Admin: change {name, paths, credits_detection, intro_detection, scan_interval_minutes (null = the server's, 0 = never), language, sources} (language: details language for this library, empty = the server's; sources: the details sources switched on, the online ones in the order they are asked: tmdb, wikidata (movies), tvmaze (shows), omdb, plugins; null = all, TMDB first; changing either downloads the details again)"),
    ("DELETE", "/library/sections/{id}", "Admin: remove a library (files stay on disk)"),
    ("POST", "/library/sections/{id}/refresh", "Admin: scan the library now (?wait=1 to wait for the result, ?path= to scan only one folder of it)"),
    ("POST", "/library/sections/{id}/analyze", "Admin: read every file of the library again with ffprobe (in the background)"),
    ("POST", "/library/sections/{id}/deepanalyze", "Admin: deep analysis of the library: read every packet to work out the connection speed each file needs (in the background)"),
    ("POST", "/library/sections/{id}/emptyTrash", "Admin: take the unavailable items (files gone from disk) out of the library for good"),
    ("GET", "/library/sections/{id}/all", "Browse: ?type=movie|show|episode &sort=title|year:desc|added_at:desc|rating:desc|random &genre=Drama &year>=2000 &unwatched=1 &title~=star &q= &offset &limit"),
    ("GET", "/library/sections/{id}/genres", "Genres and years in a library with counts"),
    ("GET", "/library/sections/{id}/collections", "The library's collections, each with its size, how many of them you have seen (viewedLeafCount), smart when a plugin fills it from a list, onHome when it is a row on your home page, a picture and the address of its items"),
    ("PUT", "/library/sections/{id}/collections/home", "Put a collection on your home page as a row {title, on} (a pinned smart playlist of your own; on=false takes it off)"),
    ("GET", "/library/sections/{id}/categories", "The library's categories (one per genre) with a picture and size"),
    ("GET", "/library/metadata/{id}/related", "Rows for a movie or show page: Other Editions, Related Movies/Shows, More by <first director>, More with <first two actors> (?count=, default 6)"),
    ("GET", "/library/sections/{id}/filters", "Every filter the library page offers (?type=show|season|episode, ?collection= for one collection's titles), with the values found and counts, counted on what the filters in the address leave (the same as /all takes: ?unwatched=true, ?genre=…, ?collection= for one collection; a filter that is on is counted without itself) (labels and folders for the owner only; duplicates with ?includeAdvanced=1); use them in /all as field=value (several: a,b)"),
    ("GET", "/library/metadata/{id}", "One movie, show, season or episode with media details"),
    ("PUT", "/library/metadata/{id}", "Admin: edit {language_override, credits_detection (on/off/empty = library), title, sort_title, summary, year, genres, rating, content_rating, tagline, studio, original_title, originally_available, directors, writers, producers, countries, labels, collections, edition}"),
    ("GET", "/library/metadata/{id}/children", "Seasons of a show, episodes of a season"),
    ("GET", "/library/metadata/{id}/allLeaves", "Every episode of a show"),
    ("GET", "/library/metadata/{id}/thumb", "Poster picture"),
    ("GET", "/library/metadata/{id}/art", "Wide background picture (from the online details)"),
    ("GET", "/library/metadata/{id}/logo", "The logo chosen for a title; 404 without one"),
    ("GET", "/library/metadata/{id}/square", "The square poster chosen for a title; 404 without one"),
    ("PUT", "/library/metadata/{id}/image/{slot}", "Admin: choose a picture by hand (slot: poster, art, logo or square) {data: base64, also as a data: address} or {url}"),
    ("GET", "/library/metadata/{id}/images/{slot}", "Admin: the pictures TMDB has for a movie or show to choose from (slot: poster, art or logo): {images: [{preview, url, lang, width, height}]}, the details' language first"),
    ("DELETE", "/library/metadata/{id}/image/{slot}", "Admin: take the hand-chosen picture away again (a refresh brings the online one back)"),
    ("GET", "/library/metadata/{id}/matches", "Admin: search online details for a movie or show ?title= &year= (for Fix match)"),
    ("PUT", "/library/metadata/{id}/match", "Admin: use this online match {source: tmdb|tvmaze|wikidata, id} → plot, cast, posters, episodes"),
    ("DELETE", "/library/metadata/{id}/match", "Admin: unmatch: forget the online details and go back to the file names (also PUT …/unmatch); automatic matching then leaves it alone until a new match"),
    ("POST", "/library/metadata/{id}/refresh", "Admin: download the details again"),
    ("GET", "/library/metadata/{id}/cast/{n}", "Photo of the n-th cast member (older downloads)"),
    ("GET", "/library/people/{key}", "An actor and every movie and show you can see that they are in (with their role) ?name= "),
    ("GET", "/library/people/{key}/details", "About an actor from TMDB: biography, birth, more photos, filmography with what of it is in your libraries (item) ?name= &refresh=1"),
    ("GET", "/library/people/{key}/media", "The same list at a second address"),
    ("GET", "/library/people/{key}/thumb","An actor's photo; one photo per person, shared by everything they are in"),
    ("GET", "/library/metadata/{id}/markers", "Credits markers (ms), where they came from and where the video counts as watched"),
    ("GET", "/library/metadata/{id}/chapters", "The chapters of a movie or episode [{index, title, start, end (ms), thumb}]; thumb is a picture from the chapter"),
    ("GET", "/library/metadata/{id}/mediainfo", "Everything about the files of a movie or episode, read with ffprobe now: {files: [{id, part, name, size, container, bitrate (kbit/s), duration, streams: […]}]}, the parts of a split one and its other versions too; the path (file) for admins only"),
    ("GET", "/library/metadata/{id}/lyrics", "The words of a song {synced, lines: [{t (ms, when synchronized), text}]}, from a .lrc / .txt file beside it or the song's tags; 404 without"),
    ("PUT", "/library/metadata/{id}/markers", "Admin: set credits markers {credits: [ms, …]} or {credits: null} to use the chapters again"),
    ("POST", "/library/sections/{id}/credits", "Admin: run credits detection for a library now (in the background; see /api/metadata/status)"),
    ("POST", "/library/metadata/{id}/credits", "Admin: run credits detection for one movie, show, season or episode"),
    ("POST", "/library/sections/{id}/intros", "Admin: run intro detection for a TV library now (compares the sound at the start of each season's episodes; in the background)"),
    ("POST", "/library/metadata/{id}/intros", "Admin: run intro detection for one show, season or episode (its whole season)"),
    ("POST", "/library/sections/{id}/refreshMetadata", "Admin: download details again for a whole library (in the background)"),
    ("GET", "/api/activity", "Admin: what the server is doing and what is planned: the running job with the names still to do, scanning, the details waiting, and what the automatic credits and intro detection will do next"),
    ("POST", "/api/job/cancel", "Admin: stop the running background job (credits or intro detection, analysis, optimizing) and running library scans after the file they are working on"),
    ("GET", "/api/metadata/status", "Background work: details waiting and being downloaded, the last result, and any running job (credits detection) with progress"),
    ("GET", "/library/metadata/{id}/history", "Play history of a movie, show, season or episode, newest first (the owner sees everyone's, others their own)"),
    ("POST", "/library/metadata/{id}/report", "Report a problem {kind: playback|video|audio|subtitles|metadata|other, note}"),
    ("DELETE", "/library/metadata/{id}", "Delete the files of a movie or episode (or every episode of a season or show) from disk; needs media deletion allowed in the settings and, for others than admins, the right to delete"),
    ("POST", "/library/metadata/{id}/theme", "Admin: cut a show's theme music from an intro now, again also when it was cut before → {folder_theme: the theme file in its folder that is played instead, or null}"),
    ("POST", "/library/metadata/{id}/analyze", "Admin: read the files again with ffprobe (streams, length; in the background)"),
    ("POST", "/library/metadata/{id}/deepanalyze", "Admin: deep analysis: read every packet to work out the connection speed the files need (in the background)"),
    ("POST", "/library/metadata/{id}/optimize", "Admin: save a version every browser plays directly {quality: original|tv|mobile} (in the background; played instead of converting)"),
    ("GET", "/api/duplicates", "Admin: the movies and episodes that are in the library more than once (?section= for one library), a group each with what every copy's file has (resolution, HDR, sound, subtitles, size, who watched it) and the best one marked → {size, groups: [{id, title, best, copies: [..]}]}; needs duplicate_cleanup on"),
    ("POST", "/api/duplicates/resolve", "Admin: keep one copy and delete the files of the others {keep, remove: [ids]}; their watched state, ratings, history and playlist places go to the one kept → {kept, removed, deleted}"),
    ("POST", "/api/duplicates/keep", "Admin: these copies are meant to be there {ids: [..]}: left out of the duplicates page and filter until another copy comes"),
    ("GET", "/api/night", "Movie night: what a new one can be chosen from ?kind=movie|show|both &unwatched=1 &section= &max_age= &year_from= &year_to= → {count, genres: [{name, count}]}"),
    ("POST", "/api/night", "Movie night: start a vote on movies, shows or both {count (20), kind (movie, show, both), unwatched (true: only ones you have not seen; a show: not started), genre, section, max_minutes (a show: per episode), max_age (only titles rated for that age; none without a rating), year_from, year_to (released in these years, a show: begun; none without a year)} → the night with its code, link, qr (SVG) and your key; others join with the link, without an account"),
    ("GET", "/api/night/{code}", "How a movie night stands (no sign-in) ?key= (yours, for your own votes) → {code, link, qr, host, people: [{name, voted, done, away (their page is closed: not waited for)}], films: [{id, title, year, type (movie, show), episodes, summary, tagline, directors (a show: its creators), cast: [{name, role}], duration, genres, rating, poster}], matched, done, top (the most liked once all are through without a match), me}"),
    ("POST", "/api/night/{code}/join", "Take part in a movie night (no sign-in) {name} → the night with your key"),
    ("POST", "/api/night/{code}/vote", "A thumb up or down in a movie night (no sign-in) {key, id, like}, or {key, id, undo: true} to take one back → the night (matched: the first movie everyone likes)"),
    ("GET", "/api/night/{code}/poster/{id}", "The poster of one of a movie night's movies (no sign-in) ?w="),
    ("DELETE", "/api/night/{code}", "End your movie night"),
    ("GET", "/api/shares", "Admin: the guest links there are → {shares: [{code, link, qr, item, title, season, episode, episodeTitle, note, createdAt, expiresAt, maxPlays (0 = no limit), plays, active}], publicUrl (a public address is set)}"),
    ("POST", "/api/shares", "Admin: a guest link to one movie or episode, for someone without an account {item, days (3, at most 90), plays (1; 0 = no limit), note (who it is for)} → the link"),
    ("DELETE", "/api/shares/{code}", "Admin: end a guest link"),
    ("GET", "/api/share/{code}", "What a guest link shows (no sign-in) ?key= (of a viewing that runs: also the audio tracks, subtitles and parts)"),
    ("POST", "/api/share/{code}/start", "Start watching with a guest link (no sign-in; counts as one viewing) {key (one that still runs goes on, not counted)} → the title with the viewing's key, good for 12 hours"),
    ("GET", "/api/share/{code}/poster", "The poster of a guest link's title (no sign-in) ?w="),
    ("GET", "/api/share/{code}/{key}/stream/{what}", "The video of a guest link while a viewing runs (no sign-in): decision (how it plays: {method, allowed, start}), file (as it is), video.mp4 (converted) or subtitles/{n} (WebVTT); ?offset= &quality= &audio= &subtitle= &part= &videoCodecs="),
    ("GET", "/api/notifications", "The bell: your notifications, newest first {unread, notifications: [{id, kind: episode|download|wish|plugin, at, read, count, detail, text, latest, item}]} (episode: item is the show, count how many new ones, detail the one when it is one, latest its id)"),
    ("POST", "/api/notifications/read", "Mark {id} read, or without an id all of yours"),
    ("DELETE", "/api/notifications", "Clear all your notifications"),
    ("GET", "/api/channels", "Own channels: each with what is on now and next for you {channels: [{id, name, source, value, section, shuffle, label, now: {start, end, offset, item}, next}], now, can_edit} (ms since 1970; a channel with nothing on for you is left out; in a break after a movie now is the title that comes then, its start still ahead); with ?hours= (at most 48) also each one's guide"),
    ("GET", "/api/channels/{id}", "A channel with what is on now (offset: how far it is, to join there) and its guide ?hours= (6; at most 48)"),
    ("GET", "/api/channels/suggestions", "Admin: channels to make with one click from what the library has most of {suggestions: [{name, source, value, shuffle, count}]}: the biggest genres, collections of 3 movies or more, the shows with the most episodes; ones there already are left out"),
    ("GET", "/api/channels/sources", "Admin: what a channel can be made of ?section=: {shows: [{id, title, year, section}], collections: [names], genres: [names]}"),
    ("POST", "/api/channels", "Admin: a new channel {name, source: show|collection|genre, value: the show's id or the name, section (for a collection or genre: only this library), shuffle, pause: minutes of break after each movie (0 to 30)}; its programme begins now"),
    ("PATCH", "/api/channels/{id}", "Admin: change a channel (the same fields); its programme goes on"),
    ("DELETE", "/api/channels/{id}", "Admin: remove a channel"),
    ("POST", "/api/merge", "Admin: merge movies or episodes into one with several versions (1080p, 4K …) {ids: [first = the one that stays, ..]}; the others are left out of the lists and offered on its page"),
    ("POST", "/library/metadata/{id}/split", "Admin: take the merged versions apart again (?version=<id> for just one of them) → {split}"),
    ("DELETE", "/library/metadata/{id}/optimize", "Admin: delete the optimized versions"),
    ("GET", "/api/log", "Admin: the server's recent messages (the last 500) → {lines: [{t, msg}]}, oldest first"),
    ("GET", "/api/optimized", "Admin: every optimized version → {items: [{id, title, quality, size}]}"),
    ("DELETE", "/api/optimized", "Admin: delete all optimized versions → {removed}"),
    ("POST", "/api/maintenance/optimize", "Admin: compact the library file → {before, after} bytes"),
    ("POST", "/api/maintenance/cleanup", "Admin: remove leftover conversions and old cache files → {freed} bytes"),
    ("POST", "/api/maintenance/themes", "Admin: cut the theme music of every show still waiting for it from an intro, now and in the background → {started, shows}"),
    ("GET", "/api/log/download", "Admin: the whole server log as a text file (?gz=1: compressed)"),
    ("GET", "/api/maintenance/backups", "Admin: the backups in the backup folder → {backups: [{name, size, time}]}, newest first"),
    ("POST", "/api/maintenance/restore", "Admin: put a backup back in place of the library {name}; the current state is backed up first"),
    ("GET", "/library/sections/{id}/firstCharacter", "How many items start with each letter, with the filters of /all → {Directory: [{key, size}]}"),
    ("POST", "/api/maintenance/backup", "Admin: save a copy of the library file into the backup folder now → {path}"),
    ("GET", "/api/maintenance/database", "Admin: download a copy of the library file"),
    ("GET", "/api/maintenance/report", "Admin: download a text report (version, system, libraries, settings without keys, plugin messages)"),
    ("GET", "/api/reports", "Admin: reported problems ?open=1"),
    ("PUT", "/api/reports/{id}", "Admin: {resolved: true|false}"),
    ("DELETE", "/api/reports/{id}", "Admin: delete a report"),
    ("POST", "/api/together", "Watch together: open a room {item, position} → {code}; send the link #/together/{code}"),
    ("GET", "/api/together/{code}", "A room's state {item, position (ms), paused, seq, members}; asking keeps you in it"),
    ("POST", "/api/together/{code}", "Play, pause, seek or switch video for everyone {position, paused, item}"),
    ("DELETE", "/api/together/{code}", "Leave a room"),
    ("GET", "/api/together/{code}/people", "Who else may see the room's video, to ask them in → {people: [{id, name, online, invited, in_room}]}"),
    ("POST", "/api/together/{code}/invite", "Ask people into the room {users: [ids]}; they see the invitation in the app"),
    ("DELETE", "/api/together/{code}/invite", "Say no to an invitation"),
    ("GET", "/api/together/invites", "Rooms you were asked into → {invites: [{code, by, item, title, members}]}"),
    ("GET", "/api/together/{code}/guest", "The link for guests without an account of a room you are in → {guest: {link, qr, control, guests} or null, publicUrl}"),
    ("POST", "/api/together/{code}/guest", "Make the room's link for guests, or change it {control (true: guests may play, pause and jump too; false)} → as the GET"),
    ("DELETE", "/api/together/{code}/guest", "End the room's link for guests"),
    ("GET", "/api/guest-room/{code}", "A room as its guests see it (no sign-in) ?key= (yours: you stay in it) &item= (the title you have already: its details are left out) → the title and room: {position (ms), paused, seq, by, control, elsewhere, people}"),
    ("POST", "/api/guest-room/{code}/join", "Watch along in a room as a guest (no sign-in) {name} → the room with your key"),
    ("POST", "/api/guest-room/{code}/update", "Play, pause or jump for everyone as a guest, where guests may (no sign-in) {key, position (ms), paused} → {seq}"),
    ("GET", "/api/guest-room/{code}/poster", "The poster of what the room plays (no sign-in) ?w="),
    ("GET", "/api/guest-room/{code}/{key}/stream/{what}", "The video for a guest in a room (no sign-in): as /api/share/{code}/{key}/stream/{what}"),
    ("GET", "/api/players", "\"Play on …\": the apps you may start a movie or episode on (yours, and for a home profile those of the other home profiles) ?self=your own player id → {players: [{id, name, product, user, mine}]}"),
    ("GET", "/api/players/wait", "For an app that can be played on: wait up to 25 s for an order ?id=player id &name= &product= → {orders: [{action: play, item, offset?, by, title}]}; asking keeps it listed"),
    ("POST", "/api/players/{id}/play", "Start a movie or episode on a player {item, offset? (ms; without it the player resumes)}"),
    ("GET", "/api/players/{id}", "Remote control: what a player plays → {id, name, product, online, state: {item, title, subtitle, position, duration, paused, volume, next} or null}"),
    ("POST", "/api/players/{id}/command", "Remote control: {action: pause|resume|toggle|seek|skip|next|stop|volume, value?} (seek to value ms, skip by value ms, volume 0–100)"),
    ("POST", "/api/players/state", "For the player itself: say what it plays ?id= {state} (null: nothing) → {watched} (a remote control is looking: report every second or two)"),
    ("GET", "/library/metadata/{id}/decision", "How it would play: direct, remux or transcode ?quality=720p-4; with &offset=seconds also \"start\", where stream.mp4 asked for that time really starts (a copied picture starts at a key frame)"),
    ("GET", "/library/parts/{id}/file", "The original file, with seeking (Range requests); ?download=1"),
    ("GET", "/library/parts/{id}/subtitles/{n}", "A subtitle track as WebVTT (n, or xN for side files), with its timing set by synchronizing or by hand"),
    ("POST", "/library/parts/{id}/subtitles/{n}/sync", "Admin: listen to the sound and move the subtitle track so its lines fall on the speech (also fixes 23.976 / 25 fps stretches); only kept when certain. Takes a while"),
    ("PUT", "/library/parts/{id}/subtitles/{n}/timing", "Admin: set the timing of a subtitle track {offset_ms, scale} or move it {delta_ms}, or {reset: true}"),
    ("GET", "/library/parts/{id}/frame", "A small still for the player's seek bar ?t=seconds (rounded to 10 s, cached)"),
    ("GET", "/video/transcode/{id}/stream.mp4", "Converted stream for any container ?quality= &offset=seconds &audio=streamIndex &transcode=1 &level=4.1 (H.264 level the player needs)"),
    ("GET", "/video/transcode/hls/{session}/{file}", "The playlist and parts of an HLS stream started with start.m3u8 (the session id is the key; no sign-in)"),
    ("GET", "/video/transcode/{id}/start.m3u8", "HLS (MPEG-TS, H.264/AAC) stream ?quality= &offset= &level=4.1 (redirects to the playlist)"),
    ("GET", "/status/sessions", "What is playing right now"),
    ("GET", "/video/transcode/sessions", "Admin: running HLS transcodes"),
    ("DELETE", "/video/transcode/sessions/{id}", "Stop a transcode"),
    ("POST", "/:/timeline", "Report progress ?ratingKey= &time=ms &state=playing|paused|stopped (&channel=1: watching on a channel, no resume point; marked watched only with channels_mark_watched on and played from nearly its beginning) → {ok, watched, minutesLeft (screen time left today, for a profile with screen time)}; {ok: false, stopped: true, message} when the owner stopped it or screen time is up (then also screenTime: true)"),
    ("POST", "/:/scrobble", "Mark watched ?key= (several: key=1,2,3)"),
    ("POST", "/:/unscrobble", "Mark unwatched ?key= (several: key=1,2,3)"),
    ("POST", "/:/rate", "Your rating ?key= &rating=0-10"),
    ("PUT", "/api/items/{id}/favorite", "{favorite: true|false}"),
    ("PUT", "/api/items/{id}/tracks", "The sound and subtitles chosen for its movie or show (an episode: its show) {audio: \"de\", subtitle: \"off\" | \"en\" | \"en:forced\" | \"en:sdh\"}; \"\" or null takes a choice away; items show it as trackPick"),
    ("POST", "/api/continue/remove", "Take titles off your Continue Watching row without marking them watched {ids: [..]}; they come back once watched again"),
    ("GET", "/api/items/{id}/activity", "Who watched, is watching, rated or put this title on their watchlist (a show or season: its episodes too), newest first; your own always, other people's when they share it (shareActivity pref), an admin sees everyone's"),
    ("PUT", "/api/items/{id}/watchlist", "Put a movie, show, season or episode on your watchlist or take it off {watchlist: true|false}; watching it takes it off by itself (a show once every episode is watched)"),
    ("POST", "/api/me/prefs", "Settings that follow you from browser to browser {key: text, …}; null removes a key (GET /api/me returns them as prefs)"),
    ("POST", "/api/me/profile", "Your full name and e-mail address {full_name, email} (each only when sent)"),
    ("POST", "/api/me/2fa/setup", "Start two-step sign-in → {secret, uri, qr (an SVG picture of the link)} for an authenticator app (not active yet)"),
    ("POST", "/api/me/2fa/enable", "Switch it on with a code from the app {code}"),
    ("POST", "/api/me/2fa/disable", "Switch it off {password, code}"),
    ("GET", "/library/metadata/{id}/theme", "The theme music of a movie or show: a theme.mp3 or theme-1.mp3 (also .m4a .flac .ogg .wav .aac) in its folder, else for a show the one cut from its intro during maintenance; 404 when there is none"),
    ("GET", "/api/preroll", "A video to play before a movie (from the pre-roll list in the settings) → {url} or {url: null}"),
    ("GET", "/api/preroll/{n}/file", "One of the pre-roll videos, with seeking"),
    ("GET", "/api/rss", "Your watchlist feed {enabled, url}; the address holds a private key, so a feed reader needs no sign-in"),
    ("POST", "/api/rss", "{enabled: true|false, regenerate: true} switch your watchlist feed on or off, or make a new address"),
    ("GET", "/rss/watchlist/{key}.xml", "Public: the watchlist as RSS (the key is the private part of the address)"),
    ("GET", "/api/watchlist", "Your watchlist ?sort=added (newest first)|oldest|title|year|rating|added_at &type=movie|show|season|episode, and the filters of a library page (genre=…, year>=…, q=…, rules=…)"),
    ("GET", "/api/short", "Something short: what fits into ?minutes=30 (time left to watch), from what you are watching (begun, next episodes) and your watchlist (a show gives its next unseen episode) &limit=30"),
    ("GET", "/api/upcoming", "Coming soon: episodes of shows in your libraries and titles from plugins (Radarr / Sonarr through the wish list) still to come ?days=1…90 (default 30) → {today, entries: [{kind, show_id, title, year, season, episode, name, date, poster, thumb, note, source}]}"),
    ("GET", "/api/watchlist/filters", "The filters of the library menu with the values found on your watchlist ?type=movie|show|season|episode &includeAdvanced=1; counted on what the filters in the address leave, as for a library"),
    ("POST", "/api/watchlist", "Put several on your watchlist or take them off {ids: [..], watchlist: true|false}"),
    ("GET", "/api/downloads", "Your downloads, newest first, with state (queued|converting|ready|failed), progress and size ?all=1 (admin: everyone's)"),
    ("POST", "/api/downloads", "Download movies or episodes (a season or show: every episode) {ids: [..], quality: original|1080p-8|720p-4|…}; the original, or a file that already fits, is ready at once, others are converted in the background"),
    ("GET", "/api/downloads/{id}/file", "Save a ready download (?part=n for a movie in parts, original quality)"),
    ("POST", "/api/downloads/{id}/retry", "Try a failed download again"),
    ("DELETE", "/api/downloads/{id}", "Remove a download (stops its conversion, deletes the converted copy)"),
    ("DELETE", "/api/downloads", "Remove several ?state=finished (ready and failed)|ready|failed|all &all=1 (admin: everyone's)"),
    ("GET", "/api/dashboard", "Admin: what is playing (who, how, bandwidth), processor and memory of the computer and the server, bytes sent, the last hour in samples, users and who is active"),
    ("GET", "/api/dashboard/stats", "Admin: bandwidth (all and outside the local network), processor and memory (computer and server) and streams over ?range=realtime|12h|24h|7d|30d|90d|365d|all, as samples on an even grid"),
    ("POST", "/api/dashboard/stop", "Admin: stop what a user is playing {user, item, message}: converted streams end at once, the player shows the message on its next report, and the same video can't start again for 30 s unless the player heard it"),
    ("GET", "/api/dashboard/history", "Admin: viewings of the last days ?days=30 &user=id as [[at, user, kind, minutes], …] to count per day, plus most played titles, top users and the latest viewings"),
    ("GET", "/api/stats/plays", "The statistics page: like /api/dashboard/history (?days=365, up to 3660), with the most watched shows, movies and genres, and prev (the time before, to compare), rewatched, decades, countries, cast and directors (with how many movies and shows, and which: titles), marathon, progress (shows finished, going, given up) and library (how much of it was ever watched); everyone but an admin gets only their own viewings"),
    ("GET", "/hubs", "Home rows: continue watching, rows for the time of year (Halloween, Christmas, New Year's Eve, Valentine's Day; ?date=MM-DD tries a day), recently added movies and TV, the movies you watched last, pinned playlists"),
    ("GET", "/hubs/sections/{id}", "A library's Recommended rows: continue watching, recently released and added, today's genre, person or network, unwatched picks, the time of year, recently watched; ?date=MM-DD tries a day, ?count= titles per row (20)"),
    ("GET", "/hubs/home/continueWatching", "Started but not finished, plus next episodes"),
    ("GET", "/hubs/home/onDeck", "Next episode of shows you are watching"),
    ("GET", "/hubs/home/recentlyAdded", "Newest items ?type=movie|episode &limit="),
    ("GET", "/hubs/search", "Search titles and genres ?query="),
    ("GET", "/playlists", "Playlists: filter ?kind=default|smart|manual &smart=1 &owner=me|others|server &title=… &min_items= &pinned=1; sort ?sort=title|updated_at:desc|item_count:desc|duration|created_at"),
    ("POST", "/playlists", "Create {title, summary, kind: manual|smart, ids: [..], query: {match_all, rules: [{field, op, value}], sort, limit, sections}, shared, pinned}"),
    ("POST", "/playlists/preview", "Try smart rules without saving {query}"),
    ("GET", "/playlists/{id}", "One playlist"),
    ("PUT", "/playlists/{id}", "Change {title, summary, query, shared, pinned}"),
    ("DELETE", "/playlists/{id}", "Delete (default playlists can only be unpinned)"),
    ("GET", "/playlists/{id}/items", "Contents, with the same filters and sorts as browsing (no sort or ?sort=playlist keeps your order)"),
    ("GET", "/playlists/{id}/filters", "The filters of the library menu with the values found in the playlist ?type=movie|episode &values=0 &filter=genre; counted on what the filters in the address leave, as for a library"),
    ("POST", "/playlists/{id}/items","Add {ids: [..]} or ?ids=1,2 (a show or season adds all its episodes)"),
    ("DELETE", "/playlists/{id}/items/{itemId}", "Remove one entry (a show or season removes all its episodes)"),
    ("DELETE", "/playlists/{id}/items", "Remove several ?ids=1,2 (or {ids: [..]}), or everything ?all=1"),
    ("POST", "/playlists/{id}/items/remove", "Same as above for clients that can't send a body with DELETE {ids: [..]} or {all: true}"),
    ("PUT", "/playlists/{id}/items/{itemId}/move", "Reorder ?after=itemId (0 = to the top)"),
    ("POST", "/playlists/{id}/copy", "Save a playlist's current contents as a new manual playlist"),
    ("GET", "/api/users", "Admin: every user"),
    ("POST", "/api/users", "Admin: add a local user directly, without an invite {username, password, email, admin, allowed_sections: [ids]|null, home, pin} (a home profile needs no password)"),
    ("PATCH", "/api/users/{id}", "Admin: {screen_time: {minutes, weekend_minutes, bedtime: 20:00, until: 07:00} (null: none), admin, allowed_sections: [ids]|null, allow_transcode, allow_delete, allow_download, reset_2fa (true: switch off their two-step sign-in), max_age (age limit, null = none), block_unrated, kids (kids mode: a simpler app without settings, downloads or deleting), password, email, home, pin (empty removes it)}"),
    ("PUT", "/api/users/{id}/avatar", "Admin: a person's profile picture {emoji} | {data: base64 JPEG, PNG, WebP or GIF, at most 2 MB} | {remove: true} → {ok, avatar, avatar_url}"),
    ("PUT", "/api/me/avatar", "Your profile picture (not in kids mode) {emoji} | {data: base64 picture, at most 2 MB} | {remove: true} → {ok, avatar, avatar_url}"),
    ("GET", "/api/avatar/{id}", "A person's own profile picture (for someone signed in; without a sign-in only a home profile's, in the local network)"),
    ("DELETE", "/api/users/{id}", "Admin: remove a user"),
    ("DELETE", "/api/users/{id}/tokens", "Admin: sign a user out everywhere"),
    ("GET", "/api/invites", "Admin: open and used invites"),
    ("POST", "/api/invites", "Admin: invite someone {email, note, days, allowed_sections, admin, send_mail, lang} → link to send; with send_mail the server mails it (mailed: true, or mail_error)"),
    ("DELETE", "/api/invites/{code}", "Admin: cancel an invite"),
    ("GET", "/api/invites/{code}", "Check an invite (no sign-in)"),
    ("POST", "/api/invites/{code}/accept", "Join with an invite {username, password, email} → token (no sign-in)"),
    ("POST", "/api/password/forgot", "Forgot password {name: user name or e-mail address, lang}: a link to set a new one goes to the account's e-mail address (no sign-in; needs the mail server in the settings)"),
    ("GET", "/api/password/reset/{code}", "Check a link from the forgot-password mail → {valid, username} (no sign-in)"),
    ("POST", "/api/password/reset/{code}", "Set the new password {password}; signs out every device (no sign-in)"),
    ("GET", "/api/plugins", "Admin: installed plugins, their hooks, settings and errors"),
    ("POST", "/api/plugins/reload", "Admin: look for new or changed plugins"),
    ("POST", "/api/plugins/upload", "Admin: install a plugin from a zip {data: base64 (at most 35 MB), replace: true to put it over the one with the same id} → {ok, id, name, version, replaced, enabled, files, count, errors}; 409 with exists when it is there already"),
    ("POST", "/api/plugins/{id}/enable", "Admin: switch a plugin on"),
    ("POST", "/api/plugins/{id}/disable", "Admin: switch a plugin off"),
    ("PUT", "/api/plugins/{id}/settings", "Admin: plugin settings {..}"),
    ("GET", "/api/plugins/log", "Admin: recent plugin runs"),
    ("DELETE", "/api/plugins/{id}", "Admin: delete a plugin: its folder and its settings (one shipped with the server does not come back)"),
    ("PUT", "/api/plugins/{id}/placement", "Admin: where the plugin's panel is shown {placement: settings|sidebar|both, empty = where the plugin suggests}"),
    ("GET", "/api/plugins/panels", "Switched-on plugins that give each person a panel → {panels: [{id, name, description, settings, sidebar, admins_only}]}: in Settings → Account and/or as a page in the left menu"),
    ("GET", "/api/plugins/{id}/library", "For a plugin with reads_library: every movie and episode with its files (key=… from server.library)"),
    ("GET", "/api/plugins/{id}/history", "For a plugin with reads_library: one person's play history ?user=name&since=unix seconds (key=… from server.history) → {plays: [{at, manual, item}]}"),
    ("POST", "/api/plugins/{id}/call/{action}", "Run a plugin's own action (any JSON body is passed on); an answer with mark_watched marks those items watched for you"),
    ("GET", "/api/settings", "Admin: server settings"),
    ("POST", "/api/settings/mail-test", "Admin: send a test mail with the mail server from the settings {to (empty = your own address), lang}"),
    ("PUT", "/api/settings", "Admin: change {server_name, hw_accel: auto|none|vaapi|qsv|nvenc, transcoder_quality: automatic|speed|quality|max, h264_preset, h264_minimum_crf, hw_constant_quality, hdr_tone_mapping, relay_server, relay_secret, transcode_helper, transcode_helper_secret, transcode_helper_source, scheduled_scans_enabled, scan_interval_minutes, watched_threshold_percent, played_at_behaviour: 0-3, credits_markers_behaviour: never|scheduled|asap (likewise intro_markers_behaviour, loudness_behaviour, thumbnails_behaviour, subtitle_sync_behaviour), max_transcodes, continue_watching_weeks, continue_watching_limit, continue_watching_include_premieres, metadata_enabled, meta_cast, meta_artwork, local_pictures, local_pictures_first, nfo_read, nfo_write, nfo_dir, pictures_dir, meta_episodes, meta_ratings, music_details, meta_person_details, metadata_language (see languages), cast_photos_limit, tmdb_api_key, imdb_ratings_file, watch_folders, credits_from_picture, port (after a restart), public_url, smtp_host, smtp_port, smtp_security: starttls|ssl|none, smtp_user, smtp_password, smtp_from, home_profiles, duplicate_cleanup, screen_time, channels, channels_mark_watched, kids_mode, movie_night, guest_links, guest_rooms_all, notifications, offline_episodes, trusted_proxies, ffmpeg, ffprobe, transcoding_enabled, group_recent_episodes, preroll_paths, max_gpu_transcodes, max_cpu_transcodes, transcode_dir, downloads_dir, remote_max_mbps (0 = no limit for people outside the home network), max_remote_plays, paused_stop_minutes, no_auth_networks, maintenance_start_hour, maintenance_end_hour, utc_offset_minutes, backup_enabled, backup_dir, backups_keep, optimize_weekly, cleanup_weekly, refresh_metadata, refresh_metadata_days (1-365), refresh_details, refresh_details_new_days (1-365), refresh_details_old_days (1-365), refresh_details_max (1-5000 a night), deep_analysis}"),
    ("GET", "/api/transcoder", "Admin: is ffmpeg there, which hardware encoders; helper: whether the transcode helper answers and what it converts with"),
    ("GET", "/api/browse", "Admin: list folders on the server ?path= (to pick library folders)"),
    ("POST", "/api/nfo/write", "Admin: write the details of every movie and show (with their episodes) into .nfo files next to the videos (in the background; files other programs wrote are left alone)"),
    ("POST", "/api/imdb-ratings/refresh", "Admin: download IMDb's ratings file now and update every rating (in the background; progress in /api/metadata/status)"),
    ("GET", "/api/import/old-server", "Admin: is the old server's data found here, is an import running, and the last import's report"),
    ("GET", "/api/import/old-server/preview", "Admin: what the old server's database holds ?db=folder or file: libraries with suggested folders here, accounts, counts; 202 {reading: true} while a large one is still being read: ask again"),
    ("GET", "/api/trakt", "Your Trakt connection: whether the server has a Trakt app, whether you are connected (and as whom), what the last sync did; admins also get the Client ID and the settings"),
    ("PUT", "/api/trakt", "Admin: change {client_id, client_secret, scrobble, send_marked_watched, sync_enabled, sync_watched, sync_ratings, sync_watchlist, interval_minutes}"),
    ("POST", "/api/trakt/connect", "Start connecting your Trakt account → {code, url, expires_in, interval}: type the code in at the address"),
    ("POST", "/api/trakt/poll", "Ask whether the code was typed in → {status: waiting|connected|expired|denied}"),
    ("POST", "/api/trakt/disconnect", "Forget (and revoke) your Trakt login"),
    ("POST", "/api/trakt/sync", "Sync your watched titles, ratings and watchlist with Trakt now, in both directions (in the background; the result is in GET /api/trakt)"),
    ("GET", "/api/plex-sync", "Admin: syncing with a Plex server: address, interval, what is synced, folder translations, Plex accounts (tokens shown as their last letters), whether it runs and the last run's report"),
    ("PUT", "/api/plex-sync", "Admin: change {enabled, url, interval_minutes, watched, resume, ratings, markers, matches, playlists, watchlist, direction, path_map: [{from, to}], accounts: [{id?, token?, user_id}]} (a known id without a token keeps its token)"),
    ("POST", "/api/plex-sync/test", "Admin: check {url?, token? or account_id?}: the Plex server's name, its movie and show libraries and their folders with the folder here"),
    ("POST", "/api/plex-sync/run", "Admin: sync with Plex now (in the background; the report is in GET /api/plex-sync)"),
    ("POST", "/api/import/old-server", "Admin: import {db, path_map: [{from, to}], accounts: {oldAccountId: userId}, libraries, watched, playlists, markers, details} (in the background; progress in /api/metadata/status)"),
];

/// The topic an address belongs to, in the order the API page shows them.
pub const GROUPS: &[&str] = &[
    "Server and sign-in",
    "Libraries",
    "Movies, shows and episodes",
    "Playback and streaming",
    "Watched, ratings and favourites",
    "Home and search",
    "Playlists",
    "Users and invites",
    "Plugins",
    "Settings",
    "Dashboard",
];

pub fn route_group(path: &str) -> &'static str {
    let g = if path.starts_with("/library/sections") || path.starts_with("/api/browse") || path.starts_with("/api/import") || path.starts_with("/api/plex-sync") {
        1
    } else if path.starts_with("/library/metadata/{id}/decision") || path.starts_with("/library/parts") || path.starts_with("/video") || path.starts_with("/status") || path.starts_with("/api/downloads") {
        3
    } else if path.starts_with("/library/metadata") || path.starts_with("/library/people") || path.starts_with("/api/metadata") {
        2
    } else if path.starts_with("/api/dashboard") {
        10
    } else if path.starts_with("/:/") || path.starts_with("/api/items") || path.starts_with("/api/watchlist") {
        4
    } else if path.starts_with("/hubs") || path.starts_with("/api/filters") {
        5
    } else if path.starts_with("/playlists") {
        6
    } else if path.starts_with("/api/users") || path.starts_with("/api/invites") || path.starts_with("/api/trakt") {
        7
    } else if path.starts_with("/api/plugins") {
        8
    } else if path.starts_with("/api/settings") || path.starts_with("/api/transcoder") {
        9
    } else if path.starts_with("/library") {
        // Any other library address belongs with the movies and shows, never with sign-in.
        2
    } else {
        0
    };
    GROUPS[g]
}


/// The details of every address, keyed "METHOD /path" (docs_details.json).
pub fn route_details() -> &'static serde_json::Map<String, serde_json::Value> {
    static D: std::sync::OnceLock<serde_json::Map<String, serde_json::Value>> = std::sync::OnceLock::new();
    D.get_or_init(|| serde_json::from_str(include_str!("docs_details.json")).unwrap_or_default())
}

/// One address for GET /api/docs: method, path, what it does and its details.
pub fn route_json(r: &(&str, &str, &str)) -> serde_json::Value {
    let mut v = serde_json::json!({"method": r.0, "path": r.1, "description": r.2});
    if let Some(d) = route_details().get(&format!("{} {}", r.0, r.1)).and_then(|d| d.as_object()) {
        for (k, x) in d { v[k] = x.clone(); }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_address_has_its_details_and_no_details_are_left_over() {
        let d = route_details();
        assert!(!d.is_empty(), "docs_details.json is not valid JSON");
        for r in ROUTES {
            let key = format!("{} {}", r.0, r.1);
            let Some(x) = d.get(&key) else { panic!("no details for {key} in docs_details.json") };
            let auth = x["auth"].as_str().unwrap_or("");
            assert!(matches!(auth, "none" | "user" | "admin"), "{key}: auth {auth}");
            assert_eq!(r.2.starts_with("Admin:"), auth == "admin", "{key}: \"Admin:\" and auth {auth}");
            assert!(x.get("returns").is_some(), "{key}: no example answer");
        }
        for key in d.keys() {
            assert!(ROUTES.iter().any(|r| format!("{} {}", r.0, r.1) == *key), "{key} is in docs_details.json but not in ROUTES");
        }
    }
}
