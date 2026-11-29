//! Playlists and smart playlist rules.

use super::*;

/// One condition of a smart playlist (or of a library filter).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rule {
    pub field: String,
    #[serde(default = "default_op")]
    pub op: String,
    #[serde(default)]
    pub value: Value,
}

fn default_op() -> String {
    "is".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct SmartQuery {
    /// true = every rule must match; false = any rule.
    #[serde(default = "yes")]
    pub match_all: bool,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// e.g. "added_at:desc" or "title" (several separated by commas).
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub limit: Option<usize>,
    /// Only look in these libraries (empty = all the user may see).
    #[serde(default)]
    pub sections: Vec<u64>,
}

pub(super) fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PlaylistKind {
    /// Items picked by hand, in the order chosen.
    Manual,
    /// Items chosen by rules, refreshed every time it is opened.
    Smart,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Playlist {
    pub id: u64,
    /// 0 = a default playlist the server provides for everyone.
    pub owner_id: u64,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub kind: PlaylistKind,
    #[serde(default)]
    pub items: Vec<u64>,
    #[serde(default)]
    pub query: Option<SmartQuery>,
    #[serde(default)]
    pub default_key: Option<String>,
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub pinned: bool,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Playlist {
    pub fn is_default(&self) -> bool {
        self.default_key.is_some()
    }
}


pub fn rule(field: &str, op: &str, value: Value) -> Rule {
    Rule {
        field: field.into(),
        op: op.into(),
        value,
    }
}

/// A collection on the home page is a pinned smart playlist of its own owner: "collection is <name>"
/// within its library, in the order of the years (a film series from the first part on).
impl Db {
    /// Whether this collection is on this person's home page.
    pub fn collection_on_home(&self, owner: u64, sid: u64, title: &str) -> bool {
        self.collection_playlist(owner, sid, title).is_some_and(|i| self.playlists[i].pinned)
    }

    /// The playlist made for this collection (also when it was taken off the home page on the playlist's page).
    fn collection_playlist(&self, owner: u64, sid: u64, title: &str) -> Option<usize> {
        self.playlists.iter().position(|p| {
            p.owner_id == owner && p.kind == PlaylistKind::Smart && p.query.as_ref().is_some_and(|q| {
                q.sections == [sid] && q.rules.iter().any(|r| r.field == "collection" && r.op == "is" && r.value.as_str() == Some(title))
            })
        })
    }

    /// Puts a collection on this person's home page or takes it off; true when something changed.
    pub fn set_collection_on_home(&mut self, owner: u64, sid: u64, title: &str, on: bool) -> bool {
        match (self.collection_playlist(owner, sid, title), on) {
            (None, false) => false,
            (Some(i), true) => !std::mem::replace(&mut self.playlists[i].pinned, true),
            (Some(i), false) => {
                self.playlists.remove(i);
                true
            }
            (None, true) => {
                let kind = match self.sections.iter().find(|s| s.id == sid).map(|s| s.kind) {
                    Some(SectionKind::Show) => "show",
                    _ => "movie",
                };
                let id = self.new_id();
                let t = now();
                self.playlists.push(Playlist {
                    id,
                    owner_id: owner,
                    title: title.into(),
                    summary: String::new(),
                    kind: PlaylistKind::Smart,
                    items: vec![],
                    query: Some(SmartQuery {
                        match_all: true,
                        rules: vec![rule("kind", "is", Value::from(kind)), rule("collection", "is", Value::from(title))],
                        sort: "year,title".into(),
                        limit: None,
                        sections: vec![sid],
                    }),
                    default_key: None,
                    shared: false,
                    pinned: true,
                    created_at: t,
                    updated_at: t,
                });
                true
            }
        }
    }
}
