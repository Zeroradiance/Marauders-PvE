# Self-host backend — reference

> **Superseded (2026-12-21).** This is the earlier pre-port reference (the "nakama-lite / stand-in"
> era). The current, authoritative plan is **[`docs/PORT-PLAN.md`](PORT-PLAN.md)** — a full port of
> Nakama to Rust. This file is kept for history only.

The working guide for the `rust-backend` branch: what we are building, what it replaces, the locked
architecture, and the references that prove each piece. The full research record (reasoning, dead ends,
evidence index) is `Marauders_Network_RE_Assessment.md` (~1,700 lines) on the **`reverse-engineering`**
branch; this file is the self-contained distillation for building against.

Last updated 2026-12-21.

---

## 1. Goal

A **self-hosted client-server** setup: our own Rust backend, friends join our raids and play PvE, **no
official backend**. Marauders already plays standalone/offline with the PvE mod (the client hosts itself,
`NM_Standalone`), so nothing here depends on the official online services.

**The join-bounce gate is cleared (2026-12-21):** a second game copy joined the host's raid over loopback,
boarded the ship, pulled its loadout from the stand-in stash, and stayed connected 3+ minutes — **no kick**.
The old ~3 s bounce came from the official online-services / anti-cheat layer, which a self-hosted backend
does not run. Friends joining self-hosted raids is viable (cross-PC needs the host's UDP 7777 reachable,
e.g. ZeroTier — see [COOP.md](COOP.md); lightly tested, parked until asked).

## 2. Locked architecture (§13, settled 2026-12-09)

Everything **we write** is Rust (+ Tauri for the two UI apps). Cross-platform, Windows + Linux.

```
SERVER MACHINE  (dedicated box, or a player-host)
  ├─ UE raid process ─────────── runs the raid world (the engine; clients join THIS)
  │    └─ native glue (shim) ───── the only way Rust reaches into the game
  ├─ Rust AI brain ──────────── bot DECISIONS ("the brain"); runs on the server, fika-style option;
  │                             in-client mode for single-player
  ├─ Rust backend (nakama-lite) ─ accounts/stash/RPC/matchmaking + admin API; replaces
  │                             nakama_standin.py on the same port (7350); serves the web dashboard
  └─ Web dashboard ──────────── admin/player UI, opens in any browser

CLIENT MACHINE  (thin)
  └─ UE client ──────────────── renders + input only. No AI, no backend logic.

DESKTOP APPS (Tauri = Rust core + webview UI)
  ├─ Dashboard (desktop wrapper over the web UI; optional)
  └─ Launcher / orchestrator ── replaces launcher.pyw: starts the server stack, launches the game
                                pointed at the server, pre-raid settings
```

**Locked decisions:** (1) backend = Rust **nakama-lite**; (2) AI = Rust brain + UE hands; (3) AI-on-server
is one mode (single-player may run AI in-client); (4) dashboard = web-first, served by the backend, optional
Tauri wrapper; (5) launcher = Tauri app; (6) the UE raid sim + replication and UE4SS stay as-is (not ours to
rewrite); (7) everything we write builds and runs natively on **both** Windows and Linux.

**Unchanged / not Rust:** the UE raid simulation + replication (the engine — already fast C++), UE4SS as the
mod loader / injection door (third-party C++).

## 3. What the backend replaces (the spec)

The online backend is **multi-service**, not one endpoint (verified in
`exe-re-specs/slice2-nakama-backend-spec.md`, on the `reverse-engineering` branch):

| Service | Role | Client surface |
|---|---|---|
| **Nakama Cloud** (Heroic Labs) | Accounts (Steam auth), stash/inventory, custom RPCs, realtime (parties/matchmaker/notifications) | `nakama-cpp.dll` over WinHTTP |
| **AWS API Gateway** | REST/GraphQL game-state | the exe's own HTTP stack |
| **AWS DynamoDB** | Heavy game-state CRUD | aws-cpp-sdk |
| **AWS GameLift** | **Dedicated raid sessions** (the official server path) | aws-cpp-sdk over WinHTTP |
| **AwsWs** (custom) | Matchmaking websocket | the game's own WS stack |
| **t17os / t17service** | Launcher / auth token | HTTPS |

The client already **speaks Nakama** (`nakama-cpp.dll`), and `pvenet.dll` rewrites the WinHTTP import tables
to point `*.nakamacloud.io` at `127.0.0.1:7350` (TLS dropped). A self-hosted backend that answers on that
port is a drop-in — the client is unchanged.

