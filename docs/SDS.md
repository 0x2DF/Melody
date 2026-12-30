# Software Design Specification (SDS)

## 1. Overview

Melody is a **local-first desktop music player**, built so that the same code can later ship as an Android app. Requirements are in [SRS.md](SRS.md).

### 1.1 Design Principles
1. **Bytes stay where they are.**
   - Local files play in place.
   - Catalog tracks stream from hosts the user controls.
   - Preset tracks stream from their public providers.
   - Melody infrastructure never receives, stores or relays audio.
2. **The device is the system of record.** The library index, playlists, queue, play history, settings and caches live in a local SQLite database. Discoveries are the one exception: the backend holds the list, because the user's assistant and all their devices share it, and each device keeps a copy (§6.18).
3. **Thin backend.** The server handles only what cannot be done on the device:
   - Accounts, tiers, avatars and account deletion.
   - The Jam session registry and the signing of Jam tickets.
   - The user's discoveries, as text, and the connector through which an assistant edits them.
   - A proxy that keeps third-party API keys secret and enforces tier gates.
4. **Core logic in Rust, UI in React.**
   - Everything that must keep running without a visible window lives in the Rust core: scanning, the index, the queue, playback and networking. On Android this is what keeps background playback working.
   - The React UI renders state and sends commands.
5. **Platform differences behind interfaces.** File access, folder picking, media controls, secret storage and the background playback host are traits. Desktop and Android implement them separately.

### 1.2 System Context

```mermaid
graph TB
    subgraph Device["User device (Tauri app)"]
        UI["React UI (WebView)"]
        CORE["Rust core"]
        DB[("SQLite: index, playlists, queue, history, caches")]
        FILES[("Local audio files (scan folders)")]
        CACHE[("Offline cache")]
        SECRETS[("OS credential store")]
        UI <-- "IPC commands / events" --> CORE
        CORE --- DB
        CORE -- "read only" --- FILES
        CORE --- CACHE
        CORE --- SECRETS
    end

    subgraph Melody["Melody backend (Supabase)"]
        AUTH["Auth"]
        PG[("Postgres: profiles, tiers, feature gates, preset sources, jam sessions, discoveries, rate limits")]
        ST[("Storage: avatars")]
        EF["Edge Functions: similarity, jam-ticket, account, discoveries-mcp"]
    end

    subgraph Third["Third-party services"]
        LFM["Last.fm API"]
        LB["ListenBrainz API"]
        LRC["LRCLIB"]
        RB["Radio Browser"]
        PRE["Preset sources (Jamendo, Internet Archive)"]
        YT["YouTube (search page, embedded player)"]
    end

    USERSRC["User catalog sources (manifest hosts, Subsonic servers)"]
    PEER["Jam peers (same LAN)"]
    AI["User's AI assistant (e.g. Claude)"]

    CORE --> AUTH
    CORE --> PG
    CORE --> EF
    CORE --> ST
    EF --> LFM
    EF --> LB
    CORE --> YT
    UI -- "embedded player" --> YT
    AI -- "MCP, OAuth" --> EF
    CORE --> LRC
    CORE --> RB
    CORE --> PRE
    CORE --> USERSRC
    CORE <-- "TLS WebSocket + file transfer" --> PEER
```

---

## 2. Technology Stack

| Layer | Choice |
|---|---|
| App shell | Tauri 2 (Windows desktop; Android later) |
| Core | Rust, `tokio` async runtime |
| Audio decoding | `symphonia` (MP3, FLAC, AAC-LC/M4A, ALAC, Vorbis, WAV, AIFF); Opus through `symphonia-adapter-libopus` (bundled libopus, built with CMake); Monkey's Audio, WMA and Dolby Digital (Plus) through `karbon-audio`, whose WMA decoder (`karbon-audio-lgpl`) is LGPL-2.1-or-later |
| Audio output | `cpal` (WASAPI; AAudio on Android), `rubato` for resampling |
| Spectrum analysis | `realfft` |
| Tags & artwork | `lofty` for tags and embedded pictures, `karbon-audio` for those it cannot read (WMA above all); `image` for thumbnails |
| File system | `walkdir` (scan), `notify` (desktop watch) |
| Local database | SQLite via `rusqlite` (bundled, FTS5 enabled), schema migrations embedded in the binary |
| HTTP | `reqwest` (rustls), with range requests for streaming |
| Secrets | `keyring` (Windows Credential Manager); Android Keystore later |
| OS media controls | `souvlaki` (SMTC) |
| Jam networking | `axum` (HTTPS + WebSocket), `rustls`, `rcgen` (ephemeral self-signed certificates) |
| Jam ticket verification | `jsonwebtoken` with the `jam-ticket` public key |
| IPC types | `ts-rs`: TypeScript types generated from the Rust definitions |
| Tauri plugins | `dialog` (folder picker), `deep-link`, `single-instance`, `updater`, `opener` |
| UI | React 19, TypeScript, Vite, React Router; TanStack Virtual for long lists and grids |
| UI state | Zustand (mirrors core state; UI-only state such as modals) and TanStack Query (async data via IPC) |
| Styling & widgets | Tailwind CSS 4, Radix UI (Dialog, Slider, DropdownMenu, ContextMenu, Tooltip), `tailwind-merge`, `react-icons`, `react-hot-toast`, `dnd-kit` |
| Backend | Supabase: Auth, Postgres with RLS, Edge Functions (Deno); schema managed by migrations in the repo |
| Tests | `cargo test`, `wiremock`, Vitest + Testing Library, pgTAP, WebdriverIO + `tauri-driver` |

### 2.1 Repository Layout
```
Melody/
  docs/                  SRS.md, SDS.md, PLAN.md
  app/                   React UI (Vite)
    src/components/      shared UI kit
    src/views/           Home, Search, Explore, Discoveries, Radio, Jam, Library views, Settings
    src/stores/          Zustand stores
    src/ipc/             wrappers for commands and events, over generated types
  src-tauri/             Tauri app crate (commands, plugins, platform implementations)
  crates/
    melody-core/         library, index, sources, queue, playlists, similarity matching
    melody-audio/        playback engine
    melody-jam/          Jam host/guest networking
  supabase/
    migrations/          SQL schema, RLS, functions
    functions/           Edge Functions: similarity, jam-ticket, account, discoveries-mcp
    tests/               pgTAP tests
  web/                   static page that approves an assistant's access
```
The core crates have no Tauri dependency. That lets them be tested headless and reused unchanged on Android. `melody-audio` and `melody-jam` depend on `melody-core`; `melody-core` depends on neither and drives the engine through its `PlaybackEngine` trait.

---

## 3. Platform Abstraction

```rust
/// Shows a skin's icon for the running app.
trait AppIcon: Send + Sync { fn show(&self, skin: &str) -> Result<()>; }

/// Enumerates and reads audio files under user-granted folders.
trait LibraryFs: Send + Sync {
    fn walk(&self, root: &FolderRef) -> Result<Box<dyn Iterator<Item = FileEntry>>>;
    fn open(&self, file: &FileRef) -> Result<Box<dyn MediaSource>>; // seekable reader
    fn file(&self, root: &FolderRef, rel_path: &str) -> FileRef;     // a file by its place in a folder
    fn stat(&self, file: &FileRef) -> Result<FileStat>;               // size, mtime
    fn watch(&self, root: &FolderRef, tx: Sender<FsEvent>) -> Result<Option<WatchHandle>>;
    fn is_reachable(&self, root: &FolderRef) -> bool;
    fn canonical(&self, root: &FolderRef) -> Result<String>;          // `/`-separated identity of a folder
}

trait FolderPicker { async fn pick_folder(&self) -> Result<Option<FolderRef>>; }
trait FileDialogs { async fn open_file(&self, filter: FileFilter, max_bytes: u64) -> Result<Option<PickedFile>>; async fn save_file(&self, name: &str, filter: FileFilter, bytes: &[u8]) -> Result<Option<String>>; } // the platform shows the dialog and reads or writes the file, so the UI never supplies a path
trait FileManager { fn reveal(&self, file: &FileRef) -> Result<()>; } // opens the folder holding a file, with the file selected
trait SecretStore { fn get(&self, key: &str) -> Result<Option<String>>; fn set(&self, key: &str, v: &str) -> Result<()>; fn delete(&self, key: &str) -> Result<()>; }
trait MediaControls { fn set_metadata(&self, m: &NowPlaying); fn set_state(&self, s: PlaybackState); fn on_command(&self, f: Box<dyn Fn(MediaCommand) + Send>); }
trait PlaybackHost { fn start(&self, engine: Arc<dyn PlaybackEngine>); fn stop(&self); } // keeps the process playing
```

| Interface | Desktop | Android (future) |
|---|---|---|
| `FolderRef` / `FileRef` | Absolute paths | Storage Access Framework tree/document URIs |
| `LibraryFs` | `std::fs` + `walkdir`; `notify` watcher | Kotlin plugin over `DocumentsContract`; no watcher, rescan on start and on demand |
| `FolderPicker` | Tauri dialog plugin | `ACTION_OPEN_DOCUMENT_TREE` with persisted URI permission |
| `FileManager` | File Explorer, through the Tauri opener plugin | None |
| `SecretStore` | `keyring` | Android Keystore-backed encrypted preferences |
| `MediaControls` | `souvlaki` | `MediaSession` via Kotlin plugin |
| `PlaybackHost` | The app process | Foreground service (media playback type) that keeps the Rust engine alive with the UI closed |
| `AppIcon` | `WM_SETICON`, small and big, on the main window | Launcher activity aliases |

`SecretStore` values are limited to 2,560 bytes, the Windows Credential Manager maximum. The core stores only small secrets there and refuses a larger one with a message.

On both platforms the first run prompts for folders through `FolderPicker`. No default folder is ever assumed.

---

## 4. UI Design

### 4.1 Visual Language

#### Theme layer and skins
Every visual choice is a `--melody-*` CSS variable, mapped into Tailwind. Components use only these tokens, plus four classes that apply the ones Tailwind has no utility for: `skin-panel` (panels and floating surfaces), `skin-art` (artwork), `skin-header` (view headers) and headings (display typeface). `styles/theme.css` declares the Evergreen skin, which is also the default of every token; `styles/skins.css` declares each other skin under `:root[data-skin='<id>']`. Layout, spacing and row heights are the same in all skins.

| Group | Tokens |
|---|---|
| Colour | window, panel, elevated, hover, text, text-muted, accent, on-accent, danger, control |
| Header | header (colour), header-strength (how much of it covers the panel), header-image |
| Surface | window-image, panel-image, panel-border, panel-shadow, art-shadow |
| Shape | radius-panel, radius-control, radius-small, radius-art, radius-pill |
| Type | font, font-display, heading-transform, heading-spacing |

| Skin | `id` | Character |
|---|---|---|
| Evergreen | `evergreen` | Near-black, neutral panels, green accent, Figtree |
| Liner Notes | `liner` | Light cream and burnt orange, Fraunces headings |
| Phosphor | `phosphor` | Green terminal, scanlines, JetBrains Mono |
| Tidepool | `tidepool` | Deep teal and aqua, large radii, Nunito |
| Blueprint | `blueprint` | Drafting blue, grid, dashed borders, IBM Plex Mono |
| Aurora | `aurora` | Night sky glows, violet accent, Outfit |
| Gilded Deco | `deco` | Black and gold, double rules, Poiret One headings |

Fonts are open-licence `@fontsource` packages bundled with the app; the CSP allows no remote fonts. The chosen skin is the `ui.skin` setting, which the core validates. `useSkin` sets `data-skin` on the document element and keeps a copy in `localStorage`, used only to paint the next start before the settings arrive.

