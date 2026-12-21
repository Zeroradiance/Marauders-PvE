# Slice 27 — Full-Binary Decomp Failure Recovery (Phase 5 residual closure)

**Scope:** the 21 functions the full-binary saved-C sweep (Phase 5) could not decompile to C.
Phase 5 closed the saved-C gap for **232,865 / 232,886 = 99.99%** of the exe; this slice accounts
for every one of the 21 residuals, attempts automated recovery, and characterizes what stays
unreachable. Ground truth: `disasm/decomp-coverage-full.json` (exhaustive coverage pass) and
`disasm/full-decomp/decomp-all-summary.json` (saved-C sweep summary) — the two failure sets are
byte-identical (same 21 addresses + reasons), so the attribution below is confirmed by two
independent passes.

**Evidence:**
- `disasm/stage121-failure-recovery-retry.json` — 30-min-timeout retry of the 7 potentially-recoverable
  functions (CraftQuery engine): fresh full disasm + strings + callees for all 7.
- `disasm/stage122-xcode-varnode-disasm.json` — disasm + strings + callees for the 11 `.xcode`
  "process died" + 3 varnode fragments (CraftQuery engine).
- `disasm/stage103-phase3-data2-monsters.json` — prior manual-read characterization of the
  `.data2` monster family (Phase 3).

---

## 1. The 21 failures, by category

| # | Category | Count | Addresses | Recoverable to C? |
|---|---|---|---|---|
| A | `.data2` monster registry builders | 3 | FUN_141ae8d20 (394 KB), FUN_141b48f70 (293 KB), FUN_141b90620 (174 KB) | No — decompiler complexity wall (see §2) |
| B | Large registry builders (input / UMG) | 2 | FUN_141c65ac0 (141 KB), FUN_141cedc70 (136 KB) | No — same complexity wall |
| C | Niagara parameter registry | 1 | FUN_1410a78a0 (28 KB) | No — response-buffer overflow; content is a data table (§3) |
| D | Vector reserve allocator | 1 | FUN_1439d73c0 (164 B) | No — illegal-op on conditional-execution pattern; fully characterized by disasm (§3) |
| E | `.xcode` Denuvo-protected fragments | 11 | FUN_146485d5d … FUN_14e727651 (1.1–14 KB each) | No — Denuvo control-flow flattening + MBA; not real game code (§4) |
| F | Vnode-hash SSE fragments | 3 | FUN_140563900, FUN_140565900, FUN_14056853a (2.6–3.4 KB each) | Marginal — real SIMD code, Ghidra varnode-hash bug; isolated helpers (§5) |

**Total: 21.** Categories A–E = 18 functions that are either decompiler-walled or protected
non-code; category F = 3 small real-SIMD helpers blocked by a Ghidra bug.

---

## 2. Categories A + B — the 5 timeout monsters (definitive complexity wall)

> **⚠️ RETRACTED (see §8).** This section's "definitive complexity wall" verdict is WRONG. The ~60 s
> `process: timeout` was the **2nd arg to `decompileFunction()`** (the decompile-subprocess
> per-command timeout), which every prior retry passed as 60 — not a capability limit. With
> `fn_timeout_secs=7200` the monsters decompile fine (3/5 banked at time of writing; the rest are
> slow, not walled). The characterization below (descriptor-registry table builders, no gameplay
> logic) remains correct and is now confirmed by the recovered C.

Stage121 retried all 5 at a **30-minute** `decompile_timeout_min` (honored verbatim, no runaway
backstop). All 5 still returned `process: timeout`. This **rules out "just needs more time"** —
the decompiler cannot finish these within any practical budget. They are compiler-unrolled
descriptor-registry table builders with enormous chkstk stack frames (33–71 KB), ~60–70% MOV
density, and 1:1 string↔alloc correlation. Content was fully characterized in Phase 3
(`stage103-phase3-data2-monsters.json`, slice25 §4): engine/AI/animation-blueprint/UMG/input
name tables, **no gameplay logic**. Recovery path for the (absent) C: the disasm is captured
(stage121) and the *content* (the name tables) is already extracted; a C reconstruction would add
no understanding beyond what the strings + structure already give.

- FUN_141ae8d20 — 394 KB; characterized in slice21 (debug/animation registry).
- FUN_141b48f70 — 293 KB; `.data2` descriptor-registry builder.
- FUN_141b90620 — 174 KB; `.data2` descriptor-registry builder.
- FUN_141c65ac0 — 141 KB; **input/console registry** (Phase 4 attribution). Disasm (stage121) shows
  the repeated register-table-init block pattern (LEA descriptor → FUN_141a554d0/FUN_1419616c0 →
  FUN_141c5e050 store), matching the `.data2` family.