**The custom surface** = **78 `AwsN_*` native C++ RPCs** in the exe (0 Blueprint/script matches — confirmed
native), plus the live Nakama RPC literals `masterstartfunction` and `healthcheck_rpc`. A replacement backend
must implement them **matching the game's own typos exactly** (the client sends the literal names). All 78 are
listed with their request/response shapes in slice2 §3.

**Spec sources for nakama-lite** (what to build against):
- `backend/nakama_standin.py` — the current Python stand-in; its endpoint list + behaviour *is* the working spec.
- `coverage.json` — unanswered endpoint/RPC counts; the tally of what is still missing.
- `exe-re-specs/slice2-nakama-backend-spec.md` — the RPC + storage surface, disassembly-backed where it matters.
- The exe decomp (232,874 / 232,886 functions saved-C) — the client-side calling surface.

## 4. Nakama is open source — and the build decision

**Verified 2026-12-21:** the Nakama **server** is open source — `heroiclabs/nakama`, **Apache-2.0**, Go,
~14k stars, active. The client SDK `nakama-cpp` is also Apache-2.0. This was already on file in the
assessment §10 ("the real find").

**What the decomp does and does not contain:**
- The exe decomp captured the **client-side calling surface** — including the 78 `AwsN_*` RPCs (native C++ in
  the exe) and how the game calls Nakama. That is the spec any backend must serve.
- It did **not** capture `nakama-cpp.dll`'s internals (slice2 notes the exe only shows the NClient *usage*
  surface) — but nakama-cpp is open source anyway, so we can read it on GitHub.
- It never contained the Nakama **server** logic (Go, runs on AWS, never shipped in the game) — but the
  Nakama engine is open source anyway, and the custom RPCs are fully spec'd by slice2 + the stand-in.

