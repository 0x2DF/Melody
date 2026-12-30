# Software Requirements Specification (SRS)

## 1. Introduction

### 1.1 Purpose
This document specifies the requirements for **Melody**, a local-first desktop music player. Its design is described in [SDS.md](SDS.md).

### 1.2 Product Summary
Melody plays the music you already own. On first launch it asks which folders to scan and builds a library from them. It plays every file **in place**: audio never leaves the device it lives on.

A signed-in user can extend the library with **catalog sources** they control. These are their own web-hosted catalogs (a Melody manifest or a Subsonic-compatible server) and admin-curated **preset public sources**. Signed-in users also get:
- **Explore** across all their sources.
- **Recommendations** of similar artists and tracks, based on ListenBrainz and Last.fm data.
- **Lyrics**.
- Internet **radio**.
- **Jam**: a shared queue that guests on the same Wi-Fi add to, played on the host's device.
- **Discoveries**: a personal list of songs to listen to again before adding them to the library, which the user's own AI assistant can add to.

The layout follows the familiar "streaming app" arrangement, dark by default and re-skinnable:
- A sidebar with navigation and a library panel.
- Content views with gradient headers.
- Card grids and track rows.
- A persistent player bar at the bottom of the window.

### 1.3 Scope
- **In scope:** a desktop application for Windows, designed so that an Android port later reuses the same UI and core.
- **Out of scope:**
  - Uploading, hosting or storing user audio on Melody infrastructure.
  - Billing and payments.
  - AI or LLM features inside the app. An outside assistant may edit Discoveries (Requirement 24).
  - Syncing playlists or queues across devices. Discoveries is the only list that syncs.
  - A web build.
  - Remote listen-along (Jam is same-network only).
  - Free-text prompt playlist generation.

### 1.4 Definitions
| Term | Meaning |
|---|---|
| Scan folder | A folder the user selected for the app to index. There may be several. |
| Library | All tracks indexed from scan folders. |
| Catalog source | A remote collection of tracks that the user configures, read from a Melody manifest URL or a Subsonic-compatible server the user controls or has access to. |
| Preset source | A public, legally streamable catalog (for example Jamendo or the Internet Archive). Administrators curate the list of preset sources. |
| Source | Any of: library, catalog source or preset source. |
| Playable track | A track Melody can play now from a local file, a reachable source, or the offline cache. |
| Suggestion-only track | A recommended track that matches no source. It is shown but cannot be played. |
| Queue | The ordered list of tracks for playback on this device. |
| Jam | A temporary shared queue hosted on one device, to which guests on the same local network add tracks. |
| Discovery | A song the user wants to listen to again before deciding whether to add it to the library. It is a description of a song, not a track: it has no audio and belongs to no source. |
| Assistant | An AI application, such as Claude, that the user has connected to their Melody account. |
| Tier | The user's access level: Unregistered, Registered or Premium. |

---

## 2. User Tiers

| Tier | How obtained | Description |
|---|---|---|
| **Unregistered** | No account / signed out | Local library, local playlists, queue, settings. |
| **Registered** | Sign up | All features. |
| **Premium** | Assigned by an administrator | Currently identical to Registered; reserved for features gated in future. |

- Tiers are **not tied to billing**. Administrators assign Registered and Premium manually.
- The minimum tier for each feature is configuration, not code. Moving a feature between tiers SHALL NOT require a new release.

### 2.1 Feature Access
| Feature | Unregistered | Registered | Premium |
|---|---|---|---|
| Scan folders, library browsing, local search | ✓ | ✓ | ✓ |
| Playback, queue, current queue view | ✓ | ✓ | ✓ |
| Playlists (local tracks) | ✓ | ✓ | ✓ |
| Favorites, 100 Most Played | ✓ | ✓ | ✓ |
| Embedded / sidecar lyrics | ✓ | ✓ | ✓ |
| Catalog sources, manifest generation, offline cache | — | ✓ | ✓ |
| Explore (catalog + preset sources) | — | ✓ | ✓ |
| Online lyrics | — | ✓ | ✓ |
| Recommendations, playlist autofill | — | ✓ | ✓ |
| Radio | — | ✓ | ✓ |
| Jam (host or join) | — | ✓ | ✓ |
| Discoveries | — | ✓ | ✓ |

When an Unregistered user opens a gated view, the system SHALL show a sign-in splash explaining what the feature offers.

---

## 3. Application Layout & Look and Feel

### 3.1 Visual Style
- The default skin, Evergreen, is a dark theme: near-black window, dark neutral content panels, a single green accent colour, rounded panels and a clean sans-serif typeface.
- The user can choose among Evergreen, Liner Notes, Phosphor, Tidepool, Blueprint, Aurora and Gilded Deco (Requirement 20). A skin changes colours, typeface, shapes, borders, textures and the app icon; layout and views are the same in all of them.
- Gradient view headers.
- Album art leads: card grids for albums, artists, playlists and stations; compact rows for tracks.

