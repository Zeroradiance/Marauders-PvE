---
name: marauders-re
description: Structured continuation of the Marauders reverse-engineering workspace — resume the Ghidra DB, run decompile/recovery workstreams (DLL failures, monster relocation, sweeps), deposit evidence correctly, and keep tracker/docs in sync. Use when picking up RE work in ~/Projects/marauders.
---

# Marauders RE continuation

You are continuing a static reverse-engineering workspace for Marauders (UE 4.26, Steam 1789480).
The full agent contract is `AGENTS.md` in the repo root — **read it first, every session.** This skill
is the operational procedure on top of it. For multi-person parallel work (task board, DB lanes,
deposit protocol) see `docs/60-COLLABORATION.md`.

**Portability:** this skill is committed to the repo and works on ANY machine with ANY AI tool.
`<repo-root>` = the directory containing `AGENTS.md` (on the build machine: `~/Projects/marauders`).
All paths below are repo-root-relative; build-machine-specific facts are marked as such.

## 0. Orient (before anything else)

```bash
cd <repo-root>
# 1. Current state — read the top entry of the tracker
head -5 RE-STEP-TRACKER.md
# 2. Coverage ground truth
cat exe-re-specs/disasm/full-decomp/decomp-all-summary.json
# 3. Is anything already running? (never double-launch)
pgrep -af "analyzeHeadless|decompile" | grep -v pgrep
free -g   # RAM headroom — large decompiles are RAM-bound
```

Current baseline (verified 2026-12-20): exe **232,874 / 232,886** saved-C; residual 12 =
`FUN_141ae8d20` (parked, needs 128 GB+ machine) + 11 Denuvo `.xcode` fragments (static wall).
DLL sweep done (50/50 binaries), **584,749/584,754 (99.999%) saved-C** — the 32 game-relevant failure funcs
recovered (stages 132/133/134) **+ 14 of the 19 engine/third-party funcs recovered** (stages 136–141 on
parallel 12.2 lanes + the EOSSDK forced-merge pair on a Ghidra 12.3_DEV built from master via the #9700
fix). **Vendor/engine DLL lane CLOSED** — residual 5 (embree ×3 timeout-confirmed + d3dcompiler_47
memory-range ×1 + d3dcompiler_43 process-died ×1), all documented with recovery paths in `slice18` §4;
never labeled "100% done". T6 consolidation done → `slice29-cross-reference-understanding.md`.

## 1. Pick the workstream (each needs explicit user go-ahead — never auto-relaunch)

| Workstream | Runbook | Precondition |
|---|---|---|
| ~~DLL failure recovery (32 funcs, stages 132/133/134)~~ | **DONE 2026-12-20** — 32/32 recovered (`dll-decomp/<name>/decomp-recovery-12.2.jsonl`); runbook kept for reference | — |
| ~~Engine/third-party DLL recovery (19 funcs, stages 136–141 + 12.3_DEV)~~ | **DONE 2026-12-20** — 14/19 recovered (EOSSDK 9/9, d3dcompiler_47 2, d3dcompiler_43 1, APEX 1, dbghelp 1); residual 5 = embree ×3 (timeout-confirmed) + d3dcompiler_47 memory-range + d3dcompiler_43 process-died, documented residuals, **lane CLOSED** (`slice18` §4) | — |
| ae8d20 monster relocation | `exe-re-specs/disasm/ae8d20-relocation-runbook.md` | 128 GB+ machine or dev; DB copy only when idle |
| ~~Naming walkthrough~~ | **DONE 2026-12-20** — `slice28-naming-walkthrough.md` (commit `eb79326`); per-subsystem naming decomposition remains an optional follow-up lane | — |
| Join-bounce runtime | `exe-re-specs/slice4-join-bounce-static.md` (static done) | explicit consent + AC ground rules |
| ~~Cross-reference / understanding pass~~ | **DONE 2026-12-20** — `slice29-cross-reference-understanding.md` (unified model + SUBSYSTEM-MAP regenerated with honest statuses) | — |
| Denuvo `.xcode` fragment recovery (11) | runtime-only — no static runbook (packed section); observe under a running game | explicit consent + AC ground rules |
| Upscaling integration (T9: DLSS/XeSS/FSR) | early recon in `slice28` §7 + `slice29` §8 (exe carries D3D11RHI + D3D12RHI + RDG); confirm active RHI, locate swapchain/post-process hook | **T6 done → unblocked**; still needs user go-ahead |

New disassembly beyond these: follow the standard chain in `AGENTS.md`
(name → VA → xref → decompile → save evidence → write slice → update tracker).

## 2. Ghidra DB rules

- Primary exe DB: `ghidra-db` symlink → `.ghidra-cache/eae97d2fc03db25e-…/` (Ghidra 12.1.4).
  Verify exe sha256 pairing (`eae97d2fc03db25e…`) then smoke-test `0x140b30420` before trusting queries.