- FUN_141cedc70 — 136 KB; **UMG style/asset-icon registry** (Phase 4 attribution; called by the
  CoreStyle loader FUN_141d242f0).

---

## 3. Categories C + D — Niagara registry + vector allocator (characterized by disasm)

**FUN_1410a78a0 (28 KB, Niagara parameter registry, "Response buffer size exceeded").** The
decompiler *can* process it but the C output exceeds the decompiler's response buffer. Disasm
(stage121) + 193 referenced strings confirm it is the **Niagara parameter-description registry**:
System / Emitter / Effect parameter-name tables ("System Delta Time", "Emitter Spawn Rate",
"Effect Position", "System Local To World", …), built by repeated registry-entry init blocks
(index counter @0x14580ed58, capacity @0x14580ed5c, array @0x14580ed50, entry-init via
FUN_1410155c0). Content = a data table; the missing C adds no understanding beyond the 193 names.

**FUN_1439d73c0 (164 B, vector reserve allocator, "Illegal op in iblock").** Fully readable from
the 51-instruction disasm (stage121): a **vector reserve/expand allocator** —
- power-of-2 capacity loop: `EBX=2; if ECX>2 { do { EBX*=2 } while (EBX<ECX) }`
- element stride 0x54 (84 B) + 0x20 (32 B) header: `EDI = EBX*0x54 + 0x20`
- global hook probe at `0x145680c50` (if non-null, call it with 0x64 — a protection/alloc hook)
- then allocate (`FUN_1439abbe0`) + memset (`memset @0x143f663f6`) + header write
  (`[RDI]=capacity`, `[RDI+8]=0`, `[RDI+0x18]=data`, `[RDI+0x10]=data+capacity*0x50`).

The "Conditional execution: Illegal op in iblock" is a **Ghidra decompiler limitation** on the
conditional-execution (cmov/setcc) pattern in the capacity loop, not a real code defect. The
function is small and its behaviour is fully determined by the disasm; no C needed.

---

## 4. Category E — the 11 `.xcode` Denuvo-protected fragments (not real game code)

All 11 (stage122 disasm) show one **uniform Denuvo protection scheme**:
- **Fake stack manipulation** to hide real control flow: `LEA RSP,[RSP±0x8]` + `PUSH/POP` of
  scratch values, `SUB RSP,RAX` / `ADD RSP,RAX` juggling.