### 3.2 Window Layout
1. **Sidebar** (left, collapsible)
   - **Navigation:** Home, Search, Explore, Discoveries, Radio, Jam.
   - **Library panel:**
     - Filter chips: Playlists, Albums, Artists, Songs, Folders.
     - The user's playlists, with a "+" to create one.
   - **Footer:** profile (or a Sign in button), Settings.
2. **Main view**
   - A gradient header with the view title, back/forward buttons and the account controls.
   - The view's content.
3. **Player bar** (bottom; visible while the queue is non-empty or radio is playing)
   - **Left:** art, title and artist (opens the Detailed Track View), and a Favorite button.
   - **Centre:** shuffle, previous, play/pause, next, repeat, and a seek bar with elapsed and total time.
   - **Right:** lyrics, current queue, volume with mute, and an options menu.
4. **Overlays:** Detailed Track View, Current Queue View, and modals (sign in, add source, create playlist, autofill, Jam join).
5. **Mini player** (desktop; a window of its own, opened from the player bar): art, title and artist, a Favorite button, a seek bar, shuffle, previous, play/pause, next, repeat, volume with mute, the next track in the queue, and a button back to the main window (Requirement 22).

### 3.3 Future Android Layout
The same views adapt to a phone layout:
- A bottom navigation bar replaces the sidebar.
- A mini player sits above the navigation bar.
- The Detailed Track View becomes the full-screen player.

---

## 4. Functional Requirements

### Requirement 1 – First Run & Scan Folders
**User Story:** As a user, I want to choose which folders Melody scans, so that my library contains exactly the music I intend.

**Acceptance Criteria:**
1. WHEN the app starts for the first time THEN the system SHALL prompt the user to select at least one scan folder, on desktop and on Android.
2. The system SHALL NOT assume or pre-select any folder.
3. WHEN the user skips folder selection THEN the system SHALL keep the library empty and show a prompt to add a folder in every library view.
4. WHEN in Settings THEN the user SHALL be able to add, remove and rescan scan folders.
5. WHEN a scan folder is removed THEN its tracks SHALL be removed from the library. Playlist entries referring to them SHALL be kept and marked unavailable.

**Edge Cases:**
- IF a selected folder contains no supported audio files THEN the system SHALL say so and offer to choose another folder.
- IF a folder is nested inside another scan folder THEN the system SHALL index its files once.
- IF a folder becomes inaccessible (unplugged drive, revoked permission) THEN its tracks SHALL show as unavailable, not be deleted, and become available again once the folder is reachable.

---

### Requirement 2 – Local Library
**User Story:** As a user, I want my local music indexed and browsable, so that I can find and play it quickly.

**Acceptance Criteria:**
1. WHEN the app starts THEN the system SHALL rescan scan folders incrementally, processing only new, changed or removed files.
2. WHILE the desktop app runs THEN the system SHALL detect file changes in scan folders and update the library without a restart.
3. The system SHALL read tags and embedded artwork and present the library as Albums, Artists, Songs and Folders.
4. The Folders view SHALL mirror the directory structure under each scan folder.
5. WHEN browsing any library view THEN a shuffle action SHALL shuffle all tracks in that scope, including subfolders in the Folders view.
6. Scanning SHALL run in the background with visible progress, and the library SHALL be usable during a scan.
7. Audio files SHALL never be copied, moved, modified or uploaded by the scan.
8. Track lists SHALL have a Quality column giving each track's codec, with its bitrate for lossy audio (e.g. `FLAC`, `MP3 320`), shown where the window has room. A source track shows what its source reports, which MAY be the container alone or nothing.

**Edge Cases:**
- IF a file is corrupt or unsupported THEN the system SHALL skip it and list it in a scan report.
- IF a file is identified as HE-AAC THEN the system SHALL treat it as unsupported.
- IF two files have identical metadata THEN both SHALL be indexed as separate tracks.
- IF tags are missing THEN the system SHALL fall back to file and folder names ("Unknown Artist", "Unknown Album").
- IF artwork is missing THEN the system SHALL use folder artwork (e.g. `cover.jpg`) or a placeholder.
- IF a file is moved within scan folders THEN playlist entries SHALL follow it when its identity can be matched.

---

### Requirement 3 – Playback & Player Bar
**User Story:** As a listener, I want reliable playback controls, so that I can control what I hear.

**Acceptance Criteria:**
1. The system SHALL play the supported formats listed in §5.6.
2. Play/pause, next, previous, seek and volume SHALL respond within 200 ms.
3. Consecutive tracks SHALL play gaplessly when the format allows it.
4. The seek bar SHALL show elapsed and total time and allow seeking, including within streamed catalog tracks.
5. Repeat modes SHALL be: off, repeat queue, repeat track.
6. The system SHALL integrate with operating-system media controls (media keys, OS now-playing widgets).
7. Keyboard shortcuts SHALL cover play/pause, next, previous, seek and volume.
8. The player bar options menu SHALL offer:
   - Add to playlist
   - Open in File Explorer (Requirement 3, criterion 12)
   - Remove from queue
   - Go to album
   - Go to artist
   - Clear queue
   - Save queue as playlist
