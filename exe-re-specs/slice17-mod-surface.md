# Slice 17 — Mod Surface (how mods load / hook)

**Target:** the modding surface — how a mod gets into the game (pak side) and how it hooks the running process
(native side), and what the anti-cheat/DRM constrains.
**Status:** mapped at the mechanism level, grounded in the existing Marauders-PvE project + install survey.
This is the **re-modding pillar's** foundation.
**Method:** 100% read-only. Install survey + network RE assessment + PAK_WORK_STATUS + prior slices.

---

## 1. The three mod layers

A Marauders mod (the Marauders-PvE project is the reference) operates on three layers:

### 1.1 Pak / content layer (UE standard mount + override)
- The shipped content is a **single 10.2 GB `pakchunk0-WindowsNoEditor.pak`** (+ `.sig` signature) under
  `RaidGame/Content/Paks/`.
- UE 4.26 mods mount via the standard mechanisms: a **`_P` suffix pak** (patch pak, mounts after and overrides
  the base), **loose files** in `Content/Paks/` or a `~mod`/`LogicMods`-style directory, or **`--fileopenlog` /
  loose asset loading**. The unpacked tree already ships **plaintext loose files** (INI, `.locres`, `.uplugin`),
  so config/localization/plugin mods are loose-file edits; asset mods (BP/widgets/meshes — the Bulk of Slices
  11–14) go in a patch pak or loose `.uasset`.
- **Why this matters:** the game's moddable surface is overwhelmingly **Blueprint + data** (abilities Slice 11,
  widgets Slice 12, FX Slice 14, GOAP tables Slice 10, progression Slice 13). A mod can reskin/rebalance/add
  content **without touching native code** — the pak/BP layer is the natural mod surface.

### 1.2 Script layer (UE4SS + Lua)
- **UE4SS** (the UE scripting/mod loader) hosts **`mods/PvEDirector`** — **100+ Lua modules** (`main.lua`
  director, `bots.lua`, `rivals.lua`, `ai.lua`, `launch.lua`, `loadout.lua`, …) that drive the PvE experience
  (bot AI, raid director, loadouts) by hooking BP/UE objects at runtime.
- **`mods/PvEBridge`** loads native DLLs and exposes an external command channel (the plug point for a custom
  Rust backend).
- UE4SS is **added by the mod** — the clean install has no UE4SS (verified: no `d3d11.dll`/`xinput`/UE4SS proxy
  in the install's Binaries).

### 1.3 Native layer (DLL injection / IAT redirection)
- **`pvenet.dll` / `pvepatch.dll`** — native C DLLs loaded via PvEBridge that do **import-table (IAT)
  redirection**: they redirect the game's network calls to a private/local server. This is the UE analogue of
  fika's BepInEx `Fika-Plugin` (C# hooks).
- The clean-install native DLLs are the game's own: `aws-c-*.dll` (AWS), `nakama-cpp.dll`, `pgos_client.dll`,
  `steam_api64.dll`, `tbb.dll`, `turbojpeg.dll` — the backend/steam/perf libs (re-dlls workstream).

## 2. What the DRM / anti-cheat constrains (the hard boundaries)

Denuvo Anti-Cheat + EAC/EOS shape *how* a mod can run. **Evidence-checked 2026-12-18 against the actual binary**
(`native_names` scan of the exe + `dd` string context):

> **Correction:** an earlier note (network assessment, 2026-12-08) listed "two separate Denuvo products" —
> Anti-Tamper **and** Anti-Cheat. Re-scanning the exe, **every Denuvo string is "Anti-Cheat"** — `Denuvo
> Anti-Cheat stub notice`, `Global\DenuvoAntiCheatUpdateServiceLauncherMutex`, `\\.\pipe\DenuvoUpdateService`,
> `denuvo-anti-cheat.sys`, `denuvo-anti-cheat-api-stub.dll`, `denuvo_dl`. **`ANTI-TAMPER`/`AntiTamper` = 0
> hits.** There is no standalone Denuvo file in the install either. The "Anti-Tamper" label was an *inference*
> from "Exe is Denuvo-protected" + code appearing moved/virtualized — but Denuvo Anti-Cheat itself also
> virtualizes/moves code, so the two were conflated. **Only Denuvo Anti-Cheat is evidenced.** (The network
> assessment should be corrected accordingly.)

| Protection | Evidence | Constraint on modding |
|---|---|---|
| **Denuvo Anti-Cheat** (confirmed in exe) | Strings above; `denuvo-anti-cheat-runtime.dll` + "Denuvo Anti-Cheat Update Service" run while the game is up; components "never touched", challenges never answered. Some code appears moved/virtualized (a syscall-stub patch got the process killed, exit -1) | Constrains *going online* with a modded client. The `ServerChallenge(TokenReturn, TokenReturn2)` RPC is plausibly its channel (unproven). **IAT patching (what `pvenet.dll` does) is NOT detected** — so the native redirect approach works offline. |
| **EasyAntiCheat** | Present, but services Stopped; skipped by launching the exe directly | Not a blocker for offline/local play. |
| **EOS anti-cheat** | Loaded but its functions are never used | Not a blocker. |

**Reading:** the working mod model is **offline / local (listen-server) play** — UE4SS Lua + IAT-redirect DLLs
to a local server, with the official online services (PGOS/Nakama/AwsWs) bypassed. Going *online* with a modded
client hits Denuvo Anti-Cheat (the join-bounce, parked — needs live consent + AC ground rules).

## 3. How this fits the whole-game picture + self-host

- **Slices 6–16** mapped *what* the game is; **Slice 17** shows *how a mod changes it*: pak/BP for content
  (the dominant surface), UE4SS Lua for runtime behavior, native DLL for network redirection.
- **Self-host path (settled, assessment §13):** the client-hosted listen-server model + solve the join bounce.
  The mod's native redirect (`pvenet.dll` → local server) + UE4SS director are the client-side hooks; the Rust
  backend (nakama-lite) is the server side. The `PvEBridge` command channel is the natural plug point for a
  custom Rust backend.
- **Recoverability:** every mod surface is either (a) pak/BP data (fully extracted — Slices 11–14), (b) UE4SS
  Lua (readable), or (c) native DLL (re-dlls workstream). Nothing is unrecoverable; the only *runtime* unknown
  is the join-bounce (parked, needs consent).

## Open items (Slice 17)
- **Join-bounce runtime** — parked (needs live consent + AC ground rules). The `ServerChallenge` RPC + the
  client-side `SetMatchStartedDontLetOthersJoin` are the leads.
- **`pvenet.dll`/`pvepatch.dll` deep pass** — the IAT-redirect mechanics (re-dlls workstream) — confirms exactly
  which imports are redirected for self-host.
- **UE4SS hook surface** — which UE/BP objects PvEDirector hooks (from the PvE project's Lua, not the exe) —
  relevant if extending the director.