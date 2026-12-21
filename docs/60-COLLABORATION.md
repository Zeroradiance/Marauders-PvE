# 60 — Collaboration: how multiple people (and AI sessions) work on this repo

**Purpose:** this repo is worked on by more than one person and more than one AI session at a time —
the repo owner, core agent sessions, and volunteers from the shared Discord channel, each possibly using
a *different* AI tool (Claude Code, Qwen Code, or whatever they bring). This doc is the operational
protocol: who does what, how tasks get claimed, which Ghidra DB lanes are free, where results get
deposited, and how commits travel until the push decision lands.

**Pattern source:** the structure follows what proven community decomp projects established —
see fnvdecomp.com/how (`momusdigital/fnv_decomp`): a shared to-do queue, the repo itself as the AI
briefing pack, one universal work loop, an automated check on every contribution so that *a result from
any AI or person is worth exactly what the check proves — not which model wrote it*, credit to
contributor **and** model, and strict legal hygiene (source/analysis only, never game files).

The ground rules themselves (game read-only, Rust-only tooling, evidence in-repo, never push without a
decision) live in `AGENTS.md` — this doc wires them into parallel work, it does not restate them.

---

## 0. The model in one picture

```
shared queue (task board) → pick + claim a task → brief YOUR AI (the repo is the pack:
AGENTS.md + skill + solved-example slices) → work in YOUR OWN lane (own machine/DB copy) →
verify + deposit (universal loop) → automated check (doc-check) → integrate + credit
```

The automated check is the equalizer. Anyone's contribution — from a home PC's local model or the most
expensive frontier AI — lands the same way and counts the same, because the deposit gate
(§4) + `doc-check` (§5) verify the result, not the toolchain that produced it.

## 1. Portability — the repo IS the briefing pack

Everything an outsider and their AI needs is committed to this repo; no machine-specific knowledge is
required beyond `50-REPRODUCING.md` Path A:

| What | Where | Role (fnv terms) |
|---|---|---|
| The contract | `AGENTS.md` | ground rules + state + workstreams |
| Tool pointers | `CLAUDE.md` (`@AGENTS.md`), `QWEN.md` | any AI tool imports/reads the contract |
| The procedure | `.qwen/skills/marauders-re/SKILL.md` (mirrored `.claude/skills/`) | the universal work loop, machine-agnostic |
| The map + method | `docs/00`–`50` | index, methodology, tooling, reproduction |
| Solved examples | `exe-re-specs/sliceN-*.md` + their `disasm/` evidence | "similar solved examples" to brief an AI with |
| The live queue | `RE-STEP-TRACKER.md` §Task board | the shared to-do list |

The skill and every doc use **repo-root-relative paths** with build-machine facts marked as such —
a contributor on any machine follows them unchanged.

## 2. The task board (canonical: `RE-STEP-TRACKER.md` §"Task board")

The board is the single place tasks get **claimed** — one source, no drift. Rows carry: ID, task,
**difficulty/hardware hint**, owner, status, DB lane, deposit destination. It maps the **whole program**,
not just decompilation: static-RE work, runtime-phase tasks (consent-gated), repo/push decisions, and
✅ done rows with pointers to results — so no completed or deferred workstream vanishes. New workstreams
enter as new rows (claim protocol step 1); when one finishes, its row goes ✅ and the tracker gets the
dated entry (§4 step 4).

**Queue by difficulty, fnv-style:** small machine-light tasks (naming-walkthrough items, doc work) suit
any AI or a local model; medium tasks (DLL failure recovery) suit any 62 GB machine with the right
Ghidra setup; large/RAM-heavy tasks (ae8d20-class, working set ~86 GB) need the strongest available
setup **and** the right hardware (128 GB+) — send the right task to the right lane, not the first
available one.

**Claim protocol:**
1. Pick an unclaimed row (or propose a new one with the owner).
2. Edit the row: set **Owner** + **Status** 🔄. One owner per task; if two claims collide, the earlier
   timestamp on the board wins — check before starting, not after.
3. Announce the claim in the coordination channel (Discord).
4. Work it in your own lane (§3) and deposit per §4.
5. On completion: row → ✅ Done with a pointer to the result; tracker gets a dated entry;
   run `scripts/doc-check`; commit.

**Credit:** every deposited result credits the contributor **and the AI model that did the work**
(board row + tracker entry + the slice write-up where applicable). Credit follows the evidence, the
fnv way.

## 3. DB lanes (the Ghidra parallelism rule)

