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
- **Drive the game yourself** (user, 2026-12-25: "stop asking me"): start, drive and close it without asking.
  Back up the save first, restore it after. One game instance only.
- Never commit game files, keys or publisher art. `docs/superpowers/specs/mockups/` stays ignored.

## Read next

1. Design (approved 2026-12-24): [superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md](superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md)
2. Current plan: [superpowers/plans/2026-12-24-stage2a-rust-mod-bridge.md](superpowers/plans/2026-12-24-stage2a-rust-mod-bridge.md)
3. As needed: `exe-re-specs/` (decompile), upstream `docs/internals/`, `docs/COOP.md`.

## State (2026-12-26: who is online, TODO item 3; blocking loose ends)

Done and seen in the game with a signed-in player and scripted second accounts (Mira, Nils):
- A friend shows ONLINE within a few seconds of coming and OFFLINE about 10 s after leaving, with the panel
  open. Search results show it too, and a friend accepted while online shows ONLINE.
- How: the stand-in's 2 s `/pve/events` poll is the sign of life (`ONLINE_FOR` 8 s). `pve_friends.rs` answers
  friends list, search, `/player/get_presence` (body `{status,presence}`) and `/player/get_player_presence`
  (body `{data:{id:{status,presence}},fail_players:[]}`, parser FUN_1803e4f10; the stand-in adds the bots), and
  pushes `OnFriendPresenceChanged` `{player_id, player_presence, presence_seq}` (seq must rise, FUN_180438b20).
  Blocked either way shows offline. Status is only online or offline: nothing says "in a raid".
- A blocked player's request now stays in their own sent list and never reaches the blocker (seen: no dot, no
  entry). Unblocking drops it.
- BLOCKED tab drawing the friend list after UNBLOCK is the game's own: any friend list change (also just a new
  friend, no unblock) refills the one shared list with friends while BLOCKED stays highlighted. Not fixed.
- The profile card always shows both BLOCK and UNBLOCK: its script shows the whole button row and never reads the
  block state (pak `kismet_disasm.txt`, PgosOverlay_GenericPlayerView_WBP). Game's own.
- There is no button to take back a sent request (only a "Request Sent" label; no such function in PgosWeaver), so
  `del_sent_friend_request` cannot be tried in game.
- Test sign-ins removed and the save restored (`backup/sess-1226-presence`). Game closed. Running (release):
  `nakama-server`, `pgos-standin` (no `--server` flags, log `capture/pgos-wire-run61.log`), `realtime-probe`,
  `socat`. `main.lua` still carries the uncommitted probe loader. `cargo test -p nakama-server` 161 and
  `-p pgos-standin` 29 pass. If cargo says `SAVE_FILE` is missing from `nakama_protocol`, it is a stale build:
  `touch crates/nakama-protocol/src/lib.rs`.

## State (2026-12-26: friends and blocking, TODO items 1 and 2)

Done and seen in the game with a signed-in player and scripted second accounts: find by name, send a request, a
request arriving (red dot on the side bar, no restart), accept, reject, un-friend from the profile, being accepted
or un-friended by the other side while you watch. Server: `crates/nakama-server/src/pve_friends.rs`; the stand-in
forwards the game's friend requests and polls `/pve/events` every 2 s to push them down the game's socket.

- Shapes (proven, pgos_client.dll decompile and in game): requests lists `friend_request_info_list[{player_info,
  message, created_time}]`; accept `{friend_info, total_received_num}`; reject `{total_received_num}`; search
  `info_list[{player_info, player_presence, remark, is_friend, is_blocked}]`; socket messages are `MsgType:` /
  `Service:friend` lines, a blank line, JSON (`OnFriendRequest`, `OnAddFriendResponse`, `OnFriendRemoved`).
- Friends only work signed in (`pve-launcher account signup|signin`), and only when the stand-in was started with
  `--server` and `--token-file` (the launcher does that; a hand-started one needs the flags).
- Blocking (item 2, seen in game): BLOCK removes the friend and lists them under BLOCKED; UNBLOCK empties it. A
  blocked player's new request looks sent to them and never arrives (unit test only). Calls
  `add_to_blocklist` / `remove_from_blocklist` (body `player_id`, reply body null) and `get_blocklist`.
- Seen once: right after UNBLOCK the BLOCKED tab drew the friend list until the tabs were switched. Cause not
  looked into.
- Test sign-in was removed afterwards (`data/accounts.json`, `config/account_token`, `account.json`,
  `server_url.txt` did not exist before). To test friends again: `pve-launcher account signup --server
  http://127.0.0.1:7350` for the player and for the second accounts.
- Real players show OFFLINE (item 3). Another player's profile card shows made-up numbers and "Test Guild" (the
  canned reply; guild is item 9, their stats need each player's save on the server).
- Taking back a sent request (`del_sent_friend_request`) is built and tested, not tried in game.
- Do not call the search box's own functions from a probe (`SetSearchText`, `OnEndSearch_AddFriend_SearchField`
  with a string): the game crashed. Type instead: `HoverableEditBox:StartEdit()`, then `xdotool type` + Return.

Real clicks work while the screen is unlocked (`click.sh`), but the mouse is shared with the user. Driving scripts:
`~/.config/Claude/side-session-notes/local_eb341a8e-58fc-460d-8311-b4eff53e7819/drive-scripts/`. Game closed,
save restored. Running (release): `nakama-server`, `pgos-standin` (no `--server` flags, log
`capture/pgos-wire-run61.log`), `realtime-probe`, `socat`. `main.lua` still carries the uncommitted probe loader.
`cargo test -p nakama-server` 159 and `-p pgos-standin` 28 pass.

