# Playtest walkthrough — the Rust backend

This is how to play Marauders against **our own server** instead of the
official backend. The whole thing is two windows and one game launch.

## How it fits together (30 seconds)

- The game's backend calls leave the game through `pvenet.dll` (in the game's
  `native/` folder). It rewrites them to go to `127.0.0.1:7350`.
- Our Rust server (`nakama-server`) listens on `7350` and speaks the same
  protocol, so the game treats it like the real backend.
- The old Python backend (`nakama_standin.py`) is retired for this. The game's
  normal launcher tooling checks port 7350 first: if **our server** is already
  running there, it does not start the Python one. So the rule is simply:
  **start our server first, then launch the game.**

## Steps

1. **Start the server** (keep this window open — it logs every request the
   game makes):

   ```sh
   cd ~/Projects/marauders/Marauders-PvE
   ./target/release/nakama-server
   ```

   If you ever change backend code and need to rebuild first:

   ```sh
   env -u LD_LIBRARY_PATH cargo build --release -p nakama-server
   ```

2. **(Optional) health check** — replays the game's real request sequence
   (login, account, storage, lobby profile, stat sync, leaderboards) against
   the running server:

   ```sh
   ./target/release/playtest_smoke
   ```

   You want `11 of 11 steps passed`. If a step fails, that step's line tells
   you what the server answered.

3. **Make sure port 7350 is ours, not a leftover Python backend:**

   ```sh
   ss -tln | grep 7350
   ```

   The owner should be `nakama-server`. If a `python3` process holds 7350,
   stop it (`kill <pid>`) and start the server again.

4. **Launch the game the normal way** (the offline launcher / Steam launch
   options). The menu should load and log in; raids play as usual.

5. **What to look at in game:** the main menu appears and accepts your login,
   a raid starts with your gear, and after a raid your stats sync (the server
   window shows the storage/leaderboard writes).

6. **If something breaks:** copy what you saw in game and paste the server
   window's output. The server logs every request, so it shows exactly where
   the conversation with the game stopped.

## What is deliberately different (known, not bugs)

- **Login is offline-steam:** the server trusts the game's presented Steam id
  (no real Steam ticket verification) — correct for a self-hosted private
  server.
- **Fresh start:** our server starts with empty profiles. Gear/stats from the
  old Python backend's saves are not migrated (a later task).
- **17 secondary features stay stubbed** (tournaments, Twitch pairing, kick
  reports, mailbox push). The core loop — login, menu, stash, raid, stats,
  leaderboards — does not touch them.
- **Console dashboard** (port 7351) needs `MARAUDERS_CONSOLE_PASSWORD` set to
  log in; without it admin login is disabled on purpose.

## Verified state (2026-12-22)

`playtest_smoke` passes 11/11 against the release server on a clean boot:
healthcheck, steam authenticate (offline path), get account, storage write,
storage lists (inventory + public), `masterstartfunction` profile payload,
`statChangeArray` accumulation, `getbuildinfo`, and leaderboard writes for
`TotalSP`/`TotalXP`. Workspace suite green (100 nakama-server + 32 nakama-auth
tests), new code clippy-clean.

## Session 2, 2026-12-22 — launch-cluster fix verified, raid loaded, upstream sync

- **6157e6b verified offline:** the launch cluster (MODE/REGION + party slots +
  launch button) now shows; `matchmaking-area show attempt ok=true area=valid`
  on both lobby paths. Evidence: `shot-offline-lobby-launch-cluster-visible.png`,
  `shot-offline-launchbtn-ready-closeup.png`. Cosmetic follow-up: the shown button
  renders "READY" while the relabel log fires on an instance the shown widget doesn't
  use — relabel the shown instance next.
- **Raid launched offline:** READY click → matchmaking → Space_Solo_01 → listen
  server UDP 7777 → "LOADING THE SECTOR" → on foot inside the station. The historical
  "start matchmaking crashed" bug did not fire on this route.
- **New bug:** after leaving the raid the viewport renders pure black at full frame
  rate while the mod keeps ticking and the backend idles — menu widgets rebuilt, so
  it's the menu-reload-picks-up-a-dead-world family (issue #133 comments). Evidence:
  `shot-offline-post-raid-black.png`, UE4SS.log 07:38:48–07:39:30 UTC.
- **2026-12-23 follow-up (black screen survives the reopen fix):** b262d48a made both
  markers fire, the re-open logged ok=true — and the menu still never came back. Live
  probes of the black state (bridge): exactly one transient SIGIS_MainOverlay_C
  ("In Game Overlay Menu") reading visible=true, live MenuMain reading visible=true,
  viewport black; `gi:GetInGameOverlay()` returns none. Forcing SetVisibility+
  AddToViewport on that overlay, creating a fresh overlay on the current player
  controller, re-adding at z=100, and `r.SetRes` all changed nothing — while the raid
  world and the engine loading screen render fine. So what's dead post-raid is the menu
  world's viewport/UI present layer, not the menu-open chain the mod re-runs. splash.lua
  now logs the opened instance's identity and runs a one-shot post-reopen visibility
  probe.