The window look has two more settings the core validates: `ui.titleBar` (`slim`, `glass`, `bold`, `system`) and `ui.transparency` (`off`, `blurred`, `glass`, `clear`; a stored `mica` or `acrylic` reads as `blurred`). The window is created without a frame and transparent (`decorations: false`, `transparent: true` in `tauri.conf.json`). `TitleBar` draws the three non-system bars at the top of `Layout`, with minimize, full screen and exit buttons that call the window API (granted by `core:window:*` permissions in the capability); the bar and its title are `data-tauri-drag-region`, so dragging moves the window and double-clicking maximizes it. `useSkin` sets `data-title-bar` and `data-transparency` on the document element, with a `localStorage` copy for the next start. Transparency is `--melody-opacity` in `theme.css`: `window`, `panel`, `elevated` and the body background are mixed with transparent by that share (100% off, 55% blurred and glass, 28% clear), so every skin follows. The app crate's `window` module follows `SettingsChanged` like the skin icon does: it gives the frame back for `system` (`set_decorations`) and, for `blurred`, has `platform::set_blur` blur what is behind the window. It uses the undocumented `SetWindowCompositionAttribute` acrylic accent with all but no tint, because the Windows 11 system backdrops take no tint and look solid; dragging or resizing a blurred window can lag.

The app icon is drawn in `src-tauri/app-icon.svg` and rendered to the bundle icons in `src-tauri/icons/` with `pnpm tauri icon`; the executable and installer use it, and `src-tauri/app-icon.png` is its 1024 px copy.

Each skin has an icon drawn as `app/src/assets/skins/<id>.svg`, shown in Settings. The app crate embeds one PNG per skin and shows the chosen one on the window through `AppIcon` at startup and on every settings change. Evergreen's window icon is the app icon (`icons/128x128@2x.png`); the other skins' are their own drawings rendered to `src-tauri/icons/skins/<id>.png` (256 px) with `pnpm tauri icon <svg> -o <dir> --png 256`.

#### Evergreen tokens
These are derived from Melody v1.

| Token | Value |
|---|---|
| Window background | `#000000` |
| Panel background | `neutral-900` (`#171717`), radius `lg` |
| Elevated surface | `neutral-800` |
| Hover row | `neutral-800/50` |
| Primary text / secondary text | `white` / `neutral-400` |
| Accent | `green-500` (`#22c55e`) on primary buttons, active states, progress |
| Control edge | `neutral-500` (`#737373`): input borders and slider tracks |
| View header | Vertical gradient from an accent colour into the panel colour. Album/playlist/artist views derive the colour from the artwork; other views use `emerald-800`. |
| Typeface | Figtree |
| Icons | `react-icons` |

In every skin, text meets 4.5:1 against its background, including the faded rows of unavailable and played tracks (75% opacity) and headers coloured from artwork, and control edges meet 3:1. A test reads the tokens of each skin and checks these pairs.

### 4.2 Layout
```
┌───────────────┬──────────────────────────────────────────────┐
│ Sidebar       │ Main view                                     │
│ ┌───────────┐ │ ┌──────────────────────────────────────────┐ │
│ │ Home      │ │ │ Gradient header: ‹ › title  [account]    │ │
│ │ Search    │ │ ├──────────────────────────────────────────┤ │
│ │ Explore   │ │ │ Content: card grids / track tables       │ │
│ │ Discover. │ │ │                                          │ │
│ │ Radio     │ │ │                                          │ │
│ │ Jam       │ │ │                                          │ │
│ └───────────┘ │ │                                          │ │
│ ┌───────────┐ │ │                                          │ │
│ │ Library + │ │ │                                          │ │
│ │ [chips]   │ │ │                                          │ │
│ │ playlists │ │ │                                          │ │
│ └───────────┘ │ └──────────────────────────────────────────┘ │
│ profile  ⚙    │                                              │
├───────────────┴──────────────────────────────────────────────┤
│ Player bar: art·title·♥ | ⤨ ⏮ ⏯ ⏭ ↻  seek | lyrics queue vol ⋯ │
└───────────────────────────────────────────────────────────────┘
```

### 4.3 Navigation and Gating
```typescript
type Tier = 'unregistered' | 'registered' | 'premium'
type Feature =
  | 'catalog_sources' | 'manifest_generation' | 'offline_cache' | 'explore'
  | 'online_lyrics' | 'recommendations' | 'radio' | 'jam' | 'discoveries'

interface NavItem { id: string; label: string; icon: IconType; route: string; feature?: Feature }

const NAV: NavItem[] = [
  { id: 'home',    label: 'Home',    route: '/' },
  { id: 'search',  label: 'Search',  route: '/search' },
  { id: 'explore', label: 'Explore', route: '/explore', feature: 'explore' },
  { id: 'discoveries', label: 'Discoveries', route: '/discoveries', feature: 'discoveries' },
  { id: 'radio',   label: 'Radio',   route: '/radio',   feature: 'radio' },
  { id: 'jam',     label: 'Jam',     route: '/jam',     feature: 'jam' },
]
```
- The UI reads the feature → minimum-tier map (§8.2) at startup and caches it.
- A single `useAccess(feature)` hook decides whether a control is enabled or shows the sign-in splash.
- The core decides whether a track can play, from tier, availability and source status, and reports it as `Track.availability`. The same rule applies to play actions from the UI, media keys and queue advance.
- While `catalog_sources` is not allowed, library views, search and shuffle-all leave out source tracks. Playlist and queue entries stay listed as locked, cached copies included.

### 4.4 Views
| View | Content |
|---|---|
| Home | Favorites and 100 Most Played shortcuts, the 10 songs played most recently, the 12 albums added most recently; for Registered users "Because you played…" and "From your sources" (the 12 albums catalog sources gained most recently) |
| Search | One input, debounced 250 ms; grouped results (Library, Catalog sources, Preset sources, Stations) |
| Library: Songs / Albums / Artists / Playlists / Folders | Track table (with a Quality column where there is room, unless `ui.showQuality` is off) or card grid with sort, filter, shuffle-all. Artists lists album artists (the track artist where there is none). Playlists is a card grid with New playlist and Import playlist. Folders holds scan folder management (add, remove, rescan), a link to the scan report and a directory tree, each folder showing how many audio files are in it and every folder below it |
| Album / Artist / Playlist | Gradient header with artwork and play/shuffle actions, track table; artist pages add similar artists. A playlist's table adds drag-to-reorder, source badges, a Favorite heart and a "Suggested" marker for autofilled entries; its menu offers Edit details, export, Remove all tracks and Delete playlist. 100 Most Played is read-only and adds a Plays column |
| Explore | Sections per §6.10; source filter chips |
| Discoveries | The preview player over a list with search, sort, and status, genre and favorite filters; add, edit, import, export and refresh. Each row shows whether an assistant added it and whether it needs details (§6.18) |
| Radio | Favourites, search, browse by country/genre/language |
| Jam | Start Jam (code + QR, participants, Jam queue) or Join Jam (code entry) |
| Settings | Sections per SRS Requirement 20, grouped into five tabs (an ARIA tablist with arrow, Home and End key navigation) of which only the chosen one is rendered: Appearance; Library and Data; Playback and Shortcuts; Sources and Offline cache; Account and Reset. Appearance is a radio group of skins, each with its icon, then a radio group for the title bar, a slider for the transparency, then a switch for the Quality column; Library shares scan folder management with the Folders view; Shortcuts lists §4.7 read-only; Reset asks for confirmation |
| Detailed Track View | Overlay on the main view: artwork, metadata, source, controls, actions, lyrics pane, similar pane |
| Current Queue View | Side panel: history (dimmed), now playing, up next; drag to reorder, remove, select to play. Each entry has a menu with "Add to playlist", "Open in File Explorer" and "View spectrogram" |

In a track table a row plays through its play button or a double-click. Every row and card has a menu with "Play next" and "Add to queue".

The menus of track rows, playlist rows, queue entries and the player bar offer "Open in File Explorer" and "View spectrogram" (§6.17) for a track that is a present local file or has a playable offline copy (`fileActions`). The UI sends `track_reveal` with the track's id and never a path: `Player::track_file` finds the local file through `LibraryFs`, or the cache's complete copy, and `FileManager` shows it.

### 4.5 Shared Components
These carry over from v1, adapted for the new data model:
- **Primitives:** `Box`, `Button`, `Input`, `Modal` (on Radix Dialog), `Slider` (on Radix Slider).
- **Account:** `SignInModal`, `AccountSettings`, `Avatar`, and the profile or Sign in button in the sidebar footer and view headers.
- **Layout:** `Header` (gradient + navigation), `Sidebar`, `SidebarItem`, `Library` panel.
- **Track display:** `SongItem` (card), `MediaItem` (row), `LikeButton` (now Favorite), `PlayButton`.
- **Player:** `Player` / `PlayerContent`.
- **Hooks:** `useDebounce`.
- **Feedback:**
  - A view shows loading, empty and failed states inline; a failed one says why and offers "Try again".
  - Toasts report what happened to an action when the screen does not already show it. A repeated message is shown once.

New components:
- `TrackTable` (virtualised)
- `SourceBadge`
- `AvailabilityIndicator`
- `SeekBar`
- `QueuePanel` (sortable)
- `LyricsPane`
- `SimilarPane`
- `GateSplash`
- `ScanProgress`
- `ScanFolders`
- `OfflineIndicator`
- `JamParticipantList`
- `QrCode`

### 4.6 State Flow
- The core owns all state. IPC payload types are generated from Rust, and CI fails when the committed output is stale. The UI subscribes to core events and keeps Zustand mirrors:
  - `usePlayerStore`: playback state, position, now playing.
  - `useQueueStore`: entries, current index, shuffle/repeat; kept current while the queue is on screen.
  - `useScanStore`: scan progress.
  - `useSearchStore`: what each source answered to the last 5 queries.
  - `useSessionStore`: the `AuthState` (user, tier, gates, reachability).
  - `useJamStore`: the active Jam session.
- User actions call typed IPC commands.
- Lists and details (library pages, search, playlists, Home) load through TanStack Query, invalidated by core change events.
- For actions where a second press is a slip (play/pause, shuffle, mute, Favorite, add to playlist), a burst of presses runs the action once. Next, previous, seek, volume and repeat mode act on every press.
- While the Detailed Track View is open the view it covers is inert and hidden, so a see-through window shows only the desktop behind it, and closing it returns focus to where it was.

### 4.7 Keyboard Shortcuts
Active while the Melody window has focus and the user is not typing, in a menu or in a dialog.

| Keys | Action |
|---|---|
| Space | Play or pause (presses the focused control instead when the keyboard focused it) |
| Ctrl + Right / Left | Next / previous |
| Shift + Right / Left | Seek 10 s forward / back |
| Ctrl + Up / Down | Volume up / down 5% |

### 4.8 Mini Player
The mini player is a second Tauri window, `mini`, which the app crate's `window` module creates on `mini_player_open`: 400 × 220 logical pixels, frameless, transparent, always on top, not resizable or maximizable. It loads the same UI at the `/mini` route, which `routes.tsx` keeps outside `Layout`, so it has no sidebar, title bar or modals. The `main` capability lists both windows, so the mini player may call the same commands and listen to the same events.

`MiniPlayer` renders the page: art, title and artist, `LikeButton`, `SeekBar`, `TransportControls`, `VolumeControl` and the next entry of the queue, all from the player and queue stores that `player:state`, `player:position` and `queue:changed` keep current. It subscribes to those events itself, and to `playlists:changed` and `library:changed` so the Favorite button stays current, and to nothing else, so sign-in prompts and scan notices stay with the main window. The core owns all state, so a change made in either window reaches both through the events. `useSkin` gives the page the skin and transparency; the background is dragged through `data-tauri-drag-region` on the panel and its text. Its one window button, Back to Melody, calls `mini_player_close`.

`window::open_mini` brings an existing mini player to the front, or builds one, places it, applies the blur of the current transparency and minimizes the main window. `window::on_event` keeps the two together: when the mini player is about to close it writes its outer position to the `ui.miniPlayerPosition` setting (`x,y` in screen pixels, empty until set); once it is gone the main window is unminimized, shown and focused; when the main window is destroyed the mini player is destroyed with it. Opening reads the setting back and uses it only when the point is on one of the screens, and otherwise centres the window. `window::apply` sets the blur on both windows.

