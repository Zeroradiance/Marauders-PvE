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

## State (2026-12-24, 22:20)

**Plan 1A: Tasks 1 to 6 done and reviewed; Task 7 (real game) partly done.** Branch `rust-rewrite`,
nothing pushed. `cargo test --workspace --offline`: 353 passed, 1 ignored (before the small pvenet fix,
after which `-p pve-launcher` passed).

Proven on the real install:
- `pve-launcher copy` built `<Steam library>/marauders-pve/game` (only the pak and sig linked).
- The game **reaches the lobby and joins a raid from the copy** on **Steam's old prefix**.
- Playing left the Steam folder unchanged (same files, sizes, times). Exit restored cleanly (code 0).
- Steam "Verify integrity" passed. Our `pvenet.dll` and `pgos_client.dll.proxy11` were moved out of the
  Steam folder into `backup/steam-leftovers/`.

Not working:
1. **New own prefix (`<project>/prefix`): "The server is not reachable" at start.** Steam loaded fine, but
   no request reached port 7350 or 7352. Cause unknown; it works on the old prefix. Log:
   `backup/linux_launch-newprefix.log`.
2. **Launcher bug:** when Proton upgrades a prefix during the game start, it overwrites the Steam registry
   values the launcher just wrote ("Unable to initialize SteamAPI"). Upgrade/initialise the prefix before
   editing the registry. Log: `backup/linux_launch-oldprefix-upgrade.log`. Also `umu-run wineboot -u`
   warns "Executable not found: wineboot" (the prefix was still made).
3. **Very low frame rate** (user, 2026-12-24), no numbers yet. Suspect: Wine debug logging, about 560
   lines a second from the game thread (`seh,module` was already on, plus `+wininet,+winsock` for that
   run). Graphics card was about 50% busy. `WINEDEBUG=-all` is now set; **not yet compared**.
   Logs: `backup/linux_launch-lowfps.log`, `backup/unsec-lowfps.log`.

This PC's local settings (ignored by git):
- `config/linux_prefix.txt` names Steam's prefix again (original in `backup/linux_prefix.txt.before-1a`).
- `config/linux_env.txt` has `WINEDEBUG=-all` (was `seh,module,err`).
- `config/player_id.txt` holds the old fixed ID so saved progress still matches.

PLAY depends on two servers **started by hand**, not by the launcher: `nakama-server` (7350/7351) and
`pgos-standin` (7352, started from a Qwen session with `--log capture/pgos-wire-run42.log`). The Python
stand-in the launcher would start (`backend/nakama_standin.py`) is missing from disk.

The user allows screen help when asked: `spectacle -b -n -f -o <file>` to look, `ydotool` to click,
`xdotool` (DISPLAY=:0) for the XWayland game and launcher windows. Ask before starting or clicking.

`scripts/test_pvemode.py` has 2 failures and 3 errors that predate this work.
`exe-re-specs/name-address-crossref.tsv` is a search index only: never use a row for a native call.

## Run the current launcher

```bash
env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH DISPLAY=:0 setsid -f target/release/pve-gui
```

## Next

1. With the user's go-ahead, start the game (logging is off) and compare frame rate. Task 7 Step 7: two
   raids in one session, then one with `PvEDirector : 0` in `config/mods.txt` (restore after).
2. Fix the prefix upgrade bug (test first), then find why the new prefix cannot reach the servers.
3. Have the user decide whether `rust-rewrite` gets a clean history before its first push (only 12 of the
   499 older commits are signed by Qwen; show a keep / leave-out list first).
4. Then write plans 1B (Windows, ownership check), 1C (friends, Docker, dashboard, the launcher starts the
   Rust servers itself), 1D (Tauri launcher, Proton downloads, Linux settings).

## Carry into the later plans

- 1C: the server's `host_steam_id` must come from `config/player_id.txt`; on a fresh install they differ.
  The launcher must start the Rust server itself. The window should show the launcher's progress and
  errors (today they are only in `backend/linux_launch.log`).
- 1B/1D, small: finding a running game matches any command line naming the exe; a `game_path.txt` outside
  a Steam library gives a bad copy location; `config/game_path.txt` must still exist for the launcher to
  find the project; a file Steam dropped that cannot be deleted is not retried.