- **Crash during that probing:** an unguarded bridge lua chunk (bare `pc:GetWorld()` on a
  possibly-stale controller in the black state) AV-crashed the game — null read inside
  UE4SS, single-frame stack — the same family as upstream #133 (Lua touching dead raid
  objects during teardown). Saves quarantined to `capture/quarantine-save-run78/`.
  Lesson re-confirmed: every live probe is fully pcall-guarded.
- **RESOLVED 2026-12-23 (3c7d5ab9):** the black is the game's own end-match view. The user's
  exit (`ClientReturnToMainMenuWithTextReason`, the pause menu's Main Menu and the QUIT
  tab's raid path) opens `SIGIS_EndMatch_C` on the menu overlay; offline its data and close
  flow never run, so the full-screen widget covers the lobby. A console-only travel never
  opens it (that cycle rendered fine), and hiding the transient copies live brought the
  menu back. splash.lua's post-reopen probe now hides them ("hid 2 stuck end-match
  widget(s)") and the verified cycle at 13:29 UTC (raid → user-path exit → lobby renders)
  confirms it. The earlier reopen-chain fix (b262d48a) was necessary but not sufficient.
- **New user report, open:** the space gate arrives timer is broken in offline raids
  (2026-12-23). Updated same day: driver located and partially working on the bridge path;
  see the "2026-12-23: user reports — gate timer, objectives, title top bar" section below.
- **Upstream sync (build 68):** the fork's git history is unrelated to upstream (fresh
  repo + copied files), so a git merge is impossible; the sync is file-level. Adopted
  upstream master's `mods/PvEDirector/` wholesale (~27k lines we were missing: tuning,
  bots, vendors, voicelines, unstuck, upscale...); kept our offline `splash.lua` (a
  superset of upstream's 65-line version); upstream's `main.lua` replaces our stale
  snapshot copy (our copy had zero unique lines). PvEBridge/PvEQuitProbe identical to
  upstream. `luac -p` clean. Next launch installs the synced mod set.
- Boot gotcha: the first PLAY looked dead for ~2.5 min (compat prefix rebuild on top of
  a leftover game process from the Steam session — user diagnosis). `pgrep` can't see the
  game under pressure-vessel; use `pstree -ap <pvemode pid>`.
- Build-68 launch-cluster teardown (honest note): the cluster panel (server list + READY)
  only survives ~30 s after lobby entry. The game's own title-world cleanup destroys the
  MenuMain instance holding `Anim_ShowMatchmakingArea` / `Crew_LaunchToMatchBtn_SubWidget_C`
  ~30 s after `AfterLoginOpenMainMenu`. Diag evidence (`area=none btn=false` on the
  surviving MenuMain) proves the widgets are destroyed, not merely hidden — re-assert
  cannot restore them. Earlier verified screenshots were taken inside the 30 s window;
  later looks showed the panel gone, so the old build likely behaved the same and we
  simply never looked after it. Not caused by our offline wiring (same showLobby path as
  the verified session). The mod's own raid-start path (debug menu / test raid) is the
  reliable offline route; the vanilla cluster is cosmetic-only offline.

## Two-UI flicker: root cause from the Kismet dump (2026-12-22 night)

The lobby alternated between the PvE launch cluster (READY / MODE: STANDARD / REGION:
SOLO 1) and the game's official matchmaking page (REGION PREFERENCE: USA WEST / PLAY
SOLO). Resolved from the decompiled scripts, not live poking:

- `ue4parse --kismet-disasm` over `pak-test/unpacked/.../SIGISPlugin/Content/Widgets/MainMenu`
  and `.../ExampleBlueprints` produced fully name-resolved listings
  (`pak-extracted/functions/mainmenu_kismet_disasm.txt`, `examplebi_kismet_disasm.txt`).
- `SIGIS_ExampleGameInstance` init binds `RaidHUD.RecommendedRegionReturn`, then calls
  `LoadRegionSetting`. **With no saved region** it fires the PGOS recommended-region query
  (`RaidHUD:GetRecommendendRegion`); offline that query fails and the game opens its
  official region page, which alternates with the cluster the mod re-asserts. **With a
  saved region** the init logs "Have region saved already" and skips the query entirely.
- The game's own escape hatch is `SetAndSaveRegionSelect(WhichRegion)` (the region buttons
  call the same GameInstance function): it saves `SG_RegionSettings` and switches AWS.

Fix chain on `rust-backend`: `695131b8` (one-shot region save), `bc5d03d0` (route through
`GetOwningPlayerController` — UUserWidget has no `GetGameInstance` — plus game-native
closers `ForceCloseCrew_RegionSelect` / `FakeGoBackPress_Matchmaking`, all logged),
`301dd858` (TEMP F9 probe: `SetAndSaveRegionSelect` threw `function: 0x...` and the probe
pinpoints the failing statement; `SaveRegionSetting`+`SwitchAWSRegion` tried as fallback).