---

## 5. IPC Contract

Commands are `invoke`d from the UI. Events are emitted by the core. All payloads are serde-serialised. Errors use `AppError { code, message, details? }` (§11).

| Area | Commands | Events |
|---|---|---|
| Folders & scan | `folders_list`, `folders_add`, `folders_remove`, `scan_start`, `scan_report` | `scan:progress`, `scan:finished`, `library:changed` |
| Library | `library_tracks(query)`, `library_albums(query)`, `library_artists`, `library_folder(folderId, path)`, `library_recent_albums`, `track_get(id)`, `track_reveal(id)` | — |
| Spectrogram | `spectrogram_get(id, request)`, `spectrogram_cancel(request)` | `spectrogram:progress` |
| History | `history_recent` | `history:changed` |
| Search | `search(query, scopes)` (returns library and catalog results at once, with the sources being asked live) | `search:remote_results` (one source's tracks, or that it failed) |
| Playback | `player_get`, `play`, `pause`, `toggle`, `next`, `previous`, `seek(ms)`, `set_volume`, `set_muted`, `set_repeat`, `set_shuffle` | `player:state`, `player:position` (4 Hz), `player:track_changed`, `player:error` |
| Queue | `queue_get`, `queue_play(scope, start?, shuffle)`, `queue_add(scope)`, `queue_play_next(scope)`, `queue_play_entry(entryId)`, `queue_move(entryId, toIndex)`, `queue_remove(entryId)`, `queue_clear`, `queue_save_as_playlist(name)` | `queue:changed` |
| Playlists | `playlists_list`, `playlist_get(id)`, `playlist_create(name, description?)`, `playlist_update(id, name?, description?)`, `playlist_delete(id)`, `playlist_add(id, scope, skipHeld)`, `playlist_matches(scope)`, `playlist_remove(id, entryIds)`, `playlist_move(id, entryId, toIndex)`, `playlist_export(id, format)`, `playlist_import`, `favorite_toggle(trackId)` | `playlists:changed` |
| Autofill & similarity | `autofill_preview(playlistId, mode, count, scope)`, `autofill_apply(previewId, selection)`, `similar_for_track(id)`, `similar_for_artist(name)` | — |
| Sources | `sources_list`, `source_add(source)`, `source_update(id, change)`, `source_remove(id)`, `source_refresh(id)`, `presets_list`, `preset_toggle(id, enabled)` | `sources:status` |
| Explore | `explore_new(sourceId?)`, `explore_popular(sourceId)`, `explore_genres(sourceId?)`, `explore_genre(genre, sourceId?)`, `sources_recent_albums` | `explore:changed` (covers for a listing have arrived) |
| Discoveries | `discoveries_list`, `discovery_add(song)`, `discovery_update(id, change)`, `discovery_delete(id)`, `discovery_videos(id)`, `discovery_open(id, page)`, `discoveries_sync`, `discoveries_unsent`, `discoveries_import`, `discoveries_export`, `assistants_list`, `assistant_disconnect(id)` | `discoveries:changed` |
| Window | — | `window:minimized` (the page is not told otherwise) |
| Manifest | `manifest_generate(folderId, path, baseUrl?, artwork)`; the output folder is chosen in the system picker | `manifest:progress` |
| Offline cache | `cache_pin(refs)`, `cache_unpin(refs)`, `cache_status`, `cache_clear`, `cache_set_location(reset)`; `settings_set` refuses `cache.location`, so the UI never names a path | `cache:changed`, `cache:error` |
| Lyrics | `lyrics_get(trackId)` | — |
| Radio | `radio_search(filters)`, `radio_play(stationId)`, `radio_favorites`, `radio_favorite_toggle` | `radio:metadata` |
| Jam | `jam_start`, `jam_end`, `jam_join(code)`, `jam_leave`, `jam_add(ref)`, `jam_remove(entryId)`, `jam_move`, `jam_kick(userId)`, `jam_host_library(query)` | `jam:state`, `jam:transfer`, `jam:ended` |
| Auth & account | `auth_state` (never returns tokens), `auth_sign_up`, `auth_sign_in_password`, `auth_sign_in_magic_link`, `auth_sign_in_google`, `auth_sign_out`, `account_update(displayName)`, `account_set_avatar`, `account_delete` | `auth:changed`, `auth:error` |
| Settings | `settings_get`, `settings_set(key, value)`, `settings_reset` | `settings:changed` |
| Data folder | `data_location_get` (the folder, and why it is not beside the app) | — |
| Mini player | `mini_player_open`, `mini_player_close` | — |

Images do not cross IPC. The WebView loads artwork, avatars and station icons from the `melodyimg` custom URI scheme, which the core serves from its caches and fetches under the rules in §6.3. Library artwork is addressed as `<artwork id>-<size>`, and the signed-in user's avatar as `avatar_<id>`.

---

## 6. Components

### 6.1 Library Scanner & Index
**Responsibilities:**
- Maintain the set of scan folders, granted through `FolderPicker`.
- Scan incrementally:
  - Walk every folder before changing the index.
  - Compare `(path, size, mtime)` with the index.
  - Parse only new or changed files with `lofty`, and those indexed without a codec.
  - Detect moves: a vanished file and a new one with the same size, modification time and `track_key`, matched one to one, keep the same file id.
  - Mark other files that no longer exist as removed. Their tracks leave the library, and the file record is kept, so a file restored at the same path regains its id.
  - Never remove files under a directory that could not be read.
- Run in the background: at startup, on demand, and on desktop when `notify` reports changes (debounced by 2 s, at most 30 s).
- Mark a folder unreachable when its root cannot be accessed. Its tracks become `unavailable` rather than being deleted. Reachability is checked every 10 s.
- Extract embedded artwork, or folder images (`cover|folder|front.{jpg,png}`), into a content-addressed thumbnail cache (64, 300 and 640 px).
- Index each nested file once: keep folders as given, and de-duplicate files by canonical path. Removing a folder keeps, with the same ids, the files that another scan folder also covers. A folder can be added only once.
- Rescan the artwork of a folder's tracks when its folder image changes.
- Record skipped files (corrupt, unsupported, permission denied) in a scan report. Files that declare HE-AAC are listed as unsupported.
- Write in batches of 500 inside transactions, emitting progress events.
- Date each file when it first enters the library (`added_at`), one time for everything a scan adds. A change to the file, or a move, keeps the date. Recently added orders albums by their latest such date, then by file modification time.

**Rules:**
- The scanner opens files read-only and never writes to scan folders.
- Supported extensions: `mp3, flac, m4a, mp4, aac, alac, ogg, oga, opus, wav, aif, aiff, ape, wma`. An `.mp4` file is indexed for its audio track.
- A tag the parser refuses gets a second, lenient reading; an `.mp3` file that still fails is read through `karbon-audio`.
- Tag fallbacks: artist = "Unknown Artist", album = parent folder name ("Unknown Album" when there is none), title = file name.
- Tag text, genre counts and picture sizes are bounded; a file that makes the parser fail is reported and skipped.
- Quality: the codec comes from the file's content, not its name. The bitrate is the audio stream's, as `lofty` reports it; for a file read through `karbon-audio`, it is the average of the file without its picture.
- Album identity: `(album_artist || artist, album, disc set)`. "Various Artists" albums are grouped by album artist.

### 6.2 Track Identity & Resolution
Every track, whatever its origin, gets a **track key** used for matching across sources, moved files, imports and Jam:
```
track_key = sha1( norm(primary_artist) | norm(title) )
norm(s)   = lowercase, Unicode NFKD with diacritics stripped, remove featured-artist credits
            and remaster labels, collapse punctuation and whitespace
```
Qualifiers that name a different version ("Live", "Remix", "Acoustic", "Edit") stay in the key. Two tracks match by key only when their durations are within 3 s of each other, or either duration is unknown.
If present, the MusicBrainz recording ID (`mbid`) from tags or the source is stored and preferred for matching.

**Reference resolution:** playlist entries store a `TrackRef`. Queue and Jam entries store a `MediaRef`, which is a `TrackRef`, a Jam upload, a Jam URL or a radio station (§7). A `TrackRef` is resolved in this order:
1. The exact source reference: local file id, or source id plus item id.
2. For a local reference whose file is gone: another library file with the same `mbid`, then the same `track_key`. This covers files the scanner could not match as moved.
3. Unavailable.

**Matching** (recommendations, autofill, imports) uses `mbid` first, then `track_key`. When several sources match, preference order is: library, offline cache, catalog source, preset source.

### 6.3 Catalog Sources
**Adapter interface:**
Each kind of source has an adapter in `melody-core::sources`. The indexed kinds (manifest, Subsonic) read their whole catalog, or what is new in it, into a listing that is mirrored into the index. Preset sources are queried live.

| Adapter | Indexing | Streaming | Auth |
|---|---|---|---|
| Manifest | Fetch the manifest (and its parts); conditional GET with ETag / Last-Modified | Direct HTTP(S) with range requests | none, basic, bearer, or custom headers |
| Subsonic (OpenSubsonic) | Paged `search3` with an empty query, or else a walk of `getArtists` / `getArtist` / `getAlbum`; `getAlbumList2?type=newest` for what is new, with a full reread after 24 hours | `stream?format=raw` | token + salt, or the OpenSubsonic API-key extension |
| Jamendo (preset) | Not mirrored; live `tracks` search, popularity and tag listings | Provider stream URL | Public client ID from preset config |
| Internet Archive (preset) | Not mirrored; live advanced search over audio collections, then the matching items' metadata | Item file URL | none |

**Rules:**
- User sources (manifest, Subsonic) are mirrored into the local index (`source_tracks`), so they are searchable and listable offline. Their availability depends on reachability or the offline cache.
- Preset sources are queried live. What they answer is written into the index with `origin = preset`. A result not seen for 30 days is forgotten, unless the queue, a playlist, the play history or the offline cache names it.
- A source track's codec is named from its address or content type, so a container that holds several codecs is shown as itself (`M4A`, `OGG`). Its bitrate is known only from a Subsonic server.
- Library lists and the library part of search leave preset tracks out. An album or artist page lists them only when Melody holds no other tracks of it.
- All network access goes through the Rust core. Credentials never enter the WebView.
- Secrets are stored under the key `melody/source/{source_id}`.
- **Preset definitions** (`id, kind, name, config, enabled, sort`) are fetched with the gates and kept in `sources` with `is_preset`. The user can show or hide a preset but not edit or remove it. A preset the backend no longer lists, or has disabled, is left out of search and Explore and its tracks are unavailable.
  - Each kind's address is built into Melody, never taken from the definition.
  - `jamendo` config: `clientId`, the public API client ID. Without it the preset reports `invalid` ("not set up").
  - `internet_archive` config: `collections`, the archive.org collections searched; `netlabels` and `etree` by default.
- **Internet Archive:** a search answers with items, each about an album, so the first few are opened to list their tracks (6 items of up to 8 tracks for search, 10 of up to 3 for listings). Items that have not answered in time are left out. One file is streamed per recording, MP3 before Ogg Vorbis before lossless; private files and access-restricted items are skipped. Typed words are reduced to letters and digits before they go into a query.
- A source track's id is `sha1(source_id, item_id)`. It shares the library's album and artist identity, so an album held both ways is listed once, with each copy marked by its source.
- A track a source no longer lists is removed, unless a copy is cached.
- One cover per album is fetched into the artwork cache, 4 at a time.
- Status (`online`, `unreachable`, `auth_failed`, `invalid`) is updated on each refresh, and on a stream that fails because the source is unreachable, refuses the sign-in or answers with a server error. `refreshing` is reported while a source is being read. A source's `message` says why it is not online, or what a refresh had to skip.
- Changing a source's address to another origin without giving new credentials deletes the stored ones.
- Allowed URL schemes: `https`, or `http` only to RFC 1918, link-local or loopback addresses.
- Fetch rules, applied to every URL taken from a manifest, source or Jam peer, and to every redirect:
  - Credentials and custom headers are sent only to the origin (scheme, host and port) of the configured source URL.
  - Addresses are checked after DNS resolution, and the connection uses the checked address.
  - Private, link-local and loopback addresses are allowed only when the configured source URL is itself on one.
- System proxies are not used, since a proxy resolves names past these checks. At most 5 redirects are followed.
- A source track's URL is shared with a Jam only when it needs no credentials and resolves to a public address. Otherwise the guest uploads the file.
- Each manifest is limited to 200,000 entries and 50 MB per part.
- Refresh runs on startup (staggered), on demand, after a source is added or changed, and every 6 hours while the app runs, only while `catalog_sources` is allowed.

### 6.4 Manifest Generator
1. The user picks a folder of the library (a scan folder or one inside it), an optional base URL and, in the system picker, an output directory.
2. The generator reads tracks from the index; it does not reparse files. A sidecar `.lrc` is listed as the track's lyrics.
3. Optionally, it copies each cover from the artwork cache to `<out>/.melody/art/<hash>.jpg`.
4. It writes `<out>/melody-manifest.json` (§9). Without a base URL, addresses are relative to the manifest, which therefore has to be on the same drive or share as the music. With one, track and lyrics addresses are the base URL plus the path within the chosen folder. Each path segment is percent-encoded.
5. Above 20,000 tracks it splits the manifest into parts. Each file is written aside and renamed, the parts before the manifest that names them.
6. No audio is copied, moved or sent anywhere. Publishing is up to the user.

### 6.5 Playback Engine
**Structure:**
```mermaid
graph LR
    SRC["Source reader (file / HTTP / cache / Jam temp)"] --> DEC["Decoder (symphonia / opus)"]
    DEC --> RG["ReplayGain"]
    RG --> RS["Resampler (rubato)"]
    RS --> RB["Ring buffer (~500 ms)"]
    RB --> VOL["User volume"]
    VOL --> OUT["cpal output stream"]
    CTRL["Engine thread"] -.-> SRC
    CTRL -.-> DEC
    CTRL -.-> OUT
```
- **Interface:** the core defines the `PlaybackEngine` trait.
  - Commands: `load(source, position, playing)`, `preload(source)`, `play`, `pause`, `seek(ms)`, `set_volume`, `stop`.
  - Events: `Started`, `Position` (4 Hz, with the time actually heard), `Ended` (naming the preloaded source it continued into), `Failed` and `Interrupted` (output lost). They go to the player over a channel.
  - A `source` is a reader plus its format hint and gain, and, for audio still arriving over the network, a handle that says whether enough is there to start and can give it up. The core resolves each `MediaRef` into one, so the engine knows nothing about refs.
- **Threads:** commands, reading and decoding run on one dedicated engine thread. The output callback takes no locks and does not allocate.
- **Volume:** user volume and mute are applied in the output callback on a cubic curve, so they take effect without waiting for the ring buffer. Pause also acts there and keeps the buffer; seek flushes it.
- **ReplayGain:** when the setting is on, the track gain is applied, limited by the track peak so it cannot clip.
- **Formats:** the core sniffs each file's content, and the scanner and the engine follow the same result.
  - Monkey's Audio, ASF (WMA) and MP4 with Dolby Digital (Plus) are decoded by `karbon-audio`; its panics count as a damaged file.
  - MP3 frames inside a WAVE header, and MP4 behind ID3v2 tags, reach `symphonia` as just that stretch of the file.
  - Everything else goes to `symphonia`, with its ID3v1, ID3v2 and APE tag readers enabled so that probing skips tags.
  - Surround audio is reduced to the front pair and centre. Dolby dynamic range compression is not applied.
- **Encoder padding:** priming and padding samples are trimmed where the file records them, including M4A AAC (`iTunSMPB` tag or edit list). Raw ADTS AAC, WMA and MP3 inside a WAVE header record none.
- **Output device:** the engine plays to the system default device. When the default changes, it reopens the stream at the new device's sample rate and continues from the same position. When the device in use is removed, it moves to the new default and pauses.
- **Gapless:** the next queue entry is preloaded and its decoder primed 10 s before the current track ends, and samples are handed over without draining the output. A queue change that alters the next entry discards the preload and starts a new one.
- **HTTP reader:**
  - The core downloads into a temporary file with range requests, starting where the reader is and filling what it skipped. The engine reads that file.
  - The engine starts once 256 KiB ahead of the reader has arrived, and keeps answering commands while it waits. A load that is replaced is given up.
  - Retries 3 times with backoff before reporting an error; what has arrived still plays.
  - When a server ignores range requests, the download is sequential, and a position not yet received is waited for.
  - A track is limited to 2 GiB.
- **Radio:**
  - Continuous Icecast/SHOUTcast streams; ICY metadata is parsed for now-playing info.
  - HLS-only and HE-AAC stations are filtered out by the directory adapter.
- **Media controls:** `MediaControls` receives metadata and state, and routes OS commands back to the controller.
- **Android:** the same engine runs inside the `PlaybackHost` foreground service, using cpal's AAudio backend.

The engine runs entirely in the Rust core, which provides:
- The same format support on every platform.
- True gapless playback.
- Credentials that stay in Rust.
- Playback that continues with no WebView attached, as Android background playback requires.

### 6.6 Queue
- **Owned by the core and persisted** in SQLite (`queue_entries`, `player_state`). The core advances the queue on `track_ended`, so playback continues with no UI attached.
- **Model:** a list of entries in play order, each with its own `entry_id` and its place in the unshuffled order, plus:
  - `current_index`
  - `shuffle`: reorders the upcoming entries; turning it off restores the unshuffled order
  - `repeat` (off, all, one)
- **Entries** keep a snapshot of their metadata, so one whose track is gone stays listed as unavailable.
- **Previous:** more than 3 s into a track it restarts the track; otherwise it goes to the entry before.
- **`queue_play(scope, start?, shuffle)`:** the core expands the scope (library query, folder with its subfolders, album, artist, playlist, or an explicit list of track ids), so large lists do not cross IPC.
  - In replace mode: replaces the entries and starts at `start`.
  - In add mode: appends the selected track, or the whole scope for a play or shuffle action, and starts playback only if nothing is playing.
  - A scope above 10,000 tracks contributes 10,000 from `start`, or a random 10,000 when shuffled.
- **Skipping:**
  - Unplayable entries (unavailable or locked, or a load error) are skipped with a toast.
  - After 10 consecutive failures, playback stops.
- **Saving:** playback position is saved every 5 s and on pause or exit, then restored paused on startup. Volume and mute are saved with it. The audio output opens on the first play.
- **History:** a play is recorded once 50% of the track or 4 minutes have been heard (time skipped over does not count), and announced with `history:changed`. Recently played lists each track once, newest play first, leaving out those the library no longer holds.
- **Limit:** 10,000 entries.
- **Modes:**
  - **Radio** suspends the queue: the current index and position are kept, and playing from the queue resumes it.
  - **Jam host mode** swaps in the Jam queue, after snapshotting the regular queue, and restores the snapshot when the Jam ends. If the app starts in `jam_host` mode, the previous run stopped during a Jam: the core restores the snapshot, returns to `queue` mode and deletes the Jam temp folder.

### 6.7 Playlists
- **Storage:** stored in `playlists` and `playlist_entries`. Each entry holds a `TrackRef` plus a denormalised `title`, `artist`, `album`, `duration`, `track_key` and `mbid`, so it stays displayable and re-resolvable when the source is gone.
- **System playlists:**
  - `favorites`: written by `favorite_toggle`.
  - `most_played`: a read-only view computed from `play_history` and never stored. The top 100 tracks still in the library, by play count, are ordered by count, then by last played, and each item carries its `plays`. A "play" counts once 50% of the track or 4 minutes have been heard.
- **Ordering:** each entry has a fractional `position` (REAL), so moves are O(1). Positions are renumbered when the gap falls below 1e-9.
- **Limit:** 2,048 entries, enforced in the core. An add or import that would pass it is refused whole.
- **Entries:** the same track may be listed more than once, so entries have their own ids. Playing a playlist (`PlayScope` `playlist`) starts from an entry id, and its queue keys are entry ids. An entry resolves by file, then `mbid`, then `track_key` with a duration tolerance; one that cannot be found is shown from its snapshot, marked unavailable and skipped in playback. `playlists` holds `entry_count` and `duration_ms`, kept in step with the entries.
- **Duplicates:** the user's playlists hold a track when an entry names the same file or source item, or has the same `track_key` with a duration within the tolerance (§6.2). `playlist_matches` counts, per playlist, how many tracks of a scope it holds; the add menu marks those playlists and asks before adding to one. `playlist_add` with `skipHeld` leaves the held tracks out, deciding within its transaction.
- **Favorites:** a stored playlist with the id `favorites`. `favorite_toggle` adds the track or removes all its entries.
- **Export and import:**
  - **Dialogs:** export and import go through `FileDialogs`. Imported files are limited to 10 MiB.
  - **M3U8:** local entries as absolute paths; entries without a file on the device are left out and counted in the result. Import reads UTF-8 or Latin-1, accepts `file://` paths, backslashes and paths relative to the playlist's folder, matches by path, then falls back to `#EXTINF` artist/title and duration matching. Entries that match nothing are imported as unavailable.
  - **Melody JSON:** `{ melodyPlaylist: 1, name, description, exportedAt, entries }`, each entry with its `ref`, title, artist, album, duration and `addedBy`. Import resolves per §6.2. A file is treated as JSON by its extension or a leading `{`.
- **Origin marking:** each entry records `origin` (`library`, `catalog`, `preset`) and `added_by` (`user`, `autofill`).

### 6.8 Similarity, Recommendations & Autofill
**Data path:** the core calls the `similarity` Edge Function, which calls Last.fm and ListenBrainz.
- The Last.fm API key stays secret on the server.
- The Edge Function enforces the `recommendations` gate.
- The core caches responses for 30 days in the `similarity_cache` table.
- The Edge Function stores no request content, only a per-user request counter in the `rate_limits` table. Requests carry only artist and track names, MBIDs and tag words.

**Edge Function API (`POST /functions/v1/similarity`):**
```typescript
interface SimilarityRequest { queries: SimilarityQuery[] }          // at most 25
type SimilarityQuery =
  | { kind: 'track';  artist: string; title: string; mbid?: string; limit?: number }
  | { kind: 'artist'; artist: string; mbid?: string; limit?: number }
  | { kind: 'artist_top_tracks'; artist: string; mbid?: string; limit?: number }
  | { kind: 'tag_top'; tags: string[]; limit?: number }          // returns tracks and artists
  | { kind: 'tag_lookup'; words: string[] }                        // which words are known tags

interface SimilarityResponse { results: SimilarityResult[] }        // same order as the queries
interface SimilarityResult {
  tracks?:  { artist: string; title: string; mbid?: string; score: number; url?: string }[]
  artists?: { name: string; mbid?: string; score: number; url?: string }[]
  tags?:    string[]
  sources:  ('lastfm' | 'listenbrainz')[]
}
```
- **Last.fm methods used:** `track.getSimilar`, `artist.getSimilar`, `artist.getTopTracks`, `tag.getTopTracks`, `tag.getTopArtists`, `tag.getInfo`.
- **ListenBrainz:** similar artists and recordings, queried with MBIDs when they are available.
- **Merging:**
  - Scores are normalised to 0–1 per provider and combined by maximum, plus a 0.1 bonus when both providers agree.
  - Results are de-duplicated by MBID or normalised name.
- **Limits:** a per-user rate limit of 60 requests per minute, counted in Postgres (HTTP 429 with `Retry-After`). A batch is one request; autofill sends its seed queries as a batch. Timeout is 2.5 s per provider; partial results are returned when one provider fails.

**Track recommendations** (Detailed Track View, artist page, Home):
1. Request `track` similarity. If there are fewer than 10 results, add `artist`, then `artist_top_tracks` of the top 3 similar artists.
2. Match every result locally per §6.2 and classify it as **playable** (with its preferred source) or **suggestion-only** (with the provider's public page URL).
3. Order: playable first by score, then suggestion-only.
4. Home's "Because you played…" draws on up to 3 seed tracks sampled from the last 7 days of `play_history`.

**Autofill by contents:**
1. Seed with up to 10 tracks from the playlist, sampled evenly across it, with priority to tracks added by the user.
2. Request `track` similarity for each seed and aggregate scores per candidate, summed across seeds.
3. Add the top tracks of the top similar artists, at reduced weight.
4. Match locally, filter to the chosen scope (library, catalog/preset, or all), and remove tracks already in the playlist.
5. Return the top *N* playable tracks as a preview, plus the suggestion-only list.

**Autofill by title:**
1. Tokenise the playlist name. Single words and adjacent pairs are candidate tags.
2. Intersect them with the local genre tags in the index, and with `tag_lookup`.
3. If no tags match, return `NO_TAG_MATCH`; the UI offers autofill by contents.
4. Library candidates are tracks whose genre matches a tag. Remote candidates come from `tag_top`.
5. Match, filter and preview as above. To avoid single-artist playlists, at most 3 tracks per artist are taken unless the user asks for more.

### 6.9 Search
- **Library:**
  - An SQLite FTS5 table over `title`, `artist`, `album`, `album_artist`, `genre` and `path_tail`.
  - Uses the `unicode61 remove_diacritics 2` tokenizer and prefix matching on the last token.
  - Every word of the query must match. Exact artist or album matches come first, then bm25 ranking with titles weighted most. At most 100 results.
  - User catalog sources are mirrored in `source_tracks` and use the same FTS index.
- **Remote:**
  - Shown presets (Preset sources group) and Subsonic `search3` (Catalog sources group) are queried in parallel, with a 3 s timeout each.
  - Each source's results stream to the UI as `search:remote_results`, and again when their covers arrive. A source that does not answer is named in its group.
- **Radio:** Radio Browser search runs in parallel when the Stations scope is enabled.
- **Gating:** Unregistered sessions search the library only.

### 6.10 Explore
| Section | Source |
|---|---|
| New in your sources | Catalog tracks in `source_tracks` ordered by `first_seen_at` |
| Popular on {preset} | Preset adapter popularity listing (e.g. Jamendo popularity per week), cached for 6 h |
| Browse by genre | Genre tags of catalog tracks and each preset's fixed genre list; a genre lists catalog tracks, then each preset's tag listing (cached for 6 h) |
| For you | Recommendations from recent play history, playable results only |

- Preset source definitions come from the backend `preset_sources` table (§8.2). Only users meeting the `explore` gate can read them.
- The client caches them for offline display.
- The source filter narrows every section to one catalog source or preset.
- A preset has 10 s to answer a listing. When it does not, the last listing is shown with a notice that the source can't be reached.

### 6.11 Lyrics
- **Resolution order (SRS Requirement 14):**
  1. Embedded `SYLT`, or LRC text in the lyrics tag.
  2. A sidecar `<basename>.lrc`.
  3. Embedded `USLT`.
  4. Source lyrics: the manifest `lyrics` URL, or the OpenSubsonic `getLyricsBySongId`.
  5. LRCLIB `GET /api/get` by artist, title, album and duration, falling back to `/api/search`.
- **Caching:** local lyrics (steps 1 to 3) are read from the file on each request and not cached. Online results (steps 4 and 5) are cached in `lyrics_cache` by `track_key` and duration, including "not found" (rechecked after 7 days).
- **Result:** `Lyrics` is `synced` (timed lines), `static` (text) or `none`, with its source (`embedded` or `sidecar` for local lyrics). Embedded `SYLT` is read from MP3 in millisecond format; other formats are read from their lyrics tags, which may hold LRC text. A sidecar is read up to 1 MiB.
- **Rendering:** an LRC parser tolerates multiple timestamps per line, offsets (`[offset:]`) and unsorted lines. Malformed sync falls back to static text. On each `player:position` event, the renderer binary-searches the sorted timestamps for the current line.

### 6.12 Radio
- **Directory:** the Radio Browser API, with server discovery through its DNS list, then a random mirror, with failover.
- **Queries:** search by name, country, language and tag. Results are filtered to codecs the engine supports and `hls = false`. HE-AAC (`AAC+`) is excluded, based on the codec the directory reports.
- **Health:** each station is checked on play. A Radio Browser `click` is reported on successful start, as the directory requests.
- **Storage:** favourites are kept in `radio_favorites` with a station snapshot, so they display offline.
- **Reconnects:** a dropped stream reconnects with backoff (1, 2, 4, 8 s), then reports an error.

### 6.13 Jam
**Model:** in-room. The host's device plays, and all Jam traffic runs directly between devices on the local network. Supabase is used only to register the session, look up a code, and sign a ticket that proves the guest's identity and tier. A guest's access token never reaches the host.

```mermaid
sequenceDiagram
    participant H as Host core
    participant S as Supabase
    participant G as Guest core
    H->>H: start LAN server (axum, ephemeral port, rcgen cert)
    H->>S: rpc jam_create(lan_endpoints, cert_fingerprint)
    S-->>H: session_id, join_code
    H->>S: jam-ticket: get public key
    G->>S: jam-ticket: join(join_code)
    S-->>G: session_id, lan_endpoints, cert_fingerprint, ticket
    G->>H: WSS connect (pinned cert) + ticket
    H->>H: verify ticket signature, session id, expiry, not kicked
    H-->>G: state snapshot
    G->>H: add {ref} / upload file (HTTPS PUT)
    H-->>G: queue updates (broadcast to all)
```

**Jam ticket:** the `jam-ticket` Edge Function calls `jam_join` as the guest, then signs a token holding the guest's user id, display name, avatar URL, tier and the session id, expiring with the session. It is valid for that session only, and the host checks it without contacting the backend.

**Host LAN server:**
- `wss://<ip>:<port>/jam/{session_id}/ws`: control channel with JSON messages (below).
- `PUT https://<ip>:<port>/jam/{session_id}/files/{entry_id}`: a guest's file upload, with the entry's upload token, max 300 MB, streamed to `<temp>/melody-jam/{session_id}/`. The format is sniffed with the engine's decoders before the entry is marked `ready`.
- `GET https://<ip>:<port>/jam/{session_id}/library?q=`: paged search of the host's library metadata, for "add from host library". Requires the ticket.
- **Certificate:** ephemeral and self-signed. Its SHA-256 fingerprint is published in the session row, and guests pin it.
- **Network exposure:** the server binds to private-network addresses only. On Windows, the first start triggers the firewall prompt, which the UI explains.

**Control messages:**
```typescript
type JamClientMsg =
  | { t: 'add'; ref: JamAddRef; clientId: string }
  | { t: 'remove'; entryId: string }
  | { t: 'move'; entryId: string; toIndex: number }   // host only
  | { t: 'skip' }                                      // host only
  | { t: 'kick'; userId: string }                      // host only
  | { t: 'leave' }

type JamAddRef =
  | { kind: 'url'; url: string; meta: TrackMeta }                // public catalog or preset track
  | { kind: 'upload'; meta: TrackMeta; size: number }            // guest library file, or private-source track relayed by the guest
  | { kind: 'host'; trackId: string }                            // from the host's library

type JamServerMsg =
  | { t: 'state'; session: JamSessionState }
  | { t: 'upload_ready'; clientId: string; entryId: string; token: string }   // to the adding guest only
  | { t: 'entry_added' | 'entry_updated'; entry: JamEntry }      // includes transfer status
  | { t: 'entry_removed'; entryId: string }
  | { t: 'moved'; order: string[] }
  | { t: 'now_playing'; entryId: string; positionMs: number }
  | { t: 'participant'; event: 'joined' | 'left' | 'kicked'; user: JamUser }
  | { t: 'ended'; reason: 'host_ended' | 'host_timeout' | 'host_quit' }
  | { t: 'error'; code: string; message: string }
```

**Rules:**
- **Adding a track:**
  - For `upload` entries, the host replies with `upload_ready`. The guest then streams the file, read through its own `LibraryFs` or source adapter.
  - An entry is playable once its state is `ready`.
  - The host engine plays `url` entries directly and `host` entries from its own library. A `url` entry must be `https` and resolve to a public address (§6.3).
  - If an entry reaches the front of the queue before it is `ready`, it waits up to 10 s, then is skipped and stays in the list.
- **Order:** the host is authoritative. Guests apply server messages in order, and each guest message carries a `clientId` for idempotency.
- **Disconnects:**
  - Guests reconnect automatically with backoff.
  - Host and guests exchange WebSocket pings every 5 s. A guest that hears nothing for 15 s shows that the host is reconnecting, and treats the session as ended after 60 s. A host that is off the network for 60 s ends the session.
  - If the host app exits, the session ends immediately: guests get `ended`, and the session row is closed by `jam_end` or by expiry.
- **Cleanup:** when a session ends, the temp folder is deleted, the session row is set to `ended`, and the host's regular queue is restored. After a crash this happens at the next start (§6.6).
- **Limits:** 20 participants; 50 pending uploads per guest; sessions expire 12 h after creation.

### 6.14 Authentication, Tiers & Gates
- **Auth:**
  - The Rust core is the Supabase client. It calls Supabase Auth (email/password, magic link and Google OAuth), Postgres, Storage and the Edge Functions. The WebView holds no tokens; a password typed in the UI is passed once to the core and not stored.
  - Sign-ins that finish through a link use PKCE. The code verifier is kept in the OS credential store, so a link still works after a restart, and one verifier serves every outstanding link until a sign-in succeeds.
  - A new email address is confirmed through an emailed link before it can sign in.
  - The redirect URL is `melody://auth/callback`, handled by the `deep-link` plugin and passed to the core. The `single-instance` plugin forwards links to the running instance. A development build registers the scheme itself.
  - A link is untrusted: it can only complete a sign-in this device started, and its error text is not shown.
- **Configuration:** the URL and publishable key are built in from `MELODY_SUPABASE_URL` and `MELODY_SUPABASE_KEY`. The URL must be `https`, or `http` to this machine. A build without them works offline and offers no accounts.
- **Session storage:** only the refresh token is kept in the OS credential store. The access token stays in memory. The user's profile and tier, and the time of the last successful refresh, are cached in `account_cache`, and the gates in `gates_cache`.
- **Sync:** at startup and every 45 minutes the core refreshes the session and fetches the gates, so a change made by an administrator arrives within an hour. While the backend is unreachable it tries every 5 minutes.
- **Offline:** while the backend cannot be reached, the cached tier applies for 30 days after the last successful refresh. A refresh the backend rejects signs the user out at once and asks them to sign in again. Signing out works offline.
- **Avatars:** the app crops a chosen picture to a JPEG of at most 256 px before uploading it. It downloads avatars only from the backend's own `avatars` bucket, re-encodes them and caches them for offline display. A new profile has no picture, including one created through Google.
- **Account deletion:** the `account` Edge Function (`DELETE`) verifies the caller and, with the service role, deletes their avatar and auth user. The profile, Jam sessions and discoveries cascade. Local data is kept.
- **Tier claim:** a Custom Access Token Hook adds a `tier` claim (`registered` | `premium`) from `profiles.tier`, which server-side gates read. Tier changes apply at the next token refresh.
- **Unregistered** means no session. The core computes access as `tierRank(session?.tier ?? 'unregistered') >= tierRank(gate.min_tier)`. A gate never fetched needs a registered user.

**Enforcement:**
| Feature | Enforcement |
|---|---|
| `recommendations` (incl. autofill) | Server: Edge Function checks the JWT claim against `feature_gates` |
| `explore` | Server: RLS on `preset_sources` |
| `jam` | Server: `jam_create` / `jam_join` RPCs check the gate. Host: verifies the guest's ticket |
| `discoveries` | Server: RLS on `discoveries`; the `discoveries-mcp` Edge Function checks the gate |
| `catalog_sources`, `manifest_generation`, `offline_cache`, `online_lyrics`, `radio` | Client only: these call user-owned or public services directly, so the core enforces them |

### 6.15 Offline Cache
- **Location:** `<data>/cache` (§8.3) by default, or `Melody cache` inside the folder the user chooses. Copies are `tracks/<track id>`, written to a `.part` file and renamed when complete. `stream/` holds the files of tracks being streamed and is emptied at startup. Changing the location moves the copies; one that cannot be moved stays where it was.
- **Index:** the `offline_cache` table, with each file's path (relative to the default folder for a copy in it, so the data folder can move), `pinned`, `size`, `last_played_at` and `complete`. `offline_pins` holds the tracks, albums and playlists marked for offline use; the pinned tracks follow changes to them.
- **Filling:** pinned items download in the background, 2 at a time, resumable via range requests and retried after a failure. Unpinned tracks are kept when fully streamed during playback, if the setting is on.
- **Eviction:** when usage exceeds the limit, unpinned entries are removed in least-recently-played order. Pinned entries are never evicted; the user is notified once when a pin cannot fit (`cache:error`).
- **Removal:** unpinning leaves the copy as ordinary cache. Clearing deletes every copy and unpins everything. Removing a source deletes its copies.

### 6.16 Settings
Settings are stored as key/value JSON in the `settings` table. Each change is written in its own transaction, so a crash leaves the last committed value. Reset restores every key to its default. Scan folders and playlists live in their own tables, so reset leaves them untouched.

| Offline cache key | Default | Meaning |
|---|---|---|
| `cache.location` | empty | The chosen folder; empty for the app's own. Set only through the system picker |
| `cache.limitBytes` | 5 GiB | Size limit; 0 for none |
| `cache.whileStreaming` | true | Keep tracks that stream in full |

### 6.17 Spectrogram
- **Source:** `Player::track_audio` opens the file `track_file` names (§6.5 decoders read it), so the UI sends a track id and never a path.
- **Analysis** (`melody-audio::spectrogram`): the whole file at its own sample rate, without ReplayGain or the clipping that playback applies to a downmix. 2048-sample Hann windows, each starting 1024 after the last; the power of the left and right sides is averaged, so nothing out of phase cancels. Columns are averaged in pairs as they accumulate, leaving 1,200 to 2,400 for a file long enough, each of 1,025 frequencies.
- **Levels:** one byte each, 0 to -120 dB, of the transform's power over the window length squared (Spek's scale: a full-scale sine reads -12 dB).
- **IPC:** the answer is raw bytes: sample rate, channel count and duration as little-endian `u32`s, then the levels. One analysis runs at a time: starting one cancels the last, and `spectrogram_cancel` stops the request it names.
- **UI:** `SpectrogramDialog` draws the levels on a canvas with a palette of 256 colours. Themed colours run from the panel colour through the accent to the text colour, so louder stands out on dark and light skins alike.

---

### 6.18 Discoveries
Discoveries are descriptions of songs, held in tables of their own. They are never written to `tracks`, have no `TrackRef` and are not read by search, the queue, playlists, history or matching (§6.2).

- **Ownership:** each row of the backend's `discoveries` table carries the `user_id` it belongs to, and RLS limits every read and write to that user (§8.2). The device's copy records its `user_id` too, and the core reads only the rows of the signed-in user.
- **Local copy:** the `discoveries` table in SQLite, which the view reads. Signing out deletes it, after a warning when changes are unsent. A session the backend rejects keeps it, hidden, until the same user signs in; another user signing in deletes it.
- **Sync:** the core pushes, then pulls, at startup, after sign-in, when the view opens or is refreshed, after a local change, and every 5 minutes while running.
  - A local change is written to the copy and to `discovery_changes` in one transaction, and sent as the changed fields only. The last to arrive wins, field by field. Ids are made on the device, so a repeated send has no further effect.
  - A pull asks for rows whose `updated_at`, set by the backend, is no more than 5 minutes older than the newest seen; reapplying a row is harmless. Fields with an unsent change are not overwritten.
  - A deletion sets `deleted_at`. Deleted rows are removed after 90 days; a device that last pulled 85 days ago or more replaces its copy with a full pull.
  - A change the backend refuses for good is dropped, and followed by a full pull.
- **Duplicates:** `track_key` (§6.2) is computed when both artist and title are present, in the core and in `supabase/functions/_shared`; both are tested against the same fixture of names and keys. A unique index allows one live row per user and key. An addition that meets an existing one is answered with it, and a device whose offline addition meets one drops its own in favour of it.
- **Videos:** only the chosen `video_id` is stored. The core searches YouTube from the device: it reads the public results page for the artist and title, and takes the first 6 videos that have a length, which leaves out live streams. The page is untrusted: its size is limited, and ids are checked before use. A search runs only when a discovery without a video is previewed or the user asks for other results. The first result is chosen until the user picks another. A pasted link is reduced to its 11-character video id.
- **Preview:** YouTube's own player, visible, in a frame that the CSP allows only from the player's origin. The page loads no remote script: it controls the frame through `postMessage`, and checks the origin of what it receives. It never enters the engine, the queue or the media controls. Starting it sends `pause`; a `player:state` that starts playing, opening the Detailed Track View, leaving the view or minimizing the window stops it. When a video cannot be played, up to 3 are tried before the song is skipped, and previewing ends after 4 such songs in a row. YouTube refuses to play for a page that sends no referrer, and does not allow background play.
- **Import:** the user picks Explore Music's `music_list.json` in the system picker; `player_data.json` beside it is read when present (`FileDialogs::open_beside`). Both are limited to 10 MiB and validated. `fav` sets the favorite mark, `dislike` sets Dismissed, and the chosen video, or else the first result, becomes the video. The disc, and a reference that is not an `https` link, are kept in the note. Entries with neither artist nor title, and songs already in the list, are skipped and counted in the result.
- **Export:** Melody JSON, `{ melodyDiscoveries: 1, exportedAt, discoveries }`, written where the user chooses. Import recognises it by `melodyDiscoveries`.

**Assistant connector**
- **Protocol:** `discoveries-mcp` is a remote MCP server over Streamable HTTP. The user adds its URL to their assistant once.
- **Sign-in:** Supabase Auth's OAuth 2.1 server, with PKCE and dynamic client registration. An unauthenticated request is answered with `401` and the location of the server's metadata. The static page in `web/`, hosted over HTTPS, signs the user in, names the client asking and its redirect address, and asks for approval.
- **Limits of access:** a token issued to an assistant carries a `client_id` claim, which the app's own sessions lack. The function acts with the caller's token, never the service role, so RLS applies. Tokens with a `client_id` are refused by every other table, RPC, storage bucket and Edge Function, and cannot delete discoveries.
- **Tools:**

| Tool | Does |
|---|---|
| `search_songs(query?, status?, genre?, limit?)` | Finds discoveries, 50 at most per call |
| `add_song(title, artist?, album?, genre?, reference_url?, video_url?, note?)` | Adds one with `added_via = 'assistant'`, or returns the existing one |
| `update_song(id, change)` | Changes its details, status or favorite mark |

- **Input:** validated like any untrusted data: lengths as in §8.2, `https` reference links, and YouTube video ids. Text is shown as text only. Calls are rate-limited per user.
- **Disconnecting:** `assistants_list` and `assistant_disconnect` show and revoke the approvals given.

---

## 7. Data Models

The types are defined in Rust; the TypeScript below is what the UI receives.

```typescript
type Origin = 'library' | 'catalog' | 'preset'
type Availability = 'available' | 'unavailable' | 'cached' | 'locked'   // locked = tier-gated

interface Track {
  id: string                 // stable local id (library file id or source track id)
  origin: Origin
  sourceId?: string          // catalog/preset source
  itemId?: string            // id within the source
  title: string
  artist: string
  album?: string
  albumArtist?: string
  albumId: string            // album identity (§6.1)
  artistId: string           // the album artist's identity
  trackNo?: number
  discNo?: number
  year?: number
  genres: string[]
  durationMs?: number
  mbid?: string
  trackKey: string
  artworkId?: string
  availability: Availability
  codec?: string             // the container, where a source does not say more
  bitrateKbps?: number
}

type TrackRef =
  | { origin: 'library'; fileId: string; trackKey: string; mbid?: string }
  | { origin: 'catalog' | 'preset'; sourceId: string; itemId: string; trackKey: string; mbid?: string }

type MediaRef =
  | TrackRef
  | { origin: 'jam_upload'; sessionId: string; entryId: string }
  | { origin: 'jam_url'; url: string }
  | { origin: 'radio'; stationId: string; url: string }

type PlayScope =
  | { kind: 'library'; query: TrackQuery }      // a library list as filtered and sorted
  | { kind: 'folder'; folderId: string; path: string }
  | { kind: 'album' | 'artist' | 'playlist'; id: string }
  | { kind: 'tracks'; ids: string[] }

interface QueueItem { entryId: string; track: Track }
interface QueueState {
  entries: QueueItem[]       // in play order
  currentIndex: number
  shuffle: boolean
  repeat: 'off' | 'all' | 'one'
  mode: 'queue' | 'radio' | 'jam_host'
}
interface PlayerState {
  status: 'stopped' | 'paused' | 'playing'
  current?: QueueItem        // absent exactly when the queue is empty
  positionMs: number
  durationMs?: number
  volume: number             // 0 to 1
  muted: boolean
  shuffle: boolean
  repeat: 'off' | 'all' | 'one'
}

interface Playlist {
  id: string
  kind: 'user' | 'favorites' | 'most_played'
  name: string
  description?: string
  entryCount: number
  durationMs: number
  createdAt: number          // ms since the epoch
  updatedAt: number
}
interface PlaylistItem {
  id: string                 // the entry, not the track: a track can be listed twice
  track: Track               // as it is now; built from the snapshot and unavailable when not found
  addedBy: 'user' | 'autofill'
  addedAt: number
  plays?: number             // 100 Most Played only
}
interface PlaylistDetail {
  playlist: Playlist
  items: PlaylistItem[]
  artworkId?: string         // the first entry's, with the header colour derived from it
  color?: string
}
type Lyrics =
  | { kind: 'synced'; lines: { timeMs: number; text: string }[]; source: 'embedded' | 'sidecar' }
  | { kind: 'static'; text: string; source: 'embedded' | 'sidecar' }
  | { kind: 'none' }

interface Source {
  id: string
  kind: 'manifest' | 'subsonic' | 'jamendo' | 'internet_archive'
  name: string
  url: string
  isPreset: boolean
  enabled: boolean
  status: 'online' | 'unreachable' | 'auth_failed' | 'invalid' | 'refreshing'
  message?: string           // why it is not online, or what a refresh skipped
  trackCount: number
  lastRefreshedAt?: number   // ms since the Unix epoch
}

interface CacheRef { kind: 'track' | 'album' | 'playlist'; id: string }
interface CacheStatus {
  location: string; limitBytes: number; usedBytes: number; cacheWhileStreaming: boolean
  pinned: CacheRef[]; overLimit: number
}

interface Recommendation {
  artist: string
  title?: string             // absent for artist recommendations
  mbid?: string
  score: number
  match?: { track: Track }   // present → playable
  externalUrl?: string       // for suggestion-only
}

interface RadioStation {
  id: string                 // Radio Browser stationuuid
  name: string
  streamUrl: string
  homepage?: string
  favicon?: string
  country?: string
  language?: string[]
  tags: string[]
  codec: string
  bitrate?: number
}

interface JamSessionState {
  sessionId: string
  joinCode: string
  host: JamUser
  participants: JamUser[]
  entries: JamEntry[]
  nowPlayingEntryId?: string
}
interface JamUser { userId: string; displayName: string; avatarUrl?: string }
interface JamEntry {
  entryId: string
  addedBy: JamUser
  meta: TrackMeta
  kind: 'url' | 'upload' | 'host'
  transfer: 'not_needed' | 'pending' | 'transferring' | 'ready' | 'failed'
  progress?: number
}
interface TrackMeta { title: string; artist: string; album?: string; durationMs?: number; artworkUrl?: string }

interface Discovery {
  id: string
  title: string              // this or artist may be empty: the discovery needs details
  artist: string
  album?: string
  genre?: string             // may be nested, e.g. 'Pop/jpop'
  referenceUrl?: string
  note?: string
  videoId?: string
  status: 'to_listen' | 'added' | 'dismissed'
  favorite: boolean
  addedVia: 'user' | 'import' | 'assistant'
  createdAt: number
}
interface DiscoveryVideo { videoId: string; title: string; channel: string }
interface Assistant { id: string; name: string; approvedAt: number }

interface UserSession { userId: string; email: string; displayName: string; avatarId?: string; tier: Tier }
interface FeatureGate { feature: Feature; minTier: Tier }
interface AuthState {
  configured: boolean        // false in a build with no backend
  user?: UserSession
  tier: Tier                 // what applies now; unregistered once the offline grace runs out
  gates: FeatureGate[]
  reachable: boolean
  sessionEnded: boolean      // the backend rejected the session
}
```

---

## 8. Storage

### 8.1 Local SQLite (`<data>/melody.db`, WAL mode)
- **Access:** one writer thread owns the only writing connection; reads use a pool of read-only connections.
- **Migrations:** each table is added by the migration for the first feature that uses it.

| Table | Columns (abridged) |
|---|---|
| `scan_folders` | `id, folder_ref, canonical_path, display_name, added_at, reachable, last_scan_at` |
| `files` | `id, folder_id, rel_path, canonical_path, size, mtime, cover_stamp, status(present/removed/unavailable), indexed_at, added_at` |
| `tracks` | `pk, id, file_id NULL, source_id NULL, item_id NULL, origin, title, artist, album, album_artist, listed_artist, album_id, artist_id, title_fold, artist_fold, album_fold, track_no, disc_no, year, genres_json, genre, path_tail, duration_ms, mbid, track_key, artwork_id, replaygain_json, codec, bitrate_kbps` |
| `tracks_fts` | FTS5 over `tracks` (external content, keyed by `pk`, kept in step by triggers) |
| `artwork` | `id(hash), w64_path, w300_path, w640_path, dominant_color` |
| `sources` | `id, kind, name, url, is_preset, enabled, listed, sort, config_json, status, message, sync_token, last_refreshed_at` |
| `source_access` | singleton: `unlocked`, `presets_unlocked`, whether the tier allows catalog sources and preset sources; queries follow them |
| `source_tracks` | `track_id (→ tracks, origin = catalog or preset), source_id, item_id, first_seen_at, last_seen_at, missing, stream_url, artwork_url, lyrics_url, extension` |
| `playlists` | `id, kind (user/favorites), name, description, entry_count, duration_ms, created_at, updated_at` |
| `playlist_entries` | `id, playlist_id, ref_json, track_key, mbid, position REAL, origin, added_by, added_at, duration_ms, snapshot_json` |
| `queue_entries` | `entry_id, ref_json, snapshot_json, idx (unshuffled order), added_at` |
| `player_state` | singleton: `current_index, shuffle, shuffle_order_json (play order), repeat, position_ms, mode, saved_queue_json, volume, muted` |
| `play_history` | `id, track_key, ref_json, played_at, ms_played, completed` |
| `preset_listings` | `source_id, listing, ids_json, fetched_at` (cached popularity and genre listings) |
| `offline_cache` | `ref_key, source_id, path, size, pinned, complete, last_played_at` |
| `offline_pins` | `kind (track/album/playlist), id` |
| `lyrics_cache` | `track_key, duration_s, kind(synced/static/none), body, source, fetched_at` |
| `similarity_cache` | `request_hash, response_json, fetched_at` |
| `radio_favorites` | `station_id, snapshot_json, added_at` |
| `discoveries` | `id, user_id, title, artist, album, genre, reference_url, note, video_id, status, favorite, added_via, track_key, created_at, updated_at` (a copy of the backend's rows, §6.18) |
| `discovery_changes` | `discovery_id, user_id, is_new, fields_json, version` (what is not yet sent, one row per discovery; `version` tells a change made during a send from the one sent) |
| `discovery_sync` | `user_id, newest, pulled_at` |
| `scan_report` | `id, path, reason, at` |
| `settings` | `key, value_json, updated_at` |
| `gates_cache` | `feature, min_tier, fetched_at` |
| `account_cache` | singleton: `user_id, email, display_name, avatar_url, tier, refreshed_at` |

Indexes: `tracks(track_key)`, `tracks(mbid)`, `tracks(artist, album)`, `tracks(album_id)`, `tracks(artist_id)`, `tracks(source_id)`, one `tracks` index per library sort order, `files(folder_id, rel_path)`, `playlist_entries(playlist_id, position)`, `playlist_entries(track_key)`, the file id and the item id in `playlist_entries.ref_json`, `play_history(track_key)`, `play_history(played_at)`.

### 8.2 Supabase (Postgres)
```sql
create type tier as enum ('registered', 'premium');
create function tier_rank(t text) returns int language sql immutable as $$
  select case t when 'premium' then 2 when 'registered' then 1 else 0 end $$;

create table profiles (
  id uuid primary key references auth.users on delete cascade,
  display_name text,
  avatar_url text,
  tier tier not null default 'registered',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table feature_gates (
  feature text primary key,
  min_tier text not null check (min_tier in ('unregistered', 'registered', 'premium')),
  description text
);

create table preset_sources (
  id uuid primary key default gen_random_uuid(),
  kind text not null check (kind in ('jamendo', 'internet_archive')),
  name text not null,
  config jsonb not null,          -- public config, e.g. Jamendo client_id, collection filters
  enabled boolean not null default true,
  sort int not null default 0
);

create table jam_sessions (
  id uuid primary key default gen_random_uuid(),
  host_id uuid not null references profiles on delete cascade,
  join_code text not null unique,      -- 6 chars, unambiguous alphabet
  lan_endpoints jsonb not null,        -- [{ip, port}]
  cert_fingerprint text not null,
  status text not null default 'active' check (status in ('active', 'ended')),
  created_at timestamptz not null default now(),
  ended_at timestamptz,
  expires_at timestamptz not null default now() + interval '12 hours'
);

create table discoveries (
  id uuid primary key,
  user_id uuid not null default auth.uid() references auth.users on delete cascade,
  title text not null default '' check (length(title) <= 300),
  artist text not null default '' check (length(artist) <= 300),
  album text check (length(album) <= 300),
  genre text check (length(genre) <= 100),
  reference_url text check (reference_url ~ '^https://' and length(reference_url) <= 2000),
  note text check (length(note) <= 2000),
  video_id text check (video_id ~ '^[A-Za-z0-9_-]{11}$'),
  status text not null default 'to_listen' check (status in ('to_listen', 'added', 'dismissed')),
  favorite boolean not null default false,
  added_via text not null default 'user' check (added_via in ('user', 'import', 'assistant')),
  track_key text,                      -- null while the artist or title is missing
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  deleted_at timestamptz,
  check (title <> '' or artist <> '')
);
create unique index on discoveries (user_id, track_key) where deleted_at is null;
create index on discoveries (user_id, updated_at);

create table rate_limits (
  user_id uuid not null references auth.users on delete cascade,
  feature text not null,
  window_start timestamptz not null,
  count int not null,
  primary key (user_id, feature, window_start)
);
```

**Policies and functions:**
- **`profiles`:**
  - Owners can select and update `display_name` and `avatar_url`.
  - A `before update` trigger rejects changes to `tier` unless made by the service role.
  - A row is created by an `auth.users` insert trigger, named from the provider's metadata or the email address.
  - `display_name` is 1 to 80 characters.
- **`feature_gates`:** readable by everyone, including anonymous users. Writable by the service role only.
- **`preset_sources`:** select is allowed when `tier_rank(auth.jwt()->>'tier') >= tier_rank((select min_tier from feature_gates where feature = 'explore'))`, and denied when that gate is missing. Writable by the service role only.
- **`jam_sessions`:** no direct table access. Access is only through `security definer` RPCs:
  - `jam_create(lan_endpoints, cert_fingerprint)`: checks the `jam` gate, ends any active session the caller hosts, and returns `id` and `join_code`.
  - `jam_join(join_code)`: checks the `jam` gate and that the session is active and unexpired, then returns `id`, `lan_endpoints`, `cert_fingerprint` and the host's display name.
  - `jam_end(id)`: host only.
- **`discoveries`:**
  - Users select, insert and update only rows whose `user_id` is their own, and only when their tier meets the `discoveries` gate. Rows are deleted by setting `deleted_at`.
  - A trigger keeps `user_id` and `created_at` from changing, sets `updated_at`, refuses more than 5,000 live rows per user, and for a token with a `client_id` claim sets `added_via` to `assistant` on insert and refuses a change to `deleted_at`.
- **Assistant tokens:** a restrictive policy on every other table and on the `avatars` bucket, and a check in the Jam RPCs, refuse a token with a `client_id` claim.
- **`rate_limits`:** no direct access. The `similarity` and `discoveries-mcp` functions increment it, each under its own `feature`, through a service-role function.
- **Storage bucket `avatars`:** public read by URL. Owners write and list only under `{user_id}/`. PNG or JPEG, up to 1 MB.
- **Custom Access Token Hook:** `custom_access_token_hook(event)` adds `tier` from `profiles`.
- **Scheduled cleanup:** a `pg_cron` job marks expired sessions as ended, and deletes old rate-limit windows and discoveries deleted more than 90 days ago, every 15 minutes.

**Seed data** (a migration, so hosted projects get it):
- **`feature_gates`:** `catalog_sources`, `manifest_generation`, `offline_cache`, `explore`, `online_lyrics`, `recommendations`, `radio`, `jam` and `discoveries`, each with minimum tier `registered`.
- **`preset_sources`:** Jamendo and Internet Archive.

**Administration:** administrators manage `profiles.tier`, `feature_gates` and `preset_sources` through the Supabase dashboard or SQL with the service role.

**Type generation:** run `supabase gen types typescript > supabase/functions/_shared/database.types.ts` and commit the output as UTF-8.

### 8.3 Data Folder
`<data>` holds `melody.db`, `logs/`, `artwork/`, `avatars/` and `cache/`. The core's `data_dir` module resolves it at startup, before anything is opened.

- **Where:** `data` inside the folder of the executable. `<app_data>` (Tauri's per-user app data folder) is used instead by development builds, on platforms other than Windows, and when the install folder cannot be written to: it is under `ProgramFiles` or the Windows folder, or a test write fails. The MSI installer's default is under Program Files; the NSIS installer's default, `%LOCALAPPDATA%/Melody`, is not.
- **Pointer:** `<app_data>/location.json` records the folder last used, so an install elsewhere finds the data. A folder holding `melody.db` holds a live library.
- **Which data:** the recorded folder; failing that, the install folder's own `data`; failing that, `<app_data>`.
- **Move:** everything is copied to `data.moving`; the database through SQLite's backup API, so the write-ahead log is included, and checked with `quick_check`. Absolute paths into the old folder are rewritten (`offline_cache.path`, `cache.location`). A `data` folder already in the way is renamed `data.previous-<time>`. The staging folder is renamed to `data`, the pointer is written, and the old database is renamed `melody.db.moved`. The other old files stay. A failure before the pointer is written leaves the old folder in use. The move runs before the window loads.
- **Not found:** if the recorded folder has no library and neither does the install folder, or only a `melody.db.moved` shows that there was one, the app shows a dialog and exits. It does the same for a damaged pointer and for a database that cannot be opened.
- **Uninstall:** both installers remove only the files they installed, so `data` stays. The NSIS uninstaller's option to delete app data removes `<app_data>`, not `data`.
- **Outside `<data>`:** credentials (OS credential store) and the WebView's own profile.

### 8.4 Edge Function Secrets
`LASTFM_API_KEY`, `LISTENBRAINZ_TOKEN` (optional, for higher rate limits), `JAM_TICKET_PRIVATE_KEY`.

---

## 9. Melody Manifest Format (v1)

```json
{
  "melodyManifest": 1,
  "name": "Home NAS – Jazz",
  "generatedAt": "2026-12-10T12:00:00Z",
  "generator": "Melody 1.0",
  "baseUrl": null,
  "parts": ["melody-manifest.part-2.json"],
  "tracks": [
    {
      "id": "b3f1c2…",
      "url": "Miles%20Davis/Kind%20of%20Blue/01%20So%20What.flac",
      "title": "So What",
      "artist": "Miles Davis",
      "album": "Kind of Blue",
      "albumArtist": "Miles Davis",
      "trackNumber": 1,
      "discNumber": 1,
      "year": 1959,
      "genres": ["Jazz"],
      "durationMs": 562000,
      "mbid": "…",
      "artwork": ".melody/art/9a7e….jpg",
      "lyrics": "Miles%20Davis/Kind%20of%20Blue/01%20So%20What.lrc",
      "size": 61234567,
      "mime": "audio/flac"
    }
  ]
}
```
**Rules:**
- `id` must be unique and stable. The generator uses `sha1(relative path)`.
- `url`, `artwork`, `lyrics` and `parts` resolve relative to the manifest URL, or to `baseUrl` when it is set.
- `url`, `artwork`, `lyrics` and `parts` are URL references: path segments are percent-encoded, so that names containing `#`, `?` or `%` resolve.
- **Required fields:** `id`, `url`, `title`, `artist`. All other fields are optional.
- **Parts:** part files contain only `{ "tracks": [...] }`.
- **Invalid entries** are skipped and reported. Unknown fields are ignored, for forward compatibility.

---

## 10. Key Flows

### 10.1 First Run
1. The app starts and finds no `scan_folders`, so it shows the welcome screen with "Choose music folders".
2. `FolderPicker` returns one folder per pick (Android: a persisted SAF grant), which is saved to `scan_folders`. The welcome screen lists the chosen folders and offers "Add another folder".
3. `scan_start` emits progress; library views fill in as batches commit.
4. If the user skips this step, library views show an empty state with an "Add folder" action.

### 10.2 Playing a Track From a List
1. The UI calls `queue_play(scope, start)`. If the track is unavailable or locked, the core refuses and a toast or gate splash explains why.
2. The core rebuilds the queue according to the queue behaviour.
3. The core resolves the ref per §6.2, opens the source reader (file, cache, or HTTP with credentials from `SecretStore`) and hands it to the engine with `Load`.
4. The core emits `player:track_changed` and `queue:changed`; the UI updates the player bar.
5. 10 s before the end, the engine preloads the next entry. On `track_ended` the core advances, logs `play_history`, and updates OS media controls.

### 10.3 Recommendations in Detailed Track View
1. `similar_for_track(id)` checks `similarity_cache`.
2. On a miss, it calls the Edge Function with the session JWT (the function checks the gate) and caches the response.
3. The results are matched against `tracks` (library and catalog) and recent preset results.
4. Results are returned with `match` (playable) or `externalUrl` (suggestion-only).

### 10.4 Jam: Guest Adds a Local File
1. The guest picks a track from their own library, and the UI calls `jam_add({ kind: 'upload' })`.
2. The guest core sends `add` over WSS. The host creates an entry with `transfer: 'pending'` and replies with `upload_ready`.
3. The guest core streams the file with `PUT /files/{entry_id}`, and the host reports progress to all participants.
4. The host checks the format and marks the entry `ready`. The host engine plays it from the temp folder when its turn comes.
5. When the Jam ends, the host deletes the temp folder.

---

## 11. Error Handling

```typescript
interface AppError {
  code: string        // e.g. LIB_FOLDER_UNREACHABLE, SRC_AUTH_FAILED, PLAY_DECODE, NET_OFFLINE, GATE_DENIED, JAM_NOT_ON_LAN
  message: string     // user-presentable
  details?: unknown
  retryable: boolean
}
```

| Category | Examples | Behaviour |
|---|---|---|
| Library | Folder unreachable, permission denied, corrupt file | Mark unavailable, add to scan report, banner with "Rescan" / "Re-grant access" |
| Source | Unreachable, auth failed, invalid manifest | Status badge; tracks marked unavailable unless cached; "Edit source" action |
| Playback | Decode error, network stall, missing file | Skip to next with toast; stop after 10 consecutive failures |
| Online services | Offline, timeout, 429, 5xx | Serve cache if present; otherwise inline unavailable state with retry; exponential backoff (1 s → 30 s) |
| Gate | Feature requires a higher tier | Gate splash (sign in) or "Not available for your account" |
| Jam | Host unreachable, transfer failed, file too large | Specific message ("Join from the same Wi-Fi"); entry marked failed |
| Discoveries | Changes not sent, video not playable, video search failed | Keep the change and retry; offer other results, the browser or pasting a link |
| Auth | Bad credentials, expired session | Message from Supabase; on a rejected refresh fall back to Unregistered features with a sign-in prompt; when unreachable, apply §6.14 Offline |

- Transient failures appear as toasts. View-level failures render inline empty or error states, like the v1 `error.tsx` pattern. A persistent offline indicator appears in the sidebar footer while the operating system reports no network connection.
- The core logs to a rotating file at `<data>/logs`. Logs carry no tokens or credentials.

---

## 12. Security & Privacy

### 12.1 Security
- **Secrets:** source credentials and the Supabase refresh token live in the OS credential store. They are never written to SQLite or logs, and tokens never reach the WebView.
- **Tauri:**
  - The capability allowlist exposes only the documented commands.
  - The CSP disallows remote scripts, and frames other than the YouTube preview player (§6.18).
  - The WebView never fetches catalog URLs directly; media reaches it only as core-provided data (images through `melodyimg`, metadata).
- **Untrusted input:** manifest, Subsonic, preset, Jam, discovery and imported data is validated against schemas and size limits. URLs and redirects are restricted per §6.3, and Jam file types are sniffed before use.
- **Jam:**
  - Listens on private-network interfaces only, over TLS with a pinned ephemeral certificate.
  - Guests authenticate with session-scoped signed tickets, never their access tokens.
  - Upload tokens are scoped to a single entry.
- **Backend:**
  - RLS on every table.
  - Tier changes and gates are writable only by the service role.
  - Edge Functions validate JWTs; `similarity` and `discoveries-mcp` rate-limit per user. All but `discoveries-mcp` refuse tokens issued to an assistant.
- **Updates:** signed through the Tauri updater.

### 12.2 Data Leaving the Device
| Feature | Data sent | Recipient | Stored by Melody backend |
|---|---|---|---|
| Account | Email, display name, avatar | Supabase | Yes (account) |
| Recommendations / autofill | Artist and track names, MBIDs, tag words of seed tracks | Edge Function → Last.fm, ListenBrainz | No |
| Online lyrics | Artist, title, album, duration | LRCLIB | — |
| Radio | Search terms, station click | Radio Browser | — |
| Explore / search on presets | Search terms | Preset providers | — |
| Catalog sources | Requests and credentials | The user's own hosts | — |
| Jam session registry | Host id, LAN addresses, certificate fingerprint | Supabase | Until expiry (12 h) |
| Jam ticket | Join code; the ticket carries display name, avatar URL and tier to the host | Supabase, Jam host | No |
| Jam content | Library metadata (host), audio files (guests) | Jam peers on the LAN only | — |
| Discoveries | The discoveries, with their notes and status | Supabase, assistants the user connected | Yes, until deleted (then up to 90 days) |
| Discovery video search | Artist and title | YouTube | Only the chosen video id |
| Discovery preview | Video id, and what YouTube's player collects | YouTube | — |

No audio, library index, playlist, queue or play history is ever sent to Melody's backend.

---

## 13. Testing Strategy

- **Core unit tests** (`cargo test`):
  - Tag parsing and fallbacks.
  - Normalisation, `track_key` and duration tolerance.
  - Move detection and reference resolution.
  - Data folder: moving it, a failed move, a missing library and a protected install folder.
  - Queue operations (replace/add, shuffle restore, duplicates, removal of the current entry, limits).
  - Playlist ordering and limits.
  - LRC parser.
  - Manifest parser and generator (round trip).
  - Similarity merging and autofill selection.
  - Offline tier grace period.
  - Discoveries: sync, offline changes, duplicates, change of user, import and export, and reading a YouTube results page.
  - Fetch rules: credential scoping, redirects and private addresses.
- **Scanner tests:** fixture folders with valid, corrupt, untagged, duplicate and nested files. Incremental rescans after add, modify, move and delete. A simulated unreachable folder.
- **Audio tests:** decode a fixture of every supported format. Gapless join verified sample-exactly on fixture pairs. Seeking accuracy. Output device change and preload invalidation. HTTP reader against `wiremock`, with ranges, ignored ranges, stalls and errors.
- **Adapter tests:** `wiremock` fakes of manifest hosts and the Subsonic API, covering pagination, auth failures and malformed data.
- **Jam tests:** in-process host and multiple guests over loopback, covering join, add (url, upload, host), reorder, guest drop mid-transfer, ticket rejection, host timeout, crash recovery and cleanup.
- **Backend tests:**
  - pgTAP: RLS (tier immutability, preset visibility by tier, Jam RPC gate checks, discoveries isolated between users, and assistant tokens refused everywhere else).
  - Deno tests: `similarity` against mocked Last.fm and ListenBrainz responses (gate denial, rate limiting), ticket signing, account deletion, the connector's tools and authentication, and `track_key` against the shared fixture.
  - Account flow: the core against the local stack, following the emailed links (`pnpm test:stack`).
  - These need Docker and run locally (`pnpm test:db`, `pnpm test:functions`); CI does not run them.
- **UI tests:** Vitest and Testing Library for components and stores, with a mocked IPC layer.
- **End-to-end:** WebdriverIO with `tauri-driver` on Windows CI: first run, scan, play, queue edits, playlist creation, source add (mock host), and sign-in through a test Supabase project.
- **Performance:** benchmarks, run on demand, for scanning 100,000 synthetic files, FTS query latency, playlist operations with 1,000 × 2,048 entries, local track start time and control-to-audio latency.

---

## 14. Build & Distribution

- **CI** (GitHub Actions): lint (clippy, ESLint), test, stale generated IPC types, and build on Windows; no backend jobs. A push or pull request that changes only documentation does not run it.
- **Packages:** Windows NSIS/MSI, code-signed.
- **Updates:** `tauri-plugin-updater` with signed update manifests.
- **Backend:** `supabase/migrations` is applied with the Supabase CLI. Local development uses `supabase start`. Edge Functions are deployed with `supabase functions deploy`.
- **Approval page:** `web/` is deployed to a static HTTPS host, set as the OAuth server's authorization page.
- **Configuration:**
  - The client is built with the Supabase URL and publishable key only (§6.14).
  - Edge Function secrets live in Supabase.
  - No other secrets are shipped.

---

## 15. Android Port Considerations
- **Reuse:** the UI, the Rust crates, the database schema and the backend are reused unchanged. Only the platform trait implementations are new (§3), built as Kotlin Tauri plugins:
  - SAF folder access
  - MediaSession
  - Foreground playback service
  - Keystore secret storage
- **Folder access:** on first run, users pick folders through SAF, with no default folder. Persisted URI permissions survive restarts, and a revoked permission marks the folder unreachable (§6.1).
- **Background playback:** the `PlaybackHost` foreground service owns the engine. The queue advances in the core, so playback continues with the UI destroyed. Audio focus, becoming-noisy (headphones unplugged) and media-button events are routed to the controller.
- **Layout:** responsive breakpoints switch to the phone layout (SRS §3.3).
- **Jam:** works on Android over Wi-Fi. While a Jam is hosted, the host runs as a foreground service.
- **Discoveries:** the same view and sync. Previews play only while the view is on screen; they do not use the `PlaybackHost`.
