//! Types that cross IPC (SDS §7). The UI's types are generated from these.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Origin {
    Library,
    Catalog,
    Preset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Availability {
    Available,
    Unavailable,
    Cached,
    /// Gated by tier.
    Locked,
}

impl Availability {
    pub fn playable(self) -> bool {
        matches!(self, Availability::Available | Availability::Cached)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Track {
    pub id: String,
    pub origin: Origin,
    /// The catalog or preset source, and the track's id within it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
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
    /// The audio's codec, or for a source track whose codec is not known, its
    /// container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<u32>,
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
    Catalog,
    Preset,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct SearchResults {
    pub library: Vec<Track>,
    /// Matches among the tracks already mirrored from catalog sources.
    pub catalog: Vec<Track>,
    /// The sources being asked now, each answering with `search:remote_results`.
    pub remote: Vec<RemoteSource>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteSource {
    pub source_id: String,
    pub name: String,
    pub origin: Origin,
}

/// What one source answered to a search.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteResults {
    pub query: String,
    pub source: RemoteSource,
    pub tracks: Vec<Track>,
    /// The source did not answer.
    pub failed: bool,
}

/// Tracks of the Explore view, from one source or several.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExploreTracks {
    pub tracks: Vec<Track>,
    /// The names of the sources that could not be reached. What they answered
    /// earlier may still be listed.
    pub unreachable: Vec<String>,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QueueMode {
    #[default]
    Queue,
    Radio,
    JamHost,
}

/// The tracks a play or queue action refers to. The core expands it, so long
/// lists do not cross IPC.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PlayScope {
    /// A library list with its filter and order. Paging is ignored.
    Library {
        query: TrackQuery,
    },
    Album {
        id: String,
    },
    Artist {
        id: String,
    },
    /// A playlist's entries in order, duplicates and unavailable ones included.
    /// A start track is named by its entry id, as `PlaylistItem::id`.
    Playlist {
        id: String,
    },
    /// Everything below a directory, subfolders included.
    Folder {
        folder_id: String,
        path: String,
    },
    /// Exactly these tracks, in this order.
    Tracks {
        ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueueItem {
    pub entry_id: String,
    pub track: Track,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueueState {
    /// In play order.
    pub entries: Vec<QueueItem>,
    pub current_index: u32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub mode: QueueMode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PlayerStatus {
    /// There is nothing to play.
    #[default]
    Stopped,
    Paused,
    Playing,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct PlayerState {
    pub status: PlayerStatus,
    /// Absent exactly when the queue is empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<QueueItem>,
    pub position_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct PlayerPosition {
    pub position_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlaylistKind {
    User,
    Favorites,
    /// Read-only, computed from the play history.
    MostPlayed,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Playlist {
    pub id: String,
    pub kind: PlaylistKind,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub entry_count: u32,
    pub duration_ms: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Who put an entry in a playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum AddedBy {
    User,
    /// Suggested by autofill.
    Autofill,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct PlaylistItem {
    /// Names this entry, which is not its track: a track can be listed twice.
    pub id: String,
    /// The track as it is now. One that cannot be found is built from what the
    /// entry remembers and marked unavailable.
    pub track: Track,
    pub added_by: AddedBy,
    pub added_at: i64,
    /// How many times the track was played; only 100 Most Played says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plays: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub items: Vec<PlaylistItem>,
    /// The first entry's artwork, and the header colour derived from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PlaylistFormat {
    M3u8,
    Json,
}

/// What a finished export wrote.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistExport {
    /// The file's name.
    pub name: String,
    pub saved: u32,
    /// Entries left out because no file could be named for them (M3U8 only).
    pub skipped: u32,
}

/// A playlist that holds some of the tracks asked about.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct PlaylistMatch {
    pub id: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlaylistMatches {
    /// The tracks asked about.
    pub total: u32,
    /// Only the playlists that hold any of them.
    pub playlists: Vec<PlaylistMatch>,
}

/// What a finished import made.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistImport {
    pub playlist: Playlist,
    pub imported: u32,
    /// Entries that match nothing in the library, kept as unavailable.
    pub unavailable: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum LyricsSource {
    Embedded,
    Sidecar,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

/// What `lyrics_get` finds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[ts(export)]
pub enum Lyrics {
    /// Lines in time order.
    Synced {
        lines: Vec<LyricLine>,
        source: LyricsSource,
    },
    Static {
        text: String,
        source: LyricsSource,
    },
    None,
}

/// The user's access level (SRS §2), lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Tier {
    Unregistered,
    Registered,
    Premium,
}

/// A feature with a minimum tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Feature {
    CatalogSources,
    ManifestGeneration,
    OfflineCache,
    Explore,
    OnlineLyrics,
    Recommendations,
    Radio,
    Jam,
    Discoveries,
}

impl Feature {
    pub const ALL: [Feature; 9] = [
        Feature::CatalogSources,
        Feature::ManifestGeneration,
        Feature::OfflineCache,
        Feature::Explore,
        Feature::OnlineLyrics,
        Feature::Recommendations,
        Feature::Radio,
        Feature::Jam,
        Feature::Discoveries,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeatureGate {
    pub feature: Feature,
    pub min_tier: Tier,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct UserSession {
    pub user_id: String,
    pub email: String,
    pub display_name: String,
    /// Served by the `melodyimg` scheme as `avatar_<id>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_id: Option<String>,
    pub tier: Tier,
}

/// Who is signed in and what they may use. It never carries a token.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct AuthState {
    /// False in a build with no backend, where nobody can sign in.
    pub configured: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<UserSession>,
    /// The tier that applies now: unregistered when signed out, and when the
    /// session has not been confirmed for too long.
    pub tier: Tier,
    /// Every feature's minimum tier.
    pub gates: Vec<FeatureGate>,
    /// False after the backend could not be reached, until it answers again.
    pub reachable: bool,
    /// The backend rejected the session; the user should sign in again.
    pub session_ended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SignUpOutcome {
    SignedIn,
    /// An email with a confirmation link was sent.
    ConfirmEmail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceKind {
    Manifest,
    Subsonic,
    Jamendo,
    InternetArchive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceStatus {
    Online,
    Unreachable,
    AuthFailed,
    Invalid,
    Refreshing,
}

/// How a source is signed in to. It goes to the core once and is kept in the
/// credential store; the UI never reads it back.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SourceAuth {
    #[default]
    None,
    /// HTTP basic for a manifest; token and salt for Subsonic.
    Basic {
        username: String,
        password: String,
    },
    Bearer {
        token: String,
    },
    Headers {
        headers: std::collections::BTreeMap<String, String>,
    },
    /// The OpenSubsonic API-key extension.
    ApiKey {
        key: String,
    },
}

impl std::fmt::Debug for SourceAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SourceAuth(..)")
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct NewSource {
    pub kind: SourceKind,
    /// The source's own name, or its host, when absent.
    pub name: Option<String>,
    pub url: String,
    #[serde(default)]
    #[ts(as = "Option<SourceAuth>")]
    pub auth: SourceAuth,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct SourceChange {
    pub name: Option<String>,
    pub url: Option<String>,
    /// Absent keeps the stored credentials.
    pub auth: Option<SourceAuth>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Source {
    pub id: String,
    pub kind: SourceKind,
    pub name: String,
    pub url: String,
    pub is_preset: bool,
    pub enabled: bool,
    pub status: SourceStatus,
    /// Why the status is not online, or what a refresh had to leave out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub track_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_refreshed_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ManifestProgress {
    pub processed: u32,
    pub total: u32,
}

/// What a generated manifest holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ManifestSummary {
    pub tracks: u32,
    pub parts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum CacheScopeKind {
    Track,
    Album,
    Playlist,
}

/// What "Available offline" is switched on for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CacheRef {
    pub kind: CacheScopeKind,
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct CacheStatus {
    /// Where the files are.
    pub location: String,
    /// Zero means no limit.
    #[ts(type = "number")]
    pub limit_bytes: u64,
    #[ts(type = "number")]
    pub used_bytes: u64,
    pub cache_while_streaming: bool,
    /// What is marked "Available offline".
    pub pinned: Vec<CacheRef>,
    /// Pinned tracks that do not fit within the limit.
    pub over_limit: u32,
}

/// Why the data is not in the `data` folder beside the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DataNotice {
    /// The install folder needs administrator rights to write to.
    NotWritable,
    /// Moving it there failed, so it is still where it was.
    MoveFailed,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct DataLocation {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<DataNotice>,
}

/// What the user means to do about a discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiscoveryStatus {
    #[default]
    ToListen,
    /// The user put the song in their library themselves.
    Added,
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum AddedVia {
    User,
    Import,
    Assistant,
}

/// A song to listen to again. It describes a song and is not a track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct Discovery {
    pub id: String,
    /// The title or the artist may be empty: the discovery needs details.
    pub title: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
    pub status: DiscoveryStatus,
    pub favorite: bool,
    pub added_via: AddedVia,
    pub created_at: i64,
}

/// The fields to set on a discovery. An empty text clears its field.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct DiscoveryChange {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub reference_url: Option<String>,
    pub note: Option<String>,
    /// A YouTube link or a video id.
    pub video: Option<String>,
    pub status: Option<DiscoveryStatus>,
    pub favorite: Option<bool>,
}

/// A video found for a discovery.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoveryVideo {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    /// As YouTube writes it, such as `3:17`.
    pub length: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoveryImport {
    pub imported: u32,
    /// Already in the list, or with neither artist nor title.
    pub skipped: u32,
}

/// A page about a discovery that opens in the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DiscoveryPage {
    Video,
    /// A YouTube search for the song.
    Search,
    Reference,
}