**Verified (2026-12-22, build 68):** the probe stopped at `get-pc` — `GetOwningPlayerController`
is not exposed on widgets in this build — so `912cf941` finds the GameInstance directly via
`FindAllOf("SIGIS_ExampleGameInstance_C")` and calls `SetAndSaveRegionSelect(0)` on it. The
one-shot now logs `SetAndSaveRegionSelect(0) ok` + `ForceCloseCrew_RegionSelect ok`. The
lobby stayed on a single UI for 5+ minutes (83/83 logger samples identical; `now4.png` /
`now5.png` show READY + MODE: STANDARD MODE + REGION: SOLO 1, no official page). The F8 test
raid then loaded Spaceport_01 first-person with the director baking cover (`raid1.png`,
158 fps) — the raid path is verified on build 68. TEMP flip logger removed afterwards; the
F9 diagnostic probe stays (inert unless pressed).

## 2026-12-23 (UTC 13:3x–14:0x): user reports — gate timer, objectives, title top bar

User reports after the black-screen fix: "the space gate arrives timer is broken as well"
(clarified: no countdown showing, and the map objectives missing too), and the top menu bar
showing over the title/splash screen.

- Driver located: `mods/PvEDirector/Scripts/raidtime.lua` — writes `gm.TimeTillEvacSpawn` in
  the warmup (`config/gate_time.txt`; the file is absent on this install, so the game's own
  default applies — measured 600 s on Spaceport_01, not the 300 s an older note claimed) and
  rewrites `Txt_SpacegateTimeArriveIn` every frame. raidtime.lua's header references
  `docs/internals/SPACE_GATE.md`, which was never committed; this entry stands in for it.
- Driven-raid evidence (13:39 UTC, `capture/shot-hud-raid.png` + bridge probes): on the
  bridge-driven raid path the countdown AND its label render — `Txt_SpacegateTimeArriveIn`
  "10:00" vis=true, `Txt_OxygenText_3` "SPACE GATE ARRIVES IN" vis=true, raid timer
  `Txt_Timeremaining` "24:50" vis=true; main HUD overlay "In Game Overlay Match" vis=true
  with `HUD_Main_Widget` vis=true. The user's raid showed no countdown, so their path
  (PLAY-button flow / previous session) differs from the bridge `raid` verb — next
  increment: reproduce via the PLAY flow and diff the overlay/viewport steps.
- Objectives genuinely missing on the driven raid: "RAID MISSIONS" header vis=false,
  `Txt_NumberOfMissions_1` "0/3" vis=true, no objective rows. The tracker's data flow is
  server/PGOS-gated; per the vanilla-parity rule the feed belongs host/backend-side (match
  state the game's own HUD code consumes), not a mod widget hack.
- Title top bar: the game's own menu tab bar (`MM_CoreMM_TabBtns` under SIGIS_MainOverlay /
  the GameInstance). Our boot calls the game's own `AfterLoginOpenMainMenu` on the overlay,
  and offline the menu page (MenuMain) stays hidden — a hybrid: title widget visible, page
  hidden, bar visible over the title. Vanilla's title has no bar. Fix landed the same day:
  `splash.lua` `titleBarPass()` collapses the visible live bar copies while no menu page
  shows and restores them if a page opens (templates under /SIGISPlugin/ never touched);
  wired from showLobby, reopenProbe and the postRaidReopen tick. `luac -p` clean.

### Follow-up (14:5x UTC): title-bar fix rescoped + live-verified

- The first fix misfired at boot: MenuMain is visible in BOTH the hybrid (bar over bare
  title) and the correct page state (bar over menu page — which the user confirmed is the
  vanilla-correct look: gift/prestige/loadout/trade/... over the lobby page). Rescoped in
  900eeec4: `collapseTitleBar()` runs ONLY from reopenProbe (the hybrid is only ever the
  post-raid-reopen state); boot/showLobby untouched.
