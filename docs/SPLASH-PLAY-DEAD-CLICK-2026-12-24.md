# Splash dead PLAY click — root cause + fix (2026-12-24)

> 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.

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

## Auth-delivery fix (run42, 2026-12-24 night) + acceptance-ladder observation

The stand-in's h2c branch answered the SDK's `Upgrade: h2c` request with a bare 101;
nghttp2 sent SETTINGS/ACK/WINDOW_UPDATE, never completed the upgrade, and RST_STREAMed
(code 5) — the auth exchange died and the game never got a token (run41 wire). Fix: the
stand-in now answers plain HTTP/1.1 200 with the typed `AuthenticationRsp` by default
(the upgrade probe is behind `PGOS_STANDIN_H2C=1`), per RFC 7540 §3.2 any non-101 answer
is a normal answer to the original HTTP/1.1 request.

## Unfail v2 VERIFIED (run43, 02:22 local): title shows READY TO PLAY

The v1 unfail hid behind a guessed `Border_LogginFailed` visible read that never matched
(the panel was up but the border read hidden — the red text lives elsewhere). v2 dropped
the gate: while the title is up and offline, the mod re-applies the game's OWN ready-state
functions at 1 Hz. Probe verdict: `Set_LoginButtonLook` is callable from Lua and is the
lever — it hides `Border_ConnectingToBackend` (the "CONNECTION TO BACKEND" line) and swaps
the widget switcher to the ready look; `SwitchToLoginState` is NOT callable from Lua
(throws), unused. Screenshot capture/gbe-title-09.png: title shows green "READY TO PLAY",
no failure line, PLAY in its enabled look. The press watch stays armed, so a physical
click drops to the lobby; Enter remains the keyboard door on this Wayland session. The
native gate (`hasAuthToken=false`) is still open — that is the backend social-responder
lane — but the title no longer parks in the failed state.

## Click capture (run44/45): the pointer DOES reach the buttons

The dead-click verdict ("pointer presses never reach the splash widget") was WRONG: the
run44 hover line caught the user's mouse on `MM_GenericSmallBtn01_1.WidgetTree.Btn_Main`
— the pointer lands. The dead clicks died two ways: (1) the old watch trusted one named
child while the ready look may swap instances; (2) run44's own press watch armed on a
1162-widget class census at 10 Hz and starved the GameThread until the game looked dead
(the log froze right after armed; the frame ticker stopped) — so presses were never
sampled. Fix (8215bf38): the watch prefers the few buttons under the login widget's path
(19 armed on run45), capped-census fallback, and samples at the tick rate so short
presses cannot slip between passes. The watch logs hover per-widget and press edges; a
caught press drops the title through the same dropNow as Enter.

## run45: FIRST accepted progression on the Rust stand-in (kvdata after auth)

Wire (capture/pgos-wire-run42.log): auth dial 02:28:12 local (conn 7), then
`POST /player/set_one_player_kvdata` ×2 at 02:32:29 (conn 8/9, the `mylook` appearance
write) — ~3.5 min after auth. That is the post-auth progression signal from the iter-7
history, first time on the HTTP/1.1-200-first stand-in: the SDK accepted the
AuthenticationRsp this boot and the login manager moved on to player-state writes. The
acceptance ladder (90-300 s retries, late progression) works; the watcher watches for
the follow-on dials (dsm / group / get_gme_ticket / wsproxy) that complete the story.

run42 (boot 02:10 local): the SDK dialed `POST /auth/authentication` with the real GBE
account_token (secret FV16, open_id 76561190000000000); the stand-in answered 200 JSON
(curl probe confirms the wire bytes are intact). No follow-up dial inside the first
~3 min; gate diag still `hasAuthToken=false` (the diag is one-shot and fires pre-auth).

Context from the slice31 wire-lane verdicts (§3o/§3p, 2026-12-22): the response shape
itself was already proven acceptable (the dll's FUN_18033ccf0 parser reads exactly our
nine fields and tolerates missing keys), acceptance is **slow and rare** — iter-7 saw
post-auth progression (kvdata x2 + group x3) land ~9 min after launch, interleaved with
auth retries at 90-300 s cadence — and "the missing acceptance lives in exe/BP state,
not in response fields". So run42 is observed against the acceptance ladder (10-min
window) before any shape change; the next-request convention still applies: kvdata /
group / wsproxy dials are the acceptance signal, and continued silence past the window
is not read as shape-failure without wire evidence.

## run46/47: beat recorder silent — nil-increment bug (fixed)

run46 (beat recorder, b627eefe) logged "press watch armed on 19 button(s)" every 2 s but
ZERO "splash: beat N:" lines. Cause: the recorder's first tick ran `P.beats = P.beats + 1`
while `P.beats` was still nil — the `(P.beats or 0)` guard covered only the *condition*,
not the increment — so the block threw on its first pass and stayed silent on every later
one while everything around it (armed lines, watch loop) kept running. Fix:
`P.beats = (P.beats or 0) + 1`. The click verdict still needs one run with the fix
loaded: the recorder must show what the watched buttons actually see during a physical
click (hover has been seen true; a press never has).

## run47/48: VERIFIED — the physical PLAY click works end-to-end (f663eaaa)

run47 with the recorder live: the beat caught the user's click — `beat 24: Button p=true
h=true` on `MM_GenericSmallBtn01_1.WidgetTree.Btn_Main` at 01:40:16, and the watch logged
"PLAY pressed -- dropping the title". But the title never dropped: `dropNow` called
`findLogin()` again on the same tick, and findLogin's 2 s scan rate limit (spent by
clickPlay's own scan that tick) returned nil, so the drop silently returned. That is the
last mile of the dead-click verdict — the press always reached the widget; our drop path
ate it. (auto_play worked all along because it sets `P.dropUntil` directly, never through
dropNow.) Fix f663eaaa: `dropNow(cause, want)` takes the login widget the caller already
holds, and clickPlay caches `P.loginPath` every tick so the live() fast path serves any
caller. run48: the user's physical click logged both the press and "PLAY pressed --
offline, title dropped, lobby exposed" at 01:41:29 and the lobby came up — user-confirmed.
Click lane CLOSED; Enter remains the keyboard backup door.