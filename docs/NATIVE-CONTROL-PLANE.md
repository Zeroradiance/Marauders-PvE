# Native C++ control plane — the away-from-Lua plan

Locked 2026-12-23 (user directive: get away from Lua; new in-game code goes into a C++
UE4SS native mod; heavy logic is Rust). Concern raised and answered the same day: partial
ports cause conflicts — so ports are whole-concern, one owner per hook.

## The door (Denuvo facts, verified)

- **Loader-loaded DLLs survive Denuvo:** UE4SS.dll (mod loader), pvenet.dll (IAT hooks),
  ReShade-style proxy d3d11/dxgi. These are the viable doors.
- **External injectors / trampolines into protected code die** (exit 5). Folder-hiding
  hard-fails. Both were tried on 2026-12-22 and reverted.
- The C++ mod ABI is present in our shipped `tools/ue4ss/UE4SS.dll` (verified via
  `strings`: `CppUserModBase`, `on_dll_load`, `on_program_start`, `find_mod_by_name`) —
  native mods load through the same loader path Lua mods use. No new injection needed.

## The moves

1. **No new Lua.** All new in-game code goes into a C++ UE4SS native mod.
2. **Whole-concern ports only.** Our offline layer moves concern-by-concern; each move
   deletes its Lua in the same commit. Never a half-ported layer fighting Lua over the same
   hook. (2026-12-23 correction: hook-bound concerns — splash / post-raid — cannot move to
   the loadlib door at all; they stay thin Lua. See the constraint section.)
3. **Upstream Lua untouched.** Bots / vendors / tuning (~27k upstream lines) stay as-is —
   porting them would break the file-level sync overlay and buys nothing (thin, working,
   not the source of our bugs).
4. **Lua stays thin, heavy logic is Rust — always.** Both FPS incidents (pgosapi scan,
   postRaidReopen FindAllOf) were us giving Lua heavy work, not Lua intrinsically.

## Control-plane scope

- One native DLL replaces the F9 / debug-menu hacks (upstream `debugactions.lua`) with a
  real settings surface: bot settings, server settings, upscaler control, frame-gen.
- Talks to Rust over the bridge folder (`steps.txt`, `heartbeat.txt`) and the key-guarded
  `/raid-ai` host API (already landed: `nakama-ai` + `pve-bridge`).
- Theoretical ceiling, not planned: a Rust proxy DLL in the pvenet.dll pattern
  (loader-loaded IAT hook). Kept as the ceiling only — the settings surface does not need it.

## Reference designs

- Upstream `AI_DESIGN.md` = the bot-brain reference design (10 Hz first-match-wins decision
  loop, vision gain-sight, hearing dispersion, suppression, search stages) — mirrored in
  `crates/nakama-ai` (landed, server-side).
- Upstream `AGENTS.md` module ownership map: `bots.lua` soldiers, `playareas.lua`,
  `loadout.lua`, `launch.lua` matchmaking, `space.lua`, `debugactions.lua` (F9 buttons),
  `rivals.lua` brain; `main.lua` director-only under a 200-locals cap.

## Porting gotchas (from upstream docs — respected)

- Bad probes crash natively — `pcall` cannot catch them; diagnostics must be one-shot guarded.
- UFunction FString returns are junk through UE4SS — read properties instead.
- The offline game is authority — `OnRep_*` callbacks never run.
- Rooted world-owned objects leak the broken world on the next map load (upstream
  KNOWN_ISSUES #133) — our post-raid re-open must re-run the menu-open chain.

## Spike (first step)

Hello-world C++ UE4SS mod (`cppmods/PvEControlPlane/`), verify it loads under Proton and
logs (`pvecp_native.log` beside the game + UE4SS.log). Port order corrected 2026-12-23 —
see the constraint section below: hook-free concerns first.

**Toolchain finding (2026-12-23):** the shipped UE4SS.dll exports MSVC-mangled C++ symbols
(`??0CppUserModBase@RC@@QEAA@XZ`) with a 16-bit-wchar_t `StringViewType` — a mod MUST be
built with MSVC against the same UE4SS headers. The llvm-mingw route for the C++ mod is a
dead end (mingw stays fine for the extern-C proxy DLLs: pvenet / pvepatch). Builds happen
in CI (`.github/workflows/cppmod-build.yml`, windows-latest + MSVC, pinned UE4SS commit
b35c8f2); the artifact DLL is downloaded into the game's Mods folder for the load test.

**Blocked upstream (2026-12-23, three CI attempts):** the CppUserModBase route cannot be
built until UE4SS republishes its `UEPseudo` submodule (pseudo-UE headers their public
headers include). The original submodule URL 404s (private/deleted); the only GitHub
"mirror" is an EMPTY repo; releases are binary-only. The hand-rolled ABI shim was analyzed
and rejected: `StringType` is `std::wstring`, and MSVC's wstring layout (48 B, heap past 7
chars) differs from mingw's (32 B SSO) — the shipped MSVC-built UE4SS reads `ModName` /
`ModVersion` through MSVC string semantics and would deref a misinterpreted pointer.

