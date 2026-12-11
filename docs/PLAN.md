# Implementation Plan

## 1. Approach

This plan builds Melody, as specified in [SRS.md](SRS.md) and designed in [SDS.md](SDS.md), in phases. Each phase ends with something that runs and can be demonstrated.

- **Local first.** Phases 1–5 produce a complete offline player with no account and no backend. Online features follow once that base is solid.
- **Core before UI.** Within a phase, the Rust core and its tests come first, then the IPC commands and events, then the React views.
- **Platform traits from day one.** File access, folder picking, secrets, media controls and the playback host are traits from Phase 1, with desktop implementations only.
- **One theme layer.** All visual tokens live in a single theme layer (CSS variables mapped into Tailwind) from the start, so the re-skin investigation in Phase 13 can swap them without touching components.
- **Windows builds only.** CI, end-to-end tests and packaging target Windows. The code stays cross-platform (the SDS stack and platform traits are unchanged), but no macOS or Linux builds are produced.
- **Tests with the code.** Each phase adds the tests the SDS testing strategy (§13) describes for its components.

### Phases
| # | Phase | Result | Status |
|---|---|---|---|
| 1 | Foundations | Empty app that builds, migrates its database and passes CI on Windows | 🟡 |
| 2 | Local library | Scan folders, browse the library, search it | 🔴 |
| 3 | Playback & queue | Play local music with a full player bar, queue and media controls | 🔴 |
| 4 | Playlists & local lyrics | Playlists, Favorites, 100 Most Played, import/export, embedded and sidecar lyrics | 🔴 |
| 5 | Settings & offline polish | Complete offline player | 🔴 |
| 6 | Backend & accounts | Supabase project, sign-in, tiers and feature gates | 🔴 |
| 7 | Catalog sources & offline cache | Manifest and Subsonic sources, manifest generator, offline cache | 🔴 |
| 8 | Preset sources, Explore & remote search | Jamendo, Internet Archive, Explore view, grouped search | 🔴 |
| 9 | Recommendations & autofill | Similarity Edge Function, similar tracks and artists, playlist autofill | 🔴 |
| 10 | Online lyrics & radio | LRCLIB lyrics, Radio Browser stations and streaming | 🔴 |
| 11 | Jam | Same-network shared queue | 🔴 |
| 12 | Release hardening | Performance, accessibility, end-to-end tests, signed packages and updates | 🔴 |
| 13 | Re-skin investigation | Evaluated alternative skins and a chosen direction | 🔴 |
| 14 | Android port (outline) | Android build reusing UI and core | 🔴 |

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
- Rotating file logger under `<app_data>/logs` with a redaction guard for tokens and credentials.
- SQLite via `rusqlite` (bundled, FTS5), WAL mode, embedded migration runner. First migration creates every table and index in SDS §8.1.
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

### Core
- Scan folder management: add through `FolderPicker`, remove, list; nested folders de-duplicated by canonical path.
- Incremental scanner: walk, compare `(path, size, mtime)`, parse new and changed files with `lofty`, mark removed files, write in batches of 500 with progress events. Runs in the background.
- Tag fallbacks and album identity rules from SDS §6.1.
- Normalisation, `track_key` and `mbid` capture (SDS §6.2).
- Artwork: embedded or folder image, content-addressed thumbnails at 64, 300 and 640 px, dominant colour for view gradients.
- Scan report for skipped files.
- Reachability: unreachable folders mark their tracks unavailable and recover when reachable.
- `notify` watcher with 2 s debounce.
- Startup rescan.
- FTS5 index over library tracks; library search with diacritic folding, prefix matching on the last token and bm25 ranking with exact artist/album boost.

### IPC
- `folders_list`, `folders_add`, `folders_remove`, `scan_start`, `scan_report`; `scan:progress`, `scan:finished`, `library:changed`.
- `library_tracks`, `library_albums`, `library_artists`, `library_folder`, `track_get`, `artwork_get`.
- `search` (library scope only for now).

