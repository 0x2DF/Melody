<p align="center">
  <img src="docs/banner.webp" alt="Melody: a local-first desktop music player, shown with the icons of its seven skins" width="100%">
</p>

<p align="center">
  <a href="https://github.com/0x2DF/Melody/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/0x2DF/Melody/ci.yml?branch=master&style=for-the-badge&label=CI"></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-b7410e?style=for-the-badge&logo=rust&logoColor=white">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24c8db?style=for-the-badge&logo=tauri&logoColor=white">
  <img alt="React 19" src="https://img.shields.io/badge/React-19-149eca?style=for-the-badge&logo=react&logoColor=white">
  <img alt="SQLite" src="https://img.shields.io/badge/SQLite-local--first-003b57?style=for-the-badge&logo=sqlite&logoColor=white">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-desktop-0078d4?style=for-the-badge">
</p>

<p align="center">
  <b>A desktop music player for the files you already own.</b><br>
  Point it at your folders and browse, search and play them, with no account and no network.<br>
  Sign in to add your own streaming sources, keep tracks offline and explore free music.
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#skins">Skins</a> ·
  <a href="#development-windows">Development</a> ·
  <a href="#backend">Backend</a> ·
  <a href="#under-the-hood">Under the hood</a>
</p>

<p align="center">
  <img src="docs/screens/playlist.webp" alt="A playlist: the sidebar with the library, the tracks with their artwork, and the player bar" width="100%">
</p>

## A look around

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/home.webp" alt="Home with Favorites, 100 Most Played, recent plays and recent albums"><br><sub><b>Home.</b> Favorites, most played, and what is new.</sub></td>
    <td width="50%" valign="top"><img src="docs/screens/albums-queue.webp" alt="A grid of albums with the queue open beside it"><br><sub><b>Albums and queue.</b> Drag to reorder what plays next.</sub></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/now-playing.webp" alt="The track view with controls and synced lyrics, the current line highlighted"><br><sub><b>Now playing.</b> Synced lyrics follow along; click a line to jump there.</sub></td>
    <td width="50%" valign="top"><img src="docs/screens/settings-skins.webp" alt="Settings, Appearance: a grid of skins, each with its icon"><br><sub><b>Appearance.</b> Pick a skin and it applies at once.</sub></td>
  </tr>
</table>

## Features

| Feature | What it does |
| --- | --- |
| **Library** | Scans your folders and follows changes; browse by song, album, artist or folder. Your files are never modified |
| **Formats** | MP3, FLAC, AAC-LC, ALAC, Ogg Vorbis, Opus, WAV, AIFF, APE, WMA, and Dolby Digital (Plus) in MP4 |
| **Playback** | Gapless, ReplayGain, shuffle and repeat, a queue that survives a restart, and the Windows media keys |
| **Search** | As you type, ignoring accents, across your library and sources |
| **Playlists** | With Favorites and 100 Most Played; import and export as M3U8 or JSON |
| **Lyrics** | Embedded or `.lrc` files, synced where the timing is there |
| **Sources** | Stream from a Subsonic server or a JSON manifest you host. Needs an account |
| **Offline** | Keep tracks, albums and playlists on this computer. Needs an account |
| **Explore** | Jamendo and the Internet Archive alongside your own sources. Needs an account |
| **Discoveries** | A list of songs to listen to again, kept apart from your library and previewed on YouTube. Needs an account |
| **Skins** | Seven looks, each with its own app icon |

Radio, Jam (a shared queue over Wi-Fi) and recommendations are planned and not built yet. The
[plan](docs/PLAN.md) shows what is done and what is still to be checked.

## Skins

A skin changes colours, type, shapes, textures and the icon on the window and taskbar. Choose one
under **Settings → Appearance**. Evergreen is the default; the screenshots above use Tidepool.

