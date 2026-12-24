# Splash dead PLAY click — root cause + fix (2026-12-24)

## Symptom

Title splash shows `SYSTEM: FAIL / CONNECTING TO BACKEND`; physical clicks on PLAY do
nothing. The press watcher logs `watch diag: armed, IsPressed=false` and never sees a
press edge, so no `PLAY pressed` line ever appears.

## What the game's own code says (decomp, not guesses)

- The backend login **succeeds**: UE4SS logs `splash: PLAY shown, backend login done`
  (the Rust nakama-server completes the authenticate/steam chain; NakamaPlayerID set).
- `SIGIS_LoginWidget`'s Kismet graph
  (pak-extracted/misc/kismet_disasm.txt ~419990-421100): the native enable/act path
  gates on `CheckCompletlyLoggedInYet` = `GetPlatformPlayerID() != ""` AND
  `HasAuthToken`. Offline (no Steam platform id) the widget parks the button in its
  failed state (`Txt_LoginFailedTitle` family, "Cannot connect to the backend",
  `SwitchToLoginState(3, 7)`), and the native press handler is a no-op offline.
- `SYSTEM: FAIL / CONNECTING TO BACKEND` is the widget's own localized status string
  (pak-extracted locres `Game_en.json`) — the social (PGOS) connect display. Dead by
  design offline; the vanilla-parity fix for that text is the backend social-feed
  lane, not a widget hack.

## Why the watcher saw nothing

The watcher polls the inner button's `IsPressed()` at 10 Hz. A button parked disabled
in the failed state never edges, so a physical click left no trace (the 00:30 boot).

## Fix (f92e83d4)

splash.lua: while offline (`bridge/offline_backend` present), hand-enable the PLAY
button (`SetIsEnabled(true)`) with a one-shot log line
`splash: PLAY button disabled by the system-fail state -- enabled for offline click`.
Same hand-enable precedent as the MODE/REGION buttons.

Caveat from the verification boot (00:38 wine time): the enable line did **not** fire,
meaning `IsEnabled()` already read true on that boot. If a physical click still does
not edge the watch, the remaining suspect is pointer delivery to the widget on this
Wayland session; fallbacks ready: a keybind drop (keyboard lands here, proven) and a
deeper input diagnostic.

## Verification + verdict (2026-12-24, same night)

- Fresh boot with the enable fix: the enable line never fired (button read enabled),
  yet the user's physical clicks still left no press edge — on this Wayland session
  the pointer press never reaches the splash button widget, while the keyboard lands
  (F8/F9 precedent). Enter=PLAY keybind added (5783a048) as the keyboard door.
- The `SYSTEM: FAIL / CONNECTING TO BACKEND` line is **backend-owned** per the
  standing audit (boot-24 verdict, docs/PLAYTEST-2026-12-22 history): the widget
  waits on the PGOS social/matchmaking answers we have not built; the PGOS wire lane
  is CLOSED (the exe dials auth once and never re-asks, so no backend answer shape
  moves it). The parity fix is the backend social-handshake responder lane
  (slice30 milestone 1) — NOT more mod-side setter cycles.
- Gate diag (00:49 boot, same night): `platformId` not Lua-readable (native fn),
  `hasAuthToken=false`, `CurrentLoginState=0` (normal login state, buttons visible).
  The native gate graph `CheckCompletlyLoggedInYet` reads `IsSteamRunning()` and
  `GetPlatformBuildType()` — platform-side conditions, NOT network answers. A
  completed backend cannot flip them; the red line is not a backend bug. Upstream
  players launch through Steam (the user's Steam client runs on this PC); the
  untested native door here is a Steam-attached boot. Enter keybind stays the
  keyboard door on direct-run.
- User routed into the lobby via the self-consuming `bridge/auto_play.txt` drop
  (lobby-only since the 2026-12-23 flag split; raid driver lives on auto_raid.txt).
  Verified by screenshot capture/lobby-via-flag-now.png: top bar, hangar character,
  START MATCHMAKING cluster all live. Log: `auto-play ... title dropped, lobby
  exposed` + `AfterLoginOpenMainMenu called`.

## GBE_fork lane (user direction, 2026-12-24 night)

User: "if its steam causing the issue client dll ... why are we not looking at
https://github.com/Detanup01/gbe_fork". Release `emu-win-release-vs22.7z` downloaded
into `third-party/gbe_fork/` (fork of goldberg_emulator, LGPL-3.0); launcher integration
in `scripts/pvemode.py` behind the flag `bridge/gbe_steam.txt` (ON).

Three boot tests, each with evidence:

1. **Experimental `steam_api64.dll` pair swapped into Binaries/Win64** — no effect: the
   game's process maps its steam_api64.dll from
   `Engine/Binaries/ThirdParty/Steamworks/Steamv147/Win64/`, not the app dir
   (`/proc/<wine pid>/maps`). Swapping the Engine copy too then killed init with an
   `Unable to create interface ISteamUser` error box (user screenshot) — the
   experimental steam_api build is the one that wants a generated
   `steam_interfaces.txt` (the fork README: "Always generate the interfaces file").
2. **ColdClientLoader-style (the README's fallback)**: shipped `steam_api64.dll` stays
   exactly as-is (Denuvo sees an untouched module), GBE's experimental
   `steamclient64.dll` goes into Binaries/Win64 + `steam_settings/` identity (appid
   1789480, `account_steamid=76561190000000000`). Boot: no crash, but the real
   steam_api still loaded Proton's steamclient — it locates the client through the
   registry `HKCU\Software\Valve\Steam\ActiveProcess\SteamClientDll64`.
3. **Registry redirect**: while wine is idle, that key is rewritten to
   `C:\steamemu\steamclient64.dll` (the emu's copy in the prefix); `online()` puts the
   original line back and removes the copy. Verified: boot prints
   `SteamAPI_Init(): Loaded 'C:\steamemu\steamclient64.dll' OK`, the game authenticates
   to the backend with the real SteamID (`authenticate/steam?...username=76561190000000000`),
   and the offline→stock round trip restores registry, prefix and folder clean.

WINEDLLOVERRIDES was not the lever (it steers by-name loads; the real steam_api loads
steamclient by the registry's full path). The only override in use stays `dwmapi=n,b`
for UE4SS.

**Verdict**: the platform-side door is now covered — the game sees a running Steam with
the user's real identity, no crash, steam auth on the real SteamID. But the splash still
shows `SYSTEM: FAIL` and the gate diag still reads `hasAuthToken=false`: the native
gate's second condition (the game's own auth token) is not granted by anything on this
PC. That piece is backend-owned, so the social/auth responder lane (slice30 m1) is now
the critical path for the native PLAY door. The GBE flag stays ON: no regression, and it
is the vanilla-parity platform presence the splash gate wants.