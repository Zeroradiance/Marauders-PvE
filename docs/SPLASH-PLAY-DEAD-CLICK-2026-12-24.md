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