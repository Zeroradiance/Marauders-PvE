# HANDOFF

Current state only. Older history: [HANDOFF-ARCHIVE-2026-12-24.md](HANDOFF-ARCHIVE-2026-12-24.md) (it holds
contradicting verdicts; trust this file where they disagree).

## Rules for every session

- **One session writes code at a time.** Other tools (Qwen) read, or wait.
- **No nested sessions** (user, 2026-12-24: it burns tokens). Subagents only when the user asks for one.
- **Hand off automatically** when the context is nearly full (user, 2026-12-25): rewrite "State" and "Next",
  commit, start the next session without asking; it detaches `"self"` first.
- Read this file first. Before ending, rewrite "State" and "Next" below and commit it with the work.
- Commit locally on `rust-rewrite` (new version; `rust-backend` stays as it was on GitHub). **Never push**
  without the user asking.
- **Never start the game** without the user's go-ahead. One game instance only.
- Never commit game files, keys or publisher art. `docs/superpowers/specs/mockups/` stays ignored.

## Read next

1. Design (approved 2026-12-24): [superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md](superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md)
2. Current plan: [superpowers/plans/2026-12-24-stage2a-rust-mod-bridge.md](superpowers/plans/2026-12-24-stage2a-rust-mod-bridge.md)
3. As needed: `exe-re-specs/` (decompile), upstream `docs/internals/`, `docs/COOP.md`.

## State (2026-12-25, about 11:30: kvdata error fixed and seen gone in the game)

Branch `rust-rewrite`, nothing pushed. `cargo test -p nakama-protocol --offline`: 12 passed.
`cargo test -p pgos-standin --offline`: 21 tests, but `crew_data_comes_back_as_it_was_set` failed 4 runs of 15
(it shares `CREW_DATA` with `you_are_the_captain_of_the_crew_you_create`, which runs at the same time; test-only,
not fixed). Full workspace tests not re-run since (last: 435 passed, 8 failed in `tests/copy_command.rs` with the
game open). `scripts/test_pvemode.py`: 2 failures, 3 errors from before.
`mods/PvEDirector/Scripts/main.lua` has an uncommitted temporary probe loader (runs `bridge/probe.lua`, output in
`bridge/probe_out.txt`): never commit it.

Seen in the game:
- Crew Invite keeps the captain's lobby; region and ship picture stay, also after a crew raid and back
  (`92c3ee1e`). With money it hires: portrait in the first box, recruit in the hangar. Without: hiring page.
- START MATCHMAKING in a crew starts an offline raid. No DISBAND CREW or LEAVE CREW button shows. How it should
  work: [CREW-SIDE-DESIGN.md](CREW-SIDE-DESIGN.md), last section. The SDK replaces its crew data with the
  `set_*_custom_data` reply, so the server must echo it.
- "Guild Notification" on the invite is the game's own text, not ours.

Running: `nakama-server` (restarted with `MARAUDERS_SAVES_DIR`, `MARAUDERS_SAVE_STATE`,
`MARAUDERS_HOST_STEAM_ID` set; still the old binary, rebuild and restart it if it ever serves `pgos` paths), `pgos-standin` (7352, restarted with player values kept, `capture/pgos-wire-run53.log`), `realtime-probe`, `socat`.
Game closed, save restored (after the profile card check).

Driving the game: start with `env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH DISPLAY=:0 setsid -f
target/release/pve-launcher run`, wait about 95 s. `spectacle -b -n -f -o FILE`; click with `ydotool` relative moves
corrected by `xdotool getmouselocation`. If the user moves the mouse, clicks miss: check by screenshot and retry.
Monitor layout can change: take the game's offset from the screenshot width. Back up `backend/saves`,
`backend/crew.lua`, `backend/state.json`, `data/storage.json` before a test and restore with `nakama-server` stopped.

## Next

