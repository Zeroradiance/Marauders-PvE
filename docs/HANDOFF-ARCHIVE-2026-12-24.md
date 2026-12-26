# HANDOFF — resume here after a broken/lost session

> 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.

**Why this file exists:** sessions can die (transcript size cap, crashes). This is the
cold-start handoff — read this plus [`MASTER-PLAN.md`](MASTER-PLAN.md) and the project
continues without the old chat. Keep it updated in the same turn as any state change.

## Read first

0. **Step 0 — read-pass, automatic on every work item (fires on its own; user directive
   2026-12-23: no reminder should ever be needed):** the upstream AI docs for the system in
   question via the `AGENTS.md` router (`docs/notes/<system>.md`, `KNOWN_ISSUES.md`,
   `DECISIONS.md`, `docs/internals/`, `OFFLINE_AUDIT.md` for offline gates — they live
   upstream, fetch via gh or use `docs/UPSTREAM-DOCS-NOTES.md`); the decomp artifacts
   (`exe-re-specs/` in this tree; Kismet disasm + census on the `reverse-engineering`
   branch); and the mod's own existing patterns. Read BEFORE the first edit of the item.
1. [`HANDOFF.md`](HANDOFF.md) (this file) — in-flight state + how to run things
2. [`MASTER-PLAN.md`](MASTER-PLAN.md) — state, open lanes, standing rules, branch map
3. [`NATIVE-CONTROL-PLANE.md`](NATIVE-CONTROL-PLANE.md) — the in-game native plan
4. [`PORT-PLAN.md`](PORT-PLAN.md) — backend port status (rolling)
5. [`PLAYTEST-2026-12-22.md`](PLAYTEST-2026-12-22.md) — playtest run log

## How to run the game

- Dev clone + work home: `~/Projects/marauders/Marauders-PvE` (branch `rust-backend`).
- Launch modded: `python3 scripts/pvemode.py direct-run --sid save-1` (background; it
  installs UE4SS/Mods into the game folder and restores on exit).
- User-facing launcher: `launcher/launcher.pyw` (desktop entry `~/Games/MaraudersOffline/...`
  is an OLD copy).
- ONE game instance. Kill the RaidGame process tree before relaunching.
- Health checks: UE4SS.log shows `[PvEDirector] loaded`; auto-play drops the title ~8 s
  into boot; lobby ~15 s. Never long blind sleeps.

## In flight at this handoff (2026-12-24, ~05:00 local)

- **In-game UI door lane + pve-gui (2026-12-24 night; rust-backend tip 9edadd8a).**
  GBE overlay door PROVEN dead (game never loads steamclient64 offline, 8832f222).
  UE4SS C++ ImGui door: mod loads/draws/stable, but its popup surface was never
  *observed* — the 04:36 theory-(a) pass was blocked by the SDDM lock (KWin exposes no
  D-Bus window list; host xdotool is blind to sandboxed wine windows) and the shipped
  DX11 backend is silent by design; the earlier "never surfaced" evidence was a
  game-window crop, not a full desktop. Door DEFERRED, not closed: re-check = one
  full-desktop capture on an unlocked session with the game at splash/lobby.
  Theory-(c) carrier built: `crates/pve-gui` — contract lib (raid length/gate/female
  share, presence-based skip-intro, one-shot `bridge/auto_raid.txt`, schema-driven
  presets → the SAME `config/*.txt` + `bridge/*` files the mod reads; 5 tests green)
  plus the egui window behind the `gui` feature (eframe 0.27), compiles clean and
  smoke-ran 8 s. Identity/save-picker/GBE-toggle sections wait on the backend feeds.
  Ops notes from that boot: **UE4SS.log timestamps are UTC**; the launcher's `run`
  re-stages the whole UE4SS+Mods set and the repo's `config/UE4SS-settings.ini` by
  itself (hand-staging is redundant); the game folder keeps the staged offline layout;
  the game instance was closed cleanly ~04:39.
- **slice30 m1 + h3 dispatch mapping (2026-12-24, later that night).** m1 HTTP
  responder lane closed with a wire verdict: run42 shows the SDK accepting our
  AuthenticationRsp and progressing (kvdata×2 → group poll → auth retry) with NO
  dsm/ticket/wsproxy dials on either group fill — the acceptance wall is exe/BP state
  (slice31 §3o/§3p), so no more shape cycles on the stand-in lane; the red
  nakama-protocol group-fill test was fixed to pin the shipped rich crew fill (suite
  green). h3: saved C on the RE branch banked the receive-dispatch case table
  (`exe-re-specs/h3-receive-dispatch-mapping-2026-12-24.md`): 5 = channel message,
  10 = channel presence, 11 = error case, 14 = the case our handshake envelope rides,
  18 = NNotification vectors, 20 = NMatchmakerMatched; 12/32 not dispatched. Next
  bounded step: parser bodies FUN_18003a120/FUN_18003a1a0 + the game-registered
  listener, then the ws.rs push of the level-50 seed in the proven shape.