- 12.2 recovery runs use a **copy** (`ghidra-12.2-scratch/marauders122`, DLL side
  `ghidra-12.2-dlls-scratch`) and need `JAVA_HOME` = JDK 25+ (Ghidra 12.2 ships NO JDK; on the build
  machine that is the system `java-27-openjdk`).
- The 12.2 Exe DB (4.4 GB) is on **Proton Drive** (`protondrive:Marauders-RE/ghidra-12.2-scratch/`,
  lock files excluded) for the monster-5 hand-off — pull it with rclone (folder `README.md` §5); it no
  longer has to come from the build machine.
- **One job per DB directory.** Never copy a DB while a job holds it. Never run two sweeps against the
  same DB.
- **Ghidra DBs are scratch; consolidation is at the output-file level.** Different Ghidra builds
  (12.2, 12.3_DEV) each use a throwaway DB copy but file results into the SAME per-DLL folder
  (`dll-decomp/<name>/`) — there is no second database to reconcile. Fold-in = **union of recovered
  functions, best-result-per-function**: never double-count, never let an older FAIL overwrite a
  newer OK. Recovery shards are version-named (`decomp-recovery-<ver>.jsonl`) and Fix122 now
  self-stamps its build. Full rule: `exe-re-specs/disasm/dll-recovery-runbook.md`
  §"Multi-version consolidation rule".
- **Parallelism is the default for independent work.** When a batch has ≥2 independent items (e.g. one
  stage per DLL) and the RAM gate passes, run them concurrently on separate DB-copy lanes — do NOT
  serialize them behind one driver. Before launching a batch: `free -g` for headroom, count the lanes,
  split items across lanes. One lane per job; each lane's items still run sequentially inside the lane.
  The native decompiler is single-threaded per function, so extra cores never split one function —
  they only help when functions run side by side. (Codified 2026-12-20 after stages 136–141 were needlessly
  serialized; see `docs/60-COLLABORATION.md` §3.)
- **Kill risk when restructuring drivers:** killing a driver's process group also kills its in-flight
  Ghidra children. If you must stop a driver mid-batch, check whether the current job is still needed;
  relaunch standalone jobs directly (not through the driver) when the batch is restructured.
- **Decompiler failures are NOT dead ends.** When a function fails automated decompilation (timeout,
  forced-merge, memory-range, process-died, buffer), work the recovery ladder in
  `exe-re-specs/disasm/decompiler-failure-recovery-runbook.md`: R1 retry with adjusted budgets →
  R2 AI disasm-read characterization (produce an understanding slice from the disassembly) →
  R3 tool substitution — for forced-merge #9700, build Ghidra from master (`scripts/build-ghidra-master.sh`;
  12.3_DEV cleared the EOSSDK pair 2026-12-20). Every residual ends in an honest status (`recovered` / `characterized` /
  `parked` / `static-wall`) with a concrete next action — never "optional", never handed to "a human".

## 3. Run conventions (every tool)

```bash
cd <repo-root>/scripts/<tool> && env -u LD_LIBRARY_PATH ./target/release/<tool> … --out <repo-path>
```

- `env -u LD_LIBRARY_PATH` is mandatory in this environment.
- `--out` always a **repo path**, never `/tmp`.
- Long decompile runs go in `tmux`; they **cannot resume** — a kill means start over.
- `Fix122` params: fresh `recovery_out` every run (FileWriter truncates, no append);
  `payload_mb` ≤ 2000; effective timeout = min(fn_timeout_secs, process_timeout_secs).

## 4. Deposit checklist (after any run)

1. Verify the shard: parseable JSONL, `status=ok`, non-trivial C char count, genuine decompiled text
   (the log line `-> OK` alone is NOT sufficient).
2. Evidence → `exe-re-specs/disasm/stageN-*.json`; saved-C shards → `full-decomp/` or
   `dll-decomp/<name>/`.
3. Update `RE-STEP-TRACKER.md` (dated entry: what was verified, what wasn't) + `docs/00-INDEX.md` +
   `AGENTS.md` state table if coverage moved.
4. **Run the repo-consistency gate** (must exit 0 — WARN/INFO only for documented residuals):
   ```bash
   cd <repo-root>/scripts/doc-check && env -u LD_LIBRARY_PATH cargo build --release
   cd <repo-root> && env -u LD_LIBRARY_PATH ./scripts/doc-check/target/release/doc-check
   ```
   Report: `exe-re-specs/disasm/doc-check-report.json`. If a check FAILs, fix the drift before committing.
5. Commit locally. **Never push** — local git only until the user decides public-vs-private.

## 5. Never

- Never run the game or attach a debugger without explicit live consent (Denuvo AC + EAC).
- Never commit game files, extracted assets, the pak key, captures, or crash dumps.
- Never write new Python (Rust only; Ghidra-internal Java executors are the sole exception).
- Never use the built-in 50k-function Ghidra fallback engine.
- Never relaunch a parked workstream without the user's explicit go-ahead.
- Never label a gap "optional" or claim completion with gaps remaining — state each residual with its
  recovery path.