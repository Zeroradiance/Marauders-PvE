# Guide for AI agents

This is a static reverse-engineering workspace for **Marauders** (Steam 1789480, Unreal Engine 4.26),
built toward a self-hosted client-server with an own Rust backend, modding, and offline play. All work
here is **read-only static analysis** — the game install was never modified, and the game was never run
or debugged during RE.

**This file is the single source of truth for AI assistants** (Claude Code, Qwen Code, or anything else).
`CLAUDE.md` and `QWEN.md` are thin pointers here — edit this file, never the pointers, and never
duplicate its content into another doc.

## Reading order (do this before any task)

1. `README.md` — what the project is, status, ground rules.
2. `docs/00-INDEX.md` — the map: every directory, spec slice, and evidence file.
3. `docs/10-DEV-HANDOFF.md` — how to continue the work; how to resume the Ghidra DB **without
   re-analysing** (this matters more than anything else here).
4. `RE-STEP-TRACKER.md` — live progress. **This is the project's memory**: before working on an area,
   search it for that area's section; when you finish, append a dated entry stating what was verified
   and what wasn't. Never let a completed step vanish without saying where its result lives.
5. `docs/60-COLLABORATION.md` — how multiple people + AI tools work on this repo together: task board,
   claim protocol, DB lanes, deposit protocol, the `doc-check` consistency gate.
6. `docs/20-METHODOLOGY.md` — how the RE was done (principles, phases, evidence chain, verification
   philosophy, deferred items with recovery paths).
7. `docs/40-TOOLING.md` — every tool in `scripts/`: exact CLI, output location, conventions.
8. `docs/50-REPRODUCING.md` — how to reproduce this whole workspace on a new machine (resume path +
   full from-scratch path).
9. `docs/30-PAK-OUTPUTS.md` — what's in `pak-extracted/` and how to read it.

## Ground rules (non-negotiable)

- **The game install stays read-only / pristine / playable.** It must remain launchable.
- **Never run the game or attach a debugger without explicit live user consent.** Denuvo Anti-Cheat +
  EasyAntiCheat are present. Runtime steps are parked until the user consents and sets AC ground rules.
- **All new tooling/scripting is Rust.** The Ghidra-internal Java executors (`scripts/ghidra-query/share/`)
  are the only sanctioned exception. Legacy Python in `scripts/` is kept for provenance only — never
  extend it; write a Rust tool instead.
- **Deep RE uses the full Ghidra engine** (analyzeHeadless + the Java executors over the persisted DB).
  Never present or use the built-in 50k-function fallback engine as a substitute.
- **Evidence lives in the repo, never `/tmp`.** Every tool's `--out` points at a repo path
  (`exe-re-specs/disasm/…`) from the start.
- **Run convention:** clear the Qwen env lib path —
  `cd scripts/<tool> && env -u LD_LIBRARY_PATH ./target/release/<tool> … --out <repo-path>`.
- **Verify coverage/protection claims against actual binary data** before restating them; never let an
  inference propagate as fact. When reporting completion, separate what finished from what is still
  short of the bar.
- **Never label a known gap "optional" and never claim "complete" with gaps remaining.** Justify every
  skip or deferral by a concrete recovery path, and keep the follow-up option open.
- **Everything reverse-engineered gets documented** — nothing excluded as minor.
- **Never commit game files, extracted game assets, the pak AES key, captures, logs from the game,
  crash dumps or saves.** (Decompiled analysis output *is* work product and belongs in the repo.) If
  `git status` ever shows a game file, leave it unstaged and say so.

## Current state (verified 2026-12-20)