<table>
  <tr>
    <td width="25%"><img src="docs/screens/skin-evergreen.webp" alt="Evergreen skin"><br><img src="app/src/assets/skins/evergreen.svg" alt="" width="20"> <sub><b>Evergreen</b></sub></td>
    <td width="25%"><img src="docs/screens/skin-liner.webp" alt="Liner Notes skin"><br><img src="app/src/assets/skins/liner.svg" alt="" width="20"> <sub><b>Liner Notes</b></sub></td>
    <td width="25%"><img src="docs/screens/skin-phosphor.webp" alt="Phosphor skin"><br><img src="app/src/assets/skins/phosphor.svg" alt="" width="20"> <sub><b>Phosphor</b></sub></td>
    <td width="25%"><img src="docs/screens/skin-tidepool.webp" alt="Tidepool skin"><br><img src="app/src/assets/skins/tidepool.svg" alt="" width="20"> <sub><b>Tidepool</b></sub></td>
  </tr>
  <tr>
    <td width="25%"><img src="docs/screens/skin-blueprint.webp" alt="Blueprint skin"><br><img src="app/src/assets/skins/blueprint.svg" alt="" width="20"> <sub><b>Blueprint</b></sub></td>
    <td width="25%"><img src="docs/screens/skin-aurora.webp" alt="Aurora skin"><br><img src="app/src/assets/skins/aurora.svg" alt="" width="20"> <sub><b>Aurora</b></sub></td>
    <td width="25%"><img src="docs/screens/skin-deco.webp" alt="Gilded Deco skin"><br><img src="app/src/assets/skins/deco.svg" alt="" width="20"> <sub><b>Gilded Deco</b></sub></td>
  </tr>
</table>

## Keyboard

| Keys | Action |
| --- | --- |
| Space | Play or pause |
| Ctrl + Right / Left | Next / previous |
| Shift + Right / Left | Seek 10 s forward / back |
| Ctrl + Up / Down | Volume up / down |

## Development (Windows)

Needs Node 24 or later, pnpm, Rust (stable, MSVC), the Visual Studio C++ build tools, CMake (on `PATH`; it builds the bundled Opus library) and WebView2.

If `cmake` is not found, install it (`winget install Kitware.CMake`) or add the copy that comes with the Visual Studio build tools to `PATH`.

```
pnpm install
pnpm dev
```

`cargo test` writes the UI's IPC types to `app/src/ipc/generated`; commit them with the Rust change.

Checks run by CI: `pnpm format:check`, `pnpm lint`, `pnpm test`, `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and
`pnpm tauri build --no-bundle`.

### Building the installers

```powershell
pnpm build
```

This makes a release build and bundles it into two installers:

| Installer | File | Installs to, by default |
| --- | --- | --- |
| NSIS | `target\release\bundle\nsis\Melody_<version>_x64-setup.exe` | `%LOCALAPPDATA%\Melody` |
| MSI | `target\release\bundle\msi\Melody_<version>_x64_en-US.msi` | Program Files |

Melody keeps its library in `data` beside the app, or in your per-user app data folder when it is
installed under Program Files. To build one installer only, add `--bundles nsis` or `--bundles msi`.
To offer sign-in, set the variables under [Backend](#backend) before building.

### Build folder size

`target` holds everything Cargo compiles, and it grows as you work: Cargo keeps the outputs of
earlier dependencies, settings and toolchains. To see its size:

```powershell
"{0:N2} GB" -f ((Get-ChildItem target -Recurse -Force -File | Measure-Object Length -Sum).Sum/1GB)
```

Clean it when the space is worth a full rebuild. Stop the app first. This removes the development
and test outputs, and keeps the release build:

```powershell
cargo clean --profile dev
```

`cargo clean` removes all of `target`. That includes `target\release\data`, where a release build run
from there keeps its library, so move that folder out first if you want it.

## Backend

Accounts need a Supabase project. Without one the app works offline and offers no sign-in: it reads
`MELODY_SUPABASE_URL` and `MELODY_SUPABASE_KEY` (the publishable key) when it is built.

### Local stack

Needs Docker Desktop running. The Supabase CLI and Deno come with `pnpm install`.

```
pnpm db:start
```

It prints the API URL and publishable key. Set them before starting the app:

```powershell
$env:MELODY_SUPABASE_URL = 'http://127.0.0.1:54321'
```

```powershell
$env:MELODY_SUPABASE_KEY = '<publishable key>'
```

```
pnpm dev
```

Confirmation and sign-in emails are caught at http://127.0.0.1:54324; open their links on this
computer. Change a tier or a gate in Studio at http://127.0.0.1:54323.

To stop the stack, run the command below. Your local accounts and data are kept. Stopping the
containers in Docker Desktop is not enough, because they start again.

```
pnpm db:stop
```

Backend checks, which CI does not run: `pnpm test:db` (pgTAP), `pnpm test:functions` (Deno) and
`pnpm test:stack` (the app's account flow against the stack). After changing the schema, run
`pnpm db:types` and commit the output.

### Preset sources

Jamendo needs a client ID, which is free at https://devportal.jamendo.com. Add it to the preset
with the SQL below, in the SQL editor of the hosted project or of the local Studio. Keep the ID
out of the repository. The app picks it up the next time it reaches the backend.

```sql
update public.preset_sources set config = config || '{"clientId": "<client id>"}'
where kind = 'jamendo';
```

The Internet Archive needs no key. Its `config` can name the collections to search, as in
`{"collections": ["netlabels", "etree"]}`, which is also the default.

### Hosted project

`<ref>` is the project's reference, the 20 letters in its dashboard address.

1. Create a project at supabase.com, then apply the schema and deploy the function. `db push` works
   on the local stack unless it is given `--remote`; add `--dry-run` to see what it would apply.
   ```
   pnpm exec supabase login
   pnpm exec supabase link --project-ref <ref>
   pnpm exec supabase db push --remote
   pnpm exec supabase functions deploy account --use-api
   ```
2. In the dashboard, under Authentication:
   - URL Configuration: set the Site URL to `melody://auth/callback` and add the same address to the
     Redirect URLs. Without them, a sign-in ends at `http://localhost:3000` instead of in the app.
   - Email provider: keep "Confirm email" on and set the minimum password length to 8.
   - Hooks: add the Custom Access Token hook, of type Postgres, with
     `public.custom_access_token_hook`. Without it, Explore's presets and Discoveries stay closed.
   - SMTP: add your own server before others sign up. The built-in one sends about 2 emails an hour,
     and only to members of the project's organization.
