//! Guest links: one movie or episode for someone without an account (see api::share).

use super::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Share {
    /// What the link carries (128 random bits); whoever has it may watch.
    pub code: String,
    pub item: u64,
    /// The admin who made it.
    pub by: u64,
    /// Who it is for (only admins see it).
    #[serde(default)]
    pub note: String,
    pub created_at: u64,
    pub expires_at: u64,
    /// How often it may be started; 0 = as often as they like.
    #[serde(default)]
    pub max_plays: u32,
    #[serde(default)]
    pub plays: u32,
    /// The viewings started: their key and until when it works (loading the page again does not count anew).
    #[serde(default)]
    pub viewings: Vec<(String, u64)>,
}