**The decision (already locked, §13):** build **nakama-lite** in Rust — a single static binary, no Docker,
all-Rust, cross-platform. Running the *real* Nakama (Docker + Go + Postgres/Cassandra) is a documented
**fallback** (assessment §8/§10): least work, realtime/parties/matchmaker for free, but heavier, not Rust,
and the custom logic still lands in Nakama modules. One caveat on file: stock Nakama Steam auth verifies the
client ticket against Steam (needs a Web API key for app 1789480, which we don't own) — but the client does
**not** verify JWT signatures (the stand-in's unsigned JWTs work), so a small patch to the auth handler covers
a private deployment. **Stay with nakama-lite** unless ownership/single-binary stops mattering.

## 5. AI — three placements (and where ORBIT fits)

There are three ways to run the bot AI; they are not mutually exclusive:

1. **In-client** (single-player) — the mod's current `ai.lua`; works today, simplest. This is the default for
   one PC.
2. **Headless client + server brain** (dedicated server) — the §13 target. The Rust AI brain (decisions) runs
   on the **server machine**, and the UE raid process it drives also runs there. Marauders has **no UE server
   build**, so the server-machine raid host is a **headless client** (a full game client with rendering off —
   Fika does exactly this, ~25–50% FPS off-load). A true dedicated server would be leaner, but none exists;
   the official dedicated path was **AWS GameLift**, which a self-host replaces with our own raid hosting.
   Sequenced *after* the backend + brain are built, not skipped.
3. **In-process dormancy culling** (ORBIT-style FPS lever) — keep AI in the game process but put distant bots
   to sleep (simulated off-screen fights, hearing-based wakes). See ORBIT below.

**ORBIT** (Chazut/ORBIT v3.6.0, github.com/Chazut/ORBIT) — read in full 2026-12-21; cloned locally at
`references/orbit/` (gitignored). **MIT-licensed** (unlike Fika's CC BY-NC-SA, so patterns *and* code are
reusable with attribution). It is an EFT/SPT bot mod and the closest working precedent for our plan:

- **Stack:** a client BepInEx plugin (hard deps BigBrain + Waypoints + **SAIN**; soft Fika) + an **SPT server
  mod** (`Orbit.Server`) + an embedded Fika bridge + shared config types.
- **Server-side config + web dashboard:** every behaviour tunable lives server-side, edited in a **Blazor/Razor
  dashboard** (17 pages — Ghost Mode, zone editor, personalities, factions, looting, extraction…), and the game
  **fetches it at boot + raid start** ("save in the web UI, applies next raid, no restart"). This validates our
  §13-4 / §14 dashboard design almost exactly.
- **SAIN relationship:** SAIN is a hard dependency and owns **combat** (its BigBrain layer sits at priority 20).
  ORBIT's layer sits at priority 19 (below SAIN combat, above native patrol) and owns everything *between*
  fights — objectives, looting, extraction, Ghost Mode. ORBIT reads SAIN's per-bot personality by reflection and
  maps it to 5 archetypes (Timmy / Cautious / Average / Aggressive / VeryAggressive), each a full behaviour
  tuning block.
- **Ghost Mode:** distant bots go dormant (body deactivated) while ORBIT keeps driving supported activity
  (ghost movement / looting / gunfire investigation), simulated off-screen fights, and hearing-based wakes,
  with min/max awake-bot limits. The FPS lever — same goal as Fika-Headless but in-process.
- **Telemetry:** `OrbitTelemetry` is a stable public DTO surface with capped drain queues (ghost fights /
  wakes / hearing) for external consumers — matches our §16 design.

**What ORBIT validates for us:** server-side config mirror + browser dashboard + thin client (§13/§14);
telemetry drain-queues + diagnostic bundles (§16); and the Fika sync surface (doors, ghost gunfire, scope
views, car extraction, final bot pose) that our co-op netcode will need. **What it does not do:** ORBIT's AI
still runs *inside the game process* — not on a separate server machine. So our **Rust brain on the server**
goes beyond ORBIT, just as it goes beyond Fika (whose AI off-load was a headless *game client*).

**SAIN and Marauders-PvE:** our `ai.lua` already **adapts SAIN's default values** — bot personalities (names
and chance, gear-power window, hold-ground/search values), gear-power scores, per-type difficulty modifiers,
and the hearing-dispersion rule (see `CREDITS.md`). No SAIN *code* is included; our bot AI is written from
scratch in Lua. So the "AI improvements using SAIN" are already shipped as value adaptations; the next step is
moving the decision maths off the Lua game thread into the Rust brain (via PvEBridge), one module at a time.

## 6. Dashboard + telemetry (§14 / §16)

- **Dashboard** = web-first, served by nakama-lite, opens in any browser (no install); optional Tauri desktop
  wrapper over the same UI. Dashboard-editable tunables (`server_config`) + a dashboard-auditable earn log +
  live status (coverage / request log).
- **Telemetry** = opt-in, **off by default**. Structured JSON logs (machine-readable), crash bundles written to
  a queue the backend picks up, listed on the dashboard (live error rate, coverage gaps, recent bundles);
  optional GitHub-issue submission with a repo + token configured. Never phones home unless configured to.
  Scrubbed by default (no Steam IDs, IPs, inventory, credentials).

## 7. Deployment (§17)

- **Docker compose** for the server half (`nakama-lite` + `ai-brain` containers, shared volumes) — *optional
  packaging*, never a dependency. The UE raid-process service lands when a server build exists.
- **Runs without Docker too:** nakama-lite and ai-brain are single native binaries on Windows/Linux.
- **Local single PC (the easy path):** the Tauri launcher starts nakama-lite + ai-brain + the game on one
  machine; the backend listens on localhost:7350 and pvenet points the game at it — exactly how Marauders-PvE
  runs today, just Rust pieces instead of Python/Lua. Download → run launcher → play.

## 8. Order of work

1. **Rust backend (nakama-lite)** — REST half first (auth / account / storage CRUD / the RPCs), realtime WS as
   a marked TODO. Drop-in on port 7350 + the pvenet redirect.
2. **Rust AI brain via PvEBridge** — one module at a time (e.g. soldier targeting), start external (safe),
   verify with `send.sh`; in-process DLL later only if the bridge costs too much.
3. **Launcher + dashboard** (Tauri).
4. **(In-process DLL)** only if the bridge overhead proves too high.

## 9. References

- `Marauders_Network_RE_Assessment.md` — the full research record (`reverse-engineering` branch).
- `exe-re-specs/slice2-nakama-backend-spec.md` — the Nakama/AWS backend spec + the 78 `AwsN_*` RPCs.
- `AI_DESIGN.md` (repo root) — the AI reference design (decision loop, senses, personalities, build plan).
- `backend/nakama_standin.py` + `coverage.json` — the working backend spec + the gap tally.
- `references/fika/` and `references/orbit/` — third-party clones kept for reading (gitignored): Fika (CC
  BY-NC-SA — patterns only) and ORBIT (MIT — patterns + code reusable).
- ORBIT docs worth re-reading when building the brain/dashboard: `README.md`, `BOT_CONTROL_API.md`,
  `TESTING.md`, `Orbit.Fika/README.md`.