## State (2026-12-25, about 19:00: profile ring, stash rules, pause menu box)

Branch `rust-rewrite`, nothing pushed. `cargo test -p pgos-standin` passes (25) and `-p nakama-server` (153); full
workspace tests were not run. `mods/PvEDirector/Scripts/main.lua` has an uncommitted temporary probe loader: never
commit it. Game closed, save restored (`backup/sess-1225-*`, newest). Running: `nakama-server` and `pgos-standin`
(both rebuilt, release), `realtime-probe`, `socat`.

How the game loads and saves player data, with proof levels: **[PROFILE-AND-PLAYER-DATA.md](PROFILE-AND-PLAYER-DATA.md)**.

Done in this session:
- End screen seen with kills and a completed mission; loot count and stale DISCONNECT numbers: see that file.
- Leaving a raid by Main Menu, then EXIT, gave the gear back. Fixed in `crates/pve-mod/src/leave.rs`, seen in game.
- Old `socat` children: `scripts/realtime-probe.rs` never passed a hang-up on. Fixed, test
  `python3 -I scripts/test_realtime_probe.py`; after restarting the probe the count went to 1.
- F9 and F10 menus in the lobby start right of the side bar, no overlap (seen). Clipped F10 tab labels and
  overlapping F9 help text are upstream Lua, left alone.
- `login.rs`: on a normal start PLAY appears and no "login:" line is logged. No Blueprint calls
  `WaitingForLogIn`/`BackEndConnected`/`LoginReturned`. Guess: a safety net that does not fire today. Unchanged.
- Profile card spinner: the widget is found (see "Next" 1), not fixed.

Save restored after testing (`backup/sess-1225-1512`), game closed. Running: `nakama-server` (release,
`MARAUDERS_SAVE_STATE`, `MARAUDERS_HOST_STEAM_ID`, log appended to `backend/nakama.log`), `pgos-standin` (7352,
`capture/pgos-wire-run56.log`), `realtime-probe` (rebuilt), `socat`. Earlier driving scripts:
`~/.config/Claude/side-session-notes/local_797738a6-7fc8-436f-89d2-46ec975f191d/drive-scripts/`.

Driving the game (screen may be locked, so desktop screenshots show the lock screen):
- Start: `env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH DISPLAY=:0 setsid -f target/release/pve-launcher run`, wait
  about 115 s. Probes go in `bridge/probe.lua`, output in `bridge/probe_out.txt` (`say(...)`).
- PLAY: on the `SIGIS_LoginWidget_C` whose full name has `RaidEngine`, call
  `w["BndEvt__MM_GenericSmallBtn01_1_K2Node_ComponentBoundEvent_6_GenericSmallBtnPressed__DelegateSignature"](w)`.
- Profile card: `PgosNaviBar_BP_C:OnClicked_Profile_FocusWidget()`.
- Raid: on **one** `Crew_LaunchToMatchBtn_SubWidget_C` (name has `Captain`), call
  `w["BndEvt__Btn_Main_K2Node_ComponentBoundEvent_0_OnButtonPressedEvent__DelegateSignature"](w)`, wait 75 s.
  Calling it twice cancels; an open Guide panel blocks it.
- F9 menu actions: write the id (`extract`, `gates`) to `bridge/debug_cmd`.
- End screen CONTINUE: on the visible `SIGIS_EndMatch_C`, call
  `w["BndEvt__MM_GenericSmallBtn01_K2Node_ComponentBoundEvent_7_GenericSmallBtnPressed__DelegateSignature"](w)`.
- Pause menu: `pc["InpActEvt_InGameMenu_K2Node_InputActionEvent_3"](pc, {})`; on `SIGIS_Exit_Widget_C` call the
  `BndEvt__MM_GenericSmallBtn_MainMenu_..._11_...` then the `BndEvt__MM_GenericSmallBtn01_1_..._13_...` (EXIT) handler.
  Keys and clicks sent with `xdotool` did not reach the game with the screen locked.
- Kill for stats: `ApplyDamage(bot, 100000, pc, pc.Pawn, DamageType)` on `GOAPNodeBot_Raider_C`.
- Die: `GameplayStatics:ApplyDamage` on the `PlayerPawn_C` of `MainPlayerController_C`.
- Screenshot: console command `shot showui`; the PNG is in the prefix's
  `AppData/Local/RaidGame/Saved/Screenshots/WindowsNoEditor/`. Quit: console command `quit`.
- Back up `backend/saves`, `backend/crew.lua`, `backend/state.json`, `data/storage.json` before a test. After
  restoring, delete `backend/pgos_kvdata.json`, `checkout.txt` and `ship_lost.txt`.
- Starting a game copies `backend/saves/<id>/` over `backend/state.json` (`saves_activate`). Anything written to
  the live save while no game runs is lost at the next start: drop test files only while the game is running.
  Quit, then wait for `pve-launcher run` to exit, before restoring a backup.
- GIFT page: the gift box is the first tab of the lobby's top bar.

## Next

**The work list is [TODO.md](TODO.md)**, in order; anything untested or odd belongs to its item. Items 1 to 3 are
done. Next is item 4 (invite a friend to your crew). Known so far:
- Online friends now have CREW INVITE in the list and INVITE TO CREW on the card (card: only while you lead the
  crew and they are online).
- The stand-in answers all of `/party/*` itself (`forward.rs`): a crew is just you, and `/party/invite` only hands
  bot ids (3000000+) to the mod. Real players need the crew held on the server, and the invite, join, leave and
  kick messages pushed to both sides. Their shapes are not traced yet (pgos_client.dll, party code).
- The design spec lists open questions (party or lobby invite, what "crew" maps to).
- The second player has to be a scripted account: one game on this PC.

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