- **Native C++ control-plane spike** (lane 2):
  - Toolchain: portable llvm-mingw extracted at
    `~/Projects/marauders/toolchain/llvm-mingw-20261215-msvcrt-ubuntu-22.04-x86_64/`
    (`bin/clang++`, Windows x86_64 msvcrt target).
  - UE4SS source: `~/Projects/marauders/references/ue4ss-re-src` (from
    `UE4SS-RE/RE-UE4SS`; the old `UE4SS/UE4SS` repo is archived, docs-only).
  - Native-mod shape (from `cppmods/KismetDebuggerMod/src/dllmain.cpp` in that source):
    a Windows DLL exporting `start_mod()` / `uninstall_mod()` returning a
    `RC::CppUserModBase` subclass; headers under `UE4SS/include/`.
  - **Toolchain finding:** UE4SS.dll exports are MSVC-mangled AND their UEPseudo header
    submodule is private/deleted (empty mirror; binary-only releases) → the CppUserModBase
    native-mod route is blocked upstream; the ABI shim was rejected (MSVC vs mingw
    wstring layouts differ). CI workflow removed.
  - **Pivot + spike VERIFIED (2026-12-23):** control plane lives in our own extern-C DLL
    loaded via Lua `package.loadlib` (the door pvepatch/pvenet use in production).
    `native/pvecp.dll` loads + calls under the live game (UE4SS.log `control-plane:
    loaded, ping called` + `pvecp_native.log` beside the game). ABI rule: loadlib exports
    must be lua_CFunction-shaped (take lua_State*, return how many values pushed; return 0
    here — UE4SS exports no lua_* symbols, so a value can't be pushed back). Read-pass
    correction the same day: hook-bound concerns (splash/post-raid) stay thin Lua; the
    first whole-concern is hook-free logic instead.
  - **Concern 1 in code + VERIFIED (2026-12-23, a5167667):** pvecp.c owns `config/control_plane.txt`
    (settings store, seeded on first boot) + mirrors it to `bridge/cp_state.json`; `pvecp_cp_tick()`
    (zero-arg, 2 s beat) wired into main.lua onTick. Load test passed on the ~13:00 boot: mirror
    carried the settings echo, `pvecp_native.log` logged "settings store read, mirror written
    (changed)". Next native concern = F9/debug-menu glue absorption or /raid-ai talk.
- **PGOS wire lane CLOSED (verdict 2026-12-23, run36 third boot):** the third boot stayed
  auth-only through the 25-min window edge — exactly ONE `POST /auth/authentication` at
  13:00:13 and zero non-auth requests. With run35 (25-min stall) and run34 (group hops only
  pre-variant), three samples are exhausted: the exe dials auth once offline and never asks
  for anything else, so no answer shape the backend returns can move it past auth; the rich
  group fill was never observed; dll post-auth progression is boot-nondeterministic; and the
  exe-side LoginPGOS trigger never fires offline (t8d), so wire answers alone can't build the
  rail. The rail stays feed-based (`bridge/social.txt` → pvesocial.lua); the only documented
  lever for a vanilla exe-built rail is the dll-internal pgosproxy stub-route RE (slice31
  §3b/§3c, milestone-1 = cb vtable qwords), deprioritized — native RE work, not wire answers.
  Stop iterating stand-in answers; captures stay gitignored.
- **Save authority** (lane 7): saves API (c191cc1c) + Play-path switch (65397927) landed;
  START SERVER now passes `MARAUDERS_SAVES_DIR=backend/saves` under remote authority (local
  leaves the surface disabled); host-side raid settlement landed
  (`POST /saves/<id>/settle`, 5 tests in the crate's 107). The sender side landed in code
  the same day (concern 2: main.lua tally writer + pvecp settle_talk WinHTTP POST, DLL
  rebuilt; verification markers in NATIVE-CONTROL-PLANE.md) — pending live verification on
  the next raid. Remaining after that: the dedicated-client settle() no-op.
- **Live host restarted 2026-12-23 ~13:32 (PID 1716512, `backend/server.pid` fixed):**
  current binary with the saves API + settle + host-account seed
  (`MARAUDERS_SAVES_DIR=backend/saves`, `MARAUDERS_HOST_STEAM_ID=76561190000000000`).
  `backend/server.log` is live again — "host account seeded: steam id …" +
  `GET /saves/save-1/state` 200 — and `bridge/social.txt` carries
  `you=…|ONLINE|`, so the lane-4 seed is verified live. The old stale-socket-log note is
  void; the pgos wire truth remains the standin capture (`capture/pgos-wire-run35.log`,
  lane closed). The game dials nakama once per boot (auth + storage + buildinfo), so the
  running session's dial already happened against the old server; the next boot's dial hits
  the new one. The restart did not disrupt the running session (per-request connections,
  nothing held open).
- **Post-raid black screen: ROOT-CAUSED + FIXED + VERIFIED (2026-12-23).** Two layers. Layer 1
  (earlier fix, b262d48a): the reopen countdown sat AFTER the `MenuPlayerController_C` branch,
  which returns every tick — unreachable; moved inside the branch. That made marker 2 fire but
  the screen stayed black. Layer 2 (the real one, 3c7d5ab9): the user's exit is
  `ClientReturnToMainMenuWithTextReason`, and the game's own return-to-menu opens the end-match
  view (`SIGIS_EndMatch_C`, transient, inside the menu overlay's WidgetTree) on the menu world;
  offline its data and close flow never run, so the full-screen widget stays up over the lobby —
  the black. A console-only travel never opens EndMatch, which is why that cycle rendered; hiding
  the transient copies live brought the menu back; splash.lua's post-reopen probe now hides them
  (logged "hid 2 stuck end-match widget(s)"). Verified end-to-end 13:29 UTC: raid → user-path
  exit → menu renders (screenshot in docs/PLAYTEST.md trail). An unguarded bridge probe during
  the hunt AV-crashed the game (null read in UE4SS, upstream #133 family); saves quarantined to
  `capture/quarantine-save-run78/`. Every live probe from here is fully pcall-guarded.
- **New user report (2026-12-23): the space gate arrives timer is broken in offline raids;
  updated same day after investigation.** Driver = mods/PvEDirector/Scripts/raidtime.lua
  (writes gm.TimeTillEvacSpawn from config/gate_time.txt in the warmup — the file is absent
  on this install, so the game's own default applies, measured 600 s on Spaceport_01 — and
  rewrites Txt_SpacegateTimeArriveIn every frame). On a bridge-driven raid the countdown AND
  its "SPACE GATE ARRIVES IN" label DO render (13:39 UTC evidence, capture/shot-hud-raid.png),
  so the user's no-countdown raid went through a different path — next: reproduce via the PLAY
  button flow and diff the steps. Objectives genuinely missing ("RAID MISSIONS" header hidden,
  0/3 only): server/PGOS-gated data flow → host/backend-side feed per vanilla parity, not a
  widget hack. Title top bar = the game's MM_CoreMM_TabBtns in the offline hybrid (menu
  overlay open, MenuMain hidden); fixed via splash.lua titleBarPass() (collapse the bar while
  no page shows). Full detail in PLAYTEST.md's 2026-12-23 gate/objectives/title-bar section.
- **Lane 4 step 1 landed (2026-12-23):** host-account seed. `MARAUDERS_HOST_STEAM_ID`
  (config/env) idempotently ensures the host's steam account at boot through the generic
  Provider::Steam core, so the social feed has a local player instead of "no accounts yet".
  (Correction 2026-12-23: the game DOES dial nakama offline — the old server's final stdout
  shows per-boot `authenticate/steam` + account/getbuildinfo/getsteaminfo + storage writes +
  statChangeArray/masterstartfunction/inventory, auth timestamped identically to the pgos
  stand-in's. The seed's job is therefore not "replace a dead dial" but guaranteeing the
  anchor account exists before the first dial of a fresh store.)
  The launcher's START SERVER passes an optional `host_steam_id=` line from
  `bridge/server.txt` (save() now preserves non-port keys); the user's line is written on
  this machine (bridge/ is untracked runtime config). Step 2 landed the same day: the
  `you=` line now carries `NAME|STATUS|AVATAR_URL` and the friends-panel header shows the
  self (pvesocial.lua parses `you=`; seed carries one for parity). Step 3: the accepted
  friend edge flows through the native friend surface into the feed (test: request+accept
  flips the pair to FRIEND, `friend=Buddy|` appears) — crate at 110. Registration's native
  surface (email/username password cores) already exists in `account_http`. Remaining
  lane-4: the crew side of friends→crew (design pass 2026-12-23,
  `docs/CREW-SIDE-DESIGN.md` — game crew RPCs already backend-side; the
  invite/accept flip + `crew=` feed lines land together when the co-op leg is
  proven; no dead plumbing added). Lane 5 slice landed the same day: the backend's
  notification store now surfaces as `mail=SUBJECT` lines in the feed (newest first, pipes
  escaped) and pvesocial.lua draws a MAIL section in the friends panel (test
  `notifications_surface_as_mail_lines`; crate at 111). Lane 5 paper slice landed the
  same day: the console `announcement` setting surfaces as `news=` lines in the
  feed and a NEWS section in the friends panel (unguarded console `setting()` read;
  test `announcement_setting_surfaces_as_news_lines`; crate at 113) — the live
  host was restarted onto it (PID 1834632), so a set announcement shows without
  another restart.
  Chat deferred (channels landed backend-side but nothing writes them offline);
  cog stays local (native CP store). The 13:32 restart picked up saves +
  seed; a second restart (13:37, PID 1733157) made the live binary mail-capable.
  A third restart brought the live host
  to HEAD (`e47d490d`, PID 1834632): the apiKey + news slices are live; the api key
  stays disabled until `MARAUDERS_CONSOLE_API_KEY` is set, and the feed gains no
  `news=` lines until the `announcement` setting is written.
- **Lane 8 bridge-wiring check (2026-12-23):** the `/raid-ai` wire is complete
  server→daemon — `pve-bridge` owns the session (open/tick/close), writes fresh brain
  starts into the bridge folder's `steps.txt` (deduped per slot), and drains `feed.txt`
  perception lines back to the backend (live-verified 2026-12-22, `evidence/`). The
  mod-side half is deliberately thin: `mods/PvEBridge` is still the RE/dev bridge
  (cmd.txt/out.txt); its `steps.txt` consumer + `feed.txt` writer wait on in-game action
  execution (AllActions CDO rules landing in game), so no dead plumbing was added.
  Lane 8's remaining half is the settings surface itself (native CP + launcher fields
  for bots/server/upscaler), not the wire.
- **Door v2 — UE4SS tab mechanism (2026-12-24, 11:45):** v1 assert (`imgui.cpp:6298
  g.WithinFrameScope`) root-caused to cross-thread draw (on_update program thread vs GUI
  backend frame lifecycle); v2 registers the options page as a DebuggingGUI tab
  (`register_tab`, commit 46dc0f3e, CI run 51567680927). v2 DLL staged + relaunched:
  UE4SS.log shows "DOOR: PveOptionsDoor up, tab registered"; full-desktop capture shows
  the "PvE Options" tab in the DX11 Debugging Tools tab bar (Console/Live View/Watches/
  Dumpers/BP Mods/PvE Options), no assert dialog, game healthy at title + lobby (~64fps).
  DX11 GUI backend CONFIRMED surfacing (supersedes the 04:40 "never observed" status).
  Render functions run only on the selected tab (GUI.cpp:179-185). Door CONFIRMED LIVE:
  user clicked the tab (screenshot) — the page renders "door test v2 (tab)" + a
  "write proof" button inside the tab, no assert, game healthy. F8–F11 retirement and
  the real settings sections are unblocked behind this tab; identity/save-picker sections
  still wait on backend feeds.
- **GBE overlay door REOPENED (2026-12-24 ~11:50).** The "proven dead" verdict above is
  superseded: backend/linux_launch.log shows the game loading the emulated steam client
  (`SteamAPI_Init(): Loaded 'C:\steamemu\steamclient64.dll' OK`), the prefix has
  C:\steamemu\steamclient64.dll staged, and steam_settings/configs.overlay.ini carries
  `enable_experimental_overlay=1` (launcher gbe_steam writes it every boot). The old marker
  test can't fire on a staged release GBE DLL, so "no marker" proved nothing. Synthetic
  SHIFT+TAB capture was inconclusive (the key lands on the focused non-game window); the
  decisive test is one physical SHIFT+TAB with the game window focused (hold ~2 s, the
  overlay polls key state). Until then the UE4SS tab stays the fallback carrier only.
- **Rust launcher window grown into the settings carrier (~12:25).** crates/pve-gui now has
  the schema-driven "PvE settings" editor: every F10 tab/row from config/settings_schema.json
  (clamped to range+step, deltas-only writes to config/ai_tuning.txt exactly like
  launcher/settings.py), your-preset save/load in config/ai_presets.txt, plus the raid
  conditions that were already there. Dark Fika-grade visual pass (launcher_visuals, bigger
  viewport, retitled "Marauders PvE Launcher") — user directive: the launcher should be as
  pretty as the Fika launcher; this Rust window is that lane and retires launcher.pyw once it
  can start the game end-to-end. Root fixed to the repo config/ (game_path.txt is the launch
  bridge, not the settings root — the game folder has no config/). 9/9 lib tests pass,
  including a shipped-schema parse test; egui bin type-checks; window verified live on the
  desktop (captures in session tmp only, never GitHub).
- **Our launcher is the entry now (2026-12-24 ~12:30).** The pve-gui window grew a hero bar
  with the one big orange PLAY (old launcher's own palette: #FF8A24 on #0B0D10, Fika shape),
  which spawns `pve-launcher run` (stand-in backend, save pick, staging, game) with a
  one-instance guard. Release binaries built (`target/release/pve-gui` + `pve-launcher`) and
  `~/Desktop/MaraudersPvE.desktop` re-pointed from `python3 launcher/launcher.pyw` to the
  release window. launcher.pyw stays on disk for the not-yet-ported screens (CO-OP host box,
  LINUX page, report/update, save-management UI) until the Rust window covers them.
- **Launcher window rebuilt Fika-structure (2026-12-24 ~12:40).** main.rs rewritten to mirror
  Fika's frontend shape in egui: left side nav (Home/Server/Saves/Settings/About) + card pages
  on the old PvE palette (#FF8A24 on #0B0D10), verified live by desktop capture (captures in
  session tmp only, never GitHub). The Server page mirrors launcher.pyw's show_server()
  contract exactly: config/settings.json backend address + ports, START/STOP spawning
  target/release/nakama-server with MARAUDERS_SOCKET/CONSOLE/PUNCH_PORT env, backend/server.pid
  + backend/server.log, save-authority checkbox writing config/save_authority.txt. Saves page
  lists backend/saves with Use buttons (active_save.txt); Settings keeps the schema-driven F10
  editor, raid conditions and presets. egui 0.27 API quirks fixed along the way (Frame::none /
  .rounding, single-arg card closures, filter closure types). 9/9 tests, release build,
  screenshot-verified on the desktop.
- **Launcher polish pass (2026-12-24 ~12:45).** Visual finish raised toward the Fika grade:
  side-nav rows got hand-painted egui icons (home/server/saves/settings/about) with hover
  states, cards got drop shadows + orange title ticks, Home got a hero panel and rounded
  status pills. Screenshot-verified. Note: synthetic pointer clicks do NOT land on this
  Wayland-composited window (two attempts, identical captures) — physical clicks are the
  real test; do not treat synthetic-click failures as a UI bug.
- **Co-op + Linux pages ported; background texture on the background layer (~12:52).** The Rust
  window now carries the old launcher's remaining headless screens: Co-op (host toggle ->
  config/coop_host.txt; addresses via `hostname -I`; JOIN -> coop_last.txt + coop_join.txt +
  launch) and the LINUX page (Proton picker scanning steamapps/common + compatibilitytools.d,
  prefix/args/env -> config/linux_*.txt, PLAY WITHOUT STEAM, second copy via
  `scripts/pvemode.py joiner-run`). Visual richness pass: user pointed at Fika's background
  image + transparency; their repo has NO LICENSE file so their art is not copied — instead a
  procedural noise texture drawn once on egui's background layer (`ctx.layer_painter(LayerId::
  background())`), with translucent glass cards. GOTCHA: painting the background from inside a
  panel's closure covers the side nav (the central panel's opaque paint lands over the nav's
  widgets) — the background layer is the only correct hook; a per-panel glow-circle stack also
  banded badly and was removed. Save management (new/rename/copy/import) and report/update stay
  in the old launcher until the saves.py/report.py -> Rust lane.
- **Saves lane: save management ported to Rust; window art from the repo's own assets (~13:10).**
  `crates/pve-gui/src/saves.rs` is a faithful port of `launcher/saves.py` (same on-disk
  contracts: backend/saves/<id>/state.json+meta.json, LIVE copy, active_save.txt, stash_rows.txt,
  crew.lua slots, before-last-raid undo, zip backup/import, remote-authority fetch/upload with
  local fallback). 12 unit tests pass. The Saves page now has New save (name/rows/gear/money),
  per-save Use/Rename/Copy/Export/Undo/Delete, and Import (zip/folder/old install). `backend/
  seed.json` fetched from upstream (the anonymous account the stand-in's new_state() builds from).
  Visual richness closed with the repo's OWN committed art (assets/ README: made for this
  project): `loading/backdrop.png` paints the whole window cover-fit and darkened, `menu/logo.png`
  heads the nav, `menu/hangar_vanquisher.png` sinks into the hero at gray(42); card glass alpha
  215 -> 175 so the art reads through. GOTCHAs: serde_json 1.0.157 `Map` is NOT generic (String
  -> Value only) — item maps are BTreeMap; this registry mirror carries zip 9.x (start_file takes
  `FileOptions::<()>::default()`); the crates.io mirror and cargo need `LD_LIBRARY_PATH` cleared;
  the window must launch with WAYLAND_DISPLAY unset or xdotool/spectacle can't see it; PVE_GUI_PAGE
  env picks the start page for screenshot verification (synthetic clicks never land).
- **Report + update lanes in Rust; launcher clean pass (~13:20).** `report.rs` ports report.py
  (tail 4MB of logs, scrub home paths/usernames/steam ids/player names, newest crash from
  LOCALAPPDATA within 3 days -> Desktop zip); `update.rs` ports update.py's check half (ureq ->
  GitHub releases/latest, build_key public-test-YYYYMMDD.N compare); About carries the "Updates"
  and "Report a problem" cards. 16 tests green; live check answered public-test-20261218.68 =
  installed. User verdict on the 13:10 art pass: cluttered — `hangar_vanquisher.png` contains the
  game's own hangar UI and `backdrop.png` has the MARAUDERS title baked in, ghosting behind cards.
  Clean pass: ship photo and backdrop dropped (solid-ink window; the logo keeps the branding),
  "our launcher" stripped from all UI copy, cards alpha 235. Screenshot-verified Home + About.
  GOTCHA: the pve-gui bin is behind `required-features = ["gui"]` — plain `cargo build -p pve-gui`
  prints Finished and silently skips the binary; always build `--features gui`. User flagged
  ydotool (ReimuNotMoe/ydotool) as Wayland-native input for KDE — candidate for driving the game
  (the SHIFT+TAB verdict) where synthetic X events don't land. Native Wayland VERIFIED (~13:17):
  eframe 0.27 renders fine under KWin and the desktop icon already launches natively — drop
  `env -u WAYLAND_DISPLAY` from normal launches; keep the XWayland trick only when xdotool has to
  see/move the window. Game taskbar icon gap: a direct umu-run launch lacks the identity Steam
  adds; fix = desktop entry with StartupWMClass (class string via xprop during the next game
  session) + Icon=steam_icon_1789480 (Marauders' Steam app id, taken from the launcher's own
  desktop icon). Server page split into two labeled cards (13:20): "Server on this PC" (ports +
  START/STOP + status) and "Server on another machine (remote)" (address + dedicated-mode saves) —
  user asked for both hosting types to be visible; screenshot-verified. The app-menu entry
  `marauders-offline.desktop` (was the old python launcher + missing .ico) now runs pve-gui with
  the Steam icon. Dev tools page grew a Logs card: buttons open `backend/last_game.log` (the
  UE4SS log saved on exit — the game folder resets to stock so the log never stays there; hunting
  it in the game folder wasted a whole session 2026-12-24) and the game's `pvecp_native.log`,
  via xdg-open.
- **Custom window bar + decorations option (~13:30).** A top strip carries — / □ / ✕ (egui
  ViewportCommand Minimized/Maximized/Close, applied by egui-winit on the X11 backend); Settings →
  "Window" card toggles `config/decorations.txt` ("frame"/"none") and sends
  ViewportCommand::Decorations. Desktop entries now run the launcher under XWayland
  (`env -u WAYLAND_DISPLAY DISPLAY=:0 ...`) because winit 0.29's Wayland backend no-ops
  minimize/maximize/decorations. OBSTACLE (evidence pass, not cycling): the OS title bar stays on
  this KDE anyway — winit's X11 set_decorations writes _MOTIF_WM_HINTS but KWin ignores it for
  these windows, and a kwinrulesrc rule (titlebarrule 0 and 1, exact wmclass pve-gui) plus
  `dbus-send org.kde.KWin reconfigure` did not remove the frame on the tested build; the dead rule
  was removed from kwinrulesrc. The user's ask is therefore delivered as: our buttons + the toggle;
  the compositor-owned title bar remains until a KDE-side setting (Special Window Settings) is
  found that actually works.
- **Updater install lane COMPLETE (~14:00).** pve-gui About → Updates now has INSTALL LATEST:
  fetches the release zip + any stale deps parts (per-file SHA-256 vs GitHub's digest, damaged
  downloads deleted), installs in place under `MaraudersOffline/`, protects player data (KEEP:
  config/ except mods.txt + UE4SS-settings.ini, bridge/, backend/saves/, backend/state*.json,
  cover/), backs up every replaced file to a temp dir and rolls back on any mid-install failure.
  Port of launcher/update.py's install half into crates/pve-gui/src/update.rs (sha2 added to
  Cargo); 20 unit tests green incl. keep/install/reject/stale. Gotcha re-confirmed: the bin lives
  behind `--features gui` — plain `cargo build -p pve-gui` silently skips it.
- **ydotool installed by the user (~14:00)** for Wayland-native input injection (uinput-level),
  the door to driving the game / testing the GBE SHIFT+TAB overlay on this KDE. Daemon start +
  overlay verdict is the next lane.
- **GBE SHIFT+TAB overlay VERDICT (~14:10): dead as a carrier.** ydotool daemon up
  (`systemctl --user enable --now ydotool.service`, socket /run/user/1000/.ydotool_socket,
  /dev/uinput already ACL'd to the user). Game launched via `pve-launcher run`; the game window is
  native Wayland (Wineland Proton) — xdotool cannot see it at all. ydotool PROVED to drive the
  game: a uinput click focused it and an F9 tap opened our debug panel. With injection proven,
  SHIFT+TAB held ~2 s twice (clean menu + with panel open): the GBE overlay never opened, even
  with the emu steamclient loaded and enable_experimental_overlay=1 written. Carrier decision:
  F8–F11 stay on the existing UE4SS in-game menus; the overlay-extension plan
  (docs/INGAME-OVERLAY-PLAN.md) is blocked pending a root cause for why the overlay never presents.
  Gotchas: negative ydotool relative moves need `--`; `pkill -f <pattern>` self-matches the shell
  (bracket pattern instead); game folder restored to stock after close (verified dwmapi.dll gone).
- **Overlay root causes FOUND (~14:00), fix in flight — supersedes the dead verdict above.**
  #1: the emu resolves its INIs from its OWN dll dir (`C:\steamemu\steam_settings`), not the game
  exe dir (settings_parser -> Local_Storage::get_game_settings_path = library dir); the old
  launcher wrote the overlay ini beside the exe where the emu never sees it. Fixed in
  pve-launcher f77289ab (door files written into the prefix steamemu dir every boot).
  #2 (silent-diagnostics root cause): the wine loader never runs C++ static initializers for the
  emu PE — wine module trace shows DllMain START/END but zero ctor-side activity, no
  GBE_LOAD_MARKER, no STEAM_LOG; the cross toolchain's linker drops the init list (PE has no
  .ctors). The global `dbg_log` therefore kept an EMPTY filepath and every PRINT_DEBUG write
  silently went nowhere. Fixed in gbe_fork_src: lazy function-local logger (`dbg_log_instance()`,
  guard-initialized on first use) + load marker written from DllMain itself.
  Tooling notes: DLL build needs `make config=release_x64` (workspace Makefile defaults to
  debug_arm64 and dies on protobuf headers); `config/linux_env.txt` now carries
  `WINEDEBUG=seh,module,err`, wine loader trace lands in backend/linux_launch.log; the game's
  stderr is NOT otherwise captured anywhere; the launcher restore DELETES C:\steamemu on close,
  so rescue STEAM_LOG out of the prefix before closing the game.
- **Carrier RESOLVED 2026-12-24 ~17:00 — v4 = MSVC CI build of the UE4SS register_tab overlay, LIVE.**
  Verdict chain: GBE emu overlay dead upstream (Detanup01/gbe_fork#652); v1 vendored
  ingame_overlay crashed the game during renderer detection (crash_2026_12_24_15_31_36.dmp);
  v2/v3 locally llvm-mingw-built DLLs crashed even fully idle (three dumps, identical
  execute-AV 0x14c0dd0) while MSVC-built mods stayed stable; door-only soak passed 3.5+ min.
  v4 mirrors the door's exact proven MSVC shape (real UE4SS headers, linked register_tab,
  widgets-only tab page, GetAsyncKeyState SHIFT+TAB toggle, no keyboard hook) and builds via
  `.github/workflows/cppmod-pveoverlay.yml` (MSVC on windows-latest, same recipe as the door).
  Live at 17:01: UE4SS `Starting C++ mod 'PveOverlay'`, bridge/pveoverlay.log shows
  `dll attached` / `mod door alive` / `tab registered`, game stable at the main menu, no new
  dumps, and the `Marauders Overlay` tab is present in the UE4SS tab bar. Tab CONTENT only
  draws when the tab is selected (GUI.cpp:204 BeginTabItem gate) — panel proof needs one tab
  selection click; on this KDE ydotool keyboard injection lands but absolute pointer moves do
  not (relative-only; the physical mouse works — the user clicked the door tab before).
  The UE4SS window's open/close key is **Ctrl+O** (`Debug.ToggleGUIKey` default `O` +
  hardcoded Ctrl modifier, UE4SSProgram.cpp:1013) — it can NOT be rebound to SHIFT+TAB in the
  shipped DLL, so SHIFT+TAB stays the panel show/hide key inside the selected tab. Injected
  keys go to the focused window; the game must be focused first (user click).
- **v6 ROOT CAUSE of "SHIFT+TAB does nothing while the overlay is open" (2026-12-24 ~17:20):**
  opening the DebuggingGUI window steals keyboard focus from the game surface, and the v4/v5
  toggle polled `GetAsyncKeyState` on the game surface — blind while the overlay window has
  focus, so the user's presses landed on the window and never toggled. v6 reads the keys from
  the same imgui backend that feeds the focused window (`ImGui::IsKeyDown` for SHIFT+TAB and
  Backslash), adds Backslash as a game-untouched backup key, timestamps every log line, and
  makes the hidden state a single bright line. Commit aeb56748, CI green, staged as
  `mods/PveOverlay/dlls/main.dll`; lands on the next game launch (launcher re-stages repo mods).
- **v7 user-configurable toggle keys (2026-12-24 ~17:30):** the mod reads
  `config/overlay_keys.json` (`overlay_primary` = [mod, key], `overlay_secondary` = [key];
  fail-safe defaults shift+tab / backslash if missing or bad) on first render and the panel
  text shows the configured names. Launcher dev-tools section to edit it = next lane.
- **RAID FPS-8 ROOT CAUSE (2026-12-24 ~17:26): PveNativeSpike left on.** The Dec-23 ship-shop
  observation spike registers ProcessEvent PRE/POST callbacks with NO gate: every ship-named
  func/owner (all raid ship pawns + turrets, every frame) built two GetFullName strings + a
  hex dump and sent a record on the game thread. UE4SS.log looked "quiet" by line count only
  because records concatenate without newlines (27 MB in 1481 lines; SPIKE2 burst = one
  physical line). Director stats agreed: 4 frames in 11 s, worst gap 2844 ms. Same class as
  the earlier left-on Lua debug tools. Fix: `config/mods.txt` PveNativeSpike : 0 (launcher
  copies it to the game Mods dir at boot, main.rs:605 — lands next launch). Standing rule:
  diagnostic mods must ship gated or off; launcher dev-tools toggle section is the permanent
  home for these (user directive 2026-12-24).
- **RAID FPS BASELINE (2026-12-24 ~17:50): PvEDirector per-frame Lua, raid-state-only.** With
  the spike OFF the raid still runs ~10 fps while the same code runs ~117 fps in the lobby;
  the director's own stats show every frame >50 ms of tick time (~97 ms avg) but the measured
  sections total only ~200 ms per 10 s — the cost is unsectioned. The unsectioned remainder is
  the raid-only per-frame block AFTER the head (aim/damage/cover, fx/mags/ragdolls,
  space/minimap, rivals/interiors) — it runs every frame in raids, never in the lobby. TEMP
  timers now cover the WHOLE onTick in 10 segments (A-D head, E-H raid block, I-J tail) writing
  bridge/unsec.log every 5 s; one instrumented raid pinpoints it. UN flush was originally
  f:write(fmt,...) which glues the numbers (no substitution); now string.format. First win shipped:
  splash clickPlay keep-alive gated off in raids — its FindAllOf/FindFirstOf keep-alive was 20
  full-heap scans per 10 s (~65 ms each) in raid worlds where the widgets don't exist. GOTCHA: the game's internal clock
  runs ~1 h behind system time — UE4SS.log/profile timestamps are NOT system time.
- **GBE "create pipe failed" boot blocker + fix (2026-12-24 ~19:20, corrected same night):** every
  boot from 18:53 on loaded the emu steamclient ("[S_API] ... Loaded 'C:\steamemu\steamclient64.dll'
  OK") but the real steam_api64.dll then failed "[S_API FAIL] ... create pipe failed" → "Unable to
  enable SteamAPI" dialog. First fix attempt (12cdc56f: prefer extracted release, drop overlay ini)
  FAILED — the 18:10 boot used the extracted DLL and still hit the fail, killing the DLL-swap theory
  (the ca622990 "pass" was never proven dialog-free). The wine trace then showed the real sequence:
  after the in-process steamclient64 attaches, the shim does LoadLibrary("steamclient.dll") → NULL
  ("Skipping file search") → FAIL. Every steamclient.dll on this PC is 32-bit; a 64-bit game can
  never load one. Fix: stage the 64-bit emu build under that name (C:\steamemu\steamclient.dll) and
  patch the registry's SteamClientDll to match (kept; the 18:15 boot proved wine does NOT resolve
  this name from the reg — the lookup is search-skipping); the old 32-bit line is
  backed up to backup/gbe_steamclient32_reg.txt and restored on exit. Overlay ini writes stay
  removed (dead carrier), and every boot logs "GBE: emulator DLL source:". The reg patch alone did
  NOT clear the wine "Skipping file search" NULL — that lookup only sees already-loaded modules —
  so native/pvecp.c now preloads C:\steamemu\steamclient.dll from a DllMain helper thread (the
  door is loadlib'd by UE4SS at mod init, ahead of the game's Steam check); rebuilt pvecp.dll
  carries the wide string, verified. The preload also lost the race (the game's Steam check runs
  before any UE4SS door loads), so the real fix landed: **steamshim wiring** — the Rust launcher had
  never ported the user's 2026-12-22 decision (option 1) to replace steam_api64.dll; every boot left
  the REAL shim in place and its pipe step failed. folder_offline now copies native/steamshim.dll
  over both steam_api64.dll copies (Steamworks Steamv147/Win64 + game Binaries/Win64), folder_online
  restores them from backup. The shim's non-zero SteamInternal_ContextInit makes the exe skip
  SteamAPI_Init entirely, so the dialog cannot appear. Built via `build.sh steamshim` (llvm-mingw);
  exports (CreateInterface, SteamAPI_Init, ContextInit, …) verified in the binary.
  **2026-12-24 ~19:35 closure of the "same error" report:** the 18:32 boot the user still saw the
  dialog on ran a PRE-FIX binary — its log says "steamshim: 1 ... swapped" with no steam_api backup
  written, i.e. it swapped only the game Binaries copy. Wine's loader trace proves the exe's PE
  import resolves `steam_api64.dll` to the *Steamworks-dir* copy
  (`RaidGame\Binaries\Win64\..\..\..\Engine\Binaries\ThirdParty\Steamworks\Steamv147\Win64\`), so the
  Binaries copy is a decoy and the real DLL is what failed. The two-copy swap binary existed on disk
  since 19:28 but was never PLAYed. Fixed build (19:35) also gained an idempotency guard: a copy that
  is already byte-identical to the shim is counted, never backed up as the "original" (the 18:32 boot
  had destroyed the Binaries original without backing it up; reconstructed
  backup/steam_api64_bin.dll.original from the still-real Steamworks original, same 290,768 B file).
  Next PLAY must swap BOTH copies (log: "steamshim: 2 ... swapped") and the exe should then load the
  shim from the Steamworks path and show no dialog.
  **2026-12-24 ~19:55 REVERSAL (7d5eb256):** the 2/2-swapped, verified boot STILL showed the
  "Unable to enable SteamAPI" box with ZERO S_API pipe failures — the box is the exe's login gate
  reacting to the shim (null responders / no real Steam story), not the pipe failure. slice31 §3r
  had already parked this lane (runs 25-26 hit the same box WITH this shim; run27 proved the boot
  with the REAL dll + host Steam client + Proton bridge). Reverted: the launcher no longer swaps or
  stages the emu by default (PVE_STEAM_EMU=1 gate); folder_offline self-heals prior emu staging
  (reg restore + real files back). The dialog only goes away when the host Steam client is running
  at PLAY time — the emu lane stays parked.
  **2026-12-24 ~20:00 PROXY LANE (user decision: "simply run steam that defeats the purpose" —
  offline without Steam is the goal):** native/steamproxy.c is a thin forwarder that loads as
  steam_api64.dll. Its DllMain preloads C:\steamemu\steamclient.dll (the GBE emu under the name the
  pipe step's search-skipping LoadLibrary can see, because Wine only sees already-loaded modules)
  at process attach, then loads the real dll staged as C:\steamemu\steamreal.dll and forwards all 17
  exports. Launcher default lane now = gbe_steam staging + proxy_lane (real copies backed up, proxy
  placed in both game copies); PVE_REAL_STEAM=1 restores the host-Steam config and self-heals. The
  open question for the next PLAY: the exe's login gate rejected the shim's FAKED story; the real
  dll talking to a live emu pipe presents a complete logged-in story, so the gate may accept it.
  **2026-12-24 ~20:00 FIRST PROXY BOOT FAILED ON A SWAP MISS:** S_API pipe-failure lines present
  (emu loaded via registry, "Loaded 'C:\steamemu\steamclient64.dll' OK", then "create pipe failed")
  and NO steamproxy.log — the forwarder never loaded. Cause: steamworks_dir() joined `Win64`
  directly under Steamworks, but the exe loads `Steamworks/Steamv147/Win64` (its own relative-path
  string + wine trace); only the wrong copies (Steamworks/Win64 + the Binaries decoy) were swapped.
  Fix: steam_api_copies() walks the WHOLE Steamworks tree for steam_api64.dll, and the emu is also
  staged as `steamclient.dll` in the prefix's system32 (the optiscaler/umu-style prefix injection the
  user named) — a bare-name LoadLibrary("steamclient.dll") searches system32 too, so the pipe step
  finds the emu under either LoadLibrary semantics.
  **2026-12-24 ~20:10 SECOND PROXY BOOT: race WON, pipe STILL failed — the additions were the
  poison.** steamproxy.log shows the preload AND the real dll loaded; wine shows
  `LdrGetDllHandleEx L"steamclient.dll" -> 00006FFFF8820000` (the preloaded emu) and THEN
  "create pipe failed". The 03:12 passing boot (ca622990, lobby 60-80 fps) had NO proxy and NO
  system32 copy: there the pipe step's bare-name lookup found nothing and fell back to the
  correctly loaded steamclient64 client; with a module present under that name it takes the wrong
  client handle and fails. VERDICT: default lane = reproduce 03:12 exactly (real steam_api64 in
  every copy + registry -> C:\steamemu emu + emu steamclient64 in Binaries + steam_settings beside
  the dll), and it first undoes the 20:05 staging (system32 emu deleted, real api restored, stock
  registry restored before gbe_steam re-stages). GBE fork docs read in full 20:2x: the loader
  (ColdClientLoader) + GameOverlayRenderer64 + extra_dlls DRM patch + new_app_ticket=1 remain the
  documented next doors if 03:12 regresses; regular/x64/steam_api64.dll (emu's own api, no pipe
  step) is the untested standard-mode door.
  **2026-12-24 20:21 THIRD BOOT: the dialog was a leftover proxy copy, not the lane design.**
  Wine trace: the exe loaded `Steamv147/Win64/steam_api64.dll` and that copy was STILL the 20:05
  proxy (167,424 B): it preloaded `C:\steamemu\steamclient.dll` (emu at 00006FFFF8820000) then
  looked for `C:\steamemu\steamreal.dll` -> `c0000135` (gone after the undo) -> SteamAPI gate ->
  exit 255. UE4SS came up because dwmapi is staged by folder-offline independently. The old undo
  restored copies only from `backup/steam_api64_bin.dll.original`, which an earlier run had
  consumed — the 20:09 restore touched Binaries + Steamworks/Win64 and missed Steamv147. Fix
  (post-ead98825): the default lane now resolves the real api from a known source (repo backup
  first, else the first copy that is neither proxy nor shim), fixes every mismatching copy across
  steam_api_copies + the three explicit known paths, then READS BACK and asserts every copy
  matches before booting ("steam_api64.dll N copy/copies verified real"). The leftover was also
  repaired on disk by hand (cp Binaries -> Steamv147) at 20:25.
  **2026-12-24 20:28 boot — STILL exit 255 + the dialog, with the full proven staging in place.**
  That boot ran the fixed launcher (c162b671 + 84df4131): all three steam_api64 copies real,
  C:\steamemu re-staged with the emu under both names, registry pointed there, emu steamclient64
  in Binaries; the exit settle then restored the stock registry and deleted C:\steamemu (so the
  post-boot on-disk state looks "clean"). The SteamAPI box appeared anyway. The user halted the
  loop at ~20:2x to consult another assistant. NEXT EVIDENCE for whoever picks this up: in
  `backend/linux_launch.log`, the wine-trace section between the PREVIOUS "the game exited" line
  and the last one (line 16294 as of 20:28) — grep `build_module loaded` / `Failed to load` /
  `warn:` to see whether the real api loaded the emu from C:\steamemu and where the pipe step
  failed. Unverified suspect: the 03:12 passing boot ran through the pvemode.py lane, not
  pve-launcher — compare the lanes (WINEDLLOVERRIDES, UE4SS-settings.ini, steam_settings beside
  the emu vs beside Binaries' steamclient64, prefix ActiveProcess registry keys, stand-in server
  timing). The emu/shim/proxy doors are exhausted as staged; the GBE-documented doors (loader
  ColdClientLoader, new_app_ticket=1, regular/x64 api) remain untested.

## Standing rules (do not re-derive)

- All tooling in Rust; docs + commit + push as we go; push ONLY to the Zeroradiance fork;
  never push to upstream HaywireHayley/Marauders-PvE.
- ONE game instance; the agent may launch/close/drive it autonomously.
- Vanilla parity: backend answers the gating service; no mod widget hacks; upstream Lua
  untouched (sync = file-level overlay, never git merge).
- Before touching a system: read upstream `AGENTS.md` / `AI_DESIGN.md` /
  `docs/KNOWN_ISSUES.md` / `docs/notes/` / `docs/internals/` + decomp artifacts + existing
  mod patterns first — AUTOMATICALLY at the start of every work item, not when asked.
- Keep sessions lean; update these docs in the same turn as any change.
- Config shared across launcher/backend/Lua is JSON (user directive 2026-12-23): migrate the
  existing line-based stores (gate_time.txt, raid_length.txt, control_plane.txt, ...) with a
  read-both fallback; no new .txt config stores.
- Why thin Lua still exists (do not re-derive): the UE4SS C++ mod route is blocked upstream
  (UEPseudo gone); our extern-C loadlib door has no lua_* symbols, so C exports cannot own
  widget hooks; hook-bound UI work stays thin Lua until native hooks land
  (NATIVE-CONTROL-PLANE.md). Upstream Lua stays Lua forever (file-level sync).