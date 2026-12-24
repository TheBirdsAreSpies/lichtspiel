//! The whole library in memory (`Db`): its parts, its defaults, reading older versions and keeping it consistent.

use super::*;

impl Db {
    /// Older versions kept sign-in tokens as they were given out; keep only their hash (they still work).
    pub fn hash_old_tokens(&mut self) {
        for t in self.tokens.iter_mut().filter(|t| t.token.len() != 64) { t.token = crate::accounts::auth::token_hash(&t.token); }
    }

    /// Brings a library saved by an older version up to date (at start and after a restore).
    pub fn upgrade(&mut self) {
        if self.ticket_key.is_empty() { self.ticket_key = random_hex(32); }
        self.hash_old_tokens();
        self.settings.settle_behaviours();
    }

    /// Credits markers of an item: set by hand (extra.credits_ms), else from
    /// chapters, but only when credits markers are generated at all (server
    /// setting not "never" and the library's credits detection on).
    pub fn credits_markers(&self, it: &Item) -> Vec<u64> {
        if let Some(a) = it.extra.get("credits_ms").and_then(|v| v.as_array()) {
            return a.iter().filter_map(|v| v.as_u64()).collect();
        }
        let it = self.file_owner(it);
        if let Some(a) = it.extra.get("credits_ms").and_then(|v| v.as_array()) {
            return a.iter().filter_map(|v| v.as_u64()).collect();
        }
        let library_on = self.credits_on(it);
        if self.settings.credits_markers_behaviour == "never" || !library_on {
            return vec![];
        }
        // Found in the last file; counted from the start of the whole movie.
        let start = it.last_file_start_ms();
        it.last_file().map(|f| f.credits_ms.iter().map(|c| c + start).collect()).unwrap_or_default()
    }

    /// Intro detection for an item: a TV library with "Enable intro
    /// detection" on, and the server setting not "never" (only
    /// schedules it for show libraries).
    pub fn intro_on(&self, it: &Item) -> bool {
        self.settings.intro_markers_behaviour != "never"
            && self.sections.iter().find(|s| s.id == it.section_id).is_some_and(|s| s.kind == SectionKind::Show && s.intro_detection)
    }

    /// An episode's intro (start, end ms): set by hand (extra.intro_ms), else found.
    pub fn intro_marker(&self, it: &Item) -> Option<(u64, u64)> {
        let pair = |v: &[u64]| (v.len() == 2 && v[1] > v[0]).then(|| (v[0], v[1]));
        if let Some(a) = it.extra.get("intro_ms").and_then(|v| v.as_array()) {
            return pair(&a.iter().filter_map(|v| v.as_u64()).collect::<Vec<_>>());
        }
        let it = self.file_owner(it);
        if let Some(a) = it.extra.get("intro_ms").and_then(|v| v.as_array()) {
            return pair(&a.iter().filter_map(|v| v.as_u64()).collect::<Vec<_>>());
        }
        if it.kind != ItemKind::Episode || !self.intro_on(it) {
            return None;
        }
        it.file.as_ref().and_then(|f| pair(&f.intro_ms))
    }