- **TEB + state-blob reads**: `MOV RDI, qword ptr GS:[0x58]` (TEB) indexed by a global at
  `0x145a83208` (the protection's per-image state blob), then `MOV R8D,[RDI+R8*0x8]`.
- **Constant-XOR opaque predicates**: chains like `LEA R15D,[R8D+0x1f3b28ab]; SUB R15D,0xa20fc51c;
  SUB R15D,0xfe8e7edc` that compute a value the protector knows but the decompiler can't fold.
- **MBA (mixed boolean-arith) garbage** around every real operation: `NOT/AND/OR/XOR/SHL/ROR/ROL`
  + `CLC/STC/ADC/SBB` sequences that are algebraically redundant but syntactically hostile to the
  decompiler's p-code lifting.
- **0 referenced strings, 0–6 callees** in every one — the real logic is inlined/encrypted; there
  is no string/registry content to extract.

These are **Denuvo-protected fragments / non-code pseudo-functions** in the `.xcode` region — the
same protection wall that blocks static recovery of the encoded class descriptors (slice21/22
RaidCharacterMovement + ARaidWeapon descriptor LABs). The decompiler's "process died" is the
protector crashing the p-code lifter on the MBA + opaque-predicate storm. **Recovery is not
available statically**; it would require either (a) defeating Denuvo (out of scope, and the
Anti-Cheat boundary) or (b) runtime observation of the unpacked code (consent-gated join-bounce).
This matches the prior `.xcode` attribution in DISASM-EVIDENCE §9/§10 and slice26 §7d.

Note FUN_14e727651's disasm resolves into an overlapping region (`0x1468cb128…`), confirming these
addresses are pseudo-function entry points Ghidra synthesised over protected data, not true
function starts.

---

## 5. Category F — the 3 varnode-hash SSE fragments (real code, Ghidra bug)

FUN_140563900 / FUN_140565900 / FUN_14056853a (stage122 disasm) are **different from category E**:
they are **real, un-obfuscated SIMD code** — clean prologue (`PUSH RDI/RSI/RBX; SUB RSP,0x70;
MOVAPS xmm…`), then an SSE pixel-blend / averaging routine (`PAVGB`, `PUNPCKHBW`, `PUNPCKLBW`,
`PSUBW`, `PADDW`, `PMADDWD`, `PADDD`) — a texture/colour blend or mipmap-average helper. No
Denuvo scheme, no opaque predicates.

The failure is `Recoverable Error: Unable to find unique hash for varnode` — a **Ghidra decompiler
bug** triggered by specific varnode overlaps in the function, not protection and not a timeout.
These are small (2.6–3.4 KB), isolated SSE helpers. A C reconstruction is *marginally* feasible
with a decompiler workaround (e.g. re-disassembling the body as a fresh function, or decompiling
sub-ranges), but they are leaf helpers whose behaviour (byte-wise SIMD averaging/blending) is
already evident from the disasm. **Not on the critical path**; recorded here so the residual is
accounted, not silently dropped. Recovery path if ever needed: re-create the function body in a
scratch program and decompile, or read the SSE sequence by hand (it is short and standard).

---

## 6. Verdict

- **18 / 21** failures are **not recoverable to C** and are fully accounted: 5 decompiler-walled
  registry monsters (§2, content already extracted as name tables), 1 Niagara data-table registry
  + 1 fully-characterized allocator (§3), 11 Denuvo-protected non-code fragments (§4, static
  recovery blocked by the Anti-Cheat boundary).
- **3 / 21** are real-SIMD leaf helpers blocked by a Ghidra varnode bug (§5); recovery is
  marginal and they are not on the critical path.
- **No failure is unexplained or silently dropped.** Every one of the 21 has a concrete
  disposition + recovery path, per the standing recoverability standard.
- This closes the Phase-5 residual: the exe is at **232,865 / 232,886 saved-C = 99.99%**, and the
  21-function gap is fully characterized with no unknowns.

> **UPDATE (see §7): the §6 verdict is superseded for categories C, D, F — Ghidra 12.2 recovers 5
> of these 21 to saved C. Categories A+B (5 monsters) are being re-attempted under 12.2; category E
> (11 Denuvo fragments) remains a static wall.**

---

## 7. Ghidra 12.2 recovery (addendum, 2026-12-19) — 5 of 21 recovered to saved C

The user challenged the "accept as-is" disposition: rather than stop at characterization, the
decompiler bugs were researched against the Ghidra issue tracker. **Ghidra 12.2 (released 2026-10-22,
latest) fixes the varnode-hash bug (4 issues) and the "Illegal op in iblock" bug (#9282)**, and its
decompiler also resolves the Niagara response-buffer case. A standalone Ghidra 12.2 was installed
(`ghidra-12.2-dl/`, sha256 `2c2cd776…a7be67` verified) **alongside** — not replacing — the bundled
12.1.4, and run against a **copy** of the analysed DB (`ghidra-12.2-scratch/marauders122.rep`) so
Craft Anything's original 12.1.4 DB stays intact and forward-compatible.

**Two decompiler settings had to be raised** (the outer `decompileFunction` timeout is NOT the
binding one):
1. **Internal process timeout** — `DecompileOptions.setDefaultTimeout(secs)`. Ghidra enforces an
   internal per-function watchdog (default ~30 s) independent of the minutes-timeout passed to
   `decompileFunction()`. This was the real 30 s wall on the Niagara function.
2. **Payload / response-buffer limit** — `DecompileOptions.setMaxPayloadMBytes(mb)`. This is the
   12.1.4 "Response buffer size exceeded" wall. **Gotcha:** the decompiler converts MB→bytes in
   32-bit arithmetic, so `setMaxPayloadMBytes(2048)` (= 2^31 bytes) **overflows int and makes every
   decompile fail instantly with an empty error**; capped at 1024 MB (2^30) which is safe.

**Result (executor `scripts/ghidra-query/share/Fix122.java`; evidence
`disasm/stage124-ghidra122-redecomp.json` + `disasm/stage125-ghidra122-final.json`):**

| Function | Cat | 12.1.4 failure | 12.2 result |
|---|---|---|---|
| FUN_140563900 | F | varnode-hash | ✅ OK — 135,094 chars |
| FUN_140565900 | F | varnode-hash | ✅ OK — 117,301 chars |
| FUN_14056853a | F | varnode-hash | ✅ OK — 112,815 chars |
| FUN_1439d73c0 | D | Illegal op in iblock | ✅ OK — 617 chars |
| FUN_1410a78a0 | C | Response buffer exceeded | ✅ OK — 118,446 chars (23 s) |

The recovered C is persisted to the full-decomp store as a **recovery shard** in the exact DecompAll
record format: **`disasm/full-decomp/decomp-recovery-12.2.jsonl`** (5 records, all `status=ok`,
verified). Together with the main shards this brings the exe to **232,870 / 232,886 saved-C =
99.998%**.

**Updated disposition of the 21:**
- **5 recovered to saved C** (categories C, D, F) — above.
- **5 monsters (categories A+B)** — re-attempted under 12.2 with raised timeout/payload
  (`disasm/stage126-monsters-12.2.{json,log}`, background). Pending at time of writing.
- **11 Denuvo fragments (category E)** — unchanged; still a static wall (protected non-code;
  recovery would require defeating the protector, which is out of scope / the Anti-Cheat boundary).

**Method note (reusable):** the same 12.2 + raised-timeout/payload recipe is the fix path for any
DLL-sweep failure with these error classes (varnode-hash, illegal-op, response-buffer) — see the
DLL failure-recovery todo. The bundled 12.1.4 remains the default engine; 12.2 is used only for
recovery of its known-bug failures.

---

## 8. The monster "~60 s wall" — root cause + recovery (2026-12-19, overnight run)

**§2's "definitive complexity wall" verdict is WRONG and is retracted here.** The 5 monsters were
never walled by decompiler capability — they were being cut off by a **60-second per-command timeout
that every prior retry kept passing**, no matter how large the outer `decompile_timeout_min` was.

### 8a. Root cause — the 2nd arg to `decompileFunction()` is a subprocess timeout

Ghidra's decompiler is **not in-process**. `ghidra.app.decompiler.DecompileProcess` spawns a
**separate native OS binary** — `Ghidra/Features/Decompiler/os/linux_x86_64/decompile` — and the Java
parent blocks reading its response (`DecompileProcess.sendCommandTimeout` → `readResponse` →
`readToBurst`, a `FileInputStream.readBytes`). The **2nd argument** of
`decompileFunction(fn, timeout, monitor)` is the **per-command timeout enforced on that subprocess**
(`DecompAll.java` names this arg `timeoutS` = seconds). The effective per-function budget is the
**smaller** of (this 2nd arg, the internal `setDefaultTimeout` watchdog).

Every earlier attempt — stage121 (CraftQuery, "30-min" param), stage126 (Fix122 pre-fix) — passed
**60** as this 2nd arg, so the decompile subprocess was killed at ~60 s ("process: timeout") even
though the *outer* param claimed minutes. Evidence:
- `stage126-monsters-12.2.json`: all 5 FAIL `process: timeout` at elapsed_ms **60259 / 60526 /
  60613 / 60535 / 60530** — a hard ~60 s ceiling, not a capability limit.
- jstack on the Java parent: main thread parked in `DecompileProcess.readToBurst` (waiting on the
  subprocess), while the **child `decompile` process ran 4+ min at 98.6–99 % CPU / ~12.6 GB RSS** —
  i.e. it was *past* the old 60 s kill and actively working. (The Java parent's own CPU "freezing"
  is expected — it blocks on the child; judge progress by the child, not the parent.)

### 8b. The fix — `fn_timeout_secs` in Fix122

`scripts/ghidra-query/share/Fix122.java` gained a `fn_timeout_secs` param and now calls
`decomp.decompileFunction(fn, fnTimeoutSecs, monitor)` (was `timeoutMin` = 60). Retry params
(`.fix122-monsters-retry-params.json`): `fn_timeout_secs=7200`, `process_timeout_secs=7200`,
`payload_mb=1024`, monsters ordered **smallest-first** so each success banks incrementally to the
recovery shard. Run: `stage127-monsters-12.2-retry.{log,json}`, shard
`disasm/full-decomp/decomp-recovery-12.2-monsters-retry.jsonl`.

### 8c. Result — the monsters are SLOW, not walled (stage127, 2nd arg=7200)

| # | Function | Size | Old result (2nd arg=60) | stage127 result (2nd arg=7200) |
|---|---|---|---|---|
| 1 | FUN_141cedc70 | 136 KB | FAIL ~60 s | ✅ OK — 469,055 chars, **802 s (13.4 min)** |
| 2 | FUN_141c65ac0 | 141 KB | FAIL ~60 s | ✅ OK — 503,860 chars, **1,314 s (21.9 min)** |
| 3 | FUN_141b90620 | 174 KB | FAIL ~60 s | ✅ OK *in log* — 287,378 chars, **457 s** — **but shard record LOST** (see below) |
| 4 | FUN_141b48f70 | 293 KB | FAIL ~60 s | ❌ FAIL — hit the **7200 s** `fn_timeout_secs` cap after ~120 min (`process: timeout`) |
| 5 | FUN_141ae8d20 | 394 KB | FAIL ~60 s | ⏸ killed before reaching it (job stopped to re-run 3+4+5 at a bigger cap) |

Decompilation time does **not** scale monotonically with size (monster 3, 174 KB, finished in 7.6 min
while monster 2, 141 KB, took 21.9 min) — it tracks each function's p-code structure, which confirms
these are data-volume-bound table builders, not algorithmically hard code.

**The b90620 loss + the durability fix.** stage127's log shows `-> OK` for all three of monsters 1–3,
but the recovery shard on disk held only **2** complete records (cedc70, c65ac0). b90620's record was
written but **truncated mid-line** (283,722 chars, no trailing newline, unparseable): Fix122 used a
`BufferedWriter` with no explicit flush, so the record sat in the 8 KB buffer and the job being
stopped before `close()` lost it. **Fix:** Fix122 now calls `recoveryWriter.flush()` after every
record, so a banked monster survives even if the job is killed mid-run. b90620 is therefore re-queued.

**Big-cap re-run (stage130).** Monsters 3 + 4 + 5 re-run together at `fn_timeout_secs=21600` /
`process_timeout_secs=21600` (6 h per function — monster 4 needed >2 h), ordered smallest-first
(b90620 → 48f70 → ae8d20) into a **fresh** shard
`disasm/full-decomp/decomp-recovery-12.2-monsters-45.jsonl` (a fresh file because `FileWriter`
truncates — see §8e). Log: `stage130-monsters-45-bigcap.log`.

| # | Function | stage130 result (2nd arg=21600) |
|---|---|---|
| 3 | FUN_141b90620 | ✅ **BANKED durably** — 287,378 chars, **398 s (6.6 min)**; flush fix confirmed (record parseable + newline-terminated; C spot-checked = genuine engine function/property name-registry C — the single `chkstk` hit is the standard stack-probe prologue, not content; §8d) |
| 4 | FUN_141b48f70 | ✅ **BANKED** — 481,566 chars, **5,384 s (89.7 min)** — beat the old 7200 s cap; C spot-checked = genuine Blueprint/UFunction name-registry C (§8d) |
| 5 | FUN_141ae8d20 | ⏳ decompiling — child RSS climbing toward ~44–48 GB (largest function, 394 KB); *result pending at time of writing* |

**Banked monsters = 4/5** (cedc70, c65ac0 in the stage127 retry shard; b90620, 48f70 in the stage130
shard). If monster 5 lands → exe **232,874/232,886 saved-C**. Monster 5's decompile child is the
single largest RAM consumer on the box (~44 GB) — the decompiler copes via swap (no OOM-kill fired);
if it OOMs, that is a *hardware* limit to report honestly (recovery path = solo re-run with everything
else stopped, §8e), never "optional". *(Status update 2026-12-19 ~13:45: monster 5's child is at
RSS ~42.5 GB + VmSwap ~23.8 GB — logical working set ~66 GB — held by **zram** (zstd-compressed
swap *inside the same 62 GB physical RAM*, ~3:1; not disk), no OOM-kill fired. A 10-min sampler
logs RSS/swap/CPU to `disasm/stage130-monster5-monitor.log`. User-approved policy: on timeout/OOM,
auto-launch the 12 h solo re-run immediately — §8e.)*

### 8d. Content verification — HeartCoded's "all the game code" claim is falsified (all 4 banked monsters)

Every banked monster's recovered C was inspected directly (string counts re-verified against the
shard records 2026-12-19). Each body is a **name/registry builder** — metadata/name-table
construction, **no gameplay logic**:

| Monster | Registry type | Verified evidence (occurrence counts in recovered C) |
|---|---|---|
| FUN_141cedc70 (M1) | Slate/UMG UI style registry | `"Button"` ×94, `"CheckBox"` ×35, `"Slate"`, `"Common/Button_Hovered"`, `"BoldCondensed"`; repeating `FUN_141a553b0(…, "TableView.Row", 1)`-style string lookups + vtable(+0x200) registration calls + float style params (e.g. `0x3dcccccd` = 0.1) |
| FUN_141c65ac0 (M2) | Input/key-name registry | `"Any Key"`, `"Android_Back"`, `"Android_Volume_Down"`, `"Acceleration"` — the UE key-name catalog |
| FUN_141b90620 (M3) | Engine function/property name registry | `"ActorComponent.ReceiveBeginPlay"` ×4, `"AnimNode_SpringBone"` ×8, `"BodyInstance*"` ×16 |
| FUN_141b48f70 (M4) | Blueprint/UFunction name registry | `"Actor.AddActorWorldOffset"` ×4, `"K2_AddActorLocalOffset"` ×12, `"AIController"` ×8; **`"AIModule"` ×376 — that is the module-name string, NOT AI logic** (plus substring noise like "m**ai**n") |
| FUN_141ae8d20 (M5) | ⏳ pending — expected 5th registry of the same family; verify when banked | — |

This matches slice25 §4b's prior manual-read characterization (engine/AI/anim-blueprint/UMG/input
**descriptor registries**). **Size = how many names are registered, not logic complexity** — and
decompile time tracks p-code structure, not binary size (M3 174 KB = 6.6 min vs M1 136 KB = 13.4
min). The community claim that "they put all the game code into those five functions" is **not
supported by the decompiled output**: gameplay lives in the ~232k smaller functions; the registries
are the engine's self-description index — the bridge between pak content names (nouns) and exe
behavior (verbs).

