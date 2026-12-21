# Slice 24 — Phase 2: Game Call-Graph Sweep (wave BFS expansion)

**Status: ✅ CONVERGED** (35 waves complete; final closure check leaves exactly the 3 §10-attributed monster-function gaps — verdict in §8). **Phase 4 note:** the caller-direction audit later reopened this BFS (spillover waves 36–51, stage105–120) and drove it to a fixed point with **0 closure gaps** — see the §8a addendum and `slice26-phase4-final-verification.md`.
**Goal:** systematically decompile every game-range function reachable from the already-analyzed surface, until the BFS frontier converges (0 new callees). This is the "full decomp" closure path for the exe's game-specific code.
**Evidence:** `disasm/stage65-*.json` … `disasm/stage100-*.json` (batch JSONs, one per 24 queries). All decompilation via the full Ghidra engine (`ghidra-query` + `CraftQuery.java` over the persisted `.rep` DB), sequential jobs only (DB lock).

---

## 1. Method

Phase 2 is a **wave-based BFS over the game call graph**:

1. **Seed:** every function already decompiled in Phases 0–1 (pillar slices 20–23, depth gaps stage60–62, GOAP impls stage64, registries, RPC thunks).
2. **Wave step:** extract `callees[]` from every result JSON produced so far → keep game-range names → filter against the cumulative set of already-decompiled function names (`jq -r '.results[] | select(.decompile != null) | .name'` over all `stage*.json`) → decompile the remainder in batches of 24 (Ghidra `--query` per batch, `--maxmem 10G --timeout 600`, read-only).
3. **Feed-forward:** each wave's results contribute callees to the next wave. Repeat until a wave yields 0 new functions.

Every batch file is committed evidence (`stageN-game-callees-*.json`), never /tmp. Intermediate computation files (callee lists, cumulative name sets) live in /tmp and are explicitly not evidence.

**Batch integrity rule observed:** one Ghidra process per wave chain, batches chained `&&`-style in a single background shell — never parallel (DB lock).

## 2. Wave ledger

