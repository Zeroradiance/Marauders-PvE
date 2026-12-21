# 20 — RE Methodology (how this work was done, and how to redo it)

**Purpose:** the single narrative of *how* the Marauders reverse-engineering was carried out — the
principles that governed it, the three phases, the evidence chain every claim follows, and the verification
philosophy. This doc ties together the scattered method notes in `PAK_WORK_STATUS.md`,
`disasm/DISASM-EVIDENCE.md`, `00-INDEX.md` §4 and `10-DEV-HANDOFF.md` §E into one coherent account, so a
new dev (or a future re-run) can see the whole approach without reading every slice.

For *what was found*, read the slice specs (`exe-re-specs/sliceN-*.md`). For *how to continue*, read
`10-DEV-HANDOFF.md`. This doc is the *how it was done*.

---

## 1. Governing principles (standing, non-negotiable)

These shaped every decision. They are restated in `10-DEV-HANDOFF.md` §G and `README.md` "Ground rules";
they are collected here because they *are* the methodology.

1. **Read-only, never run.** The game install (`…/PHtest/`) stays pristine and playable. The game was never
   launched and no debugger was ever attached during RE. Denuvo Anti-Cheat + EAC are present, so every
   runtime step (notably join-bounce observation) is **parked pending explicit live user consent + anti-cheat
   ground rules.** Everything in this repo is static analysis.
2. **Evidence-first.** No claim without an artifact behind it. Every finding follows the chain in §4.
   Coverage/protection claims are verified against actual binary data before being restated — an inference
   is never propagated as fact.
3. **All new tooling is Rust.** The legacy Python helpers are kept for provenance/reproducibility only; every
   new script/driver is Rust. The only sanctioned exception is the Ghidra-internal Java executors
   (`CraftQuery.java` / `RunAIF.java` / `DecompCoverage.java`), which must run inside Ghidra's JVM.
4. **Deep RE uses the full Ghidra engine.** `analyzeHeadless` + the Java executors over the persisted 2.2 GB
   `.rep` DB. The built-in 50k-function fallback engine is never presented as a substitute.
5. **Evidence lives in the repo, never `/tmp`.** Every tool's `--out` points at a repo path from the start
   (`exe-re-specs/disasm/`). Regenerable/large dirs are git-ignored; the findings are not.
6. **Flags over silence.** Anything that can't be fully resolved is documented with its evidence and an
   escalation path — a *known unknown*, never a dropped gap. (Examples: F3 terrain-`.ubulk` ownership; the
   encoded class-descriptor walls in Pillars 2/3.)
7. **Document everything.** Everything reverse-engineered gets written up — nothing excluded as minor. This
   is why the slice specs + `docs/` layer exist and why each slice carries an honest depth note.
8. **Recoverability over assertion.** When scope is skipped or deferred, recoverability is proven per item —
   never asserted "we don't need it." Every skipped function/table has a named path back to it.

---

## 2. Phase 1 — Pak extraction & decode (100% complete)

**Goal:** every file in the unpacked Marauders pak identified, classified, and parsed to the depth its
format allows. **Result:** 60,657 files / 21 GiB unpacked; 0 unclassified, 0 parse errors, 0 skipped.
Full status + audits: `PAK_WORK_STATUS.md`. Output tree: `pak-extracted/` (see `30-PAK-OUTPUTS.md`).

The sequence that got there:

1. **AES key recovery** — pak encryption key recovered with `keysample-rs` (`~/marauders-pak.key`).
2. **Full unpack** — entire pak unpacked to a flat tree; verified live (60,657 files / 21 GiB).
3. **Surface census** — every file matched to a format by **magic/structure, not extension** (26 extensions;
   REVIEW bucket = 0). This is what caught the mislabels: `.ufont` = raw TrueType/OpenType sfnt, `.res` =
   ICU bundles, raid `.ubulk` = terrain data with no standard owner.
4. **Parse surfaces** — `ue4parse` drove the per-format passes: `--scan` (27,100 packages, 0 errors),
   `--payloads`, `--cdos`, `--datatable`, `--functions`, level/actor extraction, `--locres`, `--ini`,
   `--uplugin`, `--asset-registry`.
5. **Kismet bytecode disassembly** — 10,174 / 10,174 Blueprint functions decoded **byte-exact, 0 desync**
   (the last holdout was a UTF-16 language-switch terminator, fixed in `ue4parse` commit `6d405a5`).
