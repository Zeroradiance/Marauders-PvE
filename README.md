# Marauders — Reverse Engineering & Self-Host Workspace

Static reverse-engineering workspace for **Marauders** (Steam app 1789480, Unreal Engine 4.26), aimed at a
**self-hosted client-server** with an own Rust backend, modding, and offline play. Everything here was produced
by **read-only static analysis** — the game install was never modified, and the game was never run or debugged
during this work.

> **Start here → [`docs/00-INDEX.md`](docs/00-INDEX.md)** — the master index that explains every directory,
> every spec slice, every evidence file, and what each one means. Read that first.

## What this is, in one paragraph

The game's content (paks) and its native executable were extracted and analysed to produce a complete picture
of how a raid works: matchmaking → join → deploy → node-based raid → evacuation → rewards, plus the
replication, combat, AI, GAS, UI, and backend (Nakama / PGOS / GameLift / AwsWs) subsystems. The findings are
written up as numbered **slice specs** (`exe-re-specs/sliceN-*.md`), each grounded in raw evidence
(`exe-re-specs/disasm/*.json`) produced by the Rust tooling in `scripts/` driving a bundled Ghidra 12.1.4.

## Status (as of 2026-12-20)

| Work stream | State |
|---|---|
| **Pak extraction** (functions, names, locres, datatables, ini, media, sounds, levels, plugins) | **100% complete** — `pak-extracted/` |
| **Exe saved-C coverage** (every listed function decompiled to saved pseudo-C) | **232,874 / 232,886 (99.99%)** — `exe-re-specs/disasm/full-decomp/`; residual 12 = `FUN_141ae8d20` (parked — needs a 128 GB+ machine, runbook staged) + 11 Denuvo `.xcode` fragments (static wall) |
| **Exe static verification** (full Ghidra decompiler coverage 99.99% exhaustive, AIF orphan probe clean) | **Complete** — `exe-re-specs/disasm/DISASM-EVIDENCE.md` §9–10 |
| **Spec slices 1–29** (subsystem RE write-ups) + **all four gameplay pillars** | **Written** — `exe-re-specs/` (pillars: slice20–23; T6 consolidation: slice29) |
| **DLL sweep** (53 install DLLs → 50 unique binaries) | **Swept; 584,735/584,754 (99.997%) saved-C** — `exe-re-specs/disasm/dll-decomp/`; the 32 game-relevant failure funcs (pgos/steamclient/libcef) recovered 2026-12-20 (stages 132/133/134). **19 engine/third-party funcs remain** (EOSSDK 9, embree 3, d3dcompiler_47 3, d3dcompiler_43 2, APEX_Destructible 1, dbghelp 1) — recovery paths in `slice18` §4, recovery staged as stages 136–141 |
| **Join-bounce runtime observation** | **Parked** — needs explicit user consent + anti-cheat ground rules |
| **Packaging / AI layer / documentation** | **This structure** — `AGENTS.md` + `docs/00`–`50`; **local git only** (public-vs-private decision pending) |

## Repository layout

```
marauders/
├── README.md                 ← you are here
├── AGENTS.md                 ← SINGLE SOURCE OF TRUTH for AI agents (Claude Code / Qwen Code)
├── CLAUDE.md · QWEN.md       ← thin pointers to AGENTS.md (one per AI tool)
├── .qwen/skills/marauders-re/ ← structured RE-continuation skill (mirrored for Claude Code)
├── RE-STEP-TRACKER.md        ← live progress tracker + project memory (done / in progress / queued)
├── docs/                     ← documentation layer
│   ├── 00-INDEX.md           ← MASTER INDEX — every artifact, what it means, old→new path map
│   └── 10/20/30/40/50/60     ← handoff · methodology · pak-outputs · tooling · reproducing · collaboration
├── exe-re-specs/             ← the RE findings: slice specs 1–29 + disassembly evidence
│   ├── sliceN-*.md           ← numbered subsystem specs (the "what we found" docs)
│   ├── SUBSYSTEM-MAP.md      ← whole-game subsystem map
│   ├── pak-exe-cross-reference.md ← how pak artifacts interlock with the exe
│   └── disasm/               ← raw evidence JSON (stage dumps, coverage, AIF, native_names) + DISASM-EVIDENCE.md
├── scripts/                  ← all tooling (Rust drivers + Ghidra Java executors)
├── pak-extracted/            ← every pak-side extraction output, grouped by category
│   ├── functions/ names/ datatables/ locres/ config/ media/ levels/ plugins/ misc/
├── references/               ← external reference repos (fika, ue4view, cue4parse, marauders-wiki)
├── exe-re.cany/              ← Craft Anything RE project data (annotations/evidence/journal)
├── Marauders-PvE/            ← the PvE mod project (separate git repo)
├── ue4parse/                 ← UE4 parsing tool (separate git repo)
├── Marauders_Network_RE_Assessment.md ← the network/backend RE assessment
└── PAK_WORK_STATUS.md        ← pak extraction status log
```

