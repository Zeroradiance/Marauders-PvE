# Marauders self-host backend — full Nakama → Rust port

The backend for the **Marauders** self-host project: a **complete port of Nakama to Rust** (the
online backend the game ships with), so you and your friends can play **PvP and PvE on your own
server** — no official servers, no third-party matchmaking. One codebase, two editions:

- **Lite** — a single program with storage built in. Double-click and play on your PC. No Docker,
  no database to install.
- **Full** — the same program pointed at a real database, plus the admin dashboard, NAT punching,
  and every port selectable. For a dedicated / self-host server.

This branch is **backend-only**. The rest of the project lives on other branches:

- **Game mod** (makes Marauders playable offline / PvE) → `linux-launcher` branch.
- **Reverse-engineering** (Ghidra decomp, network map, the 78 `AwsN_*` RPC specs) →
  `reverse-engineering` branch.

## The plan (authoritative)

**[`docs/PORT-PLAN.md`](docs/PORT-PLAN.md)** is the working plan: the complete Nakama subsystem menu
(everything is in scope — no trimming), the crate that mirrors each subsystem, the phase order, and a
rolling status section. `docs/BACKEND-REFERENCE.md` is the earlier pre-port reference, kept for
history.

The whole-project picture (state + open lanes + standing rules) is
**[`docs/MASTER-PLAN.md`](docs/MASTER-PLAN.md)**; the in-game/native plan is
[`docs/NATIVE-CONTROL-PLANE.md`](docs/NATIVE-CONTROL-PLANE.md).

## What rides alongside the port

- **Server-side AI** — read the game's real AI from the decomp and run it on the server (AI brain,
  ORBIT/SAIN bot pattern), so a hosted raid has real AI.
- **Proper party / raid** — invite / guild / group-party through the backend, then join a raid a
  **server hosts** (headless UE raid), replacing the current "both clients launch their own raid"
  hack.
- **PvP** — players join different parties and fight player-vs-player, not just co-op vs bots.
  Backend side landed: an explicit `pvp` matchmaking search pairs two searching parties into one
  versus match with opposing sides (async ticket lifecycle; the join handshake carries teams).
- **Mod audit** — compare the current mod's Lua/patches against the decompiled exe + pak truth, so
  fixes come from the game's own code instead of guesses.
- **In-game overlay settings page** — our own cross-built Windows build of the GBE overlay fork
  hosts one in-game settings surface (upscaler, AI tuning, crew, debug, raid conditions) behind a
  single keybind; the mod's scattered F8–F11 menus retire into it. The baseline DLL is built and
  live-verified (2026-12-24); the page writes the same config files the mod already reads.
  Plan + build recipe: [`docs/INGAME-OVERLAY-PLAN.md`](docs/INGAME-OVERLAY-PLAN.md).

Improvements are checked against the **upstream issue tracker** (`HaywireHayley/Marauders-PvE`) so the
work lands as real fixes to things players report broken or missing.

## Layout

| path | what it is |
|---|---|
| `docs/PORT-PLAN.md` | the plan + rolling status — start here |
| `docs/MASTER-PLAN.md` | whole-project state + open lanes — the big picture |
| `docs/NATIVE-CONTROL-PLANE.md` | the away-from-Lua native C++ control-plane plan |
| `docs/INGAME-OVERLAY-PLAN.md` | in-game overlay lane: build recipe, patch mirror, options-page contract |
| `crates/nakama-protocol/` | shared API request/response + realtime types |
| `crates/nakama-auth/` | authenticate providers → session → lookup/logout |
| `crates/nakama-storage/` | keyed object storage (stash / inventories / profile) — memory / embedded file (lite) / postgres (full) backends |
| `crates/nakama-core/` | friends / guilds / leaderboards / notifications / channel chat |
| `crates/nakama-realtime/` | message router, presence, stream manager (channels) |
| `crates/nakama-match/` | match lifecycle + matchmaker (raids, PvP sessions) |
| `crates/nakama-runtime/` | RPC dispatch + module lifecycle hooks (VM backends plug in) |
| `crates/nakama-console/` | admin API: console login, user/group/storage admin, settings, audit |
| `crates/nakama-punch/` | NAT hole-punch rendezvous (full edition): friends behind NAT connect peer-to-peer |
| `crates/nakama-ai/` | server-side raid-AI brain — the exe's data-driven GOAP planner (goal regression over a bitset world) + bot catalog from the game's AI DataTables |
| `crates/pve-bridge/` | host-side bridge daemon — owns the backend raid-AI session, queues fresh brain starts into the in-game mod's step queue, proxies perception feeds |
| `crates/nakama-server/src/console_http.rs` | the admin dashboard (single-file HTML) + console API on the console port |
| `crates/nakama-server/` | the server binary: config/logger/metrics/shutdown, HTTP API + websocket gateway, the 78-RPC game registry |

