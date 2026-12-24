# HANDOFF

Current state only. Older history: [HANDOFF-ARCHIVE-2026-12-24.md](HANDOFF-ARCHIVE-2026-12-24.md) (it holds
contradicting verdicts; trust this file where they disagree).

## Rules for every session

- **One session writes code at a time.** Other tools (Qwen) read, or wait.
- Read this file first. Before ending, rewrite "State" and "Next" below and commit it with the work.
- Commit locally on `rust-rewrite` (new version; `rust-backend` stays as it was on GitHub). **Never push**
  without the user asking.
- **Never start the game** without the user's go-ahead. One game instance only.
- Never commit game files, keys or publisher art. `docs/superpowers/specs/mockups/` stays ignored.

## Read next

1. Design (approved 2026-12-24): [superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md](superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md)
2. Current plan: [superpowers/plans/2026-12-24-stage1a-own-game-copy.md](superpowers/plans/2026-12-24-stage1a-own-game-copy.md)
3. As needed: `exe-re-specs/` (decompile), upstream `docs/internals/`, `docs/COOP.md`.

## State (2026-12-24)

- **Plan 1A, Tasks 1 to 6 are built, reviewed and committed** (not pushed). The launcher now plays from
  its own copy (`<Steam library>/marauders-pve/game`, only the big pak linked), with its own player ID
  and the Steam fix built in. `pve-launcher copy` builds the copy without starting anything.
  `cargo test --workspace --offline`: 353 passed, 1 ignored.
- **Task 7 (real game) is not started.** Nothing new has run against the real install.
- This PC: `config/linux_prefix.txt` still names Steam's prefix, so the own prefix is unused and untested
  with real Proton. `config/player_id.txt` holds the old fixed ID so saved progress still matches.
- The Steam game folder is still modded. The next `copy` or PLAY cleans it first.
- **The launcher's Python stand-in (`backend/nakama_standin.py`) is missing from disk.** PLAY works only
  while a server already listens on port 7350 (today a `nakama-server` does).
- The game launches without the Steam "create pipe" error (user confirmed, before 1A). Raid frame rate:
  about 19 to 50 fps early, then a steady 90; cause unproven. Raid timing code is still in
  `mods/PvEDirector/Scripts/main.lua` (writes `bridge/unsec.log`).
- `scripts/test_pvemode.py` has 2 failures and 3 errors that predate this work.
- `exe-re-specs/name-address-crossref.tsv` is a search index only: never use a row for a native call.

## Run the current launcher

```bash
env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH DISPLAY=:0 setsid -f target/release/pve-gui
```

## Next

1. Plan 1A Task 7, with the user (the steps were reordered after the review).
2. Decide whether `rust-rewrite` should get a clean history of its own before its first push.
3. Then write plan 1B (Windows, ownership check), 1C (friends, Docker, dashboard, switch to the Rust
   server), 1D (Tauri launcher, Proton downloads, Linux settings). Each gets its own session.
4. PvP is its own stage after stage 1.

## Carry into the later plans

- 1C: the server's `host_steam_id` must come from `config/player_id.txt`; on a fresh install they differ.
  The launcher must start the Rust server itself. The window should show the launcher's progress and
  errors (today they are only in `backend/linux_launch.log`).
- 1B/1D, small: finding a running game matches any command line naming the exe; a `game_path.txt` outside
  a Steam library gives a bad copy location; `config/game_path.txt` must still exist for the launcher to
  find the project; a file Steam dropped that cannot be deleted is not retried.