1. **End-of-raid results screen: working, seen in the game (2026-12-25).** `crates/pve-mod/src/endmatch.rs`
   calls the screen's `LoggedInSuccess(true)` one second after it comes up (offline only); without it the screen
   stays black, because the game instance's `OnLoadedAccount` never fires offline. `hideEndMatch` is gone from
   `splash.lua`. Seen: YOU DIED and YOU ESCAPED! with real raid length and XP (other numbers 0, nothing was done in
   the raid), CONTINUE back to the lobby. Deaths and escapes were forced with the probe
   (`ClientReturnToMainMenuWithTextReason`), not played out.
   - **Background: plain black is the game's own** (checked 2026-12-25). The widget's `Border_0` is solid black
     (alpha 1) with a blur inside it; no script touches it, the animations have no colour track, and the asset
     imports no picture. `MM_Core_BG_Widget` is the panels' dotted texture.
   - **Side bar:** the game hides it while the screen is up (`FORCE_HideAllPGOS_UI`) and brings it back on
     CONTINUE. Our `splash.lua` `afterRaid` re-showed it over the screen; it is removed. Seen: no bar on the screen,
     bar back in the lobby after CONTINUE. Not tried: clicking the lobby tabs by hand after that (the game sets the
     bar to Visible, the removed code used click-through). Also not looked at: the bar after an exit that shows
     no screen (results 2 and 3).
   - **Do not** read widget trees from a probe without checking `IsA` first: one crashed the game (2026-12-25).
   - The numbers: the game's own exit function `FUN_141826900` fills them by reason string (`DEATH`, `ESCAPED`,
     `GUILD`, `TERMDISCONNECT`, `DISCONNECT`); `ERaidResult` 0 Escaped, 1 Death, 4 Disconnected, 5 ServerIssues,
     6 GuildMatch. Not tried: kills, loot and missions showing non-zero; DISCONNECT.
   - Driving without the user's mouse: put Lua in `bridge/probe.lua` (`WaitingForLogIn()` on the title is PLAY,
     the `open /Game/Maps/Space_Solo_01?...` console command starts a raid, the screen's
     `BndEvt__MM_GenericSmallBtn01_..._7_...` is CONTINUE). The user minds the mouse being taken.
