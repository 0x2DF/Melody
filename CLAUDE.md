# CLAUDE.md

## Working Rules

### Challenge and confirm
- Never make assumptions. If a request, requirement or design point is ambiguous or incomplete, ask before acting.
- Challenge requests that conflict with the docs, carry risks or have a better alternative. Say so, then wait for confirmation.

### Before starting a change
1. Fetch and pull:
   ```
   git fetch --prune
   git pull --ff-only
   ```
   If either fails, or there are uncommitted changes, stop and ask.
2. Confirm the change and the branch name with the user.
3. Create the branch from an up-to-date `master` and work there. Do not commit directly to `master`.

### Documentation
- [docs/SRS.md](docs/SRS.md) is the requirements specification; [docs/SDS.md](docs/SDS.md) is the design and architecture; [docs/PLAN.md](docs/PLAN.md) is the phased implementation plan.
- Update them in the same change as anything that affects requirements, design or architecture.
- Docs describe the present state only. Do not record "decision A over B", rejected alternatives or change history; integrate the outcome into the relevant section.
- If code and docs disagree, ask which is correct.

### Implementation status
- [docs/PLAN.md](docs/PLAN.md) must show the status of the implementation, in the Status column of its Phases table.
- Update it in the same change as any implementation work: 🟢 is 100% done, 🟡 is more than 0% and less than 100%, 🔴 is 0%.

## Architecture Invariants
Details are in the SDS. Raise it with the user before a change breaks any of these.

- Audio never reaches Melody infrastructure. Local files play in place and are never modified.
- The device is the system of record (SQLite), except for Discoveries, which the backend holds per user. The backend (Supabase) stays thin.
- Core logic is Rust; the React UI renders state and sends commands.
- Core crates (`crates/`) have no Tauri dependency.
- Platform differences sit behind traits.
- Secrets live in the OS credential store, never in SQLite, logs or the WebView.
- Data from manifests, sources and Jam peers is untrusted and validated.