| Area | State |
|---|---|
| Pak extraction | **100% complete** — `pak-extracted/` |
| Exe saved-C coverage | **232,874 / 232,886 functions (99.99%)** — sharded JSONL in `exe-re-specs/disasm/full-decomp/` |
| Residual (12) | `FUN_141ae8d20` — **parked** (decompiler working set ~86 GB vs 62 GB box; 128 GB relocation runbook staged) + 11 Denuvo `.xcode` fragments (static wall; runtime-only recovery, parked) |
| The 5 ".data2 monsters" | **4/5 banked** (cedc70, c65ac0, b90620, 48f70). All five are engine name/registry builders, **not gameplay** — verified from the recovered C of the 4. ae8d20 recovery: see `exe-re-specs/disasm/ae8d20-relocation-runbook.md` |
| DLL sweep | **Swept; 584,749/584,754 (99.999%) saved-C** (2026-12-20) — 53 install DLLs → 50 unique binaries swept (`exe-re-specs/disasm/dll-decomp/`); the 32 game-relevant failure funcs (pgos_client 7, steamclient64 2, libcef 23) recovered 2026-12-20 (stages 132/133/134; all `status=ok`). **14 of the 19 engine/third-party funcs recovered** (stages 136–141 + 12.3_DEV: EOSSDK 9 [7 varnode on 12.2 + 2 forced-merge on 12.3_DEV via the #9700 fix], d3dcompiler_47 2, d3dcompiler_43 1, APEX 1, dbghelp 1). **Residual 5**: embree ×3 (all timeout — stage137 COMPLETE, each hit the 2-hour cap; confirmed residual) + d3dcompiler_47 memory-range ×1 + d3dcompiler_43 process-died ×1. Recovery paths `slice18` §4 + `decompiler-failure-recovery-runbook.md`. **Vendor/engine DLL lane CLOSED** |
| Slice specs | 1–29 written, incl. all four gameplay pillars (slice20–23) + T6 consolidation (slice29) — `exe-re-specs/` |
| Docs layer | Complete (`00`/`10`/`20`/`30`/`40`/`50`/`60` + this file) |
| Repo-consistency gate | `scripts/doc-check` (8 checks) — **run before every commit; must exit 0** (`40-TOOLING.md` §11) |
| Repo visibility | **Local git only** — no remote configured; public-vs-private undecided; do NOT push without an explicit user decision |

## The Ghidra databases (the one thing that matters)

Nothing deep here works without them. None are in git (too large); they ship out-of-band.

| DB | Path (local) | Version | Used for |
|---|---|---|---|
| Exe DB (primary) | `.ghidra-cache/eae97d2fc03db25e-…/` via symlink `ghidra-db` | Ghidra 12.1.4, 2.2 GB | All exe queries (`ghidra-query`) |
| Exe 12.2 copy | `ghidra-12.2-scratch/marauders122` | Ghidra 12.2, 4.4 GB | Monster / failure recovery (Fix122) |
| DLL DB | `ghidra-db-dlls` | Ghidra 12.1.4, 3.6 GB | Phase 6 DLL sweep; 12.2 copy = `ghidra-12.2-dlls-scratch` |

- The **Exe 12.2 copy (4.4 GB)** is also on **Proton Drive** (`protondrive:Marauders-RE/ghidra-12.2-scratch/`,
  stale `.lock*` files excluded) — the monster-5 hand-off pulls it from there
  (`PROTON-DRIVE-README.md` §5 + `exe-re-specs/disasm/ae8d20-relocation-runbook.md` §2.1). The 12.1.4 DBs
  stay build-machine only.
- The DB is keyed to the exe by sha256 **`eae97d2fc03db25e…`** — verify the pairing before trusting any
  query (`docs/10-DEV-HANDOFF.md` §C), then smoke-test with `0x140b30420` (§D).
- Ghidra 12.2 ships **no JDK** — supply `JAVA_HOME` (system `java-27-openjdk`). The bundled JDK 21 is
  for 12.1.4 only.
- **Never run two jobs against the same DB directory** (the `.lock` makes copies inconsistent). One
  analyzeHeadless job per DB copy.
- Copy a DB **only when idle** — a torn copy won't open.
- **Ghidra 12.3_DEV** (`ghidra_12.3_DEV/`, built from master via `scripts/build-ghidra-master.sh`) sits
  beside 12.2 and carries the #9700 forced-merge fix — route "Forced merge caused intersection" failures
  to it (proven 2026-12-20: EOSSDK pair recovered). It uses its own fresh project DB per run; the DBs are
  scratch — results land in the shared `dll-decomp/<name>/` tree (see `dll-recovery-runbook.md`
  §"Multi-version consolidation rule").

## The toolchain (short form — full CLI in `docs/40-TOOLING.md`)

The standard workflow for every new finding: **name → VA → xref → decompile → write-up.**

1. `scripts/native_names` — locate a symbol/string in the PE → virtual address.
2. `scripts/ghidra-query` — resolve that VA in the DB: decompile / disasm / xrefs / callers / callees.
3. Save as `exe-re-specs/disasm/stageN-<topic>.json` (numbered, in-repo).
4. Write it up as `exe-re-specs/sliceN-<topic>.md`, citing the evidence, with an honest depth note.
5. Update `RE-STEP-TRACKER.md` + `docs/00-INDEX.md`.

Full-binary sweeps: `DecompAll.java` (saved-C sweep; params via `CRAFT_DECOMPALL_PARAMS`, e.g.
`exe-re-specs/disasm/.decomp-all-full-params.json` — `out_dir`/`timeout_s`/`shard_size`/`resume`),
`DecompCoverage.java` (coverage stats), `RunAIF.java` (orphan-instruction probe), `Fix122.java`
(failure-recovery probe — version-agnostic, self-stamps the Ghidra build it ran under), driven by
`scripts/dll-sweep` for the DLL side.

## How to continue (queued workstreams — each needs user go-ahead)

None of these may be relaunched without explicit user approval:

1. ~~**DLL failure recovery (32 game-relevant funcs)**~~ — **DONE 2026-12-20** (stages 132/133/134;
   32/32 recovered, all shards `status=ok`). **Engine/third-party residual now 5 of 19** (EOSSDK 9/9 —
   incl. the 2 forced-merge on Ghidra 12.3_DEV; d3dcompiler_47/APEX/dbghelp done) — remaining: embree ×3
   (stage137 COMPLETE — each hit the 2-hour cap; confirmed residual, lane closed) + d3dcompiler_47
   memory-range ×1 + d3dcompiler_43 process-died ×1 (paths in `slice18` §4 +
   `decompiler-failure-recovery-runbook.md`). Runbook + param files kept.
2. **ae8d20 relocation** — `exe-re-specs/disasm/ae8d20-relocation-runbook.md`; needs a 128 GB+ machine
   (VPS or otherwise) or dev assistance; DB-copy precondition is unblocked. **Parked — user go-ahead.**
3. ~~**Naming walkthrough**~~ — **DONE 2026-12-20**; grep-only survey landed as `slice28-naming-walkthrough.md`
   (commit `eb79326`); per-subsystem naming decomposition remains an optional follow-up lane.
4. **Join-bounce runtime observation** — parked pending explicit consent + anti-cheat ground rules.
5. ~~**Cross-reference / understanding pass (T6)**~~ — **DONE 2026-12-20**; landed as
   `slice29-cross-reference-understanding.md` (unified exe↔pak↔DLL↔backend model + per-subsystem state
   refresh + DLL-role confirmation from recovered C). `SUBSYSTEM-MAP.md` regenerated with honest statuses.
6. **Denuvo `.xcode` fragment recovery (11 fragments)** — runtime-only (static wall: packed section);
   same consent + anti-cheat ground-rules gate as join-bounce.
7. **Upscaling integration (T9)** — investigate DLSS / XeSS / FSR in the game (user request 2026-12-20);
   **T6 is now done, so this is unblocked** (still needs user go-ahead); early recon in `slice28` §7
   (exe carries both D3D11RHI + D3D12RHI + RDG) + `slice29` §8 forward pointer.

Canonical claim board for ALL of the above (incl. difficulty/hardware + owner + status):
`RE-STEP-TRACKER.md` §Task board — the whole-program map, runtime phase included.

## Working in parallel (multiple people / multiple AI sessions)

The decompile work is **RAM-bound, not CPU-bound** — parallelism means one Ghidra job **per DB copy**,
never two jobs sharing a DB directory.

- **Lanes:** each helper gets their own machine (or DB copy) + their own task from the list above.
  Large-function work (monsters) needs a RAM check before launch: normal functions are fine on 62 GB;
  ae8d20-class work needs 128 GB+.
- **Fresh shard per run:** Fix122's `FileWriter` has no append — reusing a `recovery_out` path wipes
  banked records. Same for any shard you re-run.
- **Deposit rules:** evidence JSON → `exe-re-specs/disasm/stageN-*.json`; saved-C shards →
  `full-decomp/` or `dll-decomp/<name>/`; verify each record (`status=ok` + genuine C, non-trivial char
  count) **before** banking; then update the tracker + `00-INDEX.md`, **run `scripts/doc-check` (must
  exit 0)** and commit locally. The full multi-person protocol (task board, claims, lanes, credits,
  review rules) is `docs/60-COLLABORATION.md`.
- **Never push** — local git only until the user decides public-vs-private.

## Repo hygiene

- Git-ignored (regenerable / huge): `.ghidra-cache/`, `ghidra-*-scratch/`, `ghidra-db`, `ghidra-db-dlls`,
  `ghidra-12.2-dl/`, `pak-test/`, `**/target/`, `.qwen/*` (except `.qwen/skills/`).
- **Out-of-band (Proton Drive / build machine), never in git:** the Ghidra DBs, the unpacked pak tree
  (21 GB), the pak AES key.
- **Push-time decisions (deferred, do not action without the user):** the six >100 MiB JSONLs
  (`bulkdata_scan_raids.jsonl` 417 MiB, two `payloads.jsonl` 355 MiB, plus the `libcef` / `EOSSDK` /
  `decomp-all-002` shards at 104–110 MiB — list auto-maintained by `doc-check` check 8) →
  Git-LFS / prune / host elsewhere;
  embedded git repos (`Marauders-PvE/`, `references/fika/*`, `ue4parse/`) → submodule / vendor / exclude;
  per-file size check on `full-decomp/` + `dll-decomp/` shards.

## AI-tool specifics

- **Claude Code:** `CLAUDE.md` is a one-line `@AGENTS.md` import. The continuation skill is mirrored at
  `.claude/skills/marauders-re/` (symlink to the project copy).
- **Qwen Code:** `QWEN.md` points here. The continuation skill lives at `.qwen/skills/marauders-re/SKILL.md`.
- **Any other tool:** this file is the contract. If you learn something durable about this project, put
  it in this file or the tracker — not in a tool-specific config.