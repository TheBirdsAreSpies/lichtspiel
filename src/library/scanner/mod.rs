//! Finds video files in a library's folders, works out movie titles and
//! show / season / episode numbers from the names, and reads each file's
//! container and codecs with ffprobe.

use crate::data::db::{now, sort_title, Db, Item, ItemKind, MediaFile, Section, SectionKind, Stream};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

mod files;
mod names;
mod probe;
mod credits;
mod sidecars;
mod classify;
mod scan;
mod housekeeping;
mod pictures;

pub use files::*;
pub use names::*;
pub use probe::*;
pub use credits::*;
pub use sidecars::*;
pub use classify::*;
pub use scan::*;
pub use housekeeping::*;
pub use pictures::{in_sidecar, local_roots, nfo_root, local_pictures, picture_of, LOCAL_SLOTS, NFO_STORE};

#[cfg(test)]
mod tests;