2. Header `$` did not update after test money was added by probe (maybe only the probe's way of adding it).
3. **`set_one_player_kvdata` error 200009: fixed (`c420abdf`), seen gone in the game (11:48).**
   - Proven from `pgos_client.dll`: the request (`FUN_18034a020`) sends through `FUN_1800454e0`, whose handler
     builds `HttpResponse<nullptr_t>` (`FUN_180027790`); its parser reaches `FUN_18001e7c0`, which throws
     "type must be null" for anything but `null`. The same class serves `/party/leave`, where `{}` was seen to give
     200009. Our reply was `{}` (the catch-all).
   - The same list of 29 non-party requests now gets `null` (`takes_no_data` in
     `crates/nakama-protocol/src/lib.rs`).
   - In the game: the two look saves on entering the lobby both report `result 0` in
     `capture/pgos-wire-run51.log` (they reported 200009 in run50). Only the lobby-entry saves were tried, not a
     gear change by hand. Game closed with the console's `quit` from the probe, exit code 0.
   - **Player values are now kept** (user, 2026-12-25: the server stores all character and player information).
     `crates/pgos-standin/src/kvdata.rs` keeps what `set_one_player_kvdata` and `set_player_kvdata` send in
     `backend/pgos_kvdata.json` and gives it back in `get_player_group_kvdata`. Saves arrive and are kept in the
     game, **but the side bar's profile card does not show them** (2026-12-25, 12:00): with `level` 11, `deaths` 7,
     `Escapes` 11 kept and the card's `get_player_group_kvdata` sent on opening it, the card showed LVL 0, DIED 0,
     ESCAPED 0 and "Item NAME" placeholders for head and body. **Cause unknown.** Guesses: our reply shape is
     wrong for the SDK parser (check `FUN_1803a48e0`'s response class), or that panel is filled from the game's own
     account data and not from this reply (find who calls the exe's `FUN_14091a1c0`).
     Next step: the reply now
     carries `player_id` too (the SDK's struct, `FUN_1803e91a0`; `player_id` string, `kvdata` object), **not yet
     tried in the game**. The panel is `SIGIS_Stats_Widget` inside `PgosOverlay_GenericPlayerView_WBP`; if it is
     still empty, list that widget's functions from a probe to see where it reads from.
     To open the card from a probe: `PgosNaviBar_BP_C:OnClicked_Profile_FocusWidget()`; it asks the server only
     the first time, so restart the game to test again.
   - Not covered: `get_player_kvdata` and the three `batch_get_*kvdata` reads (never seen on the wire), and
     `nakama-server`'s own PGOS answers (the game talks to `pgos-standin`). Also still thrown away:
     `set_privacy_settings`, `update_player_info`, blocklist and friend remarks. The card's kill and death
     counts show only what the game uploads with `set_player_kvdata` (seen once, run28); the save's own counts
     (`state.json`, `user.metadata`) are not mapped to it.
4. F9 / F10 menus not looked at with the side bar.
5. Shorten the 3 s after PLAY (`SETTLE` in `crates/pve-mod/src/login.rs`).
6. About 840 old `socat` children on 7444 from before the TLS fix. Restarting `socat` clears them.
7. The second copy is still untried.

## State (2026-12-24, late evening)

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
   no request reached the servers (both were running; `capture/pgos-wire-run42.log` confirms for 7352).
   The log has 14 `wininet ... create_netconn failed: 12029` on thread 013c and no URL or address, since
   wininet tracing was off. Proxy settings match the old prefix. The game never made
   `AppData/Local/RaidGame` in the new prefix, so it may fail before engine setup. **Cause still unknown:**
   needs one run on the new prefix with `WINEDEBUG=+wininet,+winsock`. Log: `backup/linux_launch-newprefix.log`.
2. ~~Prefix upgrade overwrote our Steam registry values~~ **Fixed** (`d34d80a9`, not yet tried on the real
   game): Wine's update applies `wine.inf`; the launcher now updates an outdated prefix before editing it.
   `umu-run wineboot -u` still warns "Executable not found: wineboot" (the prefix is made anyway).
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

**Do not use MangoHud:** `MANGOHUD=1` in `config/linux_env.txt` aborted the game about 10 s after start
(SIGABRT inside `libMangoHud.so`; launcher exited cleanly, copy back to stock). Removed again. For an
on-screen counter try `DXVK_HUD=fps` (untested). Log: `backup/linux_launch-mangohud-crash.log`.

**Stutter measured (menus, logging off):** about 83 fps average with 135-180 ms freezes about every 1.5 s.
In each 10 s window of `bridge/profile.txt` the director's `updateMax` matches the worst frame gap; the time
is `FindAllOf`/`FindFirstOf` searches for menu widgets (`SIGIS_MenuMain_C`, `Button`, `MM_GenericSmallBtn_C`,
matchmaking widgets). Raids not measured yet.

**Stutter fix (same night, Lua, not yet tried in the game):** `cache.all` in `cache.lua` searches once for a
widget class, then adds new widgets from `NotifyOnNewObject("/Script/UMG.Widget")`; splash.lua and
pveregion.lua use it for the lists that cost the time. Test: `lua scripts/test_cache.lua`. To check in game:
`bridge/profile.txt` in the menu should show no repeated `FindAllOf` and no 100 ms gaps; then after a raid the
lobby buttons must still work. Watch for crashes (the construction callback is new load on UE4SS).

**After the fix, user still sees poor fps in the menu (22:40).** Game's own timings on the title screen: bad for
the first ~30 s (asset and voice loading), then 89 fps with 0-2 gaps over 33 ms per 10 s. So the cause the user
sees is not in those timings. Open: `FrameRateLimit=90` + `bUseVSync=True`; monitors are DP-1 180 Hz (90 fits
evenly) and DP-3 143.97 Hz (90 does not: judder); UE4SS debug window is on (`GuiConsoleVisible = 1`);
splash.lua still runs title diagnostics (a "beat" log line each second, button watch re-collected every 2 s).

**A/B, director off (22:46): user says the splash still stutters**, so PvEDirector is not the only cause. Sampled
then: CPU 80-90% idle, GPU ~50% (7900 XT/XTX class, sometimes reading its sleep clock), swap-in near zero.
Next test: the same splash with no UE4SS at all (rename `tools/ue4ss/dwmapi.dll` for one start, restore it).

**"Marauders Overlay" debug tab crashed the game (22:48, exit 5).** `native/pveoverlay/dllmain.cpp` called
`ImGui::IsKeyDown` before setting the ImGui context (the door mod sets it first). Source fixed, **DLL not
rebuilt** (MSVC CI workflow, needs a push). All three debug-window experiments (PveOptionsDoor, PveSR, PveOverlay) are `: 0` in this PC's `config/mods.txt` (user, 22:5x); not part of any plan.

**Menu smoothness, user's settings now:** VSync off (still not great per the user), frame cap removed
(`FrameRateLimit=0` in the old prefix's GameUserSettings.ini; backup in `backup/`). The counter once read 91 while
the game's own count was 142/s with a comb-shaped frame graph (window possibly unfocused). Not yet tried: one
start with no UE4SS. The launcher has no "unlimited" option yet.

**Unlimited frame rate** is now a mod setting (`UNLIMITED_FPS`, F10 > Features or the launcher's SETTINGS), on in this
PC's `config/ai_tuning.txt`. The game rewrites `FrameRateLimit=0` back to 144 at start, so the ini edit alone does
nothing. Not yet seen in the game.

**UE4SS debug window off on this PC** (`GuiConsoleEnabled/Visible = 0` in the untracked
`config/UE4SS-settings.ini`; backup in `backup/`). It was a second DX11 window drawing inside the game; whether it
caused the stutter is untested until the next start.

**No mod loader at all (2026-12-24, 22:0x game clock): clearly smoother, 144 fps (user; frame about 9.9 ms), "still not
100%".** So UE4SS or what it loads costs a good part of it. Done by renaming `tools/ue4ss/dwmapi.dll` for one start
(restored). Next, one start each, ask first: (1) loader on, every mod `: 0` in `config/mods.txt`; (2) add PvEBridge;
(3) add PvEDirector. The earlier "director off" run still had the loader, debug window and other mods.

**Loader on, every mod off (confirmed in UE4SS.log): 143.9 fps, frames 4.4-10.6 ms**, slightly more jitter than no
loader. So the loader itself is not the stutter; a mod is. Next: only `PvEBridge : 1`, then PvEDirector.
(`config/mods.txt` is back to normal; backup `backup/mods.txt.before-allmodsoff`.)

**Only PvEBridge on: 143.9 fps, frames 4.7-9.5 ms.** The connection mod is not the cause. Next: PvEBridge +
PvEDirector, with `UNLIMITED_FPS=0` for that one run so the cap matches the other runs.

**PvEBridge + PvEDirector (debug window off, VSync off, 144 cap): the director is the cause, mostly at start.**
Two bad 10 s windows (worst 3174 then 82 ms, 30 frames over 50 ms) while it loads voice lines and 85 rival looks,
then steady ~142 fps, 0-2 gaps over 33 ms per 10 s; it still has 1-5 ticks over 25 ms per 10 s (widget searches,
~25-30 ms each). User: "it went away after a while". The earlier never-ending stutter was with the debug window,
VSync and a 90 cap on; which of those mattered was not separated. Mod list and `UNLIMITED_FPS=1` restored.

## Now: stage 2A done and seen working in the game (2026-12-24, about 23:20)

User (2026-12-24, late): start stage 2A; no further Lua stutter fixes unless asked; the rough first 20 s is
accepted for now. For the stage that ports rivals and voices: load in small steps over frames, never all at start.

`[PvEMod] loaded`, F10 upscale changes apply and restore (the user saw the picture change), game exit code 0,
`bridge/functions.tsv` has 11473 native functions under the exe's SHA-256. `cargo test --workspace --offline`:
374 passed, 1 ignored. Lua `upscale.lua` is deleted. In this build `GetConsoleVariableFloatValue` takes no world
context (the mod logs its parameters once, then calls it without). The F10 render scale slider moves in steps of
5, so 67 can only be set in `config/ai_tuning.txt`.

Plan: [superpowers/plans/2026-12-24-stage2a-rust-mod-bridge.md](superpowers/plans/2026-12-24-stage2a-rust-mod-bridge.md)
(it fixes no stutter). Ledger with rulings: `.superpowers/sdd/2026-12-24-stage2a-rust-mod-bridge/progress.md`.

Done and tested without the game:
- Task 2 and 3: `crates/pve-mod` (C interface, fake game, upscale logic with `UNLIMITED_FPS`).
- Part of Task 5: `pve-mod` watches the two ticks and applies the settings; the launcher and `mode.ps1` write
  `pveproject.txt` and say "PvE mod not built" when the DLLs are missing.

## Older list (2026-12-24)

1. Stage 2A was reviewed once: one real finding (`pvemode.py` did not write `pveproject.txt`), fixed. Small
   ones left open: F10 changes now take about 3 s; hand edits to `features.lua` and raid conditions no longer
   change the five upscaling keys (only `config/ai_tuning.txt` does); that file is rewritten in place, so one read
   can see half of it (corrected a second later); the launcher does not notice mismatched or stale DLLs (the mod
   refuses mismatched ones and logs it); `build-mod.sh` keeps stale `.obj` files and needs crates already fetched;
   the panic log has no message or location.
2. Stage 2B is done, seen working in the game and committed (2026-12-24, about 23:55): lobby tabs, game Settings
   outside raids and Quit Game are Rust; `pvemenu.lua`, `quit.lua`, `gamesettings.lua` are gone. Plan:
   [superpowers/plans/2026-12-24-stage2b-lobby-buttons.md](superpowers/plans/2026-12-24-stage2b-lobby-buttons.md).
   The pause menu's Quit Game button was then removed (user: as close to vanilla as possible; spec, "As close to
   the original game as possible"): raid quitting is the game's Main Menu, then Exit. Not yet seen in game.
   Vanilla lobby Settings and Exit are the gear and door at the bottom of the **left side bar**
   (`docs/shot-vanilla-play-tab-0755.png`, `shot-vanilla-friends-panel-rail.png`). Esc in the lobby does nothing
   (tried in game 2026-12-25). **The real bar is back** (2026-12-25): the social sign-in works, the mod calls the
   game's `SetOverlayVisibility(true)` before `StartMainMenu`, and the drawn copy (`pvesocial.lua`) is gone. See
   [SIDE-BAR-2026-12-25.md](SIDE-BAR-2026-12-25.md), "Resolved", for what is still open.
   Next design job: the **PvE overlay** that replaces the mod's added tabs and buttons (brainstorm it with the
   user). Stage 2B has had no code review:
   ask the user first (one reviewer, no subagent teams).
3. Still open from plan 1A Task 7: raid frame rates (two raids, then one with `PvEDirector : 0`), and one
   traced run on the new own prefix (`config/linux_prefix.txt` emptied, `WINEDEBUG=+wininet,+winsock`,
   restore after). Each needs the user's go-ahead.
4. Have the user decide whether `rust-rewrite` gets a clean history before its first push.
5. Later: plans 1B (Windows, ownership check), 1C (friends, Docker, dashboard, launcher starts the Rust
   servers itself), 1D (Tauri launcher, Proton downloads, Linux settings).

User, 2026-12-24: wants proper matchmaking (joining a raid goes through a "start matchmaking" button that is not
real matching). Not planned yet; fits plan 1C (friends) or its own stage.

## Carry into the later plans

- 1C: the server's `host_steam_id` must come from `config/player_id.txt`; on a fresh install they differ.
  The launcher must start the Rust server itself. The window should show the launcher's progress and
  errors (today they are only in `backend/linux_launch.log`).
- 1B/1D, small: finding a running game matches any command line naming the exe; a `game_path.txt` outside
  a Steam library gives a bad copy location; `config/game_path.txt` must still exist for the launcher to
  find the project; a file Steam dropped that cannot be deleted is not retried.