**Pivot (2026-12-23):** the control plane moves to the native door we already own and
prove in production — the loader-loaded extern-C DLLs (pvenet / pvepatch / pvenative /
pvefast, built with mingw or Rust). Same Denuvo-safe door, no UE4SS ABI dependency. The
settings surface + bridge talk to the Rust backend over the bridge folder / `/raid-ai`;
the thin Lua layer keeps reading what it already reads. If UE4SS ever republishes UEPseudo,
the CppUserModBase route (CI, MSVC) becomes viable again and the control plane can move
across whole-concern as planned.

## Spike verified (2026-12-23, extern-C door)

`native/pvecp.c` → `pvecp.dll` (llvm-mingw, `native/build.sh pvecp`), loaded from
main.lua via `package.loadlib` — the same door pvepatch/pvenet use. Live boot proof:
UE4SS.log `control-plane: loaded, ping called` + `pvecp_native.log` "pvecp_ping called"
beside the game (commit 94dbe42d). The hello-world door works; concern 1 (splash/post-raid)
is the next move.

**ABI finding — how loadlib exports must be shaped:** `package.loadlib` hands the export
straight to the Lua VM as a C function, so it must follow the `lua_CFunction` shape: takes
`lua_State*`, pushes its own return values, returns how many it pushed. Returning a plain
number (the first build returned 42) is read as "N values on the stack" → Lua pops garbage
(stack underflow). UE4SS statically links Lua and exports **no** `lua_*` symbols, so a C
export cannot push a value back; the convention for this spike is return 0 and let the
call's proof live in `pvecp_native.log`. Any real control-plane export must respect this
shape (or go through the Rust bridge instead).

## Concern 1 landed in code (2026-12-23): settings store + bridge-state mirror

First hook-free whole-concern on the door, per the constraint below. `native/pvecp.c` now owns:

- `config/control_plane.txt` — the settings store (key=value, `#` comments), seeded with defaults
  on first boot (BACKEND_URL / NAKAMA_PORT / PGOS_PORT / BOT_MASTER / CP_VERSION).
- `bridge/cp_state.json` — a mirror of the store plus a timestamp and tick count, for the Rust
  backend / launcher to read. Rewritten on any store change and every ~30 s otherwise.
- `pvecp_cp_tick()` — the zero-arg export main.lua's `onTick` calls (same shape as `pveBodies()`);
  the beat is rate-limited to 2 s inside the DLL. Proof of life: the mirror file + the log.

No Lua logic moved (there was none): tuning.lua (upstream, overlay-synced) keeps its own
`config/ai_tuning.txt` persistence for the F10 surface; the native store is the control plane's
own file, so the one-owner rule holds. The F9 / debug-menu glue absorption stays future work.

**Load test VERIFIED 2026-12-23** (boot ~13:00 host): UE4SS.log `control-plane: loaded, ping
called`; `config/control_plane.txt` seeded; `bridge/cp_state.json` carrying the settings echo
(`{"ts":...,"ticks":1,"settings":{...}}`); `pvecp_native.log` "pvecp_ping called" + "settings
store read, mirror written (changed)". The concern works end-to-end under the live game.

