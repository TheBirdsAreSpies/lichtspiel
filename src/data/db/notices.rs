//! Notifications: what the bell in the web apps and the app shows a person (see api::notices).

use super::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Notice {
    pub id: u64,
    pub user_id: u64,
    /// "episode" (new episodes of a show the person watches: `item_id` is the show, `count` how many,
    /// `detail` the one when it is one: "S2E3 · Title", `latest` its id), "download" (a converted download
    /// is ready), "wish" (a wished title arrived) or "plugin" (`text` from a plugin).
    pub kind: String,
    #[serde(default)]
    pub item_id: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub latest: u64,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// When it came (unix seconds); a merged one moves up.
    pub at: u64,
    #[serde(default)]
    pub read: bool,
}

fn one() -> u32 { 1 }
fn is_zero(v: &u64) -> bool { *v == 0 }
