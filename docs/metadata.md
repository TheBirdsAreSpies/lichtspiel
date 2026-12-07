# Movie and show details

Where titles, plots, pictures and ratings come from, and how to name files so they are found. Back to the [README](../README.md).

New movies and TV shows get their details from the internet automatically: **plot, cast
(with roles and photos), directors, writers, genres, rating, age rating, studio, poster and
background picture**, plus **season posters and every episode's title, plot, picture and air
date**. The movie or show page shows all of it, with links to IMDb, TMDB, TVmaze or
Wikipedia.

- Without any setup, movies come from **Wikidata + Wikipedia** (the plot is the article's
  plot section) and TV shows from **TVmaze**.
- For better matches, cast photos for movies and plots in your language, get a free API
  key at themoviedb.org (Settings → API) and paste it under **Settings → Movie and show
  details → TMDB API key**.
- **Plots from IMDb:** get a free key at omdbapi.com and paste it under **Settings → Movie
  and show details → OMDb API key**. From then on movie and show plots are IMDb's (in
  English); your movies get them in the background right after you save the key. (IMDb has
  no free service of its own and doesn't allow reading its pages, so OMDb is the way to get
  its plots.) Without the key the plot comes from Wikipedia or TMDB as before.
- **Language:** choose the language of titles, plots and episode names under **Settings →
  Movie and show details**; each library can have its own on the **Libraries** page ("Same as
  server" by default). Changing it downloads the details again in the background. Show
  plots come from Wikipedia in your language; episode names are only translated with a TMDB
  key. Episodes TMDB has no name or plot for in your language get the English ones.
- **Progress:** while details are being downloaded (or credits detected, or ratings
  updated) the top bar shows what is happening and how much is left, and open pages update
  themselves when new details arrive.
- **Ratings:** the page shows scores from **IMDb**, **Rotten Tomatoes** (Tomatometer),
  **Metacritic** and **TMDB**, each with the site's mark (drawn by the web app; Rotten
  Tomatoes shows the tomato from 60 % and the splat below, its audience score (Popcornmeter, only
  where Wikidata has it) a full bucket of popcorn from 60 % and a tipped one below, Metacritic's square takes the
  colour of the score). Rotten Tomatoes and Metacritic come from
  Wikidata (when Wikidata does not answer while details are fetched, the scores from before stay,
  the server log says so, and it is asked again after an hour, then 4, 16 and 64 hours, at last once
  a week); IMDb from IMDb's free ratings file (about 9 MB, downloaded once a week; can be
  switched off in Settings; **Refresh metadata** and a new match take the title's IMDb rating
  from that file at once); TMDB needs a TMDB key. Your own rating is given with **five
  stars, half stars included**: click the left half of a star for a half star (each half star
  is 1 point on the 0–10 scale used by the API, so 3½ stars = 7).
- If something was matched wrongly, or not at all, open it and press **Fix match…**: search
  by title and year and click the right entry. **Refresh details** downloads them again.
- All pictures (posters, backgrounds, actor photos, episode pictures) are saved in the data
  folder under `metadata`, so pages load them from your own server. When no background is
  found online, a still from the video is used.
- **Pictures next to the videos** (as tinyMediaManager, Kodi or Jellyfin leave them) are read at
  every scan, also when the video itself did not change. They win over the online ones; a picture
  chosen by hand with **Edit details** wins over both. Both can be switched under **Settings → Movie
  and show details**: *Pictures from your folders* (off: only online pictures, and the ones read
  before are taken away) and *Pictures from your folders before online ones* (off: a picture
  downloaded online replaces the folder's). **Unmatch** brings the folder's pictures back. Names
  (upper or lower case, `.jpg`, `.jpeg`, `.png` or `.webp`):

  | Picture | Movie | Show | Season | Episode |
  |---|---|---|---|---|
  | Poster | `Avatar (2009).jpg`, `Avatar (2009)-poster.jpg`, `poster`, `folder`, `cover`, `movie` | `poster`, `folder`, `cover`, `show` in the show's folder | `season01-poster.jpg` (`season-specials-poster.jpg`) in the show's folder, or `poster` / `folder` / `cover` in the season's folder | `<episode file>-thumb.jpg`, `<episode file>.jpg` |
  | Background | `Avatar (2009)-fanart.jpg` (`-backdrop`, `-background`), `fanart`, `backdrop`, `background`, `art` | `fanart`, `backdrop`, `background`, `art` | `season01-fanart.jpg`, or `fanart` / `backdrop` in the season's folder | |
  | Logo | `Avatar (2009)-clearlogo.png` (`-logo`), `clearlogo`, `logo` | `clearlogo`, `logo` | | |

  The names without the movie's name count only in a folder of the movie's own, not in a library
  folder many movies share.
- **Seasons here, one long season online** (Dragon Ball and other anime at TMDB): the episodes are counted
  through, so `S03E17` gets the details of episode 70. Only when the seasons have no gap and their last
  numbers add up to exactly the number of episodes online; otherwise the server log says what did not fit.
- **A poster that could not be downloaded** (the site did not answer, for example) is written to the
  server log and tried again by itself: after an hour, then at longer intervals, at last once a week.
- **Actors are shared:** each actor's photo is saved once (`metadata/people`) and used by every
  movie and show they appear in. Under each actor you see how many items of the same library
  they are in; click them to see everything of theirs in your libraries (API:
  `/library/people/{key}/media`).
- **Only real photos are used as posters.** Some Wikipedia articles show the film's logo (an
  SVG drawing) instead of a poster; such pictures, title cards and landscape images are
  skipped. Broken pictures saved by an older version are removed when the server starts and
  downloaded again.