9. WHEN the queue is empty and no radio is playing THEN the player bar SHALL be hidden.
10. WHEN previous is used more than 3 seconds into a track THEN the track SHALL restart; otherwise the previous entry SHALL play.
11. Volume and mute SHALL persist across restarts.
12. WHEN a track has a file on the device (a local file that is present, or a playable offline copy of a source track) THEN its options menu in track lists, playlists, the queue and the player bar SHALL offer Open in File Explorer, which opens the folder holding that file with the file selected.

**Edge Cases:**
- IF a track cannot be played (missing file, unreachable source, decode error) THEN the system SHALL skip to the next track and show a notice.
- IF every remaining track is unplayable THEN playback SHALL stop with a notice.
- IF the network drops during a streamed track THEN playback SHALL continue from the buffer, then skip if the track cannot resume.

---

### Requirement 4 – Play Queue
**User Story:** As a listener, I want a play queue, so that I control what plays next.

**Acceptance Criteria:**
1. WHEN a track is selected in any list THEN, in the default *replace* behaviour, the queue SHALL be replaced by all tracks in that list, starting from the selected track.
2. WHEN queue behaviour is set to *add* THEN selecting a track SHALL append it instead.
3. "Play next" and "Add to queue" SHALL be available on every track.
4. Completed tracks SHALL remain in the queue.
5. Duplicate tracks SHALL be allowed; each entry SHALL be managed independently.
6. Shuffle SHALL reorder upcoming tracks. Turning shuffle off SHALL restore the original order.
7. The queue, the current position and the playback position SHALL persist across restarts.
8. The queue SHALL be local to the device.
9. The queue SHALL hold up to 10,000 entries. Beyond that the system SHALL refuse additions with a message.

**Edge Cases:**
- IF the currently playing entry is removed THEN playback SHALL continue with the next entry, or stop if none remain.
- IF the last entry is removed THEN the queue SHALL clear and the player bar SHALL hide.
- IF queued tracks become unavailable THEN they SHALL remain listed, marked unavailable, and be skipped.
- IF a list that replaces the queue holds more than 10,000 tracks THEN the queue SHALL take 10,000 of them, starting from the selected track.
- IF a shuffle action covers more than 10,000 tracks THEN the queue SHALL take a random 10,000 of them.

---

### Requirement 5 – Current Queue View
**User Story:** As a listener, I want to see and edit the queue, so that I can rearrange what plays.

**Acceptance Criteria:**
1. The view SHALL list played, current and upcoming entries with source indicators.
2. Selecting an entry SHALL play it immediately.
3. Drag-and-drop SHALL reorder entries.
4. Removing an entry SHALL remove only that instance.
5. Unavailable entries SHALL be visibly marked.
6. WHEN the queue is empty THEN the view SHALL show an empty state.
7. Each entry SHALL have an options menu offering Add to playlist and, per Requirement 3, Open in File Explorer.

**Edge Cases:**
- IF the current entry is moved THEN playback SHALL continue uninterrupted.
- IF a reorder fails THEN the previous order SHALL be restored with a notice.

---

### Requirement 6 – Detailed Track View
**User Story:** As a listener, I want an expanded now-playing view, so that I can see artwork, lyrics and related music.

**Acceptance Criteria:**
1. The view SHALL show large artwork, title, artist, album, source and the full playback controls.
2. The view SHALL offer: Favorite, Add to playlist, Go to album, Go to artist, Open queue.
3. The view SHALL show lyrics when available (Requirement 14).
4. For Registered users the view SHALL show similar tracks and artists (Requirement 13).
5. Back SHALL return to the previous view.

**Edge Cases:**
- IF metadata is incomplete THEN the view SHALL show what is available without breaking the layout.
- IF actions are triggered repeatedly in quick succession THEN each action SHALL execute once. Stepping controls (next, previous, seek, volume and repeat mode) act on every press.

---

### Requirement 7 – Playlists
**User Story:** As a user, I want playlists, so that I can organise music from all my sources.

**Acceptance Criteria:**
1. Users SHALL be able to create, rename, describe, reorder and delete playlists, and add and remove tracks.
2. A playlist MAY mix library, catalog source and preset source tracks.
3. Each entry SHALL show its source, and entries added by autofill SHALL be marked as suggested.
4. Default playlists SHALL be:
   - **Favorites:** tracks marked with the heart button.
   - **100 Most Played:** maintained automatically from local play history; read-only; each track shows how many times it was played.