- Live verification cycle (14:49–14:53 UTC): relaunch with 900eeec4 deployed → boot reaches
  the correct page state (bar over page, untouched) → bridge `raid Spaceport_01` → raid
  loaded (MainPlayerController + pawn) → user-path exit
  (`pc:ClientReturnToMainMenuWithTextReason("ESCAPED")`, the pause menu's Main Menu call) →
  post-reopen title screen CLEAN (`capture/shot-titlebar-verify2.png`: no top bar over the
  splash). Bridge probe confirms every live `MM_CoreMM_TabBtns_C` copy (GameInstance-side
  AND In-Game-Overlay-Menu WidgetTree) reports `IsVisible()=false`; /SIGISPlugin/ templates
  untouched as designed.
- Note: `backend/last_game.log` only carries the PREVIOUS run (it flushes on exit); the live
  run's stdout sits in `backend/linux_launch.log` (wine trace) and the launcher's buffer, so
  verification used the bridge probe + screenshot instead of the log.
- DEBUG tab in the top bar: RESOLVED. First read was wrong — the visible tab is OURS
  (`pvemenu.lua` ENTRIES cloned a bar tab labelled DEBUG as the F9 menu's click door; the game's
  own `Btn_DevDebug` binding exists in SIGIS_MainOverlay but its graph gates it on
  `GetIsBuildDebugBuild`/`IsEditorInstance` and it never shows, live copies probed false).
  User: "debug in the top menu is that supposed to be there?" — no: dropped the DEBUG entry from
  pvemenu's bar tabs (F9 still opens the debug menu; the PVE chooser keeps CREW/SETTINGS).
  A first attempt hid `Btn_DevDebug` copies — a no-op against the wrong widget, removed again.

### Follow-up 2 (15:0x UTC): bottom lobby chrome over the splash — same leak class, state-driven fix

User: "why the fuck is there the bottom ui that is from the lobby at the splash screen" — the
bottom-left launch cluster (START MATCHMAKING + MODE/REGION + party slots + character card) and
the social rail were sitting over the bare post-raid title. Cause: our own keep-alive — the 2 s
pass in `clickPlay` (P.done) calls `showMatchmakingArea(true)`/`showRailBack(true)` unconditionally,
so after a raid it repainted the lobby's launch door over the title. The cluster is page chrome
(the game's own `FirstLoginToMainMenu_ShowMatchmakingArea` on first login), not title chrome.

Fix (splash.lua), state-driven on the login widget's visibility (the title/page discriminator):

- `clickPlay` P.done pass: when the live `SIGIS_LoginWidget` is visible (title back post-raid),
  re-arm (`P.done=false`, `P.dropUntil=0`) and return — this both gates the keep-alive (no more
  cluster over the title) and restores the PLAY-press/auto-play path so the launch door still
  works from the title.
- `collapseBottomChrome()` in reopenProbe (mirrors collapseTitleBar): hides the live transient
  MenuMain copy + the PGOS rail once per reopen; templates never touched. Sets `P.mmHidden` +
  clears `P.cbtn` so `showMatchmakingArea`'s hidden-chain walk doesn't early-return and the
  keep-alive restores the page chrome when the page is up.
- `showTitleBar()` (mirror of collapseTitleBar) in the keep-alive: the page's tab row comes back
  with the page (the reopen's collapse had left it down on a page that re-opened).

Verification (15:02–15:05 UTC, `capture/shot-boot-page-2.png`, `capture/shot-postraid-2.png`):
boot page = bar + cluster; raid → user-path exit → the page re-opens with the FULL chrome
(GIFT/PRESTIGE/…/DEBUG/QUIT + cluster) — vanilla post-match behavior; the bare-title transient
stays clean by construction (gate + collapse). Note: the earlier "chrome-less page" intermediate
state (first bottom-fix deploy) is why the mmHidden flag + showTitleBar exist.

Follow-up 4 — lobby symptoms (user report 2026-12-23 ~15:30): "gift takes a long time to appear",
"prestige is not showing at all", "the Guild text at the bottom ui also blinks and flashes", "same
thing with the spinning circle". Findings + fixes, all verified on the 15:46 boot
(`capture/shot-symptoms-check.png`):
- Guild blink root cause: the backend did not register `guild_getinfo`; every client call got 400 and
  the widget retried (~6x/boot). Fixed: RPC registered, answers `{"group_list": []}` — the kismet guild
  callback takes the stable "not in guild" default at length <= 0. Next boot: one call, cluster settles.
- Backend save-profile gap fixed: nakama-server lite storage never read the launcher's save, so the
  offline account logged in with empty stats. Boot now imports `backend/state.json` (MARAUDERS_SAVE_STATE,
  launcher sets it) into the host account — 107 objects; API shows cash 52743 / xp served.
- Prestige: hidden by the game's own level gate (see follow-up 3). The lobby never pulls the profile at
  all: `masterstartfunction` only fires on raid settle; on the Dec-22 boots it fired at login, but since
  12-23 the client stalls between getbuildinfo and POST /v2/storage while waiting on the dead nakama
  realtime websocket (same frontier as the spinner; client-side after DNS — the backend cannot answer a
  socket the client never writes to). The crew cluster settles via settleTick (screenshot: settled, no
  spinner). XP-curve calibration is blocked by the same lobby pull stall; probe value restored to 4877.

Follow-up 3 — prestige blink (user report 2026-12-23): "prestige keeps blinking or showing and
going away". Root cause: two writers — the game's own data gate collapses the PRESTIGE tab below
player level 50 (kismet ~423120, GetPlayersLevel → GreaterEqual 50), and our 2 s keep-alive
`showTitleBar()` re-showed it against that writer → sawtooth. Fix: showTitleBar skips PRESTIGE,
keyed on the widget name (`TabBtns_Prestige`); single writer = the game's gate. The first attempt
keyed on `Txt_Main` text was dead code: `tostring(FText)` returns "FText: <ptr>", never the label.
Verified 15:36 on a fresh launch (`capture/shot-prestige-check.png`): `TabBtns_Prestige=1`
(Collapsed — the game's level-0 gate) stable across probes 3–6 s apart; no re-show, no blink;
GIFT + all other tabs keep the keep-alive. At level 0 the tab is hidden by vanilla gating; making
the game show it natively is the backend lane (serve the save profile's XP — see MASTER-PLAN
item 9; note the Rust backend currently never reads `backend/state.json`).

Follow-up 4 — h2c ground truth (2026-12-23, runs 36-41): the PGOS dll's nghttp2 stack dials 7352
with `Upgrade: h2c` + `HTTP2-Settings`; pgos-standin honours it (101 → preface → h2 session,
`crates/pgos-standin/src/h2.rs`). run40 capture: client sends preface + SETTINGS + ACK +
WINDOW_UPDATE, then RST_STREAM on stream 1 with no HEADERS ever — the SDK never submits the
request over h2 (its ticket fetch is never issued; stall is upstream of WsConnect). run41 decoded
the RST: code 5 (STREAM_CLOSED) — the client's nghttp2 closes its own upgraded stream before
submitting it; no server-side fix exists. Verdict unchanged: wire lane closed as a verification
lane; the h2c answer is kept for parity, HTTP/1.1 stays the default path.

Follow-up 5 — realtime lane (2026-12-23, exp11-16): the nakama realtime socket IS reachable by
the backend now. pvenet's getaddrinfo hook redirects the cloud nakama name to the backend but
passed svc=443 through, and nakama-cpp's connect rides an unpatched ordinal IAT slot, so the
redirect only lands on our port if the resolved sockaddr carries it: pvenet now rewrites the
service to a TLS relay port (7443, `PVE_realtimePort`), where socat terminates TLS and forwards
plain to the gateway (REST stays plain on 7350). exp11 first-byte probe proved the client speaks
a TLS ClientHello (16 03 01 ...) the moment the redirect lands; exp16 shows the client reaching
the relay and aborting the handshake mid-way (socat `unexpected eof`) — consistent with rejecting
the self-signed cert. Next levers, in order: put the relay CA into the client's trust path
(Wine prefix store / bundled-OpenSSL CAfile), or RE nakama-cpp's TLS verify config. The lobby
profile pull (POST /v2/storage) stays gated until the realtime socket completes.

Follow-up 6 — realtime wire truth (2026-12-23, exp17-18, `capture/realtime-probe.log`): a new
Rust witness (`scripts/realtime-probe.rs`, 7443 -> relay 7444) replaced socat's ambiguous
`unexpected eof` with per-direction bytes. Ground truth per dial: client sends a real TLS1.3-
capable ClientHello (ciphers 1301/1302/1303, x25519 key_share, supported_versions, SNI
`marauderea2.us-east1.nakamacloud.io`, padded private ext); relay answers ServerHello(TLS1.3,
1301)+CCS then the encrypted cert flight; client replies CCS + a second ClientHello (same random,
key_share switched to P-256) and closes, then retries ~7x at ~2s intervals and gives up. The
probe-socket confounder is DEAD: these are full dials, not no-bytes probes. Control: system
`openssl s_client` completes against the same relay on TLS1.3 and TLS1.2 (cert chain presented)
-> server side is sane; the client's TLS stack is the odd one. RE side (decomp nakama-cpp):
FUN_1801e2960 (boost::asio::ssl lane) calls set_default_verify_paths AND installs a verify
callback lambda; FUN_1802474a0 (WinHTTP lane) does real chain validation (CertGetCertificateChain
+ chain policy + "Incorrect common name"). So cert trust is live on both lanes. Next levers, in
order: (1) TLS1.2-pinned terminator variant to test the version-retry signature; (2) CA into the
client's trust path (Wine prefix store for the SChannel/WinHTTP lane); (3) RE the boost verify
lambda's operator() body. The lobby profile pull (POST /v2/storage) stays gated until the
realtime socket completes.

Follow-up 7 — TLS1.2-pinned terminator variant (2026-12-23, exp19-21 + boots 2-3):
- exp19 (s_server -tls1_2 witness): on one socket the client sent a GREASE-flavoured CH, got the
  TLS1.2 flight, replied CCS+CH2 on the same socket; 13 ms later a SEPARATE socket sent a PURE
  TLS1.2 CH (237 B, no supported_versions/key_share) and COMPLETED (CKE+CCS+Finished, encrypted app
  bytes both ways). s_server can't carry the WS lane to the gateway, so the lane still ended there.
- `scripts/openssl-tls12.conf`: OPENSSL_CONF system-default pinning needs the top-level
  `openssl_conf = openssl_init` key (the first attempt lacked it -> pin silently ignored). With it,
  socat on 7444 rejects TLS1.3 (alert 70), accepts TLS1.2, and is a raw pipe to 7350.
- exp20 (pinned socat boot): every dial = 517 B TLS1.3-capable CH -> 1302 B TLS1.2 SH+Cert flight
  -> client closes immediately (no CH2); ~7-8 retries at ~2 s then gives up. No WS upgrade, no
  POST /v2/storage.
- Flight byte-compare: the captured 517 B CH was replayed (via a second witness probe) at
  s_server -tls1_2 and at the pinned socat (`capture/flight-sserver.bin` vs `flight-socat12.bin`,
  random-stripped): structurally identical apart from the per-connection server random and the
  ECDHE ServerKeyExchange. The server flight shape is therefore NOT the differentiator; exp19's
  completing pure-1.2 lane was client-side per-boot nondeterminism, not server-induced.
- boot2: invalid sample — game stuck pre-lobby (Wine SEH traces in linux_launch.log, no nakama dial
  for 2.5 min).
- boot3 (pinned socat + `SSL_CERT_FILE=<backend cert>` — the trust lever for the statically
  linked OpenSSL lane; set_default_verify_paths honours SSL_CERT_FILE): the TLS1.2 lane COMPLETES —
  CH -> flight -> ClientKeyExchange(P-256) -> session ticket -> encrypted app data both ways, and
  `GET /ws?token=…&format=protobuf` reaches the gateway (`capture/realtime-probe.log`,
  `capture/shot-boot3-lobby.png`). The flight-close was cert rejection; trust fixes the transport.
- boot4 (same lever + inbound-frame telemetry in the gateway, `ws.rs`): the WS upgrade again
  reaches the gateway, the 101 goes out (probe s2c 158 B record), the connection stays established
  — but the client sends ZERO frames afterwards and the lobby stays in establishing. The post-101
  stall is therefore the client's NRtClient state machine, not our frames. Decomp FUN_18018a3b0
  confirms the connect URL + `format=protobuf` + the NRtClientProtocol_Protobuf vftable. Next
  lever: RE what NRtClient expects from the server right after the handshake (on-connected
  callback / first message); the JSON-only ws.rs router is a parity gap once the client speaks.
- side note: `Saved/pgos/logs/clientsdk_*.ploge` are the client SDK's ENCRYPTED logs — timestamp
  only, no readable content; dead end as evidence.

Follow-up 8 — boot5 (2026-12-24): settle-404 fix + server-first handshake push:
- settle-404 root cause: the manual backend restart lacked the launcher env contract
  (MARAUDERS_SAVES_DIR=<repo>/backend/saves, MARAUDERS_SAVE_STATE=<repo>/backend/state.json,
  MARAUDERS_HOST_STEAM_ID, ports). Relaunch with the env -> `settle tally posted (status 200)`
  in pvecp_native.log and GIFT back in the top bar.
- NRtClient RE (g1 report): client sends nothing until the server pushes a match handshake
  Response (MatchData f1 / match_id f2 / presences f3). ws.rs gained `handshake_envelope` +
  `write_binary_frame` + `proto_walk` (hand-rolled protobuf wire codec, no new deps) and now
  pushes the envelope unprompted after the 101; inbound binary frames get a wire-walk log and a
  join-response. 113 tests green.
- boot5 telemetry: REST flow advances further than boot4 (steam authenticate -> GET
  /v2/storage/public -> GET /v2/account -> rpc getbuildinfo -> GET /ws?format=protobuf -> our
  85B push). Client STILL zero frames afterwards -> the push's schema/gate doesn't match the
  receive path. Focused RE sub-session (nrtparse) dispatched on the WS receive handler, the
  first-frame validation gate, and PGOS OnWsMsgReceived (the lobby-widget consumer).
- `.ploge` check: NO clientsdk_*.ploge exists anywhere on disk (game tree, compatdata) in the
  offline boot — the SDK only writes them under its own conditions; decryption stays an RE item,
  not on the critical path.

Follow-up 9 — boot6-9 (2026-12-24): envelope schema from the real proto + storage pull fix:
- The first handshake push (guessed field numbers) drew total silence. The decomp of
  NRtClient::onTransportMessage (FUN_18018cf90) dispatches on the envelope's oneof FIELD NUMBER
  and drops unknown/empty cases; the authoritative schema is
  references/nakama/.../rtapi/realtime.proto: Envelope{cid=1, match_data=14},
  MatchData{match_id=1, presence=2, op_code=3, data=4, reliable=5}, UserPresence{1..4},
  Match{1,2,4,5,6}. ws.rs now pushes envelope(match_data) + envelope(match) + a ping probe (f32).
- boot6-9 telemetry: the probes go out; the client STILL sends zero frames (no pong, no join) —
  the receive-side dispatch is proven, the client's send-side trigger is not; nrtparse RE open.
- Storage pull fix: the client's profile pull `GET /v2/storage/public?limit=100&user_id=` was
  (a) 401 without a session (now: token path verified) and (b) treated "public" as a collection
  name + filtered owner-only objects out — the 107 save-imported host objects never came back.
  Fixed: "public" = wildcard over all collections, and the no-owner branch also returns the
  caller's own objects. curl-verified: gifts/inventory/etc. now ride back.
- boot9: GIFT returns (blinks, as the user reported); PRESTIGE still absent — the lobby RPC
  surface (masterstartfunction/playerstats/guild_getinfo) is fully registered and now fed, so the
  remaining PRESTIGE gate is the XP→level seed lane, not a missing op.

Follow-up 10 — boot10-12 (2026-12-24): the XP seed + the page-1 ordering bug:
- XP→level curve located in-repo: config/xp_levels.txt (the mod dumps GetXPForLevel(n) from the
  game, lobby.lua) — level = count of thresholds xp exceeds; level 50 needs xp >= 211030. Seeded
  xp=211030 into backend/state.json, backend/saves/save-1/state.json AND data/storage.json (the
  embedded storage seed shadows the save-state import, which only writes missing keys).
- boot10/11 still showed no PRESTIGE: the client's single `GET /v2/storage/public?limit=100`
  page-1 covered gifts+inventory only — the list order (user_id, key) put numeric inventory keys
  ahead of the alphabetic playerstats keys, so xp never reached the client (it does not follow
  cursors). Fix: list() now ranks collections (playerstats, gifts, cosequipped first); the cursor
  carries the collection so pagination stays consistent. curl-verified: page-1 now returns all 10
  playerstats objects incl. xp=211030; 113 tests green.
- boot12: verifying whether level-50 xp opens the PRESTIGE tab now that the client sees the stats.
Follow-up 11 — boot14-15 (2026-12-24): WS header capture + E1 handshake-only experiment:
- New telemetry in http.rs logs every WS upgrade's headers. boot-14 capture: connection Upgrade,
  host marauderea2.us-east1.nakamacloud.io, sec-websocket-key/version-13, UA "Nakama C++ 2.5.0" —
  no Sec-WebSocket-Protocol at all, so the 101 needs no subprotocol echo; the stall is app-layer.
- Full client receive-dispatch chain mapped from FUN_18018cf90: cases 11,5,10,14,18,20,23,27,30,
  31,34,39,42,44,47,48,50 == vendor realtime.proto oneof numbers. match(12)/ping(32)/channel(2)
  are NOT dispatched: the boot14 match+ping probes were "Unknown message received" -> onTransportError.
- NRtClient has no onTransportConnected callback; send path FUN_18018af70 is a plain queue insert
  (no connection gate) -> the client's first send must be an explicit game-code API call.
- E1 (boot-15): pushed ONLY the dispatched case-14 handshake envelope (dropped match+ping probes
  in ws.rs). Result: client still sends zero frames ~60s after the 101. The unknown-frame-poisons-
  session hypothesis is dead; the lobby idles silent by design — h3's "client sends first frame
  after handshake" premise does not hold for the lobby flow.
- REST sequence unchanged: authenticate -> GET /v2/account -> GET /v2/storage/public -> /ws dial;
  no self-storage read, no RPC POSTs. After the dial: only /saves/settle heartbeats.
- EXE side: UE "Nakama" subsystem registration found (FUN_14060f670); boot glue FUN_1408ede70
  (NLogger::init + createDefaultClient). Game stdout does not carry NRtClient lines (no console
  sink in shipping build) and no UE log file appears under the game folder/prefix.
- Next h3 targets: Nakama subsystem vtable/BP event surface (profile/level feed into the lobby),
  native GetPlayersLevel implementation; nrtparse sub-session remains open.

Follow-up 12 — boot16-19 (2026-12-23): E1 reverted + the raid-flow driver lands:
- E1 (handshake-only push, boot-15) drew zero client frames AND lost the GIFT tab; boot-16
  restored the 3-push config (handshake f14 + match f12 + ping f32) and GIFT returned. The
  probe set stays: even though the NRtClient dispatch ignores 12/32, the lobby-establish
  behavior at boot-13 was only ever seen with all three pushes.
- Input fact: the game window is native-Wayland; xdotool cannot see it and no ydotool/wtype
  exists, so synthetic pointer/keyboard cannot drive the game. The sanctioned driver is the
  mod's autonomy pattern (bridge/auto_play.txt).
- launch.lua gained a one-shot auto-press of START MATCHMAKING under the flag: MainMenu world
  + idle lobby for 45s -> captain-press path (the same entry the button hook uses). boot-17
  (IsVisible gate) never fired; boot-18 spammed nil-arithmetic (autoDiag init); boot-19
  (MainMenu-world gate) fired clean: diag menu=true lobby=true at +45s, press, match found
  Space_Solo_01 1s later, aboard the Rustbucket 22s after the loading veil, rivals active.
- r1 result: the PLAY flow now reaches a raid end-to-end without any countdown beat between
  press and load (the offline search is MM_SEARCH_SECONDS=1; the vanilla live-matchmaking
  countdown is part of the UX the mod replaces). The bridge raid path (steps.jsonl -> mod,
  MAP_PIN forcing a map) and this path converge on the same launchMatch console open; the
  difference is map selection (pool vs pin) and the trigger (auto-press vs bridge step).
- boot-19 capture: capture/shot-boot19-raid.png (aboard ship, raid timer 02:55, rivals moving).

Follow-up 13 (boot-20/21, 2026-12-23 ~19:00-19:20 wall, user at the screen): two reports closed.

- Spacegate digit glitch: "SPACE GATE ARRIVES IN" digits alternated up/down while counting.
  Cause: raidtime.lua M.frame() recomputed the arrival from gm.TimeTillEvacSpawn every frame,
  but the game decrements TimeTillEvacSpawn itself, so our value moved at a different rate than
  the HUD's own ~1 Hz rewrite and the two writers alternated on screen. Fix: with the gate at
  "default" (the config here) the game's own countdown is the true one, so the mod no longer
  writes the text at all; with a configured gate it counts down from its own captured baseline
  (not the game's moving timer) and writes at most once a second. boot-21 verified: 3:40 -> 3:36
  across 3 s, monotonic, single source (capture/shot-boot21-gate.png, shot-boot21-gate2.png).
- "2 objectives at spawn": the game's own raid mission system assigns two type-5 (inspect)
  objectives on this map at spawn — tags A8_SpaceInvader and K19_LostFound (dumped live via
  bridge/dir_eval.lua: GetAllMissionsForRaid). The space-gate countdown beside them is the HUD's
  vanilla evac timer (remaining minus 20 min; a 25-min raid shows ~5:00 from spawn). Both are
  vanilla-parity behavior, not backend-pushed; the o1 lane (backend RAID MISSIONS feed) is
  separate and still open.
- 8 fps report: NOT the debug/logging. The mod logs ~3 lines/10 s; the in-game counter reads
  FPS 8 and the mod's own samples read 4-5 from the first menu tick of boot-20, before any raid
  and before the auto-press driver existed. The renderer is the real GPU (RADV/Vulkan shader
  cache in the process maps, not llvmpipe/swrast); the desktop Chromium instances also burn
  1-2 cores. Baseline perf on this machine is the T9 upscaling lane's problem (the mod already
  has the hooks: r.TemporalAA.Upsampling + r.ScreenPercentage via features.lua). Decision
  deferred to the user (one yes/no).
- Wayland input: the user asked about the XDG Remote Desktop Portal. Verified live: the Desktop
  portal exposes org.freedesktop.portal.RemoteDesktop AND org.freedesktop.portal.InputCapture
  (version 2, SupportedCapabilities 7 = keyboard+pointer+touch, ConnectToEIS socket). That is
  the sanctioned compositor-level input path (no root, no uinput); the Rust driver for it is
  the next input-lane item. Until then the mod auto-press remains the raid driver.
- Environment gotchas: (a) the game's UE4SS log timestamps run ~62 min behind the wall clock
  under Wineland (boot-21 log said 18:17 while the wall said 19:17); judge freshness by mtime,
  not the log's own stamps. (b) bridge/dir_eval.lua is a live Lua eval hook (dofile + delete +
  write dir_eval.out) — use it for one-shot in-raid dumps instead of restart cycles.

Follow-up 14 (boot-22→24, 2026-12-23 ~19:20-19:50 wall, user at the screen): fps attribution
closed as agent artifacts — the user was right.

- User challenge: "its not wine or lionux that is causing fps drops its you leaving debugging and
  lua logs running and tons of them." Verified and accepted; the private memory note that carried
  the "native remainder" claim was rewritten to carry the user's rule instead.
- Removed the last debug flags from bridge/: capture_on, pgos_api_dump_on, pgos_drive_on,
  region_probe, cluster_dump (profile_on / auto_play were removed earlier). The old dumps remain
  on disk as evidence (profile.txt 3.5 MB, pgos_api_dump.txt 237 KB, region_trace.txt, out.txt)
  but nothing writes them now.
- boot-23 clean measurement (zero flags): the mod's own always-on frames line reads
  "frames: 695 in 10 s ... director avg 5.4 ... scans ... FindAllOf SIGIS_LoginWidget_C x92
  2512 ms" — menu healthy (~70 ticks/s), mod Lua ~4% of one core, with ONE runaway left:
  clickPlay's 10 Hz beat reran FindAllOf("SIGIS_LoginWidget_C") whenever the cached loginPath was
  stale (~25% of GameThread).
- Fix: splash.lua findLogin() — live(P.loginPath) fast path plus full scans rate-limited to once
  per 2 s, used at both clickPlay scan sites. luac -p clean. boot-24 (fixed mod) verifies: the
  frames line's LoginWidget scan count should fall from ~92/10 s to ~5/10 s.
- The earlier "~5 fps menu / pinned GameThread" boots (20-22) all had instrumentation live
  (profile_on, auto_play, gatePlay 4 Hz, dump flags). "Native remainder" was an unverified
  hypothesis and is withdrawn from the plan; the native/exe lane re-opens only if a
  zero-instrumentation boot still shows saturation.
- h3 progress in parallel (RE only, no game cost): FUN_1408ee0e0 = client init — default host
  127.0.0.1, port 443, hardcoded api key, Nakama::createDefaultClient stored at subsystem+0xfd0,
  and a 0.1 s repeating timer registered with callback FUN_1408ee800 (vtable+0x28 pump on the
  client handle) — send side = pump + explicit game-API calls. The "authenticate" EXE hits are
  libcurl string tables / proxy code (red herrings); the StorageObject hits are the BP reflection
  surface NakamaStorageObjectListSIG / NakamaDeleteStorageObject on /Script/SIGISPlugin — the
  game's own Blueprint storage-read surface and the natural carrier for the profile/level feed.