**The rule: one Ghidra job per DB directory.** A Ghidra project directory is lock-file protected; two
jobs against one DB corrupt the lock or the copy. Parallelism = more lanes, not more threads.

**Scheduling rule (added 2026-12-20):** when a batch contains ≥2 independent items (e.g. one recovery
stage per DLL), run them **concurrently** across lanes whenever the RAM gate below passes — never
serialize independent items behind a single driver just because one driver script is simpler. The
native decompiler is single-threaded per function: extra cores only help when functions run side by
side on different lanes. Within one lane, items still run sequentially. Check `free -g` before
launching a batch; ~2–3 concurrent Ghidra jobs fit comfortably in 62 GB for routine/third-party DLL
work (each headless JVM capped at 12 GB via `GHIDRA_HEADLESS_MAXMEM`).

### Shared-machine lanes (on the build machine — update this table when you start/finish)

| Lane | Path | Ghidra | Size | State | Used for |
|---|---|---|---|---|---|
| `exe-primary` | `ghidra-db` → `.ghidra-cache/eae97d2fc03db25e-…/` | 12.1.4 | 2.2 GB | free | all routine exe queries (`ghidra-query`) |
| `exe-12.2-monsters` | `ghidra-12.2-scratch/marauders122` | 12.2 | 4.4 GB | free (idle since the stage135 halt) | monster / failure recovery (Fix122) — T2 |
| `dll-primary` | `ghidra-db-dlls` | 12.1.4 | 3.6 GB | free | DLL sweep (done); T1 starts from a copy |
| `dll-12.2` | `ghidra-12.2-dlls-scratch` | 12.2 | 3.8 GB | **in use** (stage136 done: EOSSDK 7/7 varnode; stage137 embree ×3 in progress) | DLL failure recovery (T1) |
| `dll-12.2-b` | `ghidra-12.2-dlls-scratch2` | 12.2 | 3.6 GB | **in use** (copy of `dll-12.2`, created 2026-12-20 for stages 138–141: d3dcompiler_47/43, APEX, dbghelp) | parallel DLL recovery lane 2 |
| `dll-12.3` | `ghidra-12.3-eossdk` | 12.3_DEV (master, #9700) | 0.3 GB | free (EOSSDK forced-merge pair recovered 2026-12-20, ok=2/fail=0) | forced-merge recovery (R3); rebuild via `scripts/build-ghidra-master.sh` |

Rules for shared lanes:
- **Copy a DB only when idle** — `pgrep -af analyzeHeadless` must return nothing and no `decompile`
  child may be running. A torn copy won't open. Copy `.gpr` + `.rep/`, never the `.lock` files.
- Mark a lane in-use (owner + task) in the table **before** launching a job against it; clear it when
  the job exits (banked or exhausted).
- RAM gate before launching: routine functions are fine on 62 GB; ae8d20-class work needs 128 GB+
  (`exe-re-specs/disasm/ae8d20-relocation-runbook.md`).
- **Restructuring a running driver:** killing a driver's process group also kills its in-flight Ghidra
  children. If you stop a driver mid-batch, verify whether the current job was still needed and relaunch
  it standalone if so (this happened 2026-12-20: stage137 embree was relaunched after the driver was
  stopped to parallelize stages 138–141 on `dll-12.2-b`).

### Personal lanes (any machine — always allowed, zero contention)

Anyone can work on their own machine: clone the repo, receive a DB copy out-of-band (Proton Drive /
the build machine), verify the exe sha256 pairing, build the tools, smoke-test — the full procedure is
`50-REPRODUCING.md` Path A. Personal lanes never contend with shared lanes; the deposit protocol (§4)
is how results come back.

## 4. The universal work loop + deposit protocol

Every workstream, any contributor, any AI tool — the same loop (the fnv write→build→compare cycle,
adapted to static RE):

**query/decompile → verify the shard → deposit in-repo → update docs same turn → `doc-check` → commit → credit**

1. **Verify the shard first** — parseable JSONL, `status=ok`, non-trivial C char count, genuine
   decompiled text. The log line `-> OK` alone is NOT sufficient (a past stage lost a record to a
   buffer-flush bug).
2. **Land the evidence in-repo** — query evidence → `exe-re-specs/disasm/stageN-<topic>.json`;
   saved-C shards → `exe-re-specs/disasm/full-decomp/` (exe) or `dll-decomp/<name>/` (DLL). Never
   `/tmp`.
3. **Fresh shard names** — `Fix122`'s `FileWriter` has no append: re-running into an existing
   `recovery_out` wipes banked records. Every re-run gets a fresh shard path.
4. **Update the docs in the same turn** — `RE-STEP-TRACKER.md` (dated entry: what was verified, what
   wasn't), `docs/00-INDEX.md` (if new artifacts), the relevant slice, the `AGENTS.md` state table (if
   coverage moved), board row → ✅.
5. **Agent work notes on hard functions** — when a task is large or fought hard, the contributor's
   agent leaves a short note (what was tried, what failed, what worked, timings/memory). These notes
   are how the next person/AI avoids re-fighting the same wall — and they compound like fnv's training
   notes do.
6. **Run `scripts/doc-check`** — a deposit is not done while doc-check fails (§5).
7. **Commit locally** — never push; the push decision belongs to the repo owner (§6).

### When a function fails automated decompilation

A decompiler failure (timeout, forced-merge intersection, memory-range, process-died, buffer) is
**not** a dead end and never a "leave it to a human" hand-off. Work the recovery ladder in
`exe-re-specs/disasm/decompiler-failure-recovery-runbook.md`:

- **R1** — retry with adjusted budgets (raised `fn_timeout_secs`, `payload_mb` ≤ 2000, fresh shard).
- **R2** — AI disasm-read characterization: extract the disassembly, read/annotate it, and deposit
  an understanding slice (purpose, call graph, data touched, confidence). A characterization is a
  real deliverable — distinct from saved C, never presented as a substitute for it.
- **R3** — tool substitution (different Ghidra version, IDA/Hex-Rays, Binary Ninja) only after
  R1/R2 are documented.

Every residual ends in an honest status — `recovered`, `characterized`, `parked`, or `static-wall` —
with a concrete next action. This is how the Discord volunteers and any future contributor's AI pick
up hard functions without re-fighting the same wall.

## 5. The automated check — `scripts/doc-check` (this repo's `match` equivalent)

fnv's `match` CI check proves every PR against the original bytes. This repo has no source to rebuild,
so the honest equivalent is the consistency gate: `scripts/doc-check` (Rust, std-only) verifies —

- **shard integrity** — every saved-C shard parses, has the expected fields, and its ok-count matches
  its `decomp-all-summary.json` (exe + every DLL);
- **coverage consistency** — the expected coverage recomputed from summary + recovery shards equals
  what every doc claims, and no doc states a stale/unknown coverage number;
- **index completeness** — every `sliceN-*.md` is in `00-INDEX`, every `scripts/` entry is in
  `40-TOOLING`;
- **gitignore hygiene + push-readiness** — required ignores present; tracked files >100 MiB listed
  (the push-time hazard list).

It must pass **before any deposit is declared done** (human or AI). When the repo gets a remote, the
same tool becomes the CI check on every PR — nobody skips it, owner included (fnv rule).

## 6. Commit exchange (now) and the push-time workflow (later)

**Now — local git only.** No remote exists, so commits do not travel by `git push`. The working
arrangement:
- The **build machine** is the canonical repo; its `main` is the baseline (owner + core agent sessions
  commit here).
- **Volunteers on their own clones** work in personal lanes and hand results back through the agreed
  channel (`git format-patch`/`git bundle`, or the deposit files copied in). The owner integrates and
  commits, keeping the contributor + model credit.

**At push — the fnv review pattern applies** (pending the owner's public-vs-private decision):
- Private GitHub repo; the task board migrates to **issues**; contributors fork or get write access;
  one branch + one PR per task; PR body = what / changed / how tested, **including what was NOT
  tested**.
- **CI runs `doc-check` on every PR**; two approvals to merge; a push must be approved by someone
  other than its author; nobody skips the check.
- Decide first: the **3+1 oversized files** (README §"Note for GitHub" — including
  `decomp-all-002.jsonl` at 109 MiB), the **embedded repos** (submodule/vendor/exclude), and a
  **LICENSE + legal statement** in the fnv style: analysis/source output only, never game files or
  assets, no pak key, "you need your own copy of the game", trademarks belong to their owners.

## 7. AI-session specifics

- Every AI session starts by reading `AGENTS.md` (the contract), then the tracker's top entries, then
  the board. The `marauders-re` skill carries the operational checklist; it is committed to the repo
  (`.qwen/skills/marauders-re/SKILL.md`, mirrored for Claude Code at `.claude/skills/marauders-re/`)
  and works with **any** AI tool — point the contributor's agent at `AGENTS.md` and it has everything.
- An AI session claims a board row exactly like a human (§2) — the board is tool-agnostic.
- Durable learnings go into `AGENTS.md` / the tracker / the relevant slice — never into a
  tool-specific config that the next contributor won't see.