5. Selecting a playlist track SHALL queue the playlist per Requirement 4.
6. Playlists SHALL be stored locally on the device only, with no remote storage and no cross-device synchronisation.
7. Playlists SHALL be exportable and importable as M3U8 and as Melody JSON.
8. A playlist SHALL hold at most 2,048 entries. A user SHALL be able to have at least 1,000 playlists.
9. WHEN tracks are being added THEN the playlists that already hold any of them SHALL be marked. WHEN one of those is chosen THEN the system SHALL ask whether to add them anyway, skip those already there, or cancel. The same track means the same file or source item, or the same artist and title with about the same length.

**Edge Cases:**
- IF an addition would exceed 2,048 entries THEN it SHALL be refused with a message.
- IF the user removes all entries THEN the system SHALL confirm and keep the empty playlist.
- IF an entry's track is unavailable THEN it SHALL remain listed, be marked, and be skipped during playback.
- IF the user is Unregistered (signed out) THEN catalog and preset entries SHALL be shown disabled.
- IF an imported playlist references files that cannot be found THEN those entries SHALL be imported as unavailable.

---

### Requirement 8 – Playlist Autofill
**User Story:** As a Registered user, I want to fill a playlist with fitting tracks, so that I can build playlists quickly.

**Acceptance Criteria:**
1. Autofill SHALL be offered in two modes:
   - **By contents:** based on the tracks already in the playlist.
   - **By title:** based on the playlist name, interpreted as genre or style tags.
2. Free-text prompts SHALL NOT be supported.
3. The user SHALL choose the number of tracks to add (up to the playlist limit) and the sources to draw from: library only, catalog/preset only, or all.
4. Autofill SHALL add only playable tracks. Suggestion-only matches SHALL be listed separately for information.
5. Added entries SHALL be marked as suggested.
6. Results SHALL be presented within 3 seconds (p95), and the user SHALL confirm before they are added.

**Edge Cases:**
- IF the title cannot be matched to any known tag THEN the system SHALL say so and offer autofill by contents instead.
- IF the similarity services are unreachable THEN autofill SHALL fail with a retry option; the playlist SHALL be unchanged.
- IF fewer playable tracks are found than requested THEN the system SHALL add those found and report the shortfall.

---

### Requirement 9 – Catalog Sources
**User Story:** As a Registered user, I want to add music collections I host myself, so that I can play them without Melody hosting anything.

**Acceptance Criteria:**
1. A user SHALL be able to add a catalog source of type:
   - **Melody manifest:** the URL of a manifest file (§SDS 9).
   - **Subsonic:** a server URL with credentials, for OpenSubsonic-compatible servers.
2. The system SHALL index each source's track list locally and show its tracks alongside the library, marked with their source.
3. Credentials SHALL be stored in the operating-system credential store and never sent anywhere except the source itself.
4. Sources SHALL be refreshed on startup and on demand; the system SHALL show each source's status (online, unreachable, auth failed, invalid).
5. Catalog tracks SHALL stream directly from the source to the device.
6. The user is responsible for the content and rights of sources they add. The system SHALL state this when a source is added.
7. An album held both in the library and in a source SHALL be listed once, with each copy marked by its source.
8. WHILE the user is signed out, library views, search and shuffle-all SHALL show local tracks only.

**Edge Cases:**
- IF a source is unreachable THEN its tracks SHALL remain listed, marked unavailable, unless cached offline.
- IF a manifest is invalid or partially invalid THEN valid entries SHALL be indexed and the errors reported.
- IF an entry's URL uses a scheme other than `https` (or `http` to a private-network address) THEN the entry SHALL be rejected.
- IF a source on a public address refers to a private-network address THEN the system SHALL NOT request it.

---

### Requirement 10 – Manifest Generation
**User Story:** As a Registered user, I want Melody to produce a manifest for one of my folders, so that I can host that folder myself and use it as a catalog source on other devices.

**Acceptance Criteria:**
1. The user SHALL be able to select a scan folder (or a subfolder) and an output location.
2. The system SHALL write a Melody manifest whose track URLs are relative paths to the files, plus optional extracted artwork.
3. The system SHALL NOT copy, move, transmit or upload any file. Publishing the folder and the manifest is the user's action.
4. The user SHALL be able to supply a base URL to write absolute URLs instead of relative ones.

---

### Requirement 11 – Offline Cache
**User Story:** As a Registered user, I want catalog tracks available offline, so that I can listen without a connection.

**Acceptance Criteria:**
1. The user SHALL be able to mark tracks, albums and playlists from catalog or preset sources as available offline.
2. Cached files SHALL be stored only on the user's device, in a location configurable in Settings.
3. The cache SHALL respect a configurable size limit, evicting least-recently-played unpinned items first.
4. Offline-marked items SHALL be pinned and never evicted automatically.
5. Cached tracks SHALL play without network access.
6. The size limit SHALL default to 5 GB, with choices of 1, 5, 10, 25 and 50 GB and no limit.
7. A track that streams in full SHALL be kept in the cache by default; the user can turn this off.
8. WHEN the user changes the cache location THEN the system SHALL move the cached files there.

