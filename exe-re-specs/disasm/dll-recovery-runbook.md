# DLL Failure-Recovery Runbook (Ghidra 12.2)

**Purpose:** recover the 32 DLL decompile failures kept from the Phase 6 sweep, using Ghidra 12.2 —
which fixes the exact error classes present (varnode-hash, response-buffer, illegal-op-iblock, timeout).

**Scope (verified against `decomp-all-summary.json`, 2026-12-19):**
pgos_client.dll **7** + steamclient64.dll **2** + libcef.dll **23** = **32 funcs**.
Param files (all verified vs summaries): `disasm/.fix122-dll-pgos-params.json`,
`.fix122-dll-steamclient64-params.json` (FIXED 2026-12-19 — was missing `0x38675280`),
`.fix122-dll-libcef-params.json`. `fn_timeout_secs=7200` each.

**Precondition:** monster-5 work FULLY finished — stage130 exited (RAM free). Do NOT run alongside a
40 GB+ decompile. Disk verified 2026-12-19: 786 G free, copy needs 3.6 G.

## Steps

1. **Copy the DLL DB project to a 12.2 scratch** (original stays intact under 12.1.4 — same recipe
   as the exe's `ghidra-12.2-scratch/`):

   ```bash
   cp -a ~/Projects/marauders/ghidra-db-dlls ~/Projects/marauders/ghidra-12.2-dlls-scratch
   ```

2. **Run Fix122 per DLL — SEQUENTIALLY** (not parallel; each run takes GBs of RAM).
   Stage numbers: **stage132** = pgos_client.dll, **stage133** = steamclient64.dll,
   **stage134** = libcef.dll. (stage131 is reserved for the ae8d20 solo re-run if needed.)
   Program name = **full filename incl `.dll`** (Ghidra import-naming gotcha). Template:

   ```bash
   cd ~/Projects/marauders && \
   JAVA_HOME=/usr/lib/jvm/java-27-openjdk \
   GHIDRA_HEADLESS_MAXMEM=12G \
   CRAFT_FIX122_PARAMS=$PWD/exe-re-specs/disasm/.fix122-dll-pgos-params.json \
   ./ghidra-12.2-dl/ghidra_12.2_PUBLIC/support/analyzeHeadless \
     $PWD/ghidra-12.2-dlls-scratch dlls-project \
     -process pgos_client.dll -noanalysis \
     -scriptPath $PWD/scripts/ghidra-query/share -postscript Fix122.java \
     > $PWD/exe-re-specs/disasm/stage132-dll-pgos-12.2.log 2>&1
   ```

   (swap the params file, `-process` name, and log per DLL.)

3. **Verify each recovery shard** after its run: `dll-decomp/<name>/decomp-recovery-12.2.jsonl` —
   parseable JSONL, `status=ok`, non-trivial C char count. Record recovered/failed counts per DLL.

4. **Fold results in**: tracker + slice27 §8 + memory; DLL coverage = sweep-ok + recovered.

## Multi-version consolidation rule (12.2 + 12.3_DEV + future builds)

**Ghidra databases are scratch workbenches, not deliverables.** Each recovery run (12.2,
12.3_DEV, …) uses its own throwaway DB copy, but every run files its results into the
**same per-DLL output folder** (`dll-decomp/<name>/`). Consolidation therefore happens at the
output-file level, never at the database level — the DBs can be deleted with zero loss.

- **One DLL = one output folder.** All shards for a DLL sit side by side regardless of which
  Ghidra build produced them. There is no "second database" to reconcile.
- **Recovery shards are version-named:** `decomp-recovery-<version>.jsonl` (e.g. `-12.2`,
  `-12.3`). A probe summary is `<dll>-<version>-retry.json`.
- **Each record self-describes its build:** Fix122 stamps `"ghidra": <running version>` into
  the summary JSON (since 2026-12-20). Older summaries hardcode `"12.2 probe"` — see the
  one-off note below.
- **Fold-in = union of recovered functions, best-result-per-function.** A function counts as
  recovered if ANY Ghidra version recovered it. Never double-count a function recovered by
  more than one build, and never let an older FAIL record overwrite a newer OK record.
  Coverage = sweep-ok + (union of all recovery shards for that DLL).
- **Provenance:** when a function is cleared by a build newer than the original sweep, record
  which build did it (e.g. "recovered by 12.3_DEV via #9700 fix"). That is how the tracker /
  slices know a residual was cleared by R3 tool-substitution, not by a budget tweak.

Known one-off: `EOSSDK-Win64-Shipping.dll/eossdk-12.3-dev-retry.json` carries internal
`"ghidra":"12.2 probe"` because it ran before the self-label fix. It was actually produced by
**12.3_DEV** — proven by the run log's `ghidra_12.3_DEV/...` paths, the filename, and the two
#9700 forced-merge functions (`FUN_1806f1230`, `FUN_1807198c0`) decompiling OK where 12.2
failed. The decompiled content is correct; only the stale label string is wrong.

## Notes / gotchas

- **JDK = system `java-27-openjdk` (persistent, on-disk OS package).** Ghidra 12.2 needs Java 25+.
  Do NOT point these runs at Craft Anything's bundled JDK 21 under `/run/user/1000/...` — that path
  is tmpfs (wiped at reboot, currently an empty husk) and JDK 21 is too old for 12.2 anyway. The
  exe's stage131 already runs on `java-27`; the old `JAVA_HOME` there was ignored by launch.sh.
- Fix122 flushes per record (durability fix) — a banked DLL func survives a mid-run kill.
- The three `recovery_out` shards do NOT exist yet (verified 2026-12-19) → FileWriter creates them
  fresh; no truncation risk. **If a run is ever re-done, use a FRESH recovery_out** (FileWriter has
  no append flag — re-running into the same shard wipes banked records).
- Output dirs verified to exist with Phase 6 shards: `dll-decomp/{pgos_client.dll,steamclient64.dll,libcef.dll}/`.
- libcef's 23 failures include timeout-class errors — the 7200 s per-fn budget should clear them;
  if any still fail, that is a new residual to attribute honestly, never drop silently.