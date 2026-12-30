# Implementation Plan

## 1. Approach

This plan builds Melody, as specified in [SRS.md](SRS.md) and designed in [SDS.md](SDS.md), in phases. Each phase ends with something that runs and can be demonstrated.

- **Local first.** Phases 1–5 produce a complete offline player with no account and no backend. Online features follow once that base is solid.
- **Core before UI.** Within a phase, the Rust core and its tests come first, then the IPC commands and events, then the React views.
- **Platform traits from day one.** File access, folder picking, secrets, media controls and the playback host are traits from Phase 1, with desktop implementations only.
- **One theme layer.** All visual tokens live in a single theme layer (CSS variables mapped into Tailwind) from the start, so the skins of Phase 13 swap them without touching components.
- **Windows only.** CI, end-to-end tests and packaging target Windows. Platform differences stay behind traits, so the Android port can reuse the core.
- **Tests with the code.** Each phase adds the tests the SDS testing strategy (§13) describes for its components.
- **Tables with the feature.** Each phase adds the migration for the tables it first uses.
- **Measure early.** Performance targets are benchmarked in the phase that builds the feature.

### Phases
| # | Phase | Result | Status | Remaining |
|---|---|---|---|---|
| 1 | Foundations | Empty app that builds, migrates its database and passes CI on Windows | 🟢 | |
| 2 | Local library | Scan folders, browse the library, search it | 🟢 | |
| 3 | Playback & queue | Play local music with a full player bar, queue and media controls | 🟢 | |
| 4 | Playlists & local lyrics | Playlists, Favorites, 100 Most Played, import/export, embedded and sidecar lyrics | 🟢 | |
| 5 | Settings & offline polish | Complete offline player | 🟢 | |
| 6 | Backend & accounts | Supabase project, sign-in, tiers and feature gates | 🟡 | [What is left](#remaining-in-phase-6) |
| 7 | Catalog sources & offline cache | Manifest and Subsonic sources, manifest generator, offline cache | 🟡 | [What is left](#remaining-in-phase-7) |
| 8 | Preset sources, Explore & remote search | Jamendo, Internet Archive, Explore view, grouped search | 🟡 | [What is left](#remaining-in-phase-8) |
| 9 | Recommendations & autofill | Similarity Edge Function, similar tracks and artists, playlist autofill | 🔴 | |
| 10 | Online lyrics & radio | LRCLIB lyrics, Radio Browser stations and streaming | 🔴 | |
| 11 | Jam | Same-network shared queue | 🔴 | |
| 12 | Release hardening | Performance, accessibility, end-to-end tests, signed packages and updates | 🔴 | |
| 13 | Skins | User-selectable skins, each with its own app icon | 🟢 | |
| 14 | Data folder | Data kept in the install folder, moved there without loss | 🟡 | [What is left](#remaining-in-phase-14) |
| 15 | Android port (outline) | Android build reusing UI and core | 🔴 | |
| 16 | Discoveries | A personal list of songs to listen to again, which an AI assistant can add to | 🟡 | [What is left](#remaining-in-phase-16) |

**Status key:** 🟢 100% done · 🟡 more than 0% and less than 100% · 🔴 0%

---

## 2. Phase 1 – Foundations

**Goal:** the skeleton every later phase builds on.

### Repository and tooling
- Create the layout from SDS §2.1: `app/`, `src-tauri/`, `crates/melody-core`, `crates/melody-audio`, `crates/melody-jam`, `supabase/`.
- Cargo workspace; `melody-*` crates with no Tauri dependency.
- Vite + React 19 + TypeScript + React Router app; Tailwind CSS 4; ESLint and Prettier; Vitest.
- Tauri 2 app crate with the `dialog`, `deep-link`, `single-instance`, `updater` and `opener` plugins registered.
- GitHub Actions: clippy, `cargo test`, ESLint, Vitest and a build on Windows.

### Core infrastructure
- `AppError { code, message, details, retryable }` and its conversion into IPC errors.
- Rotating file logger under `<data>/logs` with a redaction guard for tokens and credentials.
- SQLite via `rusqlite` (bundled, FTS5), WAL mode, embedded migration runner. The first migration creates the `settings` table.
- Platform traits (`LibraryFs`, `FolderPicker`, `SecretStore`, `MediaControls`, `PlaybackHost`) in the core, with desktop implementations in `src-tauri` (`std::fs`/`walkdir`/`notify`, dialog plugin, `keyring`, `souvlaki`, in-process host). `MediaControls` and `PlaybackHost` are stubs until Phase 3.
- Event bus from core to the Tauri layer, forwarded as Tauri events.
- Settings store (`settings` table, one transaction per change, defaults table, reset) with `settings_get`, `settings_set`, `settings_reset` and `settings:changed`.

### Security baseline
- Tauri capability allowlist containing only registered commands.
- CSP that forbids remote scripts.

### UI shell
- Theme layer: SDS §4.1 tokens as CSS variables, Figtree font, Tailwind mapping.
- Primitives: `Box`, `Button`, `Input`, `Modal`, `Slider`, tooltips, toasts.
- Window layout: collapsible `Sidebar` with navigation and an empty library panel, `Header` with gradient and back/forward, routed main view, hidden player bar slot.
- Typed IPC wrappers in `app/src/ipc/` and a mocked IPC layer for UI tests.
- Zustand store scaffolding and TanStack Query client with invalidation on core events.
- Placeholder routes for every view in SDS §4.4.

**Done when:** the app launches on Windows, creates and migrates `melody.db`, round-trips a setting through IPC, and CI is green.

---

## 3. Phase 2 – Local Library

**Goal:** the user chooses folders and gets a browsable, searchable library.

### Foundation changes
- Reduce the first migration to the `settings` table and delete existing development databases.
- SQLite access through one writer thread and a pool of read-only connections.
- Generate IPC TypeScript types from Rust with `ts-rs`; CI check for stale output.

### Core
- Migration: `scan_folders`, `files`, `tracks` (library columns), `tracks_fts`, `artwork`, `scan_report`.
- Scan folder management: add through `FolderPicker`, remove, list; nested folders de-duplicated by canonical path.
- Incremental scanner: walk, compare `(path, size, mtime)`, parse new and changed files with `lofty`, detect moved files, mark removed files, write in batches of 500 with progress events. Runs in the background.
- Tag fallbacks and album identity rules from SDS §6.1.
- Codec and bitrate of each track, shown in a Quality column with a setting to hide it.
- Normalisation, `track_key` and `mbid` capture (SDS §6.2).
- Artwork: embedded or folder image, content-addressed thumbnails at 64, 300 and 640 px, dominant colour for view gradients.
- Scan report for skipped files, including HE-AAC files.
- Reachability: unreachable folders mark their tracks unavailable and recover when reachable.
- `notify` watcher with 2 s debounce.
- Startup rescan.
- FTS5 index over library tracks; library search with diacritic folding, prefix matching on the last token and bm25 ranking with exact artist/album boost.

### IPC
- `folders_list`, `folders_add`, `folders_remove`, `scan_start`, `scan_report`; `scan:progress`, `scan:finished`, `library:changed`.
- `library_tracks`, `library_albums`, `library_artists`, `library_folder`, `track_get`.
- `melodyimg` URI scheme for artwork, allowed in the CSP.
- `search` (library scope only for now).

### UI
- First-run welcome screen with "Choose music folders"; skip leads to empty states with "Add folder".
- Library panel filter chips (Playlists, Albums, Artists, Songs, Folders).
- Views: Songs (virtualised `TrackTable`), Albums and Artists (card grids), Folders (directory tree), Album and Artist pages with artwork-derived gradient headers.
- Scan folder management (add, remove, rescan) and the scan report, in the Folders view.
- `ScanProgress` indicator; scan report view; banners for unreachable folders and empty folders.
- Search view: debounced input, library results group.
- `AvailabilityIndicator` on rows.

### Tests
- Scanner fixtures: valid, corrupt, untagged, duplicate-metadata, nested, moved and deleted files; simulated unreachable folder.
- `track_key` normalisation and duration tolerance cases; move detection; FTS query cases.
- Benchmarks: 100,000-file scan and no-change rescan; search latency at 100,000 tracks (`cargo test -p melody --release -- --ignored --nocapture bench`).

**Done when:** a user can pick folders on first run, watch the scan progress, browse every library view, search, and see file changes reflected without a restart, and the scan and search benchmarks meet SRS §5.1.

---

## 4. Phase 3 – Playback & Queue

**Goal:** play local music with a full set of controls.

### Playback engine (`melody-audio`)
- Source readers: local file (through `LibraryFs`). HTTP, cache and Jam readers plug into the same interface later. The engine receives resolved sources, never refs.
- Decoding with `symphonia`; Opus through a libopus-based decoder.
- ReplayGain from tags, `rubato` resampling, ~500 ms ring buffer, user volume in the output callback, `cpal` output.
- Dedicated engine thread; lock-free output callback.
- Trim encoder padding where the file records it.
- Output device handling: follow the default device; pause when the device in use is removed.
- `PlaybackEngine` interface: load, preload, play, pause, seek, volume, stop; reports start, position at 4 Hz, end, failure and interruption.
- Gapless: preload and prime the next entry 10 s before the end; hand over samples without draining output; discard the preload when a queue change alters the next entry.

### Queue (core)
- Migration: `queue_entries`, `player_state`, `play_history`.
- Persistent queue (`queue_entries`, `player_state`) with per-entry ids, duplicates allowed, 10,000-entry limit.
- `queue_play` over a scope, in replace and add modes, with the 10,000 sampling rule; play next; add; move; remove (with current-entry rules); clear.
- Shuffle as a permutation of upcoming entries, restored order when turned off; repeat off/all/one.
- Core-driven advance on `track_ended`; skip unplayable entries with notices; stop after 10 consecutive failures.
- Position saved every 5 s and on pause/exit; restored paused on startup.
- `MediaRef` and `TrackRef` resolution (SDS §6.2), including following moved files.
- Playability decided in the core (`Track.availability`) for UI actions, media keys and queue advance.
- Play history logging with the 50% / 4 minute rule.
- Queue mode field (`queue`, `radio`, `jam_host`) and snapshot/restore support, used in Phases 10 and 11.

### Platform
- `MediaControls` via `souvlaki` (SMTC), routing OS commands to the player.
- `PlaybackHost` desktop implementation.

### IPC
- Playback commands and `player:*` events; queue commands and `queue:changed`.

### UI
- Player bar: art/title/artist, Favorite (`LikeButton`), shuffle/previous/play-pause/next/repeat, `SeekBar` with times, lyrics and queue buttons, volume with mute, options menu (go to album/artist, remove from queue, clear queue; add to playlist and save queue as playlist). Hidden when the queue is empty.
- `usePlayerStore`, `useQueueStore` mirroring core events.
- Unavailable and locked states on every play action.
- "Play next" and "Add to queue" on every track row and card.
- "Open in File Explorer" in the menus of track rows, playlist rows, queue entries and the player bar, for a track with a file on the device (`track_reveal`; SRS Requirement 3).
- "View spectrogram" in the same menus: the file analysed in the background with progress and cancellation, shown in the skin’s colours or an analyser’s (SRS Requirement 23).
- Shuffle-all in every library scope, including Folders with subfolders.
- Current Queue View: history dimmed, now playing, up next, source indicators, drag-to-reorder with `dnd-kit`, remove, empty state, rollback on failed reorder.
- Detailed Track View: large artwork, metadata, source, full controls, actions, back; lyrics and similar panes as placeholders.
- Keyboard shortcuts for play/pause, next, previous, seek and volume.

### Tests
- Decode fixtures for every supported format; sample-exact gapless joins; seek accuracy; device change; preload invalidation.
- Benchmarks: control-to-audio latency and local track start time.
- Queue operations: replace/add, shuffle restore, duplicates, current-entry removal, limits, persistence round trip.

**Done when:** local tracks play gaplessly from any list, the queue survives a restart, OS media keys work and controls respond within 200 ms.

---

## 5. Phase 4 – Playlists & Local Lyrics

**Goal:** organise music and read lyrics, all offline.

### Playlists (core)
- Migration: `playlists`, `playlist_entries`, `lyrics_cache` (used from Phase 10).
- `playlists` and `playlist_entries` with `TrackRef`, denormalised snapshot, `origin`, `added_by`, fractional positions with renumbering.
- Create, rename, describe, reorder, delete; add, remove, move entries; 2,048-entry limit; confirm-and-keep on clearing.
- Adding songs a playlist already holds is flagged: the menu marks it, and the user adds anyway, skips them or cancels.
- System playlists: Favorites (`favorite_toggle`) and 100 Most Played (read-only view over `play_history`).
- Unavailable entries kept, marked and skipped.
- Export and import: M3U8 (paths/URLs, `#EXTINF` fallback matching) and Melody JSON (full `TrackRef` resolution).
- Folder removal keeps playlist entries, marked unavailable.

### Local lyrics (core)
- Lookup order for local tracks: embedded synced (`SYLT` or LRC in the lyrics tag), sidecar `.lrc`, embedded `USLT`.
- Tolerant LRC parser (multiple timestamps per line, offsets, unsorted lines) with static fallback.
- Local lyrics are read from the file each time and are not cached; `lyrics_cache` is for online lyrics.

### UI
- Sidebar playlist list with "+" create modal.
- Playlist view with gradient header, play/shuffle, editable name and description, drag-to-reorder, source badges (`SourceBadge`), suggested marker (used by autofill later).
- Add to playlist from rows, queue entries, the player bar menu and the Detailed Track View; save queue as playlist.
- Favorite (`LikeButton`) in the player bar, mini player, Detailed Track View and rows.
- Import/export actions.
- `LyricsPane`: synced highlight and scroll driven by `player:position` with binary search, click-to-seek, static text, "Lyrics not available".

### Tests
- Ordering and renumbering; limits; M3U8 and JSON round trips; import with missing files; LRC parser cases.

**Done when:** playlists, Favorites and 100 Most Played work end to end, import/export round-trips, and lyrics follow playback.

---

## 6. Phase 5 – Settings & Offline Polish

**Goal:** a complete, robust offline player.

- Settings view, in tabs, with Library (scan folder management, rescan, scan report), Playback (queue behaviour, gapless, ReplayGain), Shortcuts and Reset sections. Account, Sources, Offline cache and Recommendations sections are added in their phases.
- Home view: recently played songs, recently added albums (`files.added_at`), Favorites and 100 Most Played shortcuts.
- Consistent loading, empty and error states per view; toast conventions; offline indicator in the sidebar footer, following the operating system's network status.
- Keyboard reachability and accessible names for every control built so far; AA contrast check of the theme.
- Debounce repeated actions in the Detailed Track View.
- UI tests for stores and key components with mocked IPC.

**Done when:** the app is usable day to day with no network and no account.

---

## 7. Phase 6 – Backend & Accounts

**Goal:** sign-in, tiers and feature gates.

### Supabase (`supabase/`)
- Migrations for `tier`, `tier_rank`, `profiles`, `feature_gates`, `preset_sources`, `jam_sessions`, `rate_limits` (SDS §8.2).
- `avatars` storage bucket and policies.
- `account` Edge Function for account deletion, with Deno tests.
- RLS and policies: profile ownership, `tier` change trigger, readable gates, tier-gated preset visibility.
- `auth.users` insert trigger creating profiles.
- Custom Access Token Hook adding the `tier` claim.
- Seed data for gates and preset sources.
- Generated database types committed to `supabase/functions/_shared/database.types.ts`.
- pgTAP tests for tier immutability and preset visibility.
- Local development with `supabase start`; database and function tests run locally, not in CI.

### Client
- Migration: `gates_cache`, `account_cache`.
- Supabase client in the Rust core; `auth_*` and `account_*` commands, `auth:changed` and `auth:error`.
- Email/password, magic link and Google sign-in with PKCE; `melody://auth/callback` via `deep-link`, forwarded by `single-instance` to the core.
- Refresh token in the OS credential store; access token in memory only.
- Session refresh; sign-out on a rejected refresh; 30-day offline grace for the cached tier.
- Gate loading into `gates_cache`; `useSessionStore`; `useAccess(feature)`; `GateSplash` on gated views (Explore, Radio, Jam).
- Sidebar profile with display name, avatar and tier; Sign in button when signed out.
- Account settings: edit display name and avatar, sign out (clears session, will stop any Jam), delete account.
- A hosted Supabase project with the Google provider, set up as described in the README.

**Done when:** a user can sign up and in by all three methods, gated views show the splash when signed out, and a tier or gate change made in the dashboard reaches the app within an hour.

### Remaining in Phase 6
- Create the hosted Supabase project and set it up as described under "Hosted project" in the [README](../README.md#hosted-project).
- Create a Google OAuth client, enable the Google provider and verify Google sign-in, which has only run against mocks.
- Verify in the running app:
  - Sign up and sign in by all three methods, with a `melody://` link opening the app from the browser.
  - Explore, Radio and Jam show the sign-in splash when signed out.
  - A tier or gate change made in the dashboard arrives within an hour.

---

## 8. Phase 7 – Catalog Sources & Offline Cache

**Goal:** stream from sources the user controls, and keep tracks offline.

### Sources (core)
- Migration: `sources`, `source_tracks`, the source columns of `tracks`, `offline_cache` and `offline_pins`.
- Source registry; mirroring what each source lists into `tracks`, `source_tracks` and the FTS index.
- Fetch rules (SDS §6.3): scheme validation, credentials only to the source origin, resolved-address checks on every request and redirect; size and entry limits.
- Manifest adapter: schema validation, parts, relative/absolute URL resolution, conditional GET, auth (basic, bearer, custom headers), partial-invalid reporting.
- Subsonic adapter: full index via paged `search3` or `getArtists`/`getAlbum`, incremental refresh, token+salt or API-key auth, `stream`.
- Credentials in `SecretStore` under `melody/source/{id}`.
- Refresh on startup (staggered), on demand and every 6 hours; status tracking.

### Streaming
- HTTP range reader for the engine: read-ahead buffer, seek by byte offset, 3 retries with backoff, play-through-buffer on network loss, sequential download when a server ignores range requests.

### Manifest generator
- Folder, output directory and optional base URL; reads from the index; optional artwork extraction; percent-encoded paths; parts above 20,000 tracks; `manifest:progress`.

### Offline cache
- `offline_cache` table, configurable location, `.part` files with atomic rename.
- Pin/unpin tracks, albums and playlists; background download 2 at a time, resumable.
- Opportunistic caching of fully streamed tracks; LRU eviction of unpinned items; notice when a pin cannot fit.
- Engine reads from the cache first; cached tracks play offline and after source revocation.

### UI
- Settings → Sources: add (manifest or Subsonic) with the rights notice, edit, remove, refresh, status badges.
- Source tracks in library views and search, with `SourceBadge`.
- Manifest generation dialog, from the Folders view.
- Settings → Offline cache: location, size limit, clear; "Available offline" toggles and cache indicators.
- When signed out, library views and search leave out source tracks, and catalog entries in playlists and the queue are locked.

### Tests
- `wiremock` fakes of manifest hosts and Subsonic: pagination, auth failures, malformed data. HTTP reader ranges, ignored ranges, stalls and errors. Fetch rules. Manifest generate/parse round trip, including names with `#`, `?` and `%`.

**Done when:** a manifest generated from one machine's folder, hosted by the user, plays on another machine; a Subsonic server browses and streams; pinned tracks play with the network off.

### Remaining in Phase 7
Checks by hand in the running app:
- A generated manifest, hosted, plays on another machine.
- A real Subsonic server browses and streams.
- Pinned tracks play with the network off.

---

## 9. Phase 8 – Preset Sources, Explore & Remote Search

**Goal:** discover music across all sources.

- Jamendo and Internet Archive adapters: live search, popularity listings, stream URLs, 30-day result cache for display and matching.
- Preset source definitions from `preset_sources`, cached for offline display; Settings → Sources preset visibility toggles.
- Remote search: preset adapters and Subsonic `search3` in parallel with 3 s timeouts, streamed as `search:remote_results`. Search view grows the Catalog sources and Preset sources groups; no-results suggestions.
- Explore view: New in your sources, Popular on {preset} (6 h cache), Browse by genre, source filter chips, unreachable-source notice, offline state. The For you section is wired in Phase 9.
- Home: "From your sources" section.

**Done when:** a Registered user can search and play preset tracks, and Explore shows all sections with per-source filtering.

### Remaining in Phase 8
- Give the Jamendo preset its client ID (see the [README](../README.md#preset-sources)) and verify Jamendo, which has only run against mocks.
- Verify in the running app:
  - A Registered user searches and plays tracks from both presets.
  - Explore shows its sections, and the source filter narrows them.

---

## 10. Phase 9 – Recommendations & Autofill

**Goal:** similar music and quick playlist building.

### Edge Function (`supabase/functions/similarity`)
- JWT validation and `recommendations` gate check; per-user rate limit counted in `rate_limits` (60/min, 429 with `Retry-After`).
- Batched queries, up to 25 per request.
- Request kinds: `track`, `artist`, `artist_top_tracks`, `tag_top`, `tag_lookup`.
- Last.fm and ListenBrainz clients with 2.5 s timeouts and partial results; score normalisation, max-merge with agreement bonus, de-duplication.
- Secrets `LASTFM_API_KEY`, `LISTENBRAINZ_TOKEN`; no request content stored.
- Deno tests with mocked providers, gate denial and rate limiting.

### Core
- Migration: `similarity_cache`.
- Similarity client with 30-day `similarity_cache`.
- Matching against library, offline cache, catalog and recent preset results (mbid, then `track_key`, then name), with source preference order.
- Track recommendations with fallbacks (similar artists, then their top tracks); artist recommendations with availability flags.
- Autofill by contents and by title (tokenising, tag intersection, `NO_TAG_MATCH`, per-artist cap); scope filtering; preview and apply.

### UI
- `SimilarPane` in the Detailed Track View; similar artists on artist and album pages.
- Home "Because you played…" from the last 7 days of history; Explore "For you".
- Suggestion-only items with an external link; playable items with their source.
- Autofill modal: mode, count, sources, preview with playable and suggestion-only lists, confirm, shortfall report, retry on failure.
- Settings → Recommendations on/off.

**Done when:** recommendations appear in all listed places within 3 s uncached, and autofill adds confirmed, playable, marked entries.

---

## 11. Phase 10 – Online Lyrics & Radio

### Online lyrics
- LRCLIB lookup (`/api/get`, then `/api/search`) after local and source lyrics; cache by `track_key` and duration, including "not found" with 7-day recheck.
- Source lyrics from manifest `lyrics` URLs and OpenSubsonic.

### Radio
- Radio Browser client: DNS-based server discovery, random mirror, failover; search and browse by name, country, language and tag; codec filtering (including HE-AAC) and HLS filtering; click reporting.
- Engine radio reader: continuous Icecast/SHOUTcast streams, ICY metadata parsing, reconnect with 1/2/4/8 s backoff.
- Queue radio mode: suspend the queue, keep index and position, resume on return.
- Migration: `radio_favorites`, with station snapshots.
- Radio view: favourites, search, browse; player bar shows station and current song; Stations group in Search.

**Done when:** online lyrics fill gaps, and stations play within 2 s, show now-playing metadata and recover from drops.

---

## 12. Phase 11 – Jam

**Goal:** a same-network shared queue played on the host.

### Backend
- `jam_create`, `jam_join`, `jam_end` security-definer RPCs with gate checks; `pg_cron` expiry job; pgTAP tests.
- `jam-ticket` Edge Function: join, ticket signing and public key; `JAM_TICKET_PRIVATE_KEY`.

### Host (`melody-jam`)
- `axum` HTTPS/WSS server on private-network interfaces, ephemeral port, `rcgen` self-signed certificate and fingerprint.
- Guest authentication by signed Jam ticket, verified locally.
- Session state: entries with `addedBy`, transfer state, duplicates; host-authoritative ordering; idempotency by `clientId`.
- Control messages (SDS §6.13), including `upload_ready`; broadcast within 1 s; WebSocket pings.
- Upload endpoint: per-entry tokens, 300 MB limit, streaming to `<temp>/melody-jam/{session}/`, format sniffing, progress events.
- Host library listing endpoint.
- Permissions: host reorders, removes, skips and kicks; guests remove their own entries. 20 participants, 50 pending uploads per guest.
- Queue `jam_host` mode: snapshot regular queue, play Jam queue (url, upload from temp, host library), 10 s wait for not-ready entries, restore on end.
- `url` entries limited to public `https` addresses.
- Lifecycle: 60 s host-loss deadline, immediate end on quit, restore and cleanup at startup after a crash, temp folder cleanup, session row closed; end on sign-out.

### Guest
- Join by code: `jam-ticket` lookup, pinned-certificate WSS connection, host-loss detection, automatic reconnect with backoff, "same Wi-Fi" failure message.
- Adding from own library (upload), own catalog sources (shareable URL or relayed upload), preset sources (URL) and the host's library.

### UI
- Jam view: start (code, `QrCode`, participants via `JamParticipantList`, Jam queue) and join (code entry); `useJamStore`.
- Entry attribution, transfer progress, unavailable marking, host controls, guest removal of own entries.
- Windows firewall prompt explanation; end and kick notifications.

### Tests
- In-process host with multiple guests over loopback: join, add (url, upload, host), reorder, guest drop mid-transfer, ticket rejection, host timeout, crash recovery, cleanup.

**Done when:** a host and several guests on one network share a queue, all three add paths work, and ending the Jam restores the host's queue and deletes received files.

---

## 13. Phase 12 – Release Hardening

- Performance pass: rerun the Phase 2 and 3 benchmarks, add 1,000 × 2,048 playlist operations and catalog track start times, and fix regressions.
- UI responsiveness during scans, refreshes and Jam transfers.
- Full keyboard and screen-reader pass; WCAG 2.1 AA contrast audit.
- Security review: capability allowlist, CSP, log redaction, input validation on every untrusted path.
- End-to-end tests with WebdriverIO and `tauri-driver` on Windows CI: first run, scan, play, queue edits, playlist creation, source add against a mock host, sign-in against a test Supabase project.
- Packaging: code-signed NSIS/MSI installers for Windows.
- Third-party licence notices shipped with the app, and LGPL compliance for the WMA decoder: its source, or what is needed to rebuild the app with a changed copy, is available to everyone who receives a build.
- `tauri-plugin-updater` with signed update manifests.
- Backend deployment pipeline: migrations via Supabase CLI, `supabase functions deploy`, secrets set in Supabase.

**Done when:** signed builds install and update on Windows and every performance target is met.

---

## 14. Phase 13 – Skins

**Goal:** the user re-skins Melody, and the visual system is settled as tokens before the Android port adds a second form factor.

- Theme tokens for colour, header, surface, shape and type, with no hard-coded values left in components (SDS §4.1).
- Evergreen, the default, plus six skins, with bundled open-licence fonts.
- An icon for each skin, shown in Settings and on the running window and taskbar; under Evergreen the window shows the app icon.
- Settings → Appearance: choose a skin; `ui.skin` setting.
- A custom title bar in three styles (or the system's) with minimize, full screen and exit, and window transparency from solid through blurred to see-through; `ui.titleBar` and `ui.transparency` settings.
- A mini player: a small, frameless, always-on-top second window with the current track, Favorite button, seek bar, transport, volume and the next track, opened from the player bar and remembering its place (`mini_player_open`, `mini_player_close`, `ui.miniPlayerPosition`; SRS Requirement 22, SDS §4.8).
- Contrast tests over every skin.

Views added by later phases are built from the same tokens and checked in every skin.

**Done when:** every skin can be chosen in Settings, is applied at once and after a restart, meets WCAG AA contrast and shows its icon.

---

## 15. Phase 14 – Data Folder

**Goal:** the user chooses where Melody's data is by choosing where to install it (SDS §8.3).

- `data_dir` module: resolve the folder, move existing data, refuse to start when a library cannot be found.
- Offline cache paths recorded relative to the data folder.
- Error dialog for a start that cannot go on.
- Settings → Data: the folder, and why when it is not the install folder; `data_location_get`.
- Tests for the move and each way it can fail.

### Remaining in Phase 14
- On a real machine, with both NSIS and MSI packages: a first run over existing data, an update, an uninstall and an install into another folder keep the library.

**Done when:** an installed build keeps its data in `data` beside the app, and no update, uninstall or reinstall loses it.

---

## 16. Phase 15 – Android Port (Outline)

**Known risk, to resolve first:** the design needs the Rust core to keep running in a foreground service with the UI destroyed, while Tauri and its plugins are tied to an Android Activity. Prove this before the rest of the port.

- Android Tauri target building the existing UI and crates.
- Kotlin plugins implementing the platform traits: SAF `LibraryFs` and `FolderPicker` with persisted URI grants, Keystore `SecretStore`, `MediaSession` `MediaControls`, foreground-service `PlaybackHost`.
- cpal AAudio output; audio focus, becoming-noisy and media-button handling.
- Phone layout: bottom navigation, mini player, full-screen Detailed Track View.
- Jam hosting as a foreground service over Wi-Fi.
- Android packaging and distribution.

---

## 17. Phase 16 – Discoveries

**Goal:** the user keeps a list of songs to listen to again, apart from the library, and adds to it by talking to an AI assistant (SRS Requirement 24, SDS §6.18).

Built and tested against the local Supabase stack. It does not depend on Phase 15 and can be built before it; the Android port then reuses it.

### Backend
- Migration: `discoveries` with its policies, trigger and cleanup; the `discoveries` gate.

### Core
- Migration: `discoveries`, `discovery_changes`, `discovery_sync`.
- Sync with offline changes, tied to the signed-in user; removal at sign-out and change of user.
- Import of the Explore Music list; export and import of Melody's own file.
- YouTube search from the device.
- `discoveries_*` and `discovery_*` commands and `discoveries:changed`.

### UI
- Discoveries view behind its gate: list, search, sort, filters, add, edit, status, favorite, import, export, refresh, and the marks for assistant additions and missing details.
- Preview player with next, previous, shuffle and choosing another video; CSP exception for its frame.
- Warning at sign-out when changes are unsent.

### Assistant connector
- Migration: `feature` in `rate_limits`; refusal of assistant tokens everywhere but `discoveries`.
- `track_key` in `supabase/functions/_shared`, with a fixture shared with the core.
- `discoveries-mcp` Edge Function with `search_songs`, `add_song` and `update_song`.
- OAuth server set up on the hosted project; approval page in `web/`, deployed to a static host.
- Settings → Account: connected assistants, with disconnect (`assistants_list`, `assistant_disconnect`).
- README: how to set up the connector and add it to Claude.

### Tests
- pgTAP: one user cannot read or change another's discoveries; an assistant's token reaches nothing else and cannot delete.
- Core: sync, conflicts, duplicates, offline changes, sign-out, change of user, import, export and reading a YouTube results page.
- Deno: connector tools and authentication, shared `track_key` fixture.
- UI: the view, its filters, and the preview and Melody's player stopping each other.

**Done when:** a song the user asks Claude to add, from a computer or a phone, appears in Discoveries for that user only, can be previewed there, and appears nowhere else in Melody; and the Explore Music list has been imported.

### Remaining in Phase 16
- The assistant connector and its tests. It needs the hosted Supabase project of Phase 6, since Claude on the web and on a phone cannot reach a local one. Supabase's OAuth server is in beta, so first prove that Claude can connect to an Edge Function through it, that its tokens carry `client_id` and cannot change the account through Supabase Auth itself, and that approvals can be listed and revoked.
- Replace the YouTube search that reads the public results page with the YouTube Data API, behind an Edge Function that holds the key and limits searches per user. The results page can change without notice, and YouTube's terms restrict automated reading of it.
- Verify in the running app: signing in, importing the Explore Music list, and a preview that stops when the window is minimized.
- Verify in an installed build that YouTube's player plays in the app window. If it refuses for want of a referrer, serve the player from a page on `localhost`.