**Edge Cases:**
- IF the size limit prevents caching a pinned item THEN the system SHALL notify the user and leave it uncached.
- IF a source revokes access THEN cached copies SHALL remain playable until the user removes them.

---

### Requirement 12 – Search
**User Story:** As a user, I want one search box, so that I can find music wherever it lives.

**Acceptance Criteria:**
1. Search SHALL return results grouped as:
   - Library
   - Catalog sources
   - Preset sources
   - Radio stations
   
   Unregistered users see Library results only.
2. Search SHALL match title, artist, album and genre, and tolerate partial words and accents.
3. Library results SHALL appear within 200 ms for libraries up to 100,000 tracks.
4. Remote results SHALL appear as they arrive, within 3 seconds (p95), without blocking library results.
5. WHEN no results are found THEN the system SHALL suggest broadening the query or the selected sources.

---

### Requirement 13 – Recommendations
**User Story:** As a Registered user, I want similar artists and tracks to the music I'm playing, so that I can discover more.

**Acceptance Criteria:**
1. Recommendations SHALL be based on similarity data from ListenBrainz and Last.fm.
2. Recommendations SHALL be available:
   - For the current track, in the Detailed Track View.
   - For any artist or album page.
   - As "Because you played…" sections on Home, based on recent local play history.
3. Each recommended track SHALL be matched against the library, catalog sources and preset sources:
   - **Matched:** playable, showing the source it will play from.
   - **Unmatched:** shown as suggestion-only, not playable, with a link to its public page.
4. Recommended artists SHALL indicate whether any of their tracks are available in the user's sources.
5. Recommendations SHALL be cached locally and appear within 3 seconds (p95) when not cached.
6. Recommendations SHALL be switchable off in Settings.

**Edge Cases:**
- IF a track has no similarity data THEN the system SHALL fall back to similar artists of the track's artist, and then to the artist's top tracks.
- IF the services are unreachable THEN the system SHALL show cached results or an unavailable notice.

---

### Requirement 14 – Lyrics
**User Story:** As a listener, I want to read lyrics in time with the music.

**Acceptance Criteria:**
1. Lyrics SHALL be sought in this order:
   1. Synced lyrics embedded in the file.
   2. A sidecar `.lrc` file.
   3. Unsynced lyrics embedded in the file.
   4. Lyrics referenced by a catalog source.
   5. The online lyrics service (Registered).
2. Synced lyrics SHALL highlight and scroll with playback, and clicking a line SHALL seek to it.
3. Unsynced lyrics SHALL be shown as static text.
4. Online lyrics SHALL be cached locally.

**Edge Cases:**
- IF no lyrics are found THEN the system SHALL show "Lyrics not available".
- IF synced timestamps are malformed THEN the system SHALL fall back to static display.

---

### Requirement 15 – Explore
**User Story:** As a Registered user, I want to discover music in my catalog and preset sources.

**Acceptance Criteria:**
1. Explore SHALL combine the user's catalog sources and the enabled preset sources.
2. Explore SHALL show:
   - Recently added tracks from catalog sources.
   - Popular tracks as reported by preset sources.
   - Browsing by genre/tag.
   - Recommendations based on recent listening.
3. Explore SHALL allow filtering by source.
4. Administrators SHALL be able to add, disable and order preset sources without an app release.

**Edge Cases:**
- IF a source is unreachable THEN Explore SHALL show the remaining sources and a notice.
- IF the device is offline THEN Explore SHALL show cached sections or an offline state.

---

### Requirement 16 – Radio
**User Story:** As a Registered user, I want to listen to internet radio stations.

**Acceptance Criteria:**
1. The user SHALL be able to browse and search stations by name, country, language and genre, using a public station directory.
2. Stations SHALL be favouritable; favourites are stored locally.
3. Playing a station SHALL pause the queue. The queue SHALL resume where it left off when the user returns to it.
4. The player bar SHALL show the station name and, when the stream provides it, the current song.
5. Switching stations SHALL start playback within 2 seconds on a typical connection.

**Edge Cases:**
- IF a station is unreachable THEN the system SHALL notify the user.
- IF a stream drops THEN the system SHALL try to reconnect automatically before giving up.
- IF a station uses a format the player does not support, including HE-AAC, THEN it SHALL be hidden or marked unsupported.

---

### Requirement 17 – Jam
**User Story:** As a Registered user, I want friends in the same room to add songs to what my device is playing.