- Details you change yourself with **Edit details** are never overwritten.
- For best results name files like `Movies/The Matrix (1999)/The Matrix (1999).mkv` and
  `TV Shows/Twin Peaks/Season 1/Twin Peaks - S01E02.mkv`.

## Naming files (the Plex way)

Movies are read the way Plex's naming guide describes:

| What | Example |
|---|---|
| Movie in its own folder, or on its own | `Avatar (2009)/Avatar (2009).mkv`, `Avatar (2009).mkv` |
| Exact match by id (folder or file name; `{tvdb-…}` for shows, in the show's folder). An id TMDB does not know (TheTVDB keeps a revival like `Scrubs (2026) {tvdb-465690}` as a show of its own, TMDB as a new season) is looked up at TVmaze (shows) or Wikidata (movies) | `Batman Begins (2005) {imdb-tt0372784}`, `{tmdb-272}` |
| A show of the same name with another year (a revival, a remake) is a show of its own | `Scrubs/…` and `Scrubs (2026)/…` |
| Edition | `Blade Runner (1982) {edition-Final Cut}.mkv` |
| Split movie (up to 8 parts, played one after the other) | `The Dark Knight (2008) - pt1.mp4`, `- pt2.mp4` (also cd, disc, disk, dvd, part) |
| Several episodes in one file (4 to 6) | `Sam & Max - S01E04E06.avi`, also `S01E04E05E06`, `S01E04-E06`, `S01E04-06` |
| Extras in a subfolder of the movie's folder | `Avatar (2009)/Trailers/Teaser.mkv` — also `Behind The Scenes`, `Deleted Scenes`, `Featurettes`, `Interviews`, `Scenes`, `Shorts`, `Other`, `Extras` |
| Extras next to the movie | `Avatar (2009)-trailer.mkv` — also `-behindthescenes`, `-deleted`, `-featurette`, `-interview`, `-scene`, `-short`, `-other` |
| A trailer file on its own | `Avatar (2009)/trailer.mkv` or `movie-trailer.mkv` |
| Subtitles next to the video, with their language (`de`, `ger`, `German`) and `forced` or `sdh` / `cc` | `Avatar (2009).de.srt`, `Avatar (2009).en.forced.srt`, `Avatar (2009).en.sdh.srt` |

**Several episodes in one file:** each episode is listed on its own, with its own name, plot and
picture. Playing any of them plays the whole file (it is not cut). Watched to its end, all of them
count as watched, and the next episode is the first one after the file. The numbers are a range:
`S01E04E06` is 4, 5 and 6. Deleting one of them deletes the file, so the others go too.

**Trailers:** the **▶ Trailer** button on a movie or show page plays a trailer file when there
is one. Otherwise it plays the first online trailer found while matching (from TMDB, or from
Wikidata when no TMDB key is set). Online trailers play in the page from YouTube, nothing is
downloaded, and they also appear in the **Extras** row marked "online". Titles matched before
this version get their online trailers after **Refresh metadata**.

Extras are shown on the movie's page, not as movies of their own; an extras folder without a
movie next to it is read as ordinary movies. When a file name finds nothing online (a release
name like `funxd.mkv`), the name of the movie's own folder is tried. Extras in TV libraries are
left out.

**Leaving files out:** a `.lichtspielignore` file in any library folder lists what the scan
skips in that folder and below, one pattern per line (`#` starts a comment):

```
Samples/
*.sample.mkv
Extras/2019/*
```

A pattern without `/` matches a file or folder name at any depth; one with `/` matches the
path from the folder the file is in. `*` stands for any characters except `/`, `**` for any
characters, `?` for one. Upper and lower case count the same.