### UI
- First-run welcome screen with "Choose music folders"; skip leads to empty states with "Add folder".
- Library panel filter chips (Playlists, Albums, Artists, Songs, Folders).
- Views: Songs (virtualised `TrackTable`), Albums and Artists (card grids), Folders (directory tree), Album and Artist pages with artwork-derived gradient headers.
- `ScanProgress` indicator; scan report view; banners for unreachable folders and empty folders.
- Search view: debounced input, library results group.
- `AvailabilityIndicator` on rows.

### Tests
- Scanner fixtures: valid, corrupt, untagged, duplicate-metadata, nested, moved and deleted files; simulated unreachable folder.
- `track_key` normalisation cases; FTS query cases.

**Done when:** a user can pick folders on first run, watch the scan progress, browse every library view, search, and see file changes reflected without a restart.

---

## 4. Phase 3 – Playback & Queue

**Goal:** play local music with a full set of controls.

### Playback engine (`melody-audio`)
- Source readers: local file (through `LibraryFs`). HTTP, cache and Jam readers plug into the same interface later.
- Decoding with `symphonia`; Opus through a libopus-based decoder.
- Gain stage (volume, ReplayGain from tags), `rubato` resampling, ~500 ms ring buffer, `cpal` output.
- Controller task: `Load`, `Play`, `Pause`, `Seek`, `SetVolume`, `Preload`, `Stop`; emits state, position at 4 Hz, `track_ended`, errors.
- Gapless: preload and prime the next entry 10 s before the end; hand over samples without draining output.

### Queue (core)
- Persistent queue (`queue_entries`, `player_state`) with per-entry ids, duplicates allowed, 10,000-entry limit.
- `queue_play_list` in replace and add modes; play next; add; move; remove (with current-entry rules); clear.
- Shuffle as a permutation of upcoming entries, restored order when turned off; repeat off/all/one.
- Core-driven advance on `track_ended`; skip unplayable entries with notices; stop after 10 consecutive failures.
- Position saved every 5 s and on pause/exit; restored paused on startup.
- `TrackRef` resolution (SDS §6.2), including following moved files.
- Play history logging with the 50% / 4 minute rule.
- Queue mode field (`queue`, `radio`, `jam_host`) and snapshot/restore support, used in Phases 10 and 11.

### Platform
- `MediaControls` via `souvlaki` (SMTC, MPNowPlayingInfoCenter, MPRIS), routing OS commands to the controller.
- `PlaybackHost` desktop implementation.

### IPC
- Playback commands and `player:*` events; queue commands and `queue:changed`.

### UI
- Player bar: art/title/artist, Favorite placeholder, shuffle/previous/play-pause/next/repeat, `SeekBar` with times, lyrics and queue buttons, volume with mute, options menu (go to album/artist, remove from queue, clear queue; playlist items enabled in Phase 4). Hidden when the queue is empty.
- `usePlayerStore`, `useQueueStore` mirroring core events.
- `canPlay(track)` guard on every play action.
- "Play next" and "Add to queue" on every track row and card.
- Shuffle-all in every library scope, including Folders with subfolders.
- Current Queue View: history dimmed, now playing, up next, source indicators, drag-to-reorder with `dnd-kit`, remove, empty state, rollback on failed reorder.
- Detailed Track View: large artwork, metadata, source, full controls, actions, back; lyrics and similar panes as placeholders.
- Keyboard shortcuts for play/pause, next, previous, seek and volume.

### Tests
- Decode fixtures for every supported format; sample-exact gapless joins; seek accuracy.
- Queue operations: replace/add, shuffle restore, duplicates, current-entry removal, limits, persistence round trip.

**Done when:** local tracks play gaplessly from any list, the queue survives a restart, OS media keys work and controls respond within 200 ms.

---

## 5. Phase 4 – Playlists & Local Lyrics

**Goal:** organise music and read lyrics, all offline.

### Playlists (core)
- `playlists` and `playlist_entries` with `TrackRef`, denormalised snapshot, `origin`, `added_by`, fractional positions with renumbering.
- Create, rename, describe, reorder, delete; add, remove, move entries; 2,048-entry limit; confirm-and-keep on clearing.
- System playlists: Favorites (`favorite_toggle`) and 100 Most Played (read-only view over `play_history`).
- Unavailable entries kept, marked and skipped.
- Export and import: M3U8 (paths/URLs, `#EXTINF` fallback matching) and Melody JSON (full `TrackRef` resolution).
- Folder removal keeps playlist entries, marked unavailable.