| Wave | Stage | New callees | Decompiled OK | Notes |
|---|---|---|---|---|
| 1 | stage65 | 167 | 167/167 | 7 batches; first expansion off the Phase 0–1 seed |
| 2 | stage66 | 139 | 139/139 | 6 batches |
| 3 | stage67 | 120 | 120/120 | 5 batches |
| 4 | stage68 | 96 | 96/96 | 4 batches |
| 5 | stage69 | 96 | 96/96 | 4 batches |
| 6 | stage70 | 83 | 83/83 | 4 batches (3×24 + 1×11) |
| 7 | stage71 | 85 | 85/85 | 4 batches (3×24 + 1×13) |
| 8 | stage72 | 134 | 134/134 | 6 batches (5×24 + 1×14) |
| 9 | stage73 | 213 | 170/213 | **widened filter** (see §3); 9 batches; 43 fails = thunk labels (see §3b) |
| 10 | stage74 | 45 | 45/45 | thunk targets re-queried by name (see §3b); 2 batches |
| 11 | stage75 | 190 | 190/190 | 8 batches (7×24 + 1×22) |
| 12 | stage76 | 159 | 159/159 | 7 batches (6×24 + 1×15) |
| 13 | stage77 | 142 | 139/142 | 6 batches (5×24 + 1×22); re-run after the §3c runaway kill; 3 huge-function timeouts → stage78 retry |
| 14 | stage79 | 172 | 172/172 | 8 batches (7×24 + 1×4); zero failures under the §3c timeout cap |
| 15 | stage80 | 185 | 185/185 | 8 batches (7×24 + 1×17); zero failures |
| 16 | stage81 | 188 | 188/188 | 8 batches (7×24 + 1×20); zero failures |
| 17 | stage82 | 157 | 157/157 | 7 batches (6×24 + 1×13); zero failures |
| 18 | stage83 | 153 | 153/153 | 7 batches (6×24 + 1×9); zero failures |
| 19 | stage84 | 122 | 122/122 | 6 batches (5×24 + 1×2); zero failures |
| 20 | stage85 | 67 | 67/67 | 3 batches (2×24 + 1×19); zero failures |
| 21 | stage86 | 47 | 47/47 | 2 batches (1×24 + 1×23); zero failures |
| 22 | stage87 | 43 | 43/43 | 2 batches (1×24 + 1×19); zero failures |
| 23 | stage88 | 14 | 14/14 | 1 batch; zero failures |
| 24 | stage89 | 6 | 6/6 | 1 batch; zero failures |
| 25 | stage90 | 6 | 6/6 | 1 batch; zero failures |
| 26 | stage91 | 1 | 1/1 | 1 batch; zero failures |
| 27 | stage92 | 9 | 9/9 | 1 batch; zero failures |
| 28 | stage93 | 1 | 1/1 | 1 batch; zero failures — wave feed-forward frontier reached 0 here |
| 29 | stage94 | 41 | 41/41 | 2 batches; zero failures — **seed-stage callee sweep** (§3d), found by the post-wave-28 closure check, not by feed-forward |
| 30 | stage95 | 269 | 269/269 | 12 batches (11×24 + 1×5); zero failures — frontier = full closure check after wave 29 opened large new regions (§3d) |
| 31 | stage96 | 70 | 70/70 | 3 batches (2×24 + 1×22); zero failures — closure check after wave 30 (269→70, −74%) |
| 32 | stage97 | 39 | 39/39 | 2 batches (1×24 + 1×15); zero failures — closure check after wave 31 (70→39, −44%) |
| 33 | stage98 | 20 | 19/20 | 1 batch; **1 timeout**: FUN_141d17510 (27,990 B, ~128× wave median) hit the 3-min cap → stage99 10-min retry; closure check after wave 32 (39→20, −49%) |
| 34 | stage99 | 9 | 9/9 | 1 batch under an explicit 10-min cap; zero failures — 8 new closure-check funcs + FUN_141d17510 retry **succeeded** (the 3-min cap had been too tight for its 27,990 B) |
| 35 | stage100 | 1 | 1/1 | single frontier function FUN_1437ba900 (114 B) decompiled OK (closure check after wave 34: 9→1); zero failures |

Frontier trend (new per wave): 167 → 139 → 120 → 96 → 96 → 83 → 85 → 134 → 170 → 45 → 190 → 159 → 142 → 172 → 185 → 188 → 157 → 153 → 122 → 67 → 47 → 43 → 14 → 6 → 6 → 1 → 9 → 1 → **0 (feed-forward) → 41 (seed sweep) → 269 → 70 → 39 → 20 → 9 → 1 → 0 (closure check, converged)**. The wave feed-forward reached 0 at wave 28, but the definitive closure check (§3d) then exposed 41 never-queried seed-stage callees; sweeping them (wave 29) opened 269 further callees in large contiguous regions (`FUN_141cd*–141ce*`, `FUN_141d2*`, `FUN_14aa*–14ab0*`), and the closure-check frontier has since shrunk 269 → 70 → 39 → 20 → 9 → 1 → 0, roughly halving each wave. **From wave 29 on, the frontier is computed by full closure check (every game-range callee in every evidence JSON vs the true cumulative), not by wave feed-forward alone** — that is the authoritative convergence criterion.

Cumulative unique decompiled functions repo-wide (all evidence JSONs): **3,567** (true cumulative over all `*.json`, per §3d). The only non-decompiled game-range callees are the **3 §10-attributed monster-function gaps** (`FUN_141ae8d20`, `FUN_141b48f70`, `FUN_141b90620`) — see §3c and the convergence verdict in §8.

## 3. Filter correction (waves 9+) — an honest correction

Waves 1–8 filtered callees with `^FUN_14[012]` (image range 0x140000000–0x142FFFFFF), under the assumption that all game code lives below 0x143. A post-wave-8 audit of **unfiltered** callee names proved that assumption wrong:

