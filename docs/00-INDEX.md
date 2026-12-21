# 00 — Master Index (read this first)

**What this repo is:** a static reverse-engineering workspace for *Marauders* (Steam 1789480, UE 4.26),
built toward a self-hosted client-server with an own Rust backend, modding, and offline play. All work is
read-only; the game was never run or modified during RE.

**If you are an AI assistant** (Claude Code / Qwen Code): read `AGENTS.md` first — it is the single
source of truth for AI agents; `CLAUDE.md` (`@AGENTS.md`) and `QWEN.md` are thin pointers to it, and
`.qwen/skills/marauders-re/` carries the structured continuation skill.

**How to read this repo:**
1. `README.md` — what the project is + status + ground rules.
2. **This file** — the map of every directory, spec, and evidence file.
3. `docs/10-DEV-HANDOFF.md` — **how to continue the work** (use the findings, resume the Ghidra DB without
   re-analysing, the standard new-disassembly workflow). Read this before digging in.
4. `AGENTS.md` — **the AI-agent contract** (ground rules, verified state, workstreams, parallel lanes).
5. `docs/60-COLLABORATION.md` — **how multiple people + AI tools contribute** (task board, claim
   protocol, DB lanes, deposit protocol, the `doc-check` consistency gate).
6. `docs/20-METHODOLOGY.md` — **how the RE was done** (principles, the three phases, the evidence chain,
   the verification philosophy, what's deferred and why).
7. `docs/50-REPRODUCING.md` — **how to reproduce this workspace** (Path A: resume from the shipped DB;
   Path B: full from-scratch rebuild with per-phase verification gates).
8. `docs/30-PAK-OUTPUTS.md` — **what's in `pak-extracted/`** (every category, key files, how to read it).
9. `docs/40-TOOLING.md` — **every script in `scripts/`** (role, exact CLI, output location).
10. `RE-STEP-TRACKER.md` — live progress (done / in-progress / queued).
11. `exe-re-specs/SUBSYSTEM-MAP.md` — the whole-game subsystem coverage map (the exe inventory).
12. Individual `exe-re-specs/sliceN-*.md` — the detailed findings per subsystem.
13. `exe-re-specs/pak-exe-cross-reference.md` — the pak↔exe cross-link layer.
14. `exe-re-specs/disasm/DISASM-EVIDENCE.md` — the verification narrative (decompiler coverage, AIF probe).

---

## 1. Top-level directory map

| Path | What it is |
|---|---|
| `README.md` | Project overview, status, ground rules. |
| `AGENTS.md` | **Single source of truth for AI agents** — `CLAUDE.md` (`@AGENTS.md`) + `QWEN.md` point to it; the continuation skill lives at `.qwen/skills/marauders-re/` (mirrored for Claude Code). |
| `RE-STEP-TRACKER.md` | Live step tracker — every completed/in-progress/queued item. |
| `docs/` | This documentation layer: `00-INDEX.md` (master index) · `10-DEV-HANDOFF.md` (how to continue + resume the Ghidra DB) · `20-METHODOLOGY.md` (how the RE was done) · `30-PAK-OUTPUTS.md` (what's in `pak-extracted/`) · `40-TOOLING.md` (every script + CLI) · `50-REPRODUCING.md` (reproducing the workspace: resume vs from-scratch) · `60-COLLABORATION.md` (how multiple people + AI tools contribute: task board, lanes, deposit protocol, doc-check gate). |
| `exe-re-specs/` | **The RE findings.** Slice specs 2–29 + subsystem map + cross-reference + `disasm/` evidence. |
| `scripts/` | **All tooling** — Rust drivers + Ghidra Java executors (see §5). |
| `pak-extracted/` | **Every pak-side extraction output**, grouped by category (see §2). |
| `references/` | External reference repos: `fika/`, `ue4view/`, `cue4parse/`, `marauders-wiki/`. |
| `exe-re.cany/` | Craft Anything RE project data (annotations / evidence / investigation / journal / unknowns). |
| `Marauders-PvE/` | The PvE mod project (own git repo) — the offline/standalone play target. |
| `ue4parse/` | UE4 parsing tool (own git repo, Rust). |
| `Marauders_Network_RE_Assessment.md` | The network/backend RE assessment (the "what's the network model" doc). |
| `PAK_WORK_STATUS.md` | Pak extraction status log. |
| `.ghidra-cache/`, `ghidra-*-scratch/`, `pak-test/` | Regenerable / large — **git-ignored**. |

---

## 2. `pak-extracted/` — pak-side outputs (old → new path map)

All pak extraction outputs were regrouped from the repo root into category folders. Each source directory
kept its original name inside its category, so provenance is intact. **Old → new:**

| Category | Contains (old root dir → new path) | What's in it |
|---|---|---|
| `functions/` | `functions_out/` | `functions.jsonl` — 10,174 decoded Blueprint script functions (the BP/modding surface). |
| `names/` | `names_out/` | `names_census.jsonl` — 5,484 unique name census (occurrence frequency). |
| `datatables/` | `datatables/`, `fulltree_dt_out/`, `data_survey_out/`, `cdos_stats/` | Decoded UE DataTables (node spawns, AI loadouts, loot, ships, armor, weapons, CDO stats). |
| `locres/` | `locres_out/`, `locres_out_rs/` | Localization res files (text strings, both extractor passes). |
| `config/` | `config_out/`, `ini_out/`, `ini_out_rs/` | Game INI / config extraction. |
| `media/` | `sounds_out/`, `asset_registry_out/`, `asset_registry_out_rs/`, `misc_surface_out/`, `surface_out/` | Sound exports (9,842), asset registry (class/object paths), font/ICU/PNG manifests, surface census. |
| `levels/` | `level_actors/`, `level_payloads/`, `level_reports/`, `payloads_out/`, `payloads_out_v2/`, `payloads_engine_out/`, `planet_killer_payloads.json` | Level actor/payload extraction + reports. |
| `plugins/` | `plugins_out/`, `uplugin_out/`, `uplugin_out_rs/`, `rigvm_out/`, `userdefined_out/` | Plugin descriptors (.uplugin), RigVM, user-defined structs. |
| `misc/` | `cdos_out/`, `bulk_out/`, `terrain_out/`, `kismet_disasm.txt`, + run logs | CDO scans, bulk/ubulk data, terrain findings/renders, Kismet disasm, extraction logs. |

> `_rs` suffix = the Rust re-extractor pass (vs. an earlier pass). Both kept for cross-checking.

---

## 3. `exe-re-specs/` — the findings (slice specs)

Numbered specs, each a subsystem write-up grounded in `disasm/` evidence. (Numbering starts at slice2 —
slice1 was folded into `SUBSYSTEM-MAP.md`.)

| Slice | Title |
|---|---|
| `SUBSYSTEM-MAP.md` | Full-exe RE subsystem coverage map (the whole-game picture). |
| `pak-exe-cross-reference.md` | How pak artifacts (functions/names/sounds) interlock with the exe. |
| `slice2-nakama-backend-spec.md` | Nakama / AwsN backend spec. |
| `slice3-matchmaking-flow-spec.md` | Matchmaking flow spec (PGOS/AwsWs). |
| `slice4-join-bounce-static.md` | Join-bounce static analysis (runtime PARKED). |
| `slice5-gamelogic-replication-spec.md` | Game-logic / replication spec (MYTurret + replication surface). |
| `slice6-raid-lifecycle-spec.md` | Raid lifecycle / match-flow spec (BP/asset level). |
| `slice7-raidgame-native-classes.md` | RaidGame native class layer (exe C++ foundation). |
| `slice8-player-native-classes.md` | Player/character native class layer (movement + player-state). |
| `slice9-combat-native-classes.md` | Combat native class layer (weapons, attachments, loot, pickups). |
| `slice10-ai-native-classes.md` | AI native class layer (controllers, bots, GOAP). |
| `slice11-gas.md` | GAS / AbilitySystem native + Blueprint layer. |
| `slice12-ui.md` | UMG UI native + Blueprint layer. |
| `slice13-progress-audio.md` | Progression / economy + audio. |
| `slice14-render-physics.md` | Rendering / materials / FX + physics / destruction. |
| `slice15-engine-remainder-triage.md` | Engine-remainder triage (nothing unaccounted). |
| `slice16-pgos-weaver.md` | PgosWeaver / launcher (PGOS frontend). |
| `slice17-mod-surface.md` | Mod surface (how mods load / hook). |
| `slice18-dll-deep-pass.md` | DLL deep pass (inventory + roles + self-host relevance). |
| `slice19-awsws-url.md` | AwsWs WebSocket URL assembly (RESOLVED to structure). |
| `slice20-raidgame-native-lifecycle.md` | **RaidGame native match lifecycle (behaviour layer)** — Pillar 1. |
| `slice21-replication-protocol-detail.md` | **Replication protocol detail (custom movement RPC family)** — Pillar 2: stock UE movement RPCs replaced; `ServerMove*` family + correction handshake + native movement anti-cheat + RepLayout vocabulary + proven call chain. |
| `slice22-combat-detail.md` | **Combat deep (fire path / hit-validation / turret+frigate)** — Pillar 3: 3-layer `ServerFireProjectile` fire architecture + 9 combat registries + bespoke hit-validation/lag-compensation pipeline + ballistics (linear drag) + normalised health + `ERaidHitBoxArea` + EOS damage logging + turret/frigate flows. |
| `slice23-ai-detail.md` | **AI deep (GOAP planner / perception / movement)** — Pillar 4: priority-ordered goal-regression planner over a bitset world state (not A*/HTN) + executeGOAP priority-gated action switch + ~80-entry action/condition registry + perception chain (`AIWeaponLosTrace`/`TestPawnLineOfSight`) + AI-fire reuse of the Pillar 3 combat stack + lunge/shuffle/patrol movement impls + squad AI + GAS target-data cross-link. |
| `slice24-game-callgraph-sweep.md` | **Game call-graph sweep (Phase 2 wave BFS)** — decompiles every game-range function reachable from the analyzed surface until the BFS frontier converges; later reopened by the caller-direction audit (spillover waves 36–51, stage105–120) and driven to a fixed point with 0 closure gaps. |
| `slice25-phase3-cross-reference-completeness.md` | **Cross-reference completeness (Phase 3)** — every callee accounted for: all 174 named non-`FUN_14*` pairs classified with direct evidence (stage101/102); the 5 `.data2` monsters characterized by manual disassembly reading (stage77 + stage103) — all engine/editor descriptor-registry table builders, no gameplay logic. |
| `slice26-phase4-final-verification.md` | **Final verification (Phase 4)** — RE verified from both directions: downward closure (every callee accounted for) + upward fixed point (every caller in the evidence set or attributed); 0 gaps — 5,302 `FUN_14*` decompiled, 7 attributed failures (stage104–120). |
| `slice27-full-decomp-failure-recovery.md` | **Full-decomp failure recovery (Phase 5 residual)** — accounts for every one of the 21 saved-C sweep failures; Ghidra 12.2 recovery runs banked 9 functions; honest residual = `FUN_141ae8d20` (RAM wall, parked) + 11 Denuvo `.xcode` fragments (static wall). |
| `slice28-naming-walkthrough.md` | **Naming walkthrough (T3, grep-only)** — where names survive in the stripped exe: 1,929 unique `Class::method` anchors (2,808 ≈ 1.2% of functions directly nameable), 636 `Pgos*` + 218 `PgosClientAPI*` endpoint names, 129 `Raid*` names, the `RaidEngine` module tree, D3D11+D3D12 RHI refs (early T9 recon), worked name→address examples, and the pak reflection-name bridge. Feeds T6. |
| `slice29-cross-reference-understanding.md` | **Cross-reference / understanding pass (T6, consolidation)** — the unified "how it all fits together" model: exe native game logic ↔ pak blueprint/content ↔ DLL backend layer ↔ self-host backend; per-subsystem state refresh (corrects the stale SUBSYSTEM-MAP "PENDING" statuses); DLL roles confirmed with recovered-C symbol evidence (`pgos::client::CMatchmakingRaw` / `IClientFriends`+`steammessages_clientserver.proto` / CEF3 build 3071); naming tie-in; honest residuals with recovery paths; T9 forward pointer. |
| `decompiler-failure-recovery-runbook.md` | **Decompiler-failure recovery runbook** — the procedure for functions the automated decompiler cannot produce C for (timeout / forced-merge / memory-range / process-died / buffer): R1 retry with adjusted budgets → R2 AI disasm-read characterization → R3 tool/version substitution (check upstream issues first — e.g. forced-merge #9700 fixed on master, milestoned 12.3); honest status vocabulary (`recovered` / `characterized` / `parked` / `static-wall`). Codified 2026-12-20; first application = the 2 EOSSDK forced-merge funcs (known upstream bug, fix lands in Ghidra 12.3). |

Supporting: `subsystem_map.json` (machine-readable map), `media/`, `rust-types/`.

### `exe-re-specs/disasm/` — raw evidence
- `DISASM-EVIDENCE.md` — the verification narrative (§9 AIF orphan probe, §10 decompiler coverage).
- `stage1…stage59-*.json` — Ghidra query dumps (strings, dispatch tables, class reg, join gate, GameLift
  registry, descriptors, lifecycle, replication protocol, combat registries/fire-path/hit-validation, AI
  GOAP registries/planner-search/perception/movement).
- `decomp-coverage.json` / `decomp-coverage-full.json` — decompiler coverage (sample 100% / exhaustive 99.99%).
- `aif-scan-report.json` — AIF orphan-instruction probe (clean, no hidden code).
- `native_names-*.json` — PE string→VA locator output per pillar (ai, audio, awsws, combat, gas, player,
  render, ui, raidgame, lifecycle).
- `denuvo-check.json`, `sentry-check.json`, `sigis-*.json`, `apigw-caller.json`, etc. — targeted probes.

---

## 4. The evidence chain (how a claim is backed)

Every finding follows: **name → VA → xref → decompile → write-up.**
1. `scripts/native_names` locates a name (ASCII/UTF-16) in the PE → virtual address.
2. `scripts/ghidra-query` (CraftQuery.java) resolves that VA in the Ghidra DB → data xrefs / function
   decompile / disasm / callers / callees / referenced strings.
3. The result is saved as a `disasm/stageN-*.json` evidence file.
4. The spec slice (`exe-re-specs/sliceN-*.md`) cites the evidence and states the finding + honest depth note.

Coverage/verification claims are proven against actual binary data (`decomp-coverage-full.json`,
`aif-scan-report.json`) — never restated as inference.

---

## 5. `scripts/` — tooling (Rust + Ghidra Java executors)

| Tool | Language | Role |
|---|---|---|
| `ghidra-query/` | Rust driver + `share/CraftQuery.java` | Query the analysed Ghidra DB: decompile, disasm, xrefs, callers/callees, ptr-table dumps. |
| `ghidra-query/share/RunAIF.java` | Java executor | Aggressive Instruction Finder sweep (orphan-instruction probe). |
| `ghidra-query/share/DecompCoverage.java` | Java executor | Decompile-coverage sweep (sample / exhaustive). |
| `native_names/` | Rust | PE string→VA locator (ASCII + UTF-16LE), the name→address bridge. |
| `jsonx/` | Rust | Std-only JSON reader (query JSON evidence files). |
| `subsystem_map.rs` | Rust | Builds `subsystem_map.json` from pak-extracted artifacts. |
| `extract_media.rs`, `extract_soundwaves.py`*, `media_scan.rs`, `embedded-media-scan/` | Rust* | Media/sound extraction. |
| `characterize_terrain_ubulk.py`*, `analyze_struct_array.py`*, `decode_userdefined.py`* | Python (legacy) | Early extraction helpers — **legacy; new work is Rust-only.** |
| `ghidra-cache-persist/` | Rust | Persists the Ghidra `.rep` DB. |
| `dll-sweep/` | Rust | Phase 6 DLL saved-C sweep (50 binaries → `disasm/dll-decomp/<name>/`). |
| `doc-check/` | Rust (std-only) | **Repo-consistency gate** — 8 checks (saved-C shards, recovery adjudication, doc coverage numbers, DLL sweeps, index completeness, evidence citations, gitignore, push-readiness); run before every commit (`40-TOOLING.md` §11). |
| `monster-watchdog/`, `auto-relaunch-stage135.sh`, `sweep-watch.sh` | Rust / Bash | Run watchers + sweep status gate (`40-TOOLING.md` §11). |

\* Python files are legacy (pre-directive); they are kept for provenance/reproducibility but **all new
tooling is Rust**.

Run convention (clear the Qwen env lib path):
`cd scripts/<tool> && env -u LD_LIBRARY_PATH ./target/release/<tool> … --out <repo-path>`.
**Always point `--out` at a repo path — never `/tmp`.**

---

## 6. Cross-link layer (functions ↔ names ↔ DLLs ↔ exe)

The pak side and exe side are tied together (see `exe-re-specs/pak-exe-cross-reference.md`):
- **functions ↔ names:** `pak-extracted/functions/functions.jsonl` (BP script functions) ↔
  `pak-extracted/names/names_census.jsonl` (name census) — the BP/modding surface.
- **names ↔ exe:** `scripts/native_names` maps a name to an exe VA; `disasm/native_names-*.json` are the
  per-pillar name→address indexes (combat, ai, gas, player, render, ui, raidgame, awsws, audio).
- **exe ↔ DLLs:** `slice18-dll-deep-pass.md` inventories the DLLs and their roles; the exe's statically-linked
  GameLift/AwsWs/EOS surface is mapped in slices 2/3/4/19/20.
- **backend ↔ exe:** Nakama/AwsN (slice2), PGOS/GameLift matchmaking (slice3/16/20), join gate (slice4/20).

---

## 7. GitHub notes

- The workspace is a git repo with a clean baseline commit (`main`).
- **Embedded git repos** (`Marauders-PvE/`, `references/fika/*`, `ue4parse/`) are gitlinks — decide submodule
  vs. vendor vs. exclude before pushing.
- **Size:** the tracked tree is **3.24 GiB across 13,642 files** (verified 2026-12-20, `git ls-tree -r -l HEAD`).
  **Six files exceed GitHub's 100 MiB per-file hard limit** — `misc/bulk_out/bulkdata_scan_raids.jsonl` (417 MiB),
  `levels/payloads_out/payloads.jsonl` (355 MiB), `levels/payloads_out_v2/payloads.jsonl` (355 MiB),
  `dll-decomp/libcef.dll/decomp-all-000.jsonl` (110 MiB), `full-decomp/decomp-all-002.jsonl` (109 MiB),
  `dll-decomp/EOSSDK-Win64-Shipping.dll/decomp-all-000.jsonl` (104 MiB) — Git-LFS, prune, or host elsewhere
  before pushing. The list is auto-maintained by `scripts/doc-check` (check 8); near-limit watch:
  `full-decomp/decomp-all-001.jsonl` (98 MiB).
- **Saved-C evidence shards:** `disasm/full-decomp/` (~423 MiB) + `disasm/dll-decomp/` (~874 MiB) are
  work-product evidence (in git) — `doc-check` re-verifies their per-file sizes against the 100 MiB limit.
- **The analysed Ghidra DBs are NOT in git** (git-ignored, too large). The **12.2 copy (4.4 GB)** ships on
  **Proton Drive** (`protondrive:Marauders-RE/ghidra-12.2-scratch/` — see `PROTON-DRIVE-README.md` §5);
  the 2.2 GB 12.1.4 DB is build-machine only. See **`docs/10-DEV-HANDOFF.md`** for how a new dev resumes
  deep Ghidra work from them without re-analysing.
- The RE work lives on the fork's **`reverse-engineering` branch**
  (`github.com/Zeroradiance/Marauders-PvE`); oversized artifacts go to Proton Drive per
  `PROTON-DRIVE-MANIFEST.md`.