### Local lyrics (core)
- Lookup order for local tracks: embedded synced (`SYLT` or LRC in the lyrics tag), sidecar `.lrc`, embedded `USLT`.
- Tolerant LRC parser (multiple timestamps per line, offsets, unsorted lines) with static fallback.
- `lyrics_cache` table usage.

### UI
- Sidebar playlist list with "+" create modal.
- Playlist view with gradient header, play/shuffle, editable name and description, drag-to-reorder, source badges (`SourceBadge`), suggested marker (used by autofill later).
- Add to playlist from rows, the player bar menu and the Detailed Track View; save queue as playlist.
- Favorite (`LikeButton`) in the player bar, Detailed Track View and rows.
- Import/export actions.
- `LyricsPane`: synced highlight and scroll driven by `player:position` with binary search, click-to-seek, static text, "Lyrics not available".

### Tests
- Ordering and renumbering; limits; M3U8 and JSON round trips; import with missing files; LRC parser cases.

**Done when:** playlists, Favorites and 100 Most Played work end to end, import/export round-trips, and lyrics follow playback.

---

## 6. Phase 5 – Settings & Offline Polish

**Goal:** a complete, robust offline player.

- Settings view with Library, Playback (queue behaviour, gapless, ReplayGain), Shortcuts and Reset sections. Account, Sources, Offline cache and Recommendations sections are added in their phases.
- Home view: recently played, recently added, Favorites and 100 Most Played shortcuts.
- Consistent loading, empty and error states per view; toast conventions; offline indicator in the sidebar footer.
- Keyboard reachability and accessible names for every control built so far; AA contrast check of the theme.
- Debounce repeated actions in the Detailed Track View.
- UI tests for stores and key components with mocked IPC.

**Done when:** the app is usable day to day with no network and no account.

---

## 7. Phase 6 – Backend & Accounts

**Goal:** sign-in, tiers and feature gates.

### Supabase (`supabase/`)
- Migrations for `tier`, `tier_rank`, `profiles`, `feature_gates`, `preset_sources`, `jam_sessions` (SDS §8.2).
- RLS and policies: profile ownership, `tier` change trigger, readable gates, tier-gated preset visibility.
- `auth.users` insert trigger creating profiles.
- Custom Access Token Hook adding the `tier` claim; asymmetric JWT signing keys enabled.
- Seed data for gates and preset sources.
- Generated TypeScript types committed to `app/src/ipc/database.types.ts`.
- pgTAP tests for tier immutability and preset visibility.
- Local development with `supabase start`; CI job for migrations and pgTAP.

### Client
- supabase-js with a storage adapter over `auth_session_get/set/clear`, keeping the session in the OS credential store.
- Email/password, magic link and Google sign-in with PKCE; `melody://auth/callback` via `deep-link`, forwarded by `single-instance`; `auth:deeplink` event.
- Access token handed to the core for backend calls.
- Session refresh; fallback to Unregistered on refresh failure with a sign-in prompt; offline startup behaviour.
- Gate loading into `gates_cache`; `useSessionStore`; `useAccess(feature)`; `GateSplash` on gated views (Explore, Radio, Jam).
- Sidebar profile with display name, avatar and tier; Sign in button when signed out.
- Account settings: edit display name and avatar, sign out (clears session, will stop any Jam), delete account.

**Done when:** a user can sign up and in by all three methods, gated views show the splash when signed out, and a tier or gate change made in the dashboard reaches the app within an hour.

---

## 8. Phase 7 – Catalog Sources & Offline Cache

**Goal:** stream from sources the user controls, and keep tracks offline.

### Sources (core)
- `CatalogAdapter` trait and source registry; `sources` and `source_tracks` mirroring into `tracks` and the FTS index.
- URL scheme validation (https, or http to private/loopback addresses); size and entry limits.
- Manifest adapter: schema validation, parts, relative/absolute URL resolution, conditional GET, auth (basic, bearer, custom headers), partial-invalid reporting.
- Subsonic adapter: full index via `getArtists`/`getAlbum` or paged `search3`, incremental refresh, token+salt or API-key auth, `stream`, `getLyricsBySongId`.
- Credentials in `SecretStore` under `melody/source/{id}`.
- Refresh on startup (staggered), on demand and every 6 hours; status tracking.

