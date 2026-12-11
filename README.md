# Melody

A local-first desktop music player. See [docs/SRS.md](docs/SRS.md), [docs/SDS.md](docs/SDS.md) and [docs/PLAN.md](docs/PLAN.md).

## Development (Windows)

Needs Node 24 or later, pnpm, Rust (stable, MSVC), the Visual Studio C++ build tools and WebView2.

```
pnpm install
pnpm dev
```

`cargo test` writes the UI's IPC types to `app/src/ipc/generated`; commit them with the Rust change.

Checks run by CI: `pnpm format:check`, `pnpm lint`, `pnpm test`, `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and
`pnpm tauri build --no-bundle`.
