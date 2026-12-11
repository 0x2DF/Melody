//! Types that cross IPC (SDS §7). The UI's types are generated from these.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Origin {
    Library,
    Catalog,
    Preset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Availability {
    Available,
    Unavailable,
    Cached,
    /// Gated by tier.
    Locked,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Track {
    pub id: String,
    pub origin: Origin,
    pub title: String,
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_artist: Option<String>,
    pub album_id: String,
    /// The album artist's entry in the Artists view.
    pub artist_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_no: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc_no: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    pub genres: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mbid: Option<String>,
    pub track_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_id: Option<String>,
    pub availability: Availability,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum TrackSort {
    #[default]
    Title,
    Artist,
    /// Album, then disc and track number.
    Album,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct TrackQuery {
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
    /// Words that must all appear, as in search.
    pub filter: Option<String>,
    #[ts(as = "Option<TrackSort>")]
    pub sort: TrackSort,
    #[ts(as = "Option<bool>")]
    pub descending: bool,
    #[ts(as = "Option<u32>")]
    pub offset: u32,
    /// Zero means the largest page.
    #[ts(as = "Option<u32>")]
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TrackPage {
    pub items: Vec<Track>,
    /// Matches in the whole result, not just this page.
    pub total: u32,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct AlbumQuery {
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    pub track_count: u32,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_id: Option<String>,
    /// Header colour derived from the artwork.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub album_count: u32,
    pub track_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct ScanFolder {
    pub id: String,
    pub path: String,
    pub display_name: String,
    pub reachable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_scan_at: Option<i64>,
    /// Tracks under this folder, including those shared with a nested folder.
    pub track_count: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Subfolder {
    pub name: String,
    /// Relative to the scan folder, separated by `/`.
    pub path: String,
    pub track_count: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FolderListing {
    pub folder_id: String,
    pub path: String,
    pub folders: Vec<Subfolder>,
    /// Tracks directly in this folder.
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SearchScope {
    Library,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct SearchResults {
    pub library: Vec<Track>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ScanProgress {
    /// New and changed files read so far.
    pub processed: u32,
    /// New and changed files found; zero while folders are being walked.
    pub total: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ScanSummary {
    pub added: u32,
    pub updated: u32,
    pub moved: u32,
    pub removed: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ScanReportEntry {
    pub path: String,
    pub reason: String,
    pub at: i64,
}
