# HANDOFF

Current state only. Older history: [HANDOFF-ARCHIVE-2026-12-24.md](HANDOFF-ARCHIVE-2026-12-24.md) (it holds
contradicting verdicts; trust this file where they disagree).

## Rules for every session

- **One session writes code at a time.** Other tools (Qwen) read, or wait.
- Read this file first. Before ending, rewrite "State" and "Next" below and commit it with the work.
- Commit locally on `rust-backend`. **Never push** without the user asking.
- **Never start the game** without the user's go-ahead. One game instance only.
- Never commit game files, keys or publisher art. `docs/superpowers/specs/mockups/` stays ignored.

## Read next

1. Design (approved 2026-12-24): [superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md](superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md)
2. Current plan: [superpowers/plans/2026-12-24-stage1a-own-game-copy.md](superpowers/plans/2026-12-24-stage1a-own-game-copy.md)
3. As needed: `exe-re-specs/` (decompile), upstream `docs/internals/`, `docs/COOP.md`.

## State (2026-12-24)

- The game launches without the Steam "create pipe" error (user confirmed). Fix:
  `PROTON_DISABLE_LSTEAMCLIENT=1` in `config/linux_env.txt`, a local ignored file.
- Frame rate: about 19 to 50 fps early in a session, then a steady 90 (the set cap). Cause unproven.
  Raid timing code is still in `mods/PvEDirector/Scripts/main.lua` (writes `bridge/unsec.log`).
- The Steam game folder is still modded (mod files left in `Binaries/Win64`).
- The launcher starts `backend/nakama_standin.py` (Python), not the Rust server.
- `exe-re-specs/name-address-crossref.tsv` is a search index only: never use a row for a native call.
- `cargo test --workspace --offline`: 320 passed, 1 ignored (before plan 1A).

## Run the current launcher

```bash
env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH DISPLAY=:0 setsid -f target/release/pve-gui
```

## Next

1. Build plan 1A, task by task. Task 7 needs the user.
2. Then write plan 1B (Windows, ownership check), 1C (friends, Docker, dashboard, switch to the Rust
   server), 1D (Tauri launcher, Proton downloads, Linux settings). Each gets its own session.
3. PvP is its own stage after stage 1.