### Streaming
- HTTP range reader for the engine: read-ahead buffer, seek by byte offset, 3 retries with backoff, play-through-buffer on network loss.

### Manifest generator
- Folder, output directory and optional base URL; reads from the index; optional artwork extraction; parts above 20,000 tracks; `manifest:progress`.

### Offline cache
- `offline_cache` table, configurable location, `.part` files with atomic rename.
- Pin/unpin tracks, albums and playlists; background download 2 at a time, resumable.
- Opportunistic caching of fully streamed tracks; LRU eviction of unpinned items; notice when a pin cannot fit.
- Engine reads from the cache first; cached tracks play offline and after source revocation.

### UI
- Settings → Sources: add (manifest or Subsonic) with the rights notice, edit, remove, refresh, status badges.
- Source tracks in library views and search, with `SourceBadge`.
- Manifest generation dialog.
- Settings → Offline cache: location, size limit, clear; "Available offline" toggles and cache indicators.
- Catalog and preset entries shown disabled when signed out.

### Tests
- `wiremock` fakes of manifest hosts and Subsonic: pagination, auth failures, malformed data. HTTP reader ranges, stalls and errors. Manifest generate/parse round trip.

**Done when:** a manifest generated from one machine's folder, hosted by the user, plays on another machine; a Subsonic server browses and streams; pinned tracks play with the network off.

---

## 9. Phase 8 – Preset Sources, Explore & Remote Search

**Goal:** discover music across all sources.

- Jamendo and Internet Archive adapters: live search, popularity listings, stream URLs, 30-day result cache for display and matching.
- Preset source definitions from `preset_sources`, cached for offline display; Settings → Sources preset visibility toggles.
- Remote search: preset adapters and Subsonic `search3` in parallel with 3 s timeouts, streamed as `search:remote_results`. Search view grows the Catalog sources and Preset sources groups; no-results suggestions.
- Explore view: New in your sources, Popular on {preset} (6 h cache), Browse by genre, source filter chips, unreachable-source notice, offline state. The For you section is wired in Phase 9.
- Home: "From your sources" section.

**Done when:** a Registered user can search and play preset tracks, and Explore shows all sections with per-source filtering.

---

## 10. Phase 9 – Recommendations & Autofill

**Goal:** similar music and quick playlist building.

### Edge Function (`supabase/functions/similarity`)
- JWT validation and `recommendations` gate check; per-user rate limit (60/min, 429 with `Retry-After`).
- Request kinds: `track`, `artist`, `artist_top_tracks`, `tag_top`, `tag_lookup`.
- Last.fm and ListenBrainz clients with 2.5 s timeouts and partial results; score normalisation, max-merge with agreement bonus, de-duplication.
- Secrets `LASTFM_API_KEY`, `LISTENBRAINZ_TOKEN`; nothing stored.
- Deno tests with mocked providers, gate denial and rate limiting.

### Core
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
- LRCLIB lookup (`/api/get`, then `/api/search`) after local and source lyrics; cache including "not found" with 7-day recheck.
- Source lyrics from manifest `lyrics` URLs and OpenSubsonic.

### Radio
- Radio Browser client: DNS-based server discovery, random mirror, failover; search and browse by name, country, language and tag; codec and HLS filtering; click reporting.
- Engine radio reader: continuous Icecast/SHOUTcast streams, ICY metadata parsing, reconnect with 1/2/4/8 s backoff.
- Queue radio mode: suspend the queue, keep index and position, resume on return.
- `radio_favorites` with station snapshots.
- Radio view: favourites, search, browse; player bar shows station and current song; Stations group in Search.

**Done when:** online lyrics fill gaps, and stations play within 2 s, show now-playing metadata and recover from drops.

---

## 12. Phase 11 – Jam

**Goal:** a same-network shared queue played on the host.

### Backend
- `jam_create`, `jam_join`, `jam_end` security-definer RPCs with gate checks; `pg_cron` expiry job; pgTAP tests.