Regenerable / large artifacts are git-ignored: `.ghidra-cache/`, `ghidra-*-scratch/`, `ghidra-db-dlls/`,
`ghidra-12.2-dl/`, `pak-test/`, and all Rust `target/` build dirs.

## Ground rules (standing)

1. **The game install stays read-only / pristine / playable** — it must remain launchable.
2. **No running the game or attaching a debugger without explicit live user consent** (Denuvo Anti-Cheat +
   EasyAntiCheat are present). Runtime steps are parked until the user consents and sets AC ground rules.
3. **All new tooling/scripting is Rust.** (Ghidra-internal Java executors are the only sanctioned exception —
   Ghidra scripting runs inside its JVM.)
4. **Deep RE uses the full Ghidra engine** (analyzeHeadless + CraftQuery/RunAIF/DecompCoverage over the
   persisted `.rep` DB).
5. **Everything reverse-engineered gets documented** — nothing is excluded as minor.
6. **Evidence artifacts live in the repo, never `/tmp`.**
7. **Never commit game files, extracted game assets, the pak AES key, captures, or crash dumps.**
   (Decompiled analysis output is work product and belongs in the repo.)

The full agent-facing contract — verified state, workstreams, parallel-help lanes — is
[`AGENTS.md`](AGENTS.md).

## Note for GitHub

This workspace is a **local-only git repo** — no remote configured, nothing pushed; the public-vs-private
decision is pending. Before pushing, three things to decide:
- **Embedded git repos** (`Marauders-PvE/`, `references/fika/*`, `ue4parse/`) are currently recorded as
  gitlinks — decide whether they become submodules, are vendored, or are excluded from the pushed repo.
- **Repo size** — the tracked tree is **3.24 GiB across 13,642 files** (verified 2026-12-20 via
  `git ls-tree -r -l HEAD`). **Six files exceed GitHub's 100 MiB per-file hard limit** and must be handled
  (Git-LFS, prune, or host elsewhere) — the list is auto-maintained by `scripts/doc-check` (check 8):
  `pak-extracted/misc/bulk_out/bulkdata_scan_raids.jsonl` (417 MiB),
  `pak-extracted/levels/payloads_out/payloads.jsonl` (355 MiB), `pak-extracted/levels/payloads_out_v2/payloads.jsonl` (355 MiB),
  `exe-re-specs/disasm/dll-decomp/libcef.dll/decomp-all-000.jsonl` (110 MiB),
  `exe-re-specs/disasm/full-decomp/decomp-all-002.jsonl` (109 MiB),
  `exe-re-specs/disasm/dll-decomp/EOSSDK-Win64-Shipping.dll/decomp-all-000.jsonl` (104 MiB).
  Near-limit watch: `exe-re-specs/disasm/full-decomp/decomp-all-001.jsonl` (98 MiB).
- **Saved-C evidence shards** — `exe-re-specs/disasm/full-decomp/` (~423 MiB) and `dll-decomp/` (~874 MiB)
  are in git as work-product evidence; `doc-check` re-verifies their per-file sizes against the 100 MiB limit.

Large out-of-band data lives on **Proton Drive** (`protondrive:Marauders-RE/`): the six saved-C shards
too big for GitHub, plus the 4.4 GB analysed Ghidra DB the monster-5 run needs — see
`PROTON-DRIVE-MANIFEST.md` and the folder's `README.md` for exactly what is there and how to pull it.
The 21 GB unpacked pak tree and the pak AES key stay on the build machine, never in git — see
[`docs/50-REPRODUCING.md`](docs/50-REPRODUCING.md).

## Continuing the work (for new devs)

**→ Read [`docs/10-DEV-HANDOFF.md`](docs/10-DEV-HANDOFF.md) first.** It explains how to pick this project up:
what's already established, how to keep digging with the tools here, and — critically — how to resume the
**Ghidra deep-analysis database** (the 2.2 GB analysed project) so you never have to redo the multi-hour
analysis from scratch. The DB is *not* in git (too large, git-ignored); it ships out-of-band and is
verified against the exe by sha256 (`eae97d2fc03db25e…`). To reproduce the whole workspace (resume vs
from-scratch), see [`docs/50-REPRODUCING.md`](docs/50-REPRODUCING.md).

**AI assistants:** read [`AGENTS.md`](AGENTS.md) — the single source of truth (Claude Code imports it via
`CLAUDE.md`; Qwen Code via `QWEN.md`). The `marauders-re` skill (`.qwen/skills/marauders-re/SKILL.md`)
carries the structured continuation procedure.