## Constraint (read-pass, 2026-12-23): hook-bound concerns stay thin Lua

The loadlib door has **no Lua API on the C side**: exports are `lua_CFunction`s, reading
arguments and pushing return values needs `lua_*` symbols, and UE4SS exports none. The
production exports confirm the shape repo-wide — `pveBodies()` and friends are zero-arg
ticks that talk through bridge files, not the VM stack. Consequences:

- `splash.lua`'s concerns (`gatePlay` / `clickPlay` / `postRaidReopen`) are
  widget/controller-hook bound. They **cannot run on this door** and stay thin Lua (hooks +
  delegate calls). The "delete splash.lua in the same commit" idea is cancelled.
- The native control plane's first whole-concern is the **hook-free logic**: bridge state,
  settings persistence, `/raid-ai` talk (MASTER-PLAN lane 8), absorbing the F9 /
  debug-menu glue over time.
- Hook-bound native work remains the ceiling (the pvenet-pattern IAT proxy DLL), not
  planned — the settings surface does not need it.

## Concern 2 design (2026-12-23): the raid-tally sender ("/raid-ai talk")

Purpose: get a client's closed-raid tally to the host's `POST /saves/<id>/settle`
(dedicated-mode raid settlement, SAVE-AUTHORITY.md). Split follows the door's file-only ABI
rule — no HTTP in Lua, no upstream edits:

- **Lua side (our main.lua only):** at raid close write `bridge/raid_tally.json` in the
  server's settle vocabulary — `{outcome, kills: {K_*: n}, loot_count, loot_worth}`.
  Upstream `raidsummary.lua` / `endscreen.lua` / `killstats.lua` stay untouched (they came
  in with the build-68 wholesale sync, ec6f0651); the tally is rebuilt from structured
  reads that are all reachable from main.lua: kills-by-kind via the same
  `PlayerState.InMatchStats` K_* property read raidsummary does at close (`killstats.onKills`
  carries only a bare count, so it is not the source), outcome from the per-raid table's
  `extractedAt` + pawn health (the raid table is main.lua's own; upstream loadout.lua writes
  `extractedAt` onto it), loot from a StashedItems row count + itemdata pricing. Decision
  rule: property reads only, never parse the display strings the panels build.
- **Native side (pvecp, concern 2):** the cp tick notices a fresh `raid_tally.json`,
  POSTs it to `<BACKEND_URL>/saves/<SAVE_ID>/settle` (both from the concern-1 settings
  store; `SAVE_ID` + `HOST_API_KEY` get seeded keys like the rest), renames the file to
  mark it consumed, logs the outcome to `pvecp_native.log`. WinHTTP on the client, one
  socket, fire-once-per-tally, fail-open (a dead host never stops the game).
- **After it is live end-to-end:** the client `settle()` upload becomes a no-op on
  dedicated clients (the host copy is settled, the client copy is a cache) — the last
  line of lane 7.

**Landed in code 2026-12-23, live verification pending the next raid:** `native/pvecp.c`
grew `settle_talk()` on the cp tick (store keys `SAVE_ID` / `HOST_API_KEY` seeded on fresh
installs; WinHTTP, 5 s timeouts, fire-once via rename to `raid_tally.json.sent`, status in
the log line; build.sh links `-lwinhttp`). 2026-12-24 (26ea8a60): the POST no longer runs on
the game thread — the tick side only checks the tally file attribute + snapshots the store
keys, and a worker thread owns the WinHTTP call and the `.sent` rename (busy flag + 30 s
throttle = one POST in flight), so a dead host can never stall the game thread. `main.lua` grew the writer: `tallyRead` at
raidsummary's cadence (InMatchStats K_* last-read-wins, `raid.extractedAt`, pawn health,
one loot snapshot at the first extracted-or-dead moment) + `writeTally` on the lobby edge,
bookkept at the world-change edge (raid→menu arms, menu→raid resets, raid→raid keeps).
Syntax-checked (luac -p); DLL rebuilt. Verification markers: UE4SS.log
`raid tally: <outcome> written for the host settle endpoint` + `pvecp_native.log`
`settle tally posted (status 200)` + the host's state.json metadata moving.