6. **Deep-coverage pass** — the four "couldn't extract but still useful" items worked to their honest limits:
   SoundWave audio 9,842/9,842 (Vorbis, 161 MiB); UDS/UDE field lists 41/41 + 63/63 decoded (226 fields);
   terrain `.ubulk` characterized as a custom format (~10 heightmap interpretations vision-checked, all
   negative — the 7th F3 negative path); RigVM bytecode + name tables extracted.
7. **Completeness audits** — challenged with *"have we found every function, name, etc."*, audited against
   live data (not reassurance): functions dual-path verified (10,174); a whole-tree name census built
   (177,051 unique names, 0 package errors); an engine-payload coverage gap found **and closed**
   (398 pkgs → `payloads_engine_out/`); 3 CtrlRig packages flagged (0 functions affected).

**The two honest open flags** (documented, not dropped — `PAK_WORK_STATUS.md` §5):
- **F3** — raid-map `.ubulk` ownership: all standard closure paths exhausted (5 evidence paths, negative
  result, two surviving explanations); escalation = exe disassembly of landscape loading.
- **Denuvo exe-code limits** — inherent to the exe phase, not pak work.

---

## 3. Phase 2 — Exe static verification (complete)

**Goal:** prove the exe's static surface is fully covered before deep-diving behaviour. **Result:**
232,865 / 232,886 functions decompile to C = **99.99%**; AIF orphan-instruction probe clean.
Narrative: `exe-re-specs/disasm/DISASM-EVIDENCE.md` (§9 AIF probe, §10 decompiler coverage).

1. **The name→VA bridge** — `scripts/native_names` locates any symbol/string (ASCII + UTF-16LE) in the PE
   and returns its virtual address (image base `0x140000000`). This is the entry point for every exe
   finding; per-pillar outputs are `disasm/native_names-*.json`.
2. **The analysed DB** — the 246 MB shipping exe
   (`RaidGame-Win64-Shipping.exe`, sha256 `eae97d2fc03d…`) was loaded into Ghidra 12.1.4 and analysed; the
   2.2 GB `.rep` DB is persisted out-of-band (`scripts/ghidra-cache-persist`) and paired to the exe by
   sha256. It is git-ignored (too large) and ships separately — see `10-DEV-HANDOFF.md` §A–§C.
3. **Decompiler coverage** — `DecompCoverage.java` swept all 232,886 functions (2h21m, 36 ms avg): 99.99%
   decompile. All 21 failures attributed (11 `.xcode` noise pseudo-functions, 5 monster functions 136–394 KB
   with disasm available, 3 obfuscated fragments, 1 buffer-overflow, 1 illegal-op). **0 failures in
   `.xtext`; 0 at any investigated target.**
4. **AIF orphan-instruction probe** — `RunAIF.java` swept for code Ghidra missed: clean, no hidden code.
5. **Targeted probes** — `denuvo-check.json` (only Denuvo **Anti-Cheat** is evidenced — not a separate
   anti-tamper), `sentry-check.json`, `sigis-*.json`, `apigw-caller.json`, etc.

---

## 4. The evidence chain (every claim follows this)

```
name → VA → xref → decompile → write-up → tracker/index
```

1. **Find the name → VA.** `scripts/native_names <exe> --targets "…" --out disasm/native_names-<topic>.json`.
2. **Query the DB at that VA.** `scripts/ghidra-query --db ghidra-db --query <addr|name|ptr:addr:count>
   --out disasm/stageN-<topic>.json` resolves decompile / disasm / xrefs / callers / callees / referenced
   strings / ptr-table dumps. Multiple targets = repeat `--query`.