### Host (`melody-jam`)
- `axum` HTTPS/WSS server on private-network interfaces, ephemeral port, `rcgen` self-signed certificate and fingerprint.
- Guest authentication by Supabase JWT verified against JWKS, including the tier claim.
- Session state: entries with `addedBy`, transfer state, duplicates; host-authoritative ordering; idempotency by `clientId`.
- Control messages (SDS §6.13); broadcast within 1 s.
- Upload endpoint: per-entry tokens, 300 MB limit, streaming to `<temp>/melody-jam/{session}/`, format sniffing, progress events.
- Host library listing endpoint.
- Permissions: host reorders, removes, skips and kicks; guests remove their own entries. 20 participants, 50 pending uploads per guest.
- Queue `jam_host` mode: snapshot regular queue, play Jam queue (url, upload from temp, host library), 10 s wait for not-ready entries, restore on end.
- Lifecycle: host reconnecting with 60 s deadline, immediate end on quit, temp folder cleanup, session row closed; end on sign-out.

### Guest
- Join by code: RPC lookup, pinned-certificate WSS connection, automatic reconnect with backoff, "same Wi-Fi" failure message.
- Adding from own library (upload), own catalog sources (shareable URL or relayed upload), preset sources (URL) and the host's library.

### UI
- Jam view: start (code, `QrCode`, participants via `JamParticipantList`, Jam queue) and join (code entry); `useJamStore`.
- Entry attribution, transfer progress, unavailable marking, host controls, guest removal of own entries.
- Windows firewall prompt explanation; end and kick notifications.

### Tests
- In-process host with multiple guests over loopback: join, add (url, upload, host), reorder, guest drop mid-transfer, host timeout, cleanup.

**Done when:** a host and several guests on one network share a queue, all three add paths work, and ending the Jam restores the host's queue and deletes received files.

---

## 13. Phase 12 – Release Hardening

- Performance benchmarks and fixes: 100,000-file scan and no-change rescan, FTS latency, 1,000 × 2,048 playlist operations, control-to-audio latency, track start times.
- UI responsiveness during scans, refreshes and Jam transfers.
- Full keyboard and screen-reader pass; WCAG 2.1 AA contrast audit.
- Security review: capability allowlist, CSP, log redaction, input validation on every untrusted path.
- End-to-end tests with WebdriverIO and `tauri-driver` on Windows CI: first run, scan, play, queue edits, playlist creation, source add against a mock host, sign-in against a test Supabase project.
- Packaging: code-signed NSIS/MSI installers for Windows.
- `tauri-plugin-updater` with signed update manifests.
- Backend deployment pipeline: migrations via Supabase CLI, `supabase functions deploy similarity`, secrets set in Supabase.

**Done when:** signed builds install and update on Windows and every performance target is met.

---

## 14. Phase 13 – Re-skin Investigation

**Goal:** explore alternative skins for Melody before the Android port fixes the visual system across two form factors.

- Inventory the theme layer and list any component that still hard-codes colours, radii, spacing or typography; move those into tokens.
- Prototype several skins as alternative token sets, for example:
  - Variations on the current dark theme (accent colour, surface contrast, density).
  - A light theme.
  - A distinct visual identity that departs from the familiar streaming layout in colour, type and shape while keeping the same views.
- Evaluate each against the layout (sidebar, gradient headers, card grids, player bar), WCAG AA contrast, artwork-derived gradients and the phone layout in SRS §3.3.
- Decide whether skins are user-selectable in Settings or a single design is chosen.
- Record the chosen direction in the SDS (§4.1 visual language) and, if user-selectable, the settings and theme switching it needs.

**Done when:** a skin direction is chosen and documented, with prototypes to support it.

---

## 15. Phase 14 – Android Port (Outline)

- Android Tauri target building the existing UI and crates.
- Kotlin plugins implementing the platform traits: SAF `LibraryFs` and `FolderPicker` with persisted URI grants, Keystore `SecretStore`, `MediaSession` `MediaControls`, foreground-service `PlaybackHost`.
- cpal AAudio output; audio focus, becoming-noisy and media-button handling.
- Phone layout: bottom navigation, mini player, full-screen Detailed Track View.
- Jam hosting as a foreground service over Wi-Fi.
- Android packaging and distribution.
