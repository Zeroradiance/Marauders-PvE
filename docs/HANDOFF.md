# HANDOFF — resume here after a broken/lost session

**Why this file exists:** sessions can die (transcript size cap, crashes). This is the
cold-start handoff — read this plus [`MASTER-PLAN.md`](MASTER-PLAN.md) and the project
continues without the old chat. Keep it updated in the same turn as any state change.

## Read first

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

## In flight at this handoff (2026-12-23, ~04:00 local)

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
  - **Pivot:** control plane lives in our own extern-C DLL loaded via Lua
    `package.loadlib` (the door pvepatch/pvenet already use in production). Next:
    hello-world control-plane DLL on that door + Rust bridge; verify load + log on the
    next boot.
- **Unverified:** post-raid controller-flip fix (afb67879). Needs one raid in/out; markers
  in UE4SS.log: `raid ended (controller back to menu)` then `re-running the menu-open`.

## Standing rules (do not re-derive)

- All tooling in Rust; docs + commit + push as we go; push ONLY to the Zeroradiance fork;
  never push to upstream HaywireHayley/Marauders-PvE.
- ONE game instance; the agent may launch/close/drive it autonomously.
- Vanilla parity: backend answers the gating service; no mod widget hacks; upstream Lua
  untouched (sync = file-level overlay, never git merge).
- Before touching a system: read upstream `AGENTS.md` / `AI_DESIGN.md` /
  `docs/KNOWN_ISSUES.md` / `docs/notes/` / `docs/internals/` first.
- Keep sessions lean; update these docs in the same turn as any change.