3. **Save the evidence** as `exe-re-specs/disasm/stageN-<topic>.json` — numbered, in-repo, permanent.
4. **Write it up** as `exe-re-specs/sliceN-<topic>.md`, citing the evidence, stating the finding **and an
   honest depth note** (what's proven, what's inferred, what's recoverable-but-not-done).
5. **Update** `RE-STEP-TRACKER.md` + `docs/00-INDEX.md` so the live map stays true.

The chain is reproducible: any finding can be re-derived by re-running the cited tool with the cited
arguments against the persisted DB. That is the recoverability guarantee in §1.8 made concrete.

---

## 5. Phase 3 — Pillar deep dives (all four landed)

With the static surface proven covered, the work went depth-first through the four gameplay pillars — the
core loop's native layer, then the decision layer above it. Each pillar is a slice spec built on the §4
chain:

| Pillar | Slice | What it proved |
|---|---|---|
| 1 — Match lifecycle | `slice20-raidgame-native-lifecycle.md` | Join-gate `ServerAcceptPlayer_Validate` exec thunk; 53-op GameLift/AwsWs registry; class descriptors embed bot-pawn + `ISASpaceGameMode`. |
| 2 — Replication / movement | `slice21-replication-protocol-detail.md` | Stock UE movement RPCs **absent — replaced** by a custom `ServerMove*` family + correction handshake + native movement anti-cheat + RepLayout vocabulary. |
| 3 — Combat | `slice22-combat-detail.md` | 3-layer `ServerFireProjectile` fire architecture; 9 combat registries; bespoke hit-validation/lag-comp pipeline; ballistics with linear drag; turret/frigate flows. |
| 4 — AI | `slice23-ai-detail.md` | Priority-ordered goal-regression GOAP planner over a bitset world state (not A*/HTN); perception chain; AI fire reuses the Pillar 3 stack; lunge/shuffle/patrol movement; squad AI. |

The recurring structural discoveries that the pillars share (and that make the whole coherent):
- **Exec thunks → real functions.** Every native entry point is a thin thunk delegating to a real impl in a
  different address region. Names resolve at the thunk; logic lives behind it.
- **Validate = process + 8.** The RPC validate/process vtable-slot convention holds across pillars.
- **Owner-array validation.** Every combat/perception action validates the target through the same
  controlled-pawn owner-array gate.
- **A shared async-task scheduler** (`FUN_14348*`) drives AI fire *and* movement *and* action lifecycle.
- **Encoded class-descriptor walls** (Pillars 2/3) are an obfuscation boundary — documented honestly, with
  the recoverability path named (registrar-decode reversal or runtime, consent-gated).

---

## 6. Verification philosophy (why the claims are trustworthy)

- **Prove against binary data, then restate.** Coverage (99.99%), AIF-clean, pak 100%, Denuvo-scope — each
  is backed by a machine-readable artifact (`decomp-coverage-full.json`, `aif-scan-report.json`,
  `PAK_WORK_STATUS.md` §3 live checks), not by reasoning.
- **Honest negatives are findings.** "Stock UE movement RPCs are absent" and "the `ARaidWeapon` descriptor
  is an encoded wall" are stated as negative results with evidence — they are as load-bearing as the
  positives.
- **Twin functions are diffed, not assumed.** Where two functions look identical (world-state serializers,
  LosTrace impls, lunge/shuffle), they were diffed byte-for-byte and the exact offset/name difference is
  recorded.
- **Stale claims are corrected on discovery.** When a memory/note/doc disagreed with live data, the live
  data won and the stale record was fixed (e.g. the `NavigateToFirstConcreteItem` = UMG-widget correction in
  slice23 §10; the "~380 MiB" size claim corrected to 1.89 GiB in the handoff).

---

## 7. What is deferred, and why (recoverability per item)

- **Runtime / join-bounce observation** — parked pending live consent + AC ground rules (§1.1). Recoverable
  on demand; the static side (slice4) is already done.
- **Ghidra DB packaging + hosting (Proton Drive)** — deferred by the user until *all* RE work is finished,
  then the final DB is packaged once (tarball + sha256). Recoverable: the DB rebuilds from the exe
  (`10-DEV-HANDOFF.md` §B Option 2).
- **Repo push / embedded-repo handling / >100 MiB files** — deferred to the same end-point; the options
  (Git-LFS / prune / host-elsewhere; submodule / vendor / exclude) are laid out in `00-INDEX.md` §7.
- **Optional remaining depth** — EQS query internals, individual GOAP action bodies, lunge/shuffle/patrol
  sub-impls, the encoded-descriptor walls. Each is one `ghidra-query` invocation away (§4); none blocks the
  pillars.

---

## 8. Reproducing this from scratch

**The full procedure is `50-REPRODUCING.md`** — Path A (resume from the shipped DB, recommended) and
Path B (full from-scratch rebuild, with the per-phase verification gates the original runs hit).
Summary: read `10-DEV-HANDOFF.md` (resume the DB without re-analysing), then follow §4's chain. For a
full re-run: Phase 1 needs `ue4parse` + the pak AES key; Phase 2 needs Ghidra 12.1.4 + the bundled JDK
+ the shipping exe; Phase 3 is pure `native_names` + `ghidra-query` over the persisted DB. All tooling
is in `scripts/` (see `40-TOOLING.md`); all outputs land in-repo.