**Acceptance Criteria:**
1. A Registered user SHALL be able to start a Jam, which shows a join code and a QR code.
2. Registered users on the **same local network** SHALL be able to join with the code. Starting and joining SHALL require an internet connection to register the session. Audio and queue traffic SHALL stay on the local network.
3. Audio SHALL play only on the host's device.
4. While a Jam runs, the host's player SHALL play the Jam queue. The host's previous queue SHALL be restored when the Jam ends.
5. Guests SHALL be able to add tracks from:
   - **Their own library:** the file is sent directly over the local network to the host.
   - **Their catalog sources:** the link is shared when the source is public; otherwise the guest's device fetches the audio and sends it to the host.
   - **Preset sources:** the link is shared.
   - **The host's library:** the host shares a browsable listing of its library for the session.
6. Files received from guests SHALL be kept only in a temporary location on the host and deleted when the Jam ends.
7. The host SHALL be able to reorder, remove and skip any entry, and to remove participants. Guests SHALL be able to remove entries they added.
8. Duplicate entries SHALL be allowed and managed individually.
9. Each entry SHALL show who added it.
10. All participants SHALL see queue changes within 1 second.
11. Participants SHALL be notified when the Jam ends.

**Edge Cases:**
- IF a guest is not on the host's network THEN joining SHALL fail with a "join from the same Wi-Fi network" message.
- IF a guest leaves before their file finished transferring THEN that entry SHALL be marked unavailable and skipped.
- IF the host's connection drops THEN guests SHALL be told the host is reconnecting. The Jam SHALL end if the host has not returned within 60 seconds.
- IF the host quits the app THEN the Jam SHALL end immediately.
- IF the host app stops unexpectedly THEN the next start SHALL restore the host's previous queue and delete received files.
- IF a guest's file is larger than the transfer limit or in an unsupported format THEN the addition SHALL be refused with a message.
- IF an Unregistered user tries to join THEN they SHALL be asked to sign in.

---

### Requirement 18 – Accounts & Authentication
**User Story:** As a user, I want an account, so that I can use the online features.

**Acceptance Criteria:**
1. Users SHALL be able to sign up and sign in with email and password, an email magic link, or Google.
2. Signing in SHALL return to the app through a secure redirect into the desktop app.
3. The session SHALL be stored in the operating-system credential store and refresh automatically.
4. When signed in, the sidebar SHALL show the profile (display name, avatar) and tier.
5. Users SHALL be able to edit their display name and avatar, and to delete their account.
6. Signing out SHALL clear the session, stop any Jam and remove the device's copy of Discoveries. Local library, playlists and settings SHALL be kept.
7. All local features SHALL work without an account and without network access.

**Edge Cases:**
- IF sign-in fails THEN the system SHALL show the reason.
- IF the backend rejects a session refresh THEN the app SHALL fall back to Unregistered features and prompt the user to sign in.
- IF the backend cannot be reached THEN a signed-in user SHALL keep local features and cached tracks for 30 days after the last successful refresh, and see online features as unavailable.

---

### Requirement 19 – Tier Administration
**User Story:** As an administrator, I want to assign tiers and decide which tier each feature needs.

**Acceptance Criteria:**
1. Administrators SHALL be able to set a user's tier to Registered or Premium.
2. Administrators SHALL be able to set the minimum tier for each gated feature.
3. Users SHALL NOT be able to change their own tier.
4. A tier change SHALL take effect within one hour, or immediately after the user signs in again.

---

### Requirement 20 – Settings
**User Story:** As a user, I want to configure Melody.

**Acceptance Criteria:**
1. Settings SHALL be grouped into tabs, one category shown at a time: Appearance; Library (Library, Data); Playback (Playback, Shortcuts); Sources (Sources, Offline cache); Account (Account, Reset). Settings SHALL include:
   - **Appearance:** the skin, the title bar and the window's transparency, each applied as soon as it is chosen; and whether track lists have the Quality column (on by default).
   - **Library:** scan folders, rescan, scan report.
   - **Playback:** queue behaviour (replace or add), gapless, volume normalisation (ReplayGain).
   - **Sources:** catalog sources and preset source visibility. Registered only.
   - **Offline cache:** location, size limit, keep what is played, clear. Registered only.
   - **Recommendations:** on/off. Registered only.
   - **Data:** where the data is kept, and why when it is not beside the app.
   - **Account:** profile, connected assistants, sign out, delete account.
   - **Shortcuts:** keyboard shortcuts.
   - **Reset:** restore all settings to defaults.
2. Settings SHALL be saved immediately and survive crashes. An interrupted change SHALL leave the last saved value.
3. Resetting to defaults SHALL require confirmation and SHALL NOT delete playlists or scan folders.
4. The running window's title bar, taskbar button and task switcher entry SHALL show the app icon under Evergreen and the skin's own icon under every other skin. The installed executable and its shortcuts keep the app icon. Settings SHALL show each skin with its own icon.
5. Every skin SHALL meet WCAG 2.1 AA contrast.
6. The window SHALL have a title bar the user chooses among Slim, Glass, Bold and System. Slim, Glass and Bold are drawn by Melody, with minimize, full screen and exit buttons, and move the window when dragged. System is the operating system's own.
7. The window SHALL be see-through to the degree the user chooses on a slider with four stops: Off, Blurred, Glass and Clear. All but Off make the window's own colours partly transparent; Blurred also blurs what is behind the window. Text and controls stay readable at every level.