**Spot-check note:** each record contains exactly one `chkstk` occurrence — the standard `__chkstk`
stack-probe prologue Ghidra emits at the head of every large function, **not** registry content.

### 8e. Honest constraint — decompiler RAM vs. this machine

The decompile subprocess's RAM grows with function size: monster 4 (293 KB) uses **~41 GB RSS**. On
this 62 GB box (with ~12 GB baseline from the user's desktop + the concurrent libcef DLL sweep),
**monster 5 (394 KB) may exceed available RAM** — a *hardware* limit, not a decompiler wall. If
monster 5 OOMs/times out here, the recovery path is a **solo re-run with all other jobs stopped**
(max free RAM), writing to a **fresh** `recovery_out` (note: Fix122's `new FileWriter(recoveryOut)`
**truncates** — re-running into the same shard would wipe the banked records). Any residual is to be
reported honestly, never papered over as "optional" (standing recoverability standard).

**Approved recovery policy (2026-12-19 ~13:45):** if monster 5 times out (its own 6 h per-fn budget —
`fn_timeout_secs` is PER-FUNCTION, not a whole-run watchdog) or OOMs, **auto-launch the 12 h solo
re-run immediately, without re-asking** (user decision). Param file pre-staged:
`disasm/.fix122-ae8d20-solo-params.json` — `queries=["0x141ae8d20"]`, `fn_timeout_secs=43200`,
FRESH shard `full-decomp/decomp-recovery-12.2-ae8d20-solo.jsonl`, out `stage131-ae8d20-solo.json`.
Launch only AFTER the stage130 job has fully exited (RAM contention). Caveat: a bigger clock does NOT
change the RAM trajectory (growth is driven by p-code complexity, not the timer).

**Stage130 outcome + stage131 auto-launch (2026-12-19 14:15 / 14:16):** Monster 5 consumed exactly
its own 6 h per-fn budget — stage130 log: `-> FAIL 0x141ae8d20 (FUN_141ae8d20): Exception while
decompiling 141ae8d20: process: timeout` (i.e. the `DISPOSED_ON_TIMEOUT` kill — the exact behavior
verified in §8f; **no OOM-kill**: RSS peaked ~44 GB + swap ~28 GB, the machine held). Job exited
cleanly `ok=2 fail=1`; shard stays at 2 records; exe stays **232,874/232,886**. Per the approved
policy, auto-relaunched WITHOUT re-asking once stage130 fully exited and RAM was free (46 GiB):
**stage131** (bg task `bg_53a512b5`, wrapper pid 3460248, decompiler child pid 3460480, launched
~14:16) — `.fix122-ae8d20-solo-params.json`: 12 h per-fn budget (`fn_timeout_secs=43200`), FRESH
shard `full-decomp/decomp-recovery-12.2-ae8d20-solo.jsonl`, log `stage131-ae8d20-solo.log`
(Fix122 launch line confirmed in log: `queries=1 … fn_timeout_secs=43200`), monitor
`stage131-ae8d20-solo-monitor.log` (10-min sampler + session exit watcher re-armed). Honest risk:
ae8d20 consumed 6:00:00 and was killed — 12 h is a 2× bet; community data points (#5730) include
8+ h functions. If stage131 also times out: honest residual = ae8d20 unsaved; recovery = manual
disasm read (§10 path) or a longer run — user decision at that point. DLL failure-recovery stays
gated until monster work is fully done (RAM/IO).

**Stage131 outcome + stage135 auto-fire (2026-12-20 02:16 / 02:17):** ae8d20 consumed exactly its
12 h per-fn budget — stage131 log: `-> FAIL 0x141ae8d20 (FUN_141ae8d20): Exception while
decompiling 141ae8d20: process: timeout` (DISPOSED_ON_TIMEOUT again; **no OOM-kill** — peak true
demand RSS 44 GB + VmSwap 42.4 GB ≈ **86 GB logical**, cputime 11:40 at the last 10-min sample
02:07; the machine held, then freed everything on exit). Job exited cleanly `ok=0 fail=1`; shard
stays 0 records; exe stays **232,874/232,886**. Per the user-approved 24 h policy (approved 2026-12-19
~16:15 before stepping away), the armed auto-fire watcher (`scripts/auto-relaunch-stage135.sh`,
bg task `bg_98471a8b`, **sole firer**) detected the exit at 02:17:01, verified NOT banked, and
**fired stage135 at 02:17:06** — `.fix122-ae8d20-24h-params.json`: `fn_timeout_secs=86400` /
`process_timeout_secs=86400` (24 h), FRESH shard `full-decomp/decomp-recovery-12.2-ae8d20-24h.jsonl`,
log `stage135-ae8d20-24h.log`, out `stage135-ae8d20-24h.json` (PLANNED — never written: the run
decompiled ~9 h per `stage135-ae8d20-24h-monitor.log` — RSS ~44 GB + swap ~36 GB, cputime 08:53 at the
last sample 11:18 — then stopped with no completion record; shard stayed 0 B; workstream parked by user
decision, see RE-STEP-TRACKER.md); analyzeHeadless pid 3577490
(`JAVA_HOME=/usr/lib/jvm/java-27-openjdk` verified from `/proc/<pid>/environ`), decompiler child
pid 3577664, 10-min sampler bg task `bg_db8278d8` → `stage135-ae8d20-24h-monitor.log`. Budget
expires ~02:17 2026-12-21. A Rust `monster-watchdog` (`scripts/monster-watchdog/`, bg task
`bg_5bc550f6`, notes `disasm/monster-watchdog.log`) detected the stage135 announcement within 60 s
and waits for stage135's exit; on chain termination (banked OR exhausted) it auto-runs the DLL
failure-recovery pipeline (stage132/133/134) per `dll-recovery-runbook.md` — the runbook
precondition is a RAM/contention gate, not ae8d20 success, and the 32 DLL funcs are independent of
ae8d20. **Memory-growth caveat:** logical demand grew ~60 → 86 GB across stage131's 12 h; if growth
continues, stage135's 24 h could approach the 62 GB RAM + 62 GB zram envelope (zram ~2.8:1
compression helps). An OOM-kill would end the chain; the watchdog then proceeds to DLL recovery with
ae8d20 as an honest residual. Standing rule: do NOT kill or interfere with the run — observe only.

### 8f. Ghidra capability verification — official docs + GitHub (2026-12-19)

Prompted by the user's challenge ("you didnt read the ghidra github or their documents did you?").
Every official layer of Ghidra's capability surface was read and the §8e no-resume / no-low-memory
conclusions **confirmed and refined**. Evidence kept in-repo: `disasm/ghidra-12.2-decompiler-src/`
(shipped Java source, extracted) + `disasm/ghidra-12.2-javadoc-decompiler/` (official javadoc pages).

**Sources read (all official):**
1. **Distribution docs** (Ghidra 12.2 install): `docs/ChangeHistory.md` (every 12.x decompiler
   entry), `docs/WhatsNew.md` (12.2), `docs/GhidraAPI_javadoc.zip` → `DecompilerOptions` /
   `DecompInterface` / `DecompileProcess.DisposeState` pages extracted to `disasm/`.
2. **Distribution source**: `Ghidra/Features/Decompiler/lib/Decompiler-src.zip` →
   `disasm/ghidra-12.2-decompiler-src/` (231 entries, **Java only — no C++**):
   `DecompileOptions.java` (1,806 lines), `DecompileProcess.java`, `DecompilerConcurrentQ.java`.
3. **GitHub** (live, api.github.com, 2026-12-19): `NationalSecurityAgency/ghidra` — note
   `ghidra-sre.org` now 301-redirects to the repo itself. `Ghidra/Features/Decompiler/` =
   Module.manifest, README.md, build.gradle, **buildNatives.gradle**, data/, ghidra_scripts/, src/.
   Issues read: **#5730** (open, 7 comments, **zero NSA maintainer comments**), **#9753** (open),
   **#4039** (open), **#6192** (open), **#6231** (open).

**Confirmed claims (unchanged):**
- **No resume/checkpoint**: `DecompileProcess.java` spawns a fresh `runtime.exec(decompile)`
  subprocess per function; timeout → `DISPOSED_ON_TIMEOUT` (kill; in-RAM graph lost; C emitted only
  at completion); cancel → `DISPOSED_ON_CANCEL`. Shipped ChangeHistory contains **zero**
  resume/checkpoint entries for the decompiler across all versions. Upstream: #9753 "hangs
  indefinitely… tested up to 300 seconds four times — it never completes"; #4039 + #6192
  "Decompiler process died" (both open, no recovery mechanism); #5730 footnote — "a smart enough
  decompiler could avoid redoing large parts of the work" = acknowledged as **not existing**; the
  issue has been open since 2023-08-31 with no NSA commitment.
- **No low-memory mode**: `DecompileOptions.java` full surface (60 public setters/getters) contains
  exactly four resource abort guards — `SUGGESTED_DECOMPILE_TIMEOUT_SECS = 30`,
  `SUGGESTED_MAX_PAYLOAD_BYTES = 50`, `SUGGESTED_MAX_INSTRUCTIONS = 100000`,
  `SUGGESTED_MAX_JUMPTABLE_ENTRIES = 1024` (+ GP-6945/#9086 bad-data exception cap) — all
  "abort the function", **none memory-related**. Its `split*` options split copy *operations* in the
  output C (not work); "Cache Size (Functions)" = how many finished results the GUI window retains.
  Zero memory/heap/lowmem options; zero decompiler memory-limit ChangeHistory entries (every
  memory entry in the changelog belongs to another subsystem).

**Refinements / corrections (new this pass):**
- **The C++ decompiler core IS public on GitHub** — `Ghidra/Features/Decompiler/src/decompile/cpp/`
  = 241 entries (116 `.cc` + 115 `.hh` + Makefile/Doxyfile + 5 `.l`/`.y`), and `buildNatives.gradle`
  enumerates every `.cc` that makes up the `decompile` executable. The earlier "C++ core not shipped
  as source" statement holds only for the **binary distribution** (prebuilt `decompile` +
  Java-only `Decompiler-src.zip`). Correct phrasing: "not shipped in the distribution", never
  "does not exist". (WhatsNew 12.2: native components can be built "directly from the distribution".)
- **The original ~60 s wall is now fully explained**: the official default per-function analysis
  timeout is **30 s** (`SUGGESTED_DECOMPILE_TIMEOUT_SECS`; javadoc: "If the time a decompiler
  process is allowed to analyze a single function exceeds this value, decompilation is aborted").
  Fix122's `fn_timeout_secs` overrides it through the official `setDefaultTimeout` path, and
  `payload_mb=1024` overrides the 50 MB suggestion through the official `setMaxPayloadMBytes` path —
  the big-cap settings use Ghidra's own documented knobs, not hacks.
- **Only official huge-function mitigation = GP-6748 "Lock display"** (12.2, **GUI-only**: keeps the
  old output, F5 to refresh; #10432 fixes a rename/retype regression — per lzandman's 2026-12-08
  comment on #5730). It does not apply to headless monster decompiles.
- **ae8d20 is inside the known envelope, not a misconfiguration**: #5730 commenter EmosewaMC —
  "We have a function that takes 8+ hours to decompile and its only 20k lines of decompiled C";
  karsten-burger 2025-12-10 — "simply ridiculous that after years this flaw is still in the
  software"; k00shi 2026-09-09 gave up → IDA. Community-observed spread (minutes → 8+ h) brackets
  ae8d20's 6+ h.
- #6231 "Caching/Saving Decompilation & Access via API" (open, 2024-02) is the closest thing to a
  persistence request upstream — saving *finished* output for API access, not resuming an in-flight
  decompile; still open.

**Net effect on the plan:** none to strategy — the bigger budget (stage130/131) + freed RAM remain
the only real levers, and the 12 h solo re-run policy stands. The verification **strengthens the
hardware/complexity-envelope attribution**: this is a known, open, upstream-acknowledged decompiler
property, not a misconfiguration on our side.