- **32 unique `FUN_143*` callees** were being dropped — including `FUN_143f607b0` (a top-8 hub, 60 call sites) and the `FUN_14348*` async-task scheduler region already cross-referenced from slice23's AI movement impls.
- **47 unique `thunk_FUN_*` callees** (jump-wrapper functions) spanning 0x141a–0x14a9 were dropped — the 0x146–0x14a9 thunks were entirely invisible to the narrow filter.

Wave 9 therefore widens the filter to **all `FUN_14*` + `thunk_FUN_*`**, re-sweeps every wave-stage callee list (1,042 unique names), and decompiles the 213 not yet done. This is a scope correction, not new scope: the dropped functions were always in-scope under "full decomp"; the narrow filter was the bug.

**Non-game callees** (excluded by design, all named imports — the count grew from 77 unique at wave 9 to **168 unique named callee names / 174 name-entry pairs by wave 35** as later waves opened the EOS/matchmaking/session and game-DLL member-function import surface): CRT (math `acosf/powf/truncf/logf`, memory `memcpy/memmove/memset/malloc/free`, wide-char `wcs*/isw*/_wtof/_wtoi`, `__chkstk`, `__security_check_cookie`, `_Init_thread_footer`, `atexit`, `__stdio_common_vswprintf`), Win32 (SRWLock/CriticalSection family, `Tls*`, `GetModuleHandle*/GetProcAddress`, `GetSystemInfo/Time`, `GlobalMemoryStatusEx`, `K32GetProcessMemoryInfo`, `QueryPerformanceCounter`, `SwitchToThread`, `SHGetKnownFolderPath`, `CoTaskMemFree`, `OutputDebugStringW`), AWS SDK C++ (`AWSCredentials`, `ClientConfiguration`, `DynamoDBClient`, `aws_mem_acquire/release`, `DateTime`, `FromString`, `Millis` — cross-link slice18/19), Steam (`SteamAPI_Init`, `SteamInternal_ContextInit`), EOS SDK (`EOS_Connect_*`, `EOS_ProductUserId_*`, `AsyncCallerContext`, `StartMatchmakingRequest`/`StartMatchBackfillRequest` + destructors), protection (`_guard_check_icall` CFG, `_invoke_watson`). No unnamed system-range functions were observed in any wave. **Final classification breakdown (141 EXTERNAL import pairs + 25 in-image import thunks + 8 named game-band functions) and the 8-function residual gap are recorded in the §8 convergence verdict — Phase 3 closes them.**

## 3b. Thunk-label resolution (wave 10) — second honest correction

Wave 9 queried the 48 `thunk_FUN_*` callee labels by name; 43 returned `symbol_not_found`. Root cause established by probe: **`thunk_X` is a decompiler-side label for a jump-wrapper whose target is X** — the thunk's own address is not a queryable function symbol; it exists in the DB only as an `UNCONDITIONAL_JUMP` xref into the target (verified: `xrefs_to_entry` of `FUN_1467c18f0` shows `from_function: "thunk_FUN_1467c18f0"` at entry `0x1407e3070`).

Fix applied: strip the `thunk_` prefix and query the **target name** directly. Wave 10 decompiled all 45 previously-unseen targets (0x141a–0x14a9 region) **45/45 OK**. Samples: `FUN_1467c18f0` (163 B — atomic refcount-release path, `XADD.LOCK` InterlockedDecrement pattern, UE `TRefCountPtr` release), `FUN_14a7ee2e0` (88 B — lazy init of the `MaterialProperties` UE property via `FUN_141c32df0`). All subsequent waves convert thunk labels → targets before filtering, so the 0x146–0x14a9 region now feeds the BFS normally.

## 3c. Decompiler-runaway incident + timeout fix (wave 13) — third honest correction