## Status

Landed (compiling, tests passing): workspace scaffold, `nakama-protocol`, `nakama-auth`,
`nakama-storage`, `nakama-core`, `nakama-realtime`, `nakama-match`, `nakama-runtime`,
`nakama-console`, `nakama-ai`, `nakama-server` (boots every service + config/logger/metrics/shutdown, HTTP API + realtime
websocket on the client port). The game RPC registry landed: all 78 `AwsN_*` ops with the exe's exact
names, 61 wired to ported services and verified live over HTTP — including the party/raid
backend (party registry, MM ticket lifecycle, unified MM entry points returning live-style
session info with a raid-host pool allocator, crew chat/info/look) — 17 deliberately
unregistered with documented blockers (truthful code-5 misses until tournaments, twitch,
and kick/ban workstreams land). Game integration is complete: Steam ticket verification ported from the oracle
(real `partner.steam-api.com` call, offline fallback, keys never leaked), pvenet redirect target
(127.0.0.1:7350) matches the default socket port, and every port is selectable.
The admin dashboard landed on the console port (players / crews / storage / settings / audit,
token-guarded + audited), the lite edition now persists (embedded JSON storage under
`MARAUDERS_DATA_DIR`, survives restarts), NAT punching landed (`nakama-punch` UDP
rendezvous, selectable port), and the full edition's database driver landed
(`nakama-storage` `SqlBackend`: postgres wire protocol, boot switch on `MARAUDERS_DB_DSN`,
fatal if the DB is unreachable so volatile storage can never eat friends' data; verified
against a real Postgres container). The server-side AI brain landed (`nakama-ai`): the exe's
data-driven GOAP raid-AI planner ported (goal regression over a bitset world state,
priority-gated execution, the 13 `Brain_*` atoms), a catalog loader for the game's AI
DataTables via `MARAUDERS_AI_DATA_DIR`, a per-raid bot session layer (roster from
loadout rows, respawn lifecycle, perception feeds, JSON snapshots), and a key-guarded
raid-AI host API (`/raid-ai/*`, `MARAUDERS_HOST_API_KEY`, fail-closed) a raid host /
PvEBridge drives — verified live over HTTP against the real pak tables. The catalog now
carries the decoded `GoalFinishingConditions` (the `K_*` world-state keys with each goal's
polarity) and the archetypes' action-blueprint lists, and brains select real goals from
them (polarity-aware). Action rule data landed: the 66 action blueprints' CDO override
bags (ue4parse `--cdos`, `MARAUDERS_ACTION_RULES_DIR`), merged down the blueprint super
chain, give each archetype's actions effects/preconditions/priority — brains now execute
actions, not just select goals (a started action's effects land in the current world,
dirtying the next replan; goal progress and plan completion follow), live-verified over
the host API (`G_Warning` selected → `start:<id>` → effects satisfy the desired state →
idle). Tier stays an honest gap — the executeGOAP tier table lives in the exe's action
switch, not the CDO bags, so every action starts at tier 0 and the same-tier hold engages.
The host side of the bridge landed as `pve-bridge`: a daemon that owns one backend
session, turns each fresh `start:<id>` into a line in the mod's bridge-folder step queue
(deduped per slot), and proxies the perception feeds so the mod/tools never hold the host
API key — live-verified against the real tables (`slot=0 action=21 goal=G_Warning`
queued, then idle once the effects satisfied the desired state). The mod-side Lua
execution hook (what actually runs a queued action in-game) comes with the mod repo.
Voice stays on the Vivox SDK client-side (decision
documented in `PORT-PLAN.md`). Editions phase complete.
See `PORT-PLAN.md` §Status.

## Building

```bash
cargo build              # debug
cargo build --release    # optimized
cargo test               # all crate tests
```

Runs on Windows and Linux. The **lite** edition is a single static binary (no Docker / DB); the
**full** edition adds a database + dashboard.