    /// An episode's recap ("Previously on", start and end ms), when intro markers are made.
    pub fn recap_marker(&self, it: &Item) -> Option<(u64, u64)> {
        if it.kind != ItemKind::Episode || !self.intro_on(it) {
            return None;
        }
        let f = self.file_owner(it).file.as_ref()?;
        (f.recap_ms.len() == 2 && f.recap_ms[1] > f.recap_ms[0]).then(|| (f.recap_ms[0], f.recap_ms[1]))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Db {
    pub version: u32,
    pub machine_id: String,
    pub next_id: u64,
    pub settings: Settings,
    pub sections: Vec<Section>,
    pub items: Tracked<u64, Item>,
    pub users: Vec<User>,
    pub invites: Vec<Invite>,
    pub tokens: Vec<Token>,
    pub playlists: Vec<Playlist>,
    /// key "user_id:item_id"
    pub views: Tracked<String, ViewState>,
    pub plugins: BTreeMap<String, PluginState>,
    #[serde(default)]
    pub history: Vec<PlayEvent>,
    /// Plays that have ended, oldest first (see PlaySession).
    #[serde(default)]
    pub sessions: Vec<PlaySession>,
    #[serde(default)]
    pub reports: Vec<ProblemReport>,
    #[serde(default)]
    pub downloads: Vec<Download>,
    /// Own channels (api::channels).
    #[serde(default)]
    pub channels: Vec<Channel>,
    /// Guest links (api::share).
    #[serde(default)]
    pub shares: Vec<Share>,
    /// What the bell shows each person (api::notices).
    #[serde(default)]
    pub notices: Vec<Notice>,
    /// Signs the short-lived media tickets (auth::ticket); made on first start.
    #[serde(default)]
    pub ticket_key: String,
}

impl Default for Db {
    fn default() -> Self {
        let mut db = Db {
            version: 1,
            machine_id: random_hex(16),
            next_id: 1,
            settings: Settings::default(),
            sections: vec![],
            items: Tracked::default(),
            users: vec![],
            invites: vec![],
            tokens: vec![],
            playlists: vec![],
            views: Tracked::default(),
            plugins: BTreeMap::new(),
            history: vec![],
            sessions: vec![],
            reports: vec![],
            downloads: vec![],
            channels: vec![],
            shares: vec![],
            notices: vec![],
            ticket_key: random_hex(32),
        };
        db.ensure_default_playlists();
        db
    }
}

impl Db {
    /// Reads an older version's JSON library file.
    pub fn load_json(path: &Path) -> Db {
        let mut db = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Db>(&bytes) {
                Ok(db) => db,
                Err(e) => {
                    let backup = path.with_extension("broken.json");
                    let _ = std::fs::copy(path, &backup);
                    elog!(
                        "library file could not be read ({e}); a copy was kept at {}",
                        backup.display()
                    );
                    Db::default()
                }
            },
            Err(_) => Db::default(),
        };
        db.after_load();
        db
    }

    /// Updates that apply to a library however it was read.
    pub fn after_load(&mut self) {
        // The "Rotten Tomatoes audience" score used to be the critics' average from Wikidata ("5.2/10");
        // the audience's is the Popcornmeter, a percentage, that the next fetch brings where Wikidata has it.
        for it in self.items.values_mut() {
            let Some(r) = it.extra.get_mut("ratings").and_then(|r| r.as_object_mut()) else { continue };
            if r.get("rotten_tomatoes_audience").is_some_and(|a| !a["score"].as_str().is_some_and(|s| s.ends_with('%'))) {
                r.remove("rotten_tomatoes_audience");
            }
        }
        // Servers still called by the old default name get the new one; a name
        // chosen by the owner stays.
        if matches!(self.settings.server_name.trim(), "Home Media Server" | "Media Server") {
            self.settings.server_name = crate::server::APP_NAME.into();
        }
        self.ensure_default_playlists();
        // "Unwatched Movies" used to go from A to Z, so the home page always showed the same first titles;
        // now it is in random order (a new one every hour). A sort the owner chose stays.
        for p in self.playlists.iter_mut().filter(|p| p.default_key.as_deref() == Some("unwatched_movies")) {
            if let Some(q) = p.query.as_mut().filter(|q| q.sort == "title") { q.sort = "random".into(); }
        }
        // "Top Rated" used to take every playable item, so single episodes filled it and hardly a movie was
        // left; now it holds movies and shows. Rules the owner changed stay.
        for p in self.playlists.iter_mut().filter(|p| p.default_key.as_deref() == Some("top_rated")) {
            let Some(q) = p.query.as_mut() else { continue };
            if q.rules.len() == 1 && q.rules[0].field == "rating" {
                q.rules.insert(0, rule("kind", "in", Value::from("movie,show")));
                if p.summary == "Rated 8 or higher." { p.summary = "Movies and shows rated 8 or higher.".into(); }
            }
        }
    }

    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Adds a viewing to the play history.
    /// A watched movie or episode leaves the watchlist; a season or show once
    /// every episode of it is watched.
    pub fn record_play(&mut self, user_id: u64, item_id: u64, manual: bool) {
        self.record_play_at(user_id, item_id, manual, now());
    }

    /// The same for a viewing at another time (imported from elsewhere); the
    /// history stays in time order.
    pub fn record_play_at(&mut self, user_id: u64, item_id: u64, manual: bool, at: u64) {
        let pos = self.history.iter().rposition(|e| e.at <= at).map_or(0, |i| i + 1);
        self.history.insert(pos, PlayEvent { user_id, item_id, at, manual });
        let mut up = vec![item_id];
        let mut at = self.items.get(&item_id).and_then(|i| i.parent_id);
        while let Some(p) = at {
            up.push(p);
            at = self.items.get(&p).and_then(|i| i.parent_id);
        }
        for (n, id) in up.into_iter().enumerate() {
            if self.views.get(&format!("{user_id}:{id}")).is_none_or(|v| v.watchlist_at == 0) {
                continue;
            }
            let done = n == 0 || self.leaves(id).iter().all(|l| *l == item_id || self.view(user_id, *l).view_count > 0);
            if done {
                self.view_mut(user_id, id).watchlist_at = 0;
            }
        }
        if self.history.len() > HISTORY_MAX {
            let extra = self.history.len() - HISTORY_MAX;
            self.history.drain(..extra);
        }
    }

    /// Keeps an ended play for the statistics (when it ran long enough).
    pub fn record_session(&mut self, s: PlaySession) -> bool {
        if s.watched_ms < SESSION_MIN_MS { return false; }
        let pos = self.sessions.iter().rposition(|e| e.at <= s.at).map_or(0, |i| i + 1);
        self.sessions.insert(pos, s);
        if self.sessions.len() > SESSIONS_MAX {
            let extra = self.sessions.len() - SESSIONS_MAX;
            self.sessions.drain(..extra);
        }
        true
    }

    pub fn user(&self, id: u64) -> Option<&User> {
        self.users.iter().find(|u| u.id == id)
    }

    pub fn view(&self, user: u64, item: u64) -> ViewState {
        self.views
            .get(&format!("{user}:{item}"))
            .cloned()
            .unwrap_or_default()
    }

    pub fn view_mut(&mut self, user: u64, item: u64) -> &mut ViewState {
        self.views.entry(format!("{user}:{item}")).or_default()
    }

    pub fn can_see_section(&self, user: &User, section: u64) -> bool {
        user.admin
            || match &user.allowed_sections {
                None => true,
                Some(list) => list.contains(&section),
            }
    }

    /// Library access plus the person's age limit. Seasons and episodes take the
    /// rating of the nearest parent that has one.
    pub fn can_see_item(&self, user: &User, item: &Item) -> bool {
        if !self.can_see_section(user, item.section_id) { return false; }
        let Some(max) = user.max_age else { return true };
        if user.admin { return true; }
        let mut cur = item;
        for _ in 0..4 {
            if !cur.content_rating.trim().is_empty() {
                return match rating_age(&cur.content_rating) {
                    Some(a) => a <= max,
                    None => !user.block_unrated,
                };
            }
            match cur.parent_id.and_then(|p| self.items.get(&p)) { Some(p) => cur = p, None => break }
        }
        !user.block_unrated
    }

    /// A further file of another title that is still there (several versions of one episode or movie):
    /// shown under that title, not as a title or an episode of its own.
    pub fn is_version(&self, i: &Item) -> bool {
        i.version_of().is_some_and(|m| self.items.contains_key(&m))
    }

    /// For a further episode of a file with several, the item of the first one; any other item itself.
    pub fn file_owner<'a>(&'a self, it: &'a Item) -> &'a Item {
        let path = |i: &Item| i.file.as_ref().map(|f| f.path.clone());
        it.file_of().and_then(|o| self.items.get(&o)).filter(|o| path(o) == path(it)).unwrap_or(it)
    }

    /// The other episodes in the same file (S01E04E06), in order. One that is a version of another
    /// item is named as it is, not as that item.
    pub fn file_mates(&self, id: u64) -> Vec<u64> {
        let Some(it) = self.items.get(&id) else { return vec![] };
        let (Some(_), Some(f)) = (it.file_episodes(), &it.file) else { return vec![] };
        let mut v: Vec<&Item> = self.items.values()
            .filter(|o| o.id != id && o.parent_id == it.parent_id && o.file.as_ref().is_some_and(|x| x.path == f.path)).collect();
        v.sort_by_key(|o| o.index);
        v.into_iter().map(|o| o.id).collect()
    }

    pub fn children(&self, parent: u64) -> Vec<&Item> {
        let mut v: Vec<&Item> = self
            .items
            .values()
            .filter(|i| i.parent_id == Some(parent) && !self.is_version(i))
            .collect();
        Self::sort_children(&mut v);
        v
    }

    /// `children` of every item at once, in one pass through the library: for work on many seasons
    /// (calling `children` for each would go through the whole library each time).
    pub fn children_of_all(&self) -> std::collections::HashMap<u64, Vec<&Item>> {
        let mut map: std::collections::HashMap<u64, Vec<&Item>> = std::collections::HashMap::new();
        for i in self.items.values() {
            if let Some(p) = i.parent_id { if !self.is_version(i) { map.entry(p).or_default().push(i); } }
        }
        for v in map.values_mut() { Self::sort_children(v); }
        map
    }

    fn sort_children(v: &mut [&Item]) {
        // Songs of a double album: disc by disc.
        let disc = |i: &Item| i.extra.get("disc").and_then(|d| d.as_u64()).unwrap_or(0);
        v.sort_by(|a, b| {
            disc(a)
                .cmp(&disc(b))
                .then(a.index.unwrap_or(0).cmp(&b.index.unwrap_or(0)))
                .then(a.sort_title.cmp(&b.sort_title))
        });
    }

    /// All playable items below an item (a show → its episodes).
    pub fn leaves(&self, id: u64) -> Vec<u64> {
        let Some(item) = self.items.get(&id) else {
            return vec![];
        };
        if item.kind.playable() {
            return vec![id];
        }
        // One pass through the library per level (seasons, then their episodes), not one per season.
        let mut kids: std::collections::HashMap<u64, Vec<&Item>> = std::collections::HashMap::new();
        let mut level = std::collections::HashSet::from([id]);
        while !level.is_empty() {
            for i in self.items.values() {
                if let Some(p) = i.parent_id.filter(|p| level.contains(p)) { if !self.is_version(i) { kids.entry(p).or_default().push(i); } }
            }
            let below = level.iter().filter_map(|p| kids.get(p)).flatten().filter(|i| !i.kind.playable() && !kids.contains_key(&i.id)).map(|i| i.id).collect();
            level = below;
        }
        for v in kids.values_mut() { Self::sort_children(v); }
        fn walk(kids: &std::collections::HashMap<u64, Vec<&Item>>, id: u64, out: &mut Vec<u64>) {
            for c in kids.get(&id).into_iter().flatten() {
                if c.kind.playable() { out.push(c.id); } else { walk(kids, c.id, out); }
            }
        }
        let mut out = vec![];
        walk(&kids, id, &mut out);
        out
    }

    /// The default playlists every user gets. They are smart playlists whose
    /// rules are worked out per user (their own watch state).
    pub fn ensure_default_playlists(&mut self) {
        let defaults: Vec<(&str, &str, &str, SmartQuery)> = vec![
            (
                "continue",
                "Continue Watching",
                "Everything you started but did not finish.",
                SmartQuery {
                    match_all: true,
                    rules: vec![rule("in_progress", "is", Value::Bool(true))],
                    sort: "last_viewed_at:desc".into(),
                    limit: Some(50),
                    sections: vec![],
                },
            ),
            (
                "recent_movies",
                "Recently Added Movies",
                "Movies added in the last 30 days.",
                SmartQuery {
                    match_all: true,
                    rules: vec![
                        rule("kind", "is", Value::from("movie")),
                        rule("added_at", "in_last_days", Value::from(30)),
                    ],
                    sort: "added_at:desc".into(),
                    limit: Some(50),
                    sections: vec![],
                },
            ),
            (
                "recent_episodes",
                "Recently Added Episodes",
                "TV episodes added in the last 30 days.",
                SmartQuery {
                    match_all: true,
                    rules: vec![
                        rule("kind", "is", Value::from("episode")),
                        rule("added_at", "in_last_days", Value::from(30)),
                    ],
                    sort: "added_at:desc".into(),
                    limit: Some(50),
                    sections: vec![],
                },
            ),
            (
                "unwatched_movies",
                "Unwatched Movies",
                "Movies you have not seen yet.",
                SmartQuery {
                    match_all: true,
                    rules: vec![
                        rule("kind", "is", Value::from("movie")),
                        rule("watched", "is", Value::Bool(false)),
                    ],
                    // Random (a new order every hour), so the home page shows something else each time.
                    sort: "random".into(),
                    limit: None,
                    sections: vec![],
                },
            ),
            (
                "favorites",
                "Favorites",
                "Everything you marked with a heart.",
                SmartQuery {
                    match_all: true,
                    rules: vec![rule("favorite", "is", Value::Bool(true))],
                    sort: "title".into(),
                    limit: None,
                    sections: vec![],
                },
            ),
            (
                "top_rated",
                "Top Rated",
                "Movies and shows rated 8 or higher.",
                SmartQuery {
                    match_all: true,
                    // Movies and whole shows: single episodes (often rated 9 and more) would fill every place.
                    rules: vec![rule("kind", "in", Value::from("movie,show")), rule("rating", "gte", Value::from(8))],
                    sort: "rating:desc".into(),
                    limit: Some(100),
                    sections: vec![],
                },
            ),
        ];
        for (key, title, summary, query) in defaults {
            if self
                .playlists
                .iter()
                .any(|p| p.default_key.as_deref() == Some(key))
            {
                continue;
            }
            let id = self.new_id();
            let t = now();
            self.playlists.push(Playlist {
                id,
                owner_id: 0,
                title: title.into(),
                summary: summary.into(),
                kind: PlaylistKind::Smart,
                items: vec![],
                query: Some(query),
                default_key: Some(key.into()),
                shared: true,
                pinned: true,
                created_at: t,
                updated_at: t,
            });
        }
    }
}