During wave 13 batch ac, the native `decompile` subprocess grew to **42 GB RSS at 98% CPU** with the host down to 7 GB available — imminent OOM. The subprocess was killed (job tree terminated; 47 GB reclaimed) and the root cause was found in `CraftQuery.java`:

- **Bug:** `decomp.decompileFunction(fn, timeoutS, monitor)` — Ghidra's timeout argument is in **minutes**, but the script passed the tool's `decompile_timeout_s` value (CLI `--timeout 600`) verbatim → an effective **600-minute** "timeout". The runaway guard was disabled for every function in every wave.
- **Fix (tooling, committed):** CraftQuery.java now converts seconds → minutes (`ceil(s/60)`) and caps derived defaults at **3 minutes** as a hard backstop; an explicit `decompile_timeout_min` param is honored verbatim (deliberate long retries of known-huge functions). `ghidra-query` gained a matching `--timeout-min <m>` flag.
- **Wave 13 re-run:** batches ac–af re-launched under the cap — all completed; **139/142 decompiled**. The 3 remaining failures are the functions that triggered the incident class: `FUN_141ae8d20` (393,799 B), `FUN_141b48f70` (292,524 B), `FUN_141b90620` (173,897 B) — 800–1,800× the wave median (218 B), hitting the 3-minute cap with `process: timeout`. Their disasm (20k-line prefix each), callees (12–13 each), callers, strings (269–587 each) and xrefs are captured in stage77. **Manual disassembly reading is now complete (slice25 §4): all 3 are compiler-unrolled engine/editor descriptor-registry table builders** (huge chkstk stack frames 33–71 KB, ~64–70% MOV, 1:1 string-LEA ↔ alloc-hub-call correlation) — engine/AI/anim-blueprint/UMG property-node registries, **no gameplay logic**. (A prior loose note here tied all 3 to `GameplayDebugging`/`AIDebug`/`AnimCompress`; those tokens appear only in `FUN_141ae8d20` — corrected in slice25 §4b.)
- **Stage78 retry outcome:** the 3 were retried individually under an explicit 10-minute cap — **all 3 still time out**, matching the pre-existing attribution in `DISASM-EVIDENCE.md` §10: these are 3 of the 5 `.data2` "monster functions" (394/293/174/141/136 KB) already retried at 300 s during the exhaustive-coverage pass and attributed to a **decompiler complexity wall, not an analysis defect**. `FUN_141ae8d20` is additionally characterized in slice21 (its 587 strings are the UE legacy engine-name table). Recovery path per §10: targeted manual disassembly reading — **now executed (slice25 §4): all 3 (and the other 2 `.data2` monsters) characterized as engine/editor descriptor-registry table builders, no gameplay logic; content = captured string tables.** These were known attributed gaps, not dropped scope; the full-decomp coverage verdict keeps them listed as characterized-but-not-auto-decompilable (decompiler data-volume wall).

## 3d. Seed-stage callee sweep miss (wave 29) — fourth honest correction