3. Google sign-in: in the Google Auth Platform, set the audience to External and keep to the scopes
   `openid`, `userinfo.email` and `userinfo.profile`. Create a client of type "Web application" with
   the authorized redirect URI `https://<ref>.supabase.co/auth/v1/callback` and no JavaScript
   origins. Then enable the Google provider in Supabase with the client's ID and secret.
4. Set the project's URL and publishable key (`sb_publishable_…`, never the secret key), then open a
   new terminal to build or run the app:
   ```powershell
   setx MELODY_SUPABASE_URL "https://<ref>.supabase.co"
   ```
   ```powershell
   setx MELODY_SUPABASE_KEY "<publishable key>"
   ```
   They stay set for later builds. To use the local stack in one terminal, set the `$env:` variables
   from [Local stack](#local-stack) there.

## Under the hood

```mermaid
flowchart LR
    subgraph PC["Your computer"]
      UI["React UI"] <-->|"commands and events"| Core["Rust core"]
      Core --> DB[("SQLite")]
      Core --> Audio["Audio engine"]
      Files["Your music files"] --> Core
    end
    Core -->|"accounts"| Supabase
    Core -->|"streams"| Sources["Subsonic, manifests, preset sources"]
```

| Layer | Technology |
| --- | --- |
| Shell | Tauri 2 |
| Core | Rust: library, queue, playlists, sources, cache |
| Audio | Symphonia and cpal |
| Interface | React 19, TypeScript, Tailwind CSS 4 |
| Data | SQLite on the device; Supabase for accounts |

| Path | What lives there |
| --- | --- |
| [`app`](app) | The React UI |
| [`src-tauri`](src-tauri) | The desktop shell and platform code |
| [`crates/melody-core`](crates/melody-core) | The core, with no Tauri dependency |
| [`crates/melody-audio`](crates/melody-audio) | Decoding and output |
| [`supabase`](supabase) | Schema and functions for accounts |

- **Your audio stays yours.** It never reaches Melody's servers.
- **The device is the record.** The backend holds accounts and little else.
- **Secrets stay out of the database.** They live in the Windows credential store.

Further reading: [Requirements](docs/SRS.md) · [Design](docs/SDS.md) · [Plan](docs/PLAN.md)

## Credits

The screenshots use made-up sample music and cover art.
