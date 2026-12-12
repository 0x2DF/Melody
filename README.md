# Melody

A local-first desktop music player. See [docs/SRS.md](docs/SRS.md), [docs/SDS.md](docs/SDS.md) and [docs/PLAN.md](docs/PLAN.md).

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

1. Create a project at supabase.com, then apply the schema and deploy the function:
   ```
   pnpm exec supabase login
   pnpm exec supabase link --project-ref <ref>
   pnpm exec supabase db push
   pnpm exec supabase functions deploy account
   ```
2. In the dashboard, under Authentication:
   - URL configuration: set the site URL to `melody://auth/callback` and add it to the redirect URLs.
   - Email provider: keep "Confirm email" on and set the minimum password length to 8.
   - Hooks: enable the Custom Access Token hook with `public.custom_access_token_hook`.
   - SMTP: add your own server. The built-in one sends only a few emails an hour.
3. Google sign-in: create an OAuth client (web application) in Google Cloud with the redirect URI
   `https://<ref>.supabase.co/auth/v1/callback`, then enter its ID and secret in the Google provider.
4. Build the app with the project's URL and publishable key in the two variables above.