After wave 28 the wave feed-forward frontier reached **0** (wave 28's 3 game-range callees were all already decompiled). Before recording convergence, a definitive **closure check** was run: extract every game-range callee name (thunk-resolved, `^FUN_14`) from **every** evidence JSON in `disasm/` and diff against the cumulative decompiled set. It found **44 callee names not in the decompiled set**: the 3 monster functions themselves (known attributed gaps, already double-attempted in stage77 + stage78) **plus 41 functions that had never been queried at all**.

- **Root cause:** the wave BFS feed-forward propagated callees only from **wave-stage** results (stage65+). The **seed stages** (Phase 0–1: pillar slices, depth gaps stage60–62, GOAP impls stage64, registries, and the sigis/apigw/nakama probes) recorded callees pointing at these 41 functions — their callee lists were never swept into the frontier. (Wave 9's re-sweep covered "all wave-stage callee lists", not the seed stages.)
- **Second finding:** the cumulative metric had been rebuilt from `stage*.json` only. Five decompiled functions live in **non-stage evidence files** (`sigis-urlfield.json`, `apigw-caller.json`, `test-nakama-host.json`, etc.): `FUN_1408d06a0`, `FUN_1408ee0e0`, `FUN_140900a00`, `FUN_140901270`, `FUN_1409ffed0`. No wave re-queried them (no double work), but the stage-only cumulative (3,114) undercounted. **True cumulative = 3,119** (all `*.json`).
- **Fix:** wave 29 (stage94) sweeps the 41 seed-stage callees; all subsequent frontier computations use the true cumulative (all `*.json`). The 3 monster functions stay listed as attributed gaps — a third identical attempt after stage77/stage78 would be redundant.
- Feed-forward continues after wave 29: its callees are re-swept against the true cumulative before any convergence verdict is recorded.

## 4. Shared infrastructure (hub analysis)

Most-called game functions across waves 1–8 (call sites within wave-decompiled functions):

| Hub | Calls | Size | Role (from decompile bodies) |
|---|---|---|---|
| `FUN_141962110` | 223 | 52 B | **UE allocator free path** — lazy-inits allocator singleton (`DAT_1458aee70`) via `FUN_141962220`, then calls allocator vtable+0x30 free slot |
| `FUN_1407f1030` | 101 | 96 B | Sized-alloc helper — wraps `FUN_14196f690(n*2, 0)`, returns element count |
| `FUN_14196fb10` | 99 | 79 B | EQS context alloc (0x30B) — cross-confirmed with slice23 §EQS |
| `FUN_1407f0b50` | 95 | 121 B | Alloc/utility helper (FUN_1407f* family) |
| `FUN_14193be50` | 67 | 5 B | **memcpy thunk wrapper** (indirect-jump wrapper around memcpy) |
| `FUN_14196f690` | 65 | 32 B | Core alloc helper |
| `FUN_143f607b0` | 60 | — | Utility in the 0x143 region (only visible after the §3 filter fix) |
| `FUN_1407e79b0` | 59 | 148 B | Utility (FUN_1407e* family) |
| `FUN_140db38c0` | 22 | 7 B | Destroy thunk → `FUN_14196dff0(x, 0)` |

Shape of the game's native layer: a **thin, utility-dominated graph** — the top hubs are all 5–150-byte allocator/free/thunk wrappers, and the wave-decompiled population is overwhelmingly small functions (median 218 B). Complex logic lives in the pillar slices (20–23); the BFS is filling in the connective tissue (alloc, free, validation gates, task scheduling, reflection/serialization helpers) around them.

## 5. Size distribution (stages 65–72, n=920)

| Stat | Bytes |
|---|---|
| min | 3 |
| p25 | 126 |
| median | 218 |
| p75 | 450 |
| p95 | 1,227 |
| max | 12,067 |

3-byte minimum = tail-jump thunks. The distribution confirms the graph is dominated by small helpers; the 12 KB max is an outlier orchestrator (not one of the 21 known exhaustive-sweep decompile failures — those are attributed in `DISASM-EVIDENCE.md` §10).

## 6. Address clustering (0x10000 blocks, stages 65–72)

Top blocks by decompiled-function count: `0x141c4` (50), `0x141a5` (35), `0x141a3` (28), `0x1408b` (27), `0x14086` (27), `0x141a2` (26), `0x1407e` (25), `0x1419e` (24), `0x1407f` (24), `0x141c3` (23).

The BFS concentrates in the 0x1407e–0x1408b band (utility/alloc family + raidgame registrar region) and the 0x1419e–0x141c5 band (EQS/GOAP/movement support + reflection helpers), consistent with the pillar-slice findings: the game's hot code is the combat/AI/replication support layer, and the sweep is now deepening exactly those regions.

## 7. Semantic evidence (strings referenced by wave functions)

Recurring string tokens in wave results place large parts of the BFS inside the UE reflection/serialization layer:

- `/Script/RaidGame` + `/Script/SIGISPlugin` — the two game modules (confirms slices 7–13 module split from native code).
- `/Script/CoreUObject`, `Engine`, `Kismet`, `Default__` — engine reflection packages.
- JSON utility family: `{`/`}` tokens, `"value": "Unknown"`, `Could not print Json Value, unrecognized type.`, `Comma token expected, but not found.`, `ERROR_NAME_SIZE_EXCEEDED` — FJsonObject serialization helpers (cross-link: slice5 REST/JSON backend work and the Nakama payload path).
- `We are currently retrieving VTable ptr. Please use FVTableHelper constructor instead.` — UE4.26 VTableHelper guard.
- `Internal Error: RemoveFromPackageMap NumRemoved = %d for %s` — package map lifecycle (UE serialization).
- ` Line: %u Ch: %u` — structured/log output formatting.
- `PerformanceCapture` — profiling capture path.

## 8. Convergence verdict — ✅ CONVERGED (2026-12-19)

**Phase 2 is converged.** After 35 waves (stage65–stage100), the authoritative full closure check was re-run: every game-range callee name (thunk-resolved, `^FUN_14`) extracted from **every** evidence JSON in `disasm/` (3,384 unique names) diffed against the **true cumulative** decompiled set rebuilt over all `*.json` (3,567 unique functions).

**Result: the frontier is 0 except for 3 functions**, and all 3 are already-attributed gaps, not dropped scope:

| Gap | Size | Attribution |
|---|---|---|
| `FUN_141ae8d20` | 393,799 B | §10 monster function — decompiler complexity wall; retried at 300 s (exhaustive pass) + 10-min cap (stage78); recovery path = targeted manual disassembly reading (disasm fully captured in stage77) |
| `FUN_141b48f70` | 292,524 B | same — §10 `.data2` monster |
| `FUN_141b90620` | 173,897 B | same — §10 `.data2` monster |

**Numbers for the record:**
- 3,567 unique game-range functions decompiled repo-wide (true cumulative over all evidence JSONs).
- 3,384 unique `FUN_14*` game-range callee names referenced across all evidence; 3,381 of them decompiled, 3 are the §10 monsters above. **The BFS sweep over `FUN_14*` game code is closed.**
- **Named non-`FUN_14` callees (Phase 3 scope, not yet fully closed):** 168 unique named callee names / 174 name-entry pairs across all evidence, broken down as:
  - **141 pairs → `EXTERNAL:*` entries** — true DLL imports (CRT math/string/mem, Win32, AWS SDK, Steam, EOS SDK, matchmaking/session classes, game-DLL member fns like `AddPlayerAttributes`/`computePenetration`/`getWorldBounds`). Not present in this exe's image; accounted for by classification, cannot be decompiled here.
  - **25 pairs → in-image import thunks (0x143f60*–0x143f66* region)** — CRT/Win32 jump-wrappers Ghidra labels with the import name (`memcpy`, `malloc`-family CRT, `acos`/`pow`/`logf`, `__security_check_cookie`, `__chkstk`, `_Init_thread_footer`, etc.). These are the import mechanism itself, not game logic — excluded by design, but Phase 3 records the classification explicitly.
  - **8 pairs → named in-image functions in the game band** — `CoCreateGuid` (0x141a653f0), `malloc` (0x141954e90), `OutputDebugStringW` (0x141a6e770), `_guard_check_icall` (0x1407e0290), `` `vector_destructor_iterator' `` (0x1407e0230), `createDefaultClient` (0x14391477f — odd/unaligned entry, likely a data/mid-function label), `CXMLParserRoot` (0x143d171c0 — likely a class/vtable symbol), `_tzset` (0x143cfec40). **These 8 are NOT in the cumulative set and are the residual gap class the `FUN_14*`-only closure check could not see.** Phase 3 must query each (function vs thunk vs data label) and decompile or classify every one.
- Every wave batch is committed evidence; no /tmp intermediates were counted.

**Method note (why this verdict is trustworthy):** convergence is *not* claimed on wave feed-forward reaching 0 (that happened at wave 28 and was **wrong** — §3d). The verdict rests on the full closure check over all evidence JSONs vs the true cumulative, which caught the 41 seed-stage callees (§3d) and has since shrunk 269 → 70 → 39 → 20 → 9 → 1 → 0. A third identical decompile attempt on the 3 monsters would be redundant (already attempted 3× each: exhaustive pass, stage77, stage78); their recovery path is manual disassembly reading per DISASM-EVIDENCE §10, which remains listed as a known attributed gap.

**Next:** Phase 3 (cross-reference completeness) — **recorded in `slice25-phase3-cross-reference-completeness.md`**: the 33 in-image named callees were queried + decompiled (stage101/102) and classified (24 import thunks + 1 protection stub + 8 CRT/STL library functions, **0 game code**); the 141 EXTERNAL DLL-import pairs are classified by category. The only residual is the 3 §10 monster functions (manual-disasm recovery path, slice25 §4). Then Phase 4 (final verification + tracker/docs update) — **done, see §8a below**.

### 8a. Phase 4 addendum (2026-12-19) — caller-direction reopening, waves 36–51, final fixed point

The §8 verdict above closed the **callee-direction** BFS of Phase 2. Phase 4 (final verification) then audited the **caller direction** and found **126,871 game-range functions that directly call the decompiled subgraph without themselves being in evidence** — the UE engine layer (reflection / RPC dispatch / bootstrap) calling into game code. Tracing the callers of the §10 monsters and of `FEngineLoop::PreInit` (FUN_1407ec930) showed their callees had never been swept downward — the same class of miss §3d caught for the seed stages. The wave-BFS machinery was therefore reopened for the spillover frontier: **waves 36–51** (stage105–stage120) decompiled **~1,786 more functions** (cumulative 3,567 → 5,335), zero failures apart from the attributed ones. The spillover reached its fixed point at **wave 52 (frontier 0)**, and the authoritative full-evidence downward-closure check — every callee name in every evidence JSON vs everything queried/decompiled — leaves **0 gaps**: 5,120 unique `FUN_14*` callee names, 5,309 queried, 5,302 decompiled OK (+ 33 named non-`FUN_14*` = **5,335 total**); the 7 queried-but-failed functions are all attributed (the 3 §10 monsters + input/console registry FUN_141c65ac0 + UMG style/asset-icon registry FUN_141cedc70 + Niagara parameter registry FUN_1410a78a0 + vector reserve allocator FUN_1439d73c0). Full verification statement, upward-frontier characterization, wave ledger, and evidence index: **`slice26-phase4-final-verification.md`** (§4 ledger, §7 statement, §8 index).

## 9. Evidence index

| Stage | Files | Content |
|---|---|---|
| stage65 | `stage65-game-callees-{aa..ag}.json` | wave 1, 167 funcs |
| stage66 | `stage66-game-callees-wave2-{aa..af}.json` | wave 2, 139 funcs |
| stage67 | `stage67-game-callees-wave3-{aa..ae}.json` | wave 3, 120 funcs |
| stage68 | `stage68-game-callees-wave4-{aa..ad}.json` | wave 4, 96 funcs |
| stage69 | `stage69-game-callees-wave5-{aa..ad}.json` | wave 5, 96 funcs |
| stage70 | `stage70-game-callees-wave6-{aa..ad}.json` | wave 6, 83 funcs |
| stage71 | `stage71-game-callees-wave7-{aa..ad}.json` | wave 7, 85 funcs |
| stage72 | `stage72-game-callees-wave8-{aa..af}.json` | wave 8, 134 funcs |
| stage73 | `stage73-game-callees-wave9-*.json` | wave 9, 213 funcs (170 OK + 43 thunk-label fails) |
| stage74 | `stage74-thunk-targets-wave10-{aa,ab}.json` | wave 10, 45 thunk-target funcs, 45/45 OK |
| stage75 | `stage75-game-callees-wave11-{aa..ah}.json` | wave 11, 190 funcs, 190/190 OK |
| stage76 | `stage76-game-callees-wave12-{aa..ag}.json` | wave 12, 159 funcs, 159/159 OK |
| stage77 | `stage77-game-callees-wave13-{aa..af}.json` | wave 13, 142 funcs, 139/142 OK (3 huge-function timeouts → stage78) |
| stage78 | `stage78-wave13-huge-retry.json` | retry of the 3 huge funcs under explicit 10-min cap — all 3 still time out; confirms DISASM-EVIDENCE §10 complexity-wall attribution |
| stage79 | `stage79-game-callees-wave14-{aa..ah}.json` | wave 14, 172 funcs, 172/172 OK |
| stage80 | `stage80-game-callees-wave15-{aa..h}.json` | wave 15, 185 funcs, 185/185 OK |
| stage81 | `stage81-game-callees-wave16-{aa..ah}.json` | wave 16, 188 funcs, 188/188 OK |
| stage82 | `stage82-game-callees-wave17-{aa..ag}.json` | wave 17, 157 funcs, 157/157 OK |
| stage83 | `stage83-game-callees-wave18-{aa..ag}.json` | wave 18, 153 funcs, 153/153 OK |
| stage84 | `stage84-game-callees-wave19-{aa..af}.json` | wave 19, 122 funcs, 122/122 OK |
| stage85 | `stage85-game-callees-wave20-{aa..ac}.json` | wave 20, 67 funcs, 67/67 OK |
| stage86 | `stage86-game-callees-wave21-{aa,ab}.json` | wave 21, 47 funcs, 47/47 OK |
| stage87 | `stage87-game-callees-wave22-{aa,ab}.json` | wave 22, 43 funcs, 43/43 OK |
| stage88 | `stage88-game-callees-wave23-aa.json` | wave 23, 14 funcs, 14/14 OK |
| stage89 | `stage89-game-callees-wave24-aa.json` | wave 24, 6 funcs, 6/6 OK |
| stage90 | `stage90-game-callees-wave25-aa.json` | wave 25, 6 funcs, 6/6 OK |
| stage91 | `stage91-game-callees-wave26-aa.json` | wave 26, 1 func, 1/1 OK |
| stage92 | `stage92-game-callees-wave27-aa.json` | wave 27, 9 funcs, 9/9 OK |
| stage93 | `stage93-game-callees-wave28-aa.json` | wave 28, 1 func, 1/1 OK |
| stage94 | `stage94-game-callees-wave29-{aa,ab}.json` | wave 29, 41 funcs, 41/41 OK — seed-stage callee sweep (§3d) |
| stage95 | `stage95-game-callees-wave30-{aa..al}.json` | wave 30, 269 funcs, 269/269 OK |
| stage96 | `stage96-game-callees-wave31-{aa..ac}.json` | wave 31, 70 funcs, 70/70 OK |
| stage97 | `stage97-game-callees-wave32-{aa,ab}.json` | wave 32, 39 funcs, 39/39 OK |
| stage98 | `stage98-game-callees-wave33-aa.json` | wave 33, 20 funcs, 19/20 OK (FUN_141d17510 3-min timeout → stage99) |
| stage99 | `stage99-game-callees-wave34-aa.json` | wave 34, 9 funcs, 9/9 OK — incl. FUN_141d17510 retry under 10-min cap (succeeded) |
| stage100 | `stage100-game-callees-wave35-aa.json` | wave 35, 1 func FUN_1437ba900 (114 B), 1/1 OK — final frontier function; convergence reached here (§8) |

Each JSON: `results[]` with `name`, `size_bytes`, `decompile` (pseudo-C), `disasm`, `callees[]` ({name, entry}), `callers`, `strings[]`, `xrefs_to_entry`, `signature` — per-function Ghidra evidence, re-queryable from the persisted DB.