---

### Requirement 21 – Data Location
**User Story:** As a user, I want Melody's data kept where I install it, so that I choose which drive holds it.

**Acceptance Criteria:**
1. The system SHALL keep the library database, logs, artwork, avatars and the default offline cache in the `data` folder inside the install folder. Choosing the install folder chooses where the data is.
2. WHEN data exists in the per-user app data folder or in an earlier install folder THEN the system SHALL move it to the current install folder without losing playlists, favorites, settings or history, and keep what it moved from as a backup.
3. Credentials and tokens SHALL stay in the operating-system credential store.

**Edge Cases:**
- IF the install folder needs administrator rights to write to (such as under Program Files) THEN the system SHALL keep the data where it is, or in the per-user app data folder on a new install, and say so in Settings.
- IF moving the data fails THEN the system SHALL keep using it where it was, say so, and try again at the next start.
- IF data that existed cannot be found, such as on a missing drive, THEN the system SHALL explain this and not start. It SHALL NOT start with an empty library.
- Uninstalling or updating the app SHALL leave the data folder in place.

---

### Requirement 22 – Mini Player
**User Story:** As a user, I want a small window with the basic controls and what is playing, so that I can control music while working in other windows.

**Acceptance Criteria:**
1. The player bar SHALL have a Mini player button that opens a small window and minimizes the main window.
2. The mini player SHALL show the current track's art, title and artist, a Favorite button, a seek bar with elapsed and total time, shuffle, previous, play/pause, next, repeat, volume with mute, and the title and artist of the next track in the queue (or that none follows).
3. The mini player SHALL stay above other windows, have no frame, move when dragged by its background or text, and not be resizable. It SHALL take the chosen skin and transparency.
4. The mini player SHALL stay in step with the main window: a change made in either appears in both.
5. WHEN the user presses Back to Melody, or closes the mini player another way, THEN the system SHALL close it and bring the main window back.
6. WHEN the mini player is opened again THEN it SHALL be where it was left, or in the middle of the screen when that place is no longer on a screen.
7. WHEN the main window is closed THEN the mini player SHALL close with it.

**Edge Cases:**
- WHEN nothing is playing THEN the mini player SHALL show only "Nothing playing" and the button back to the main window.

---

### Requirement 23 – Spectrogram
**User Story:** As a user, I want to see a track's spectrogram, so that I can judge the quality of its audio.

**Acceptance Criteria:**
1. WHEN a track has a file on the device (as in Requirement 3, criterion 12) THEN its options menu in track lists, playlists, the queue and the player bar SHALL offer View spectrogram.
2. The spectrogram SHALL show the whole file as time against frequency, up to half its sample rate, with level as colour, and scales for all three. It SHALL state the codec and bitrate, sample rate, channel count and analysis window.
3. It SHALL be coloured from the skin, with a **Style** toggle, on by default, which when off shows the colours usual to spectrum analysers, whatever the skin. The choice SHALL be kept until Melody closes.
4. All channels SHALL be shown in one picture, surround downmixed to stereo.
5. Analysis SHALL run in the background with visible progress, and SHALL stop when the dialog is closed.
6. The file SHALL only be read.

**Edge Cases:**
- IF the file cannot be decoded THEN the dialog SHALL say why.

---

### Requirement 24 – Discoveries
**User Story:** As a Registered user, I want a list of songs to listen to again, which I can add to by talking to an AI assistant, so that I can decide which ones to add to my library.

**Acceptance Criteria:**
1. Discoveries SHALL belong to the user's account. Only that user, and assistants they have connected, SHALL be able to read or change them. Every device the user signs in on SHALL show the same list.
2. Discoveries SHALL be kept apart from the library. They SHALL NOT appear in library views, Search, Explore, playlists, the queue, play history, 100 Most Played or recommendations, and SHALL NOT be matched to library tracks.
3. A discovery SHALL hold a title, artist, album, genre, reference link, note, chosen video, status and favorite mark. Its status is one of:
   - **To listen:** the status of a new discovery.
   - **Added:** the user has added the song to their library themselves.
   - **Dismissed:** the user does not want it.
4. The view SHALL show the To listen discoveries by default, and allow searching, sorting, and filtering by status, genre and favorite.
5. Users SHALL be able to add, edit and delete discoveries, and change their status and favorite mark.
6. The user SHALL be able to preview a discovery in a visible YouTube player inside the view, move to the next or previous one in the list as filtered, and shuffle. A preview that ends SHALL be followed by the next.
7. WHEN a preview starts THEN Melody's playback SHALL pause. WHEN Melody's playback starts, the user leaves the view or the window is minimized THEN the preview SHALL stop.
8. WHEN a discovery has no video THEN the system SHALL look one up. The user SHALL be able to choose another result or paste a YouTube link.
9. Users SHALL be able to connect an assistant to their account, and to see and disconnect the connected ones. Connecting SHALL require the user to sign in and approve it.
10. A connected assistant SHALL be able to search, add and edit discoveries, including their status and favorite mark. It SHALL NOT be able to delete them, or to read or change anything else in the account.
11. WHEN a song is added that has the same artist and title as an existing discovery, whatever its status, THEN no second one SHALL be created, and whoever is adding it SHALL be told of the one that exists.
12. A discovery added by an assistant SHALL be marked as such, and SHALL appear in a running app within 5 minutes, or at once when the user refreshes the view.
13. Users SHALL be able to import the song list of the Explore Music app, with its favorites, dislikes (as Dismissed) and videos, and to export their discoveries to a file that can be imported again.
14. A user SHALL be able to have at most 5,000 discoveries.

**Edge Cases:**
- IF a discovery lacks a title or an artist THEN it SHALL be kept and marked as needing details. It is left out of the check for duplicates.
- IF the device is offline THEN the list SHALL be shown and stay editable, changes SHALL be sent when the connection returns, and previews SHALL be unavailable.
- IF the same discovery was changed in two places THEN the change that reaches the backend last SHALL win, field by field.
- IF the user signs out with changes not yet sent THEN the system SHALL warn that they will be lost.
- IF another user signs in on the device THEN they SHALL NOT see the previous user's discoveries.
- IF a video cannot be played in the app THEN the system SHALL offer other results and opening it in the browser.
- IF a video cannot be looked up THEN the system SHALL say so and offer pasting a link or searching in the browser.
- WHEN the account is deleted THEN its discoveries SHALL be deleted with it.

---

## 5. Non-Functional Requirements

### 5.1 Performance
1. Playback controls SHALL respond within 200 ms, online or offline.
2. A local track SHALL start within 500 ms. A catalog track SHALL start within 3 s (p95) on a typical connection.
3. Local playlist operations SHALL complete within 100 ms with 1,000 playlists.
4. Library search SHALL return within 200 ms for 100,000 tracks.
5. The initial scan SHALL process at least 200 files per second on an SSD. A rescan with no changes SHALL finish within 10 s for 100,000 files.
6. The UI SHALL stay responsive during scans, source refreshes and Jam transfers.

### 5.2 Scale
- Libraries up to 100,000 tracks.
- 1,000 playlists of up to 2,048 entries each.
- Queues up to 10,000 entries.
- Jams with up to 20 participants.
- Up to 5,000 discoveries per user.

### 5.3 Offline Operation
Library, playlists, queue, settings and cached tracks SHALL work fully without network access.

### 5.4 Privacy
1. Audio files SHALL never be uploaded to or stored on Melody infrastructure.
2. The library index, playlists, queue, play history and settings SHALL stay on the device.
3. Track metadata SHALL leave the device only while a feature that needs it is in use. The cases are listed in SDS §12.2. Melody's servers SHALL NOT store it, except for discoveries, which are text kept in the user's account.
4. Jam traffic between participants SHALL stay on the local network.

### 5.5 Security
1. Source credentials and session tokens SHALL be kept in the operating-system credential store.
2. All traffic to Melody's backend and to third-party services SHALL use TLS.
3. Content from manifests, sources, Jam peers and assistants SHALL be treated as untrusted and validated.
4. Tier-gated features that depend on Melody's backend SHALL be enforced server-side.

### 5.6 Compatibility
1. The app SHALL run on Windows 10+.
2. The app SHALL play MP3, FLAC, AAC-LC (including M4A and MP4), ALAC, Ogg Vorbis, Opus, WAV, AIFF, Monkey's Audio (APE), Windows Media Audio (WMA), and Dolby Digital and Dolby Digital Plus in MP4. Surround audio plays in stereo; Dolby Atmos objects are not rendered. A file SHALL be recognised by its content where its name is misleading, such as MP3 audio inside a WAVE header or MP4 audio named `.mp3`. HE-AAC is not supported. Detection of HE-AAC is best effort: a file or stream that does not declare it may be treated as AAC-LC.
3. The architecture SHALL allow an Android port that reuses the UI and core logic. Android playback SHALL continue in the background with system media controls.

### 5.7 Usability & Accessibility
1. Every action SHALL be reachable by keyboard, and interactive elements SHALL have accessible names.
2. Text and controls SHALL meet WCAG 2.1 AA contrast.
3. Long operations SHALL show progress, and failures SHALL explain how to recover.
