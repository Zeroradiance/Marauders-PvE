# Decompiler-failure recovery runbook

**Purpose:** when the automated decompiler (Ghidra, or any future tool) fails to produce C for a
function, this runbook defines how an AI contributor recovers the function's understanding anyway —
so failures become documented artifacts with a concrete recovery path, never dead ends labelled
"optional" or handed to "a human".

Codified 2026-12-20 after the EOSSDK forced-merge failures (stages 136–141). Precedent: slice27
characterized the 21 exe residuals by disasm read when automated recovery failed; this runbook
generalizes that into a repeatable procedure.

## When this runbook applies

Any function where the decompiler returns one of these failure classes (from Fix122 logs or the
Phase-6 sweep):

| Failure class | Example error | Meaning |
|---|---|---|
| timeout | `process: timeout` | function exceeded its time budget — slow, not walled |
| forced-merge intersection | `Low-level Error: Forced merge caused intersection` | decompiler's piece-reassembly hits a contradiction; refuses to guess. **Known upstream bugs with fixes:** #9700 (x86-64 16-byte RDX:RAX return, fixed on master, milestoned 12.3 — too big for 12.2) and #8651 (aarch64, fixed in 12.0.3). Verify which applies before treating as structural. |
| memory-range | `Trying to construct memory range beyond end of address space` | possible genuine disasm boundary (reference past image end) |
| process-died | `Decompiling process died` | OOM or crash inside the native decompiler |
| response-buffer | `Response buffer size exceeded` | payload cap hit — Fix122 `payload_mb` raises this |
| varnode-hash | (12.1.4 class) | fixed by Ghidra 12.2 for most targets |

## Recovery ladder (work top to bottom; stop at the first success)

### R1 — Retry with adjusted budgets (automated)

For timeout / response-buffer / varnode classes:
1. Re-run Fix122 on a 12.2 DB copy with raised `fn_timeout_secs` (per-function budget) and
   `payload_mb` ≤ 2000 (1024 is safe; 2048 overflows 32-bit MB→bytes).
2. Fresh `recovery_out` shard every run (FileWriter truncates, no append).
3. One job per DB directory; parallelize independent retries across lanes when RAM allows
   (skill §2 scheduling rule).

Proven: stages 132–134 recovered 32/32 game-relevant DLL funcs this way; stage136 recovered 7/9
EOSSDK varnode funcs.

### R2 — AI disasm-read characterization (the primary non-automated path)

When R1 is exhausted or the failure class is structural (forced-merge, memory-range), the AI
contributor produces the characterization directly from the disassembly:

1. **Extract the function disasm.** Use the existing ghidra-query tooling against the DB copy
   (or `objdump`/radare2 on the binary if no DB is available) to dump the full instruction list
   for the target address range. Evidence stays in the repo (`exe-re-specs/disasm/`).
2. **Read and annotate.** Walk the instructions: identify prologue/epilogue, call targets (resolve
   names from the DB's symbol/function table), string/constant references, data-section accesses,
   control-flow shape (jumptables, loops, recursion).
3. **Write the characterization slice.** A markdown slice documenting:
   - what the function does (purpose, inputs, outputs, side effects)
   - its call graph (who calls it, what it calls)
   - data it reads/writes (globals, params struct fields, registry tables)
   - confidence level and open questions
   - the raw disasm excerpt as evidence
4. **Deposit per the standard protocol** (slice → tracker → doc-check → commit). The function is
   then "characterized" — its understanding is recovered even though automated C is not.
5. **Cross-reference.** Tie the characterization back to the pak-extracted artifacts and the
   subsystem map (exe↔pak cross-reference rule) so the function's role in the system is visible.

This is NOT a substitute for saved C — it is a different deliverable (understanding vs. automated
translation). Both are honest artifacts; never present a characterization as if it were decompiled C.

### R3 — Tool/version substitution (last resort, only after R1+R2 documented)

If the function must have automated C and R1/R2 are insufficient:
- **Check the upstream issue tracker FIRST** — search NationalSecurityAgency/ghidra issues for the
  exact error string. Known bugs may have fixes on `master` or in an unreleased milestone (e.g.
  forced-merge #9700 fixed on master, milestoned 12.3; #8651 fixed in 12.0.3). A fix on master can
  be tested by building from source or running a master snapshot before waiting for the release.
  For Ghidra specifically, `scripts/build-ghidra-master.sh` reproduces the master build (12.3_DEV) —
  proven 2026-12-20 to clear the #9700 forced-merge class (the EOSSDK pair recovered, ok=2/fail=0).
- Try a different decompiler version (e.g. 12.1.4 vs 12.2 — different bug classes).
- Try IDA/Hex-Rays or Binary Ninja if available on a contributor's machine (personal lane).
- Document the attempt and result either way.

Never skip R1/R2 to jump to R3 — the ladder exists so the cheapest sufficient path is taken first.

## Status vocabulary (honest residuals)

| Status | Meaning |
|---|---|
| `recovered` | automated C saved to a shard, `status=ok`, verified non-trivial |
| `characterized` | R2 complete — understanding documented in a slice; automated C not produced |
| `parked` | recovery path staged but not yet attempted (needs hardware/consent/scope) |
| `static-wall` | no known recovery path without runtime access (e.g. Denuvo `.xcode` fragments) |

A function is NEVER "optional" or "not needed". Every residual carries one of these four statuses
with a concrete next action.

## Current application (2026-12-20) — RESOLVED via R3

The 2 EOSSDK forced-merge functions (FUN_1806f1230, FUN_1807198c0) failed on Ghidra 12.2 with
`Forced merge caused intersection`. Upstream check: this error class IS documented — issue #9700
(x86-64, 16-byte RDX:RAX return trigger) is **fixed on master and milestoned for 12.3** (12.3
unreleased; latest release 12.2, Oct 2026). **RESOLVED 2026-12-20 via R3 tool-substitution:** built
Ghidra 12.3_DEV from master (`scripts/build-ghidra-master.sh`) and re-ran both functions on it —
**both decompiled OK** (ok=2 fail=0), banked in
`dll-decomp/EOSSDK-Win64-Shipping.dll/decomp-recovery-12.3.jsonl`. EOSSDK is now 9/9 recovered
(7 varnode on 12.2 stage136 + 2 forced-merge on 12.3_DEV). This is the proven template for any
future forced-merge residual: run the master snapshot that carries the fix — do NOT treat it as
structural, and do NOT hand it to a human.