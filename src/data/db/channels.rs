//! Own channels: a programme that runs on its own from a show, a collection or a genre (see api::channels).

use super::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Channel {
    pub id: u64,
    pub name: String,
    /// What it shows: "show" (`value` = the show's id: its episodes), "collection" or "genre" (`value` = the
    /// name: its movies and shows' episodes, in `section` only when set).
    pub source: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<u64>,
    /// In a new order each time round, instead of in order (the episodes, the movies by year).
    #[serde(default)]
    pub shuffle: bool,
    /// Minutes of break after each movie (0 = none).
    #[serde(default)]
    pub pause: u64,
    /// When the programme began (s): where it stands now is counted from here.
    pub started_at: u64,
}
