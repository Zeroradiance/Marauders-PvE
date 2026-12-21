# Marauders pak work — status report

**Date:** 2026-12-17 · **Scope:** the entire unpacked Marauders pak (Steam 1789480, UE 4.26) —
every file surface, every parse pass, every documented flag.
**Directive honored:** *"entire pak / flag don't skip"* — nothing value-filtered, nothing silently
dropped, every claim below re-verified against live data on 2026-12-17.

## Bottom line

**Pak work is 100% complete.** Every file in the 60,657-file / 21 GiB unpacked tree is extracted,
identified, classified, and parsed to the depth its format allows — **0 unclassified files,
0 parse errors, 0 skipped.** Two items carry honest open flags (documented, not dropped):
**F3** (raid-map `.ubulk` ownership — all standard closure paths exhausted, §5.2 of
`ubulk-accounting.md`) and the inherent limits of Denuvo-protected exe code (that's the *exe*
phase, not pak work). Next phase per the agreed sequencing: **exe work**.

**Completeness audit (same day, §4):** challenged with *"are you sure you have found every
function, name etc"* — audited against live data, not reassurance. Functions: dual-path verified
complete (10,174). Names: no global census existed → built `--names-census`, whole tree now
inventoried (**177,051 unique names, 0 package errors**). Engine payload coverage gap found and
closed (398 pkgs → `payloads_engine_out/`). 3 CtrlRig packages flagged (0 functions affected).

**Deep-coverage pass (§4.8, 2026-12-18):** the four "couldn't extract but still useful" items were
worked to their honest limits — **SoundWave audio 9,842/9,842 extracted** (161 MiB, Vorbis, after
fixing a pickling bottleneck that had a ~13 h ETA); **UDS/UDE field lists 41/41 + 63/63 decoded**
(226 fields, 360 values); **terrain `.ubulk`** characterized as a custom format (~10 heightmap
interpretations vision-checked, all negative — 7th F3 negative path); **RigVM** bytecode blobs +
name tables extracted (bones/node-names/RigUnit types recovered).

## 1. Item status

| # | Item | Status | Evidence / artifact |
|---|---|---|---|
| 1 | Pak AES key recovery | ✅ done | `~/marauders-pak.key` (keysample-rs) |
| 2 | Full pak unpack | ✅ done | `pak-test/unpacked/` — **60,657 files, 21 GiB** (verified live) |
| 3 | Surface census (every file, any extension) | ✅ done | `ue4parse/docs/surface-census.md` — 26 extensions, **REVIEW bucket = 0**; manifest `surface_out/census.jsonl` |
| 4 | `.ubulk` accounting (2,314 files / 4.58 GiB) | ✅ done, **F3 open-flagged** | `ue4parse/docs/ubulk-accounting.md` — 2,312 texture_bulk + 2 level_bulk; manifest `bulk_out/ubulk_types.jsonl` (2,314 lines, verified) |
| 5 | F3 targeted `FBulkData` parse (terrain-bulk owners) | ✅ investigated exhaustively — **no standard owner exists; flagged** | `ubulk-accounting.md` §5.1 (byte-scan audit) + §5.2 (targeted parse: 5 evidence paths, negative result, two surviving explanations) — commit `c8ab86b` |
| 6 | Package parse surfaces (`--scan`, `--payloads`, `--cdos`, `--datatable`, `--functions`, levels, actors) | ✅ done (prior passes) | `cdos_out/`, `datatables/`, `functions_out/`, `level_reports/`, `level_actors/`, `payloads_out/`, `asset_registry_out*/`, `config_out/` |
| 7 | Kismet bytecode disassembly | ✅ **10,174 / 10,174 byte-exact, 0 desync** | `kismet_disasm.txt` (10,174 `===` sections, 0 DESYNC lines — verified live); UTF-16 terminator fix commit `6d405a5`; `BACKLOG.md` §2 RESOLVED |
| 8 | `.res` files (3,438) | ✅ identified + verified | ICU 64 LE resource bundles — magic `0x27DA0020` + `ResB` on **3,438/3,438**; `ue4parse/docs/misc-surfaces.md` §2; manifest `misc_surface_out/icu_manifest.jsonl` (3,463 incl. 25 siblings) |
| 9 | `.ufont` (127) + `.ttf` (17) | ✅ identified + verified | Raw TrueType/OpenType sfnt binaries (not UE packages) — **144/144** load in fontTools; `misc-surfaces.md` §3; manifest `misc_surface_out/font_manifest.jsonl` (144) |
| 10 | `.png` / `.PNG` (290) | ✅ identified + verified | **290/290** decode in PIL (incl. 9 uppercase `.PNG` case variants); `misc-surfaces.md` §4; manifest `misc_surface_out/png_manifest.jsonl` (290) |
| 11 | Config / localization surfaces (`.ini`, `.locres`, `.uplugin`, `.tps`, asset registry) | ✅ done (prior passes) | `ini_out*/`, `locres_out*/`, `uplugin_out*/`, `--locres` / `--ini` / `--uplugin` / `--asset-registry` modes |

## 2. What "100%" means here

- **Extraction:** the whole pak is unpacked (21 GiB, 60,657 files); every non-package surface
  (ICU, fonts, PNGs) verified as plain standard data — nothing encrypted, nothing left behind.
- **Identification:** every file matched to a format by magic/structure, not extension
  (`.ufont` = raw sfnt despite the UE-style name; `.res` = ICU bundles; raid `.ubulk` = terrain
  data with no standard owner).
- **Parsing:** UE packages parse cleanly (`--scan` 27,100 packages, 0 errors; kismet 10,174/10,174
  byte-exact); bulk data accounted by owner + class; Kismet now decodes **every** function in the
  game, including the UTF-16 language switch that was the last holdout.
- **Flags over silence:** the two open questions (F3 `.ubulk` ownership; whether the game reads
  those `.ubulk` files at runtime) are documented with all evidence and a concrete escalation path
  (exe disassembly of landscape loading) — they are *known unknowns*, not gaps.

## 3. Verification evidence (2026-12-17, live)

| Check | Result |
|---|---|
| Unpacked tree | 60,657 files / 21 GiB ✓ |
| `kismet_disasm.txt` | 10,174 function sections, **0 DESYNC** ✓ |
| `misc_surface_out/` manifests | 3,463 + 144 + 290 = 3,897 lines ✓ |
| `bulk_out/ubulk_types.jsonl` | 2,314 lines ✓ |
| `ue4parse` git | clean, pushed — `eeeb92c` on `origin/master` (private: Zeroradiance/ue4parse, moved from selouslabs 2026-12-22) ✓ |
| DroidSansFallback `.ufont`/`.ttf` byte-identity | md5 `8e6cfe94…` both ✓ |
| `names_out/names_census.jsonl` (audit) | 177,051 lines = unique names; 27,100 pkgs, 0 errors ✓ |
| `payloads_engine_out/` (audit) | 398 pkgs / 602 exports / 0 file errors ✓ |
| Function names ⊆ name census (audit) | 10,174/10,174 present, 0 missing ✓ |

## 4. Completeness audit — "have we found every function, name etc?"

Challenged on the 100% claim; audited against live data. Findings ranked by impact, gaps closed
the same day.

### 4.1 Functions — definitively complete (no gap)

- **10,174 functions** = 10,169 RaidGame + 5 Engine.
- **Dual-path agreement** (two independent extraction passes, same count):
  `kismet_disasm.txt` = 10,174 `===` sections / 0 DESYNC; `payloads_out/payloads.jsonl`
  Function-class count = 10,169 = `functions_out/functions.jsonl` RaidGame records exactly.
- `functions.jsonl`: all `exact=true`, min `payload_len` 47, 0 zero-length payloads, 82 level
  (.umap) records included — levels were never skipped.
- **Census cross-check:** all 10,174 function names present in the name census (§4.2), 0 missing.

### 4.2 Names — census gap found and closed

No global name census existed (the real gap the challenge uncovered). Built **`--names-census`**
mode in ue4parse: walks every `.uasset`/`.umap`, parses each name table, aggregates distinct
names with occurrence + package-spread counts.

- **Result:** 27,100 packages / **0 parse errors** / 1,703,501 name entries /
  **177,051 unique names** → `names_out/names_census.jsonl` (sorted by occurrences desc).
- **Sanity:** `/Script/CoreUObject`, `Class`, `None`, `Package` each appear in exactly 27,100
  packages — every package name table must contain them, so the floor is provably right.
- 0 errors means every package's name table parsed to its declared count: **name-table coverage
  is 100% of the tree**. Function surface is fully subsumed (§4.1 cross-check).

### 4.3 Payload coverage — Engine gap found and closed

`payloads_out/` was RaidGame-only (26,702 pkgs / 871,173 exports). Engine's 398 packages were
not decoded. Fixed: `--payloads-tree` on the Engine subtree → **`payloads_engine_out/`**
(398 pkgs / 602 exports / 50.5 MB / 0 errors; complete=4, partial_trailing=598 — the same shape
as RaidGame's 99.8% partial, expected for cooked packages). **Whole-tree payload coverage:
27,100 / 27,100 packages.**

### 4.4 3 CtrlRig packages — flagged, bounded (0 functions affected)

`RaidGame/Content/Characters/MainPlayer/RaiderChar01_CtrlRig{,_HitReacts,_Recoil_CtrlRig}.uasset`
hit *"FName index out of range"* in the payloads-tree **property-decode** path only. Their
structure parses and `--payloads` works; each has 4 exports (ControlRigBlueprintGeneratedClass,
one unresolved export, AnimationDataSourceRegistry, RigVM) and **0 Function exports** — so the
function and name censuses are unaffected. Flagged here for honesty; low investigation value.

### 4.5 RE-artifact coverage matrix (second audit pass — "everything for RE?")

Second challenge: *have we gone through everything in the pak, gathered for RE?* Swept all 26
extensions (60,657 files, census REVIEW=0) and reconciled **every RE-relevant class against its
source count** — live, 2026-12-17:

| RE artifact | Source | Gathered | Match |
|---|---|---|---|
| Functions (bytecode) | 10,174 UFunction exports | `functions.jsonl` + `kismet_disasm.txt` | ✓ triple-verified (§4.1) |
| Names | 27,100 name tables | `names_census.jsonl` | ✓ 0 errors (§4.2) |
| Package structure | 27,100 pkgs | scan/payloads | ✓ |
| Export payloads | 27,100 .uexp | `payloads_out/` + `payloads_engine_out/` | ✓ 27,100/27,100 |
| CDOs (default stats) | 1,686 `Default__*` (1,682 RG + 4 Engine) | `cdos_out/` 1,686 JSON | ✓ **exact** |
| DataTables | 165 (`by_kind.datatable`) | `datatables/` 165 JSON | ✓ exact |
| Levels | 37 .umap | 37 reports + 37 actor dumps | ✓ exact (3 extra .txt = summaries) |
| Localization text | 65 .locres | `locres_out/` 65 + manifest | ✓ exact |
| Config INI | 39 .ini (+uproject) | `ini_out/` 39 + uproject + manifest | ✓ exact |
| Plugin descriptors | 106 .uplugin | `uplugin_out/registry.json` 106, 0 errors | ✓ exact |
| Asset registry | registry package | `asset_registry_out/` deps/maps/names/nonmap | ✓ aggregated |
| Bulk data | 2,314 .ubulk | `bulk_out/ubulk_types.jsonl` | ✓ exact |
| Script string literals | all StringConst/UnicodeStringConst | resolved inside disasm listing | ✓ |

**Identified, dismissed as RE-irrelevant** (engine infra / client-only, no gameplay logic): ICU
3,463 · fonts 144 · PNG 290 · cursors 15 · PSD 5 · Slate XML 3 · shader cache 2 · Oodle dicts 2 ·
locmeta 6 · license txt 1. The lone `.upluginmanifest` is plain JSON (readable as-is).
**Audio/video do ship, as packages**: 9,842 `SoundWave` (171.8 MB waveform data inline in the
`.uexp` trailing regions — no audio `.ubulk` exists) + 10,372 `SoundNodeWavePlayer`; `Movies/`
holds 3 intro-media packages. All are inside the 27,100-package coverage — nothing there to miss.

**Inherent format limits (not extraction gaps):** no `.usmap` cooked (native struct schemas
stripped) — harmless at instance level, tagged properties are self-describing; **but type
definitions DO ship**: 41 `UserDefinedStruct` + 63 `UserDefinedEnum` exports exist (their tagged
prefix decodes — Guid/DisplayNameMap — full field lists sit in a custom trailing serialization,
a bounded follow-up RE task; CDO field names already carry readable prefixes, e.g.
`TurnDelay_MaxAngle_3_<GUID>`). The 3 CtrlRig packages' property-decode "errors" are diagnosed
(§4.7c): raw RigVM animation-bytecode exports, reclassified `raw_blob` (v2 manifest).

### 4.6 Stale-artifact reconciliation (so numbers don't confuse later)

- `payload_scan_tree.txt` (25,215 pkgs) = earlier run scoped to `RaidGame/Content` only
  (25,178 .uasset + 37 .umap). Superseded by the payloads manifests (26,702 = authoritative).
- `functions_out/run.log` (10,152 / 27,063) = earlier scratch run, `.uasset`-only scope. The
  rescued `functions.jsonl` (10,174) is the complete version including levels.
- `payloads_out/` (v1) labels the 3 RigVM exports `error=3`; **`payloads_out_v2/` supersedes it**
  — byte-identical coverage (26,702 pkgs / 871,173 exports) with those 3 reclassified
  `raw_blob=3, error=0` (see §4.7c).

### 4.7 Gap-coverage pass (third audit — "cover the things you can't promise")

Worked the three honest limits from §4.5/§4.6 the same day. All live-verified 2026-12-17.

**a. Asset-registry ↔ pak diff (is any content referenced-but-missing?)**
`RaidGame/AssetRegistry.bin` (v7, header `package_count` 27,102; section-2 = 82,120 name entries,
fully consumed, 0 bad). Its 27,771 `/Game/` candidate paths reconcile as: 25,198 exact files +
2,079 directories + **17 case mismatches** (registry `Anims` vs disk `anims`, one ship's anim
folder — files present; UE is case-insensitive at runtime) + 36 found elsewhere (moved/renamed) +
**458 truly absent**. The 458 decompose as: Sounds 232 (shipped as numbered variants
`_01/_02/_03`), Raid_Source 192 (source art — never cooked/shipped), BlockingStarterPack 14
(shipped as variants, e.g. `SM_LateralDoorFrame_150`), ~20 more variants (`T_SmokeBall_01_8` →
shipped `T_SmokeBall_01_8_8`). Reference checks: **0 of the 458 appear in the registry dep graph**;
452 have their leaf name in some shipped name table (soft refs the shipping game tolerates); 6 are
dead entries with no reference anywhere. **Verdict: registry-vs-ship delta inherent to the
shipped game — not an extraction gap** (the pak is 100% extracted; these assets were never in it).

**b. The 2 `level_bulk` `.ubulk` = the F3 files — characterized further, not navmesh**
- Not navmesh: neither level has any navmesh/recast export (§5 of `ubulk-accounting.md`).
- **New evidence 1:** zero filename/bulk references — the strings `ubulk` or the level's own
  filename appear nowhere in either `.uexp`/`.umap` (6th independent negative for F3).
- **New evidence 2:** the `NXS\x01` mechanism characterized — custom chunked serialization inside
  the `.uexp`: `NXS\x01` + 4CC chunk tags (`CVXM`/`CLHL`/`CVHL`/`MESH`) carrying inline f32
  collision/mesh data (2,322 NXS chunks in MoonBase_01, 398 in Rebel_Base_01). The i64 hits on
  the `.ubulk` sizes (0x410000/0x50000) are stride noise, not references.
- F3 status: pak-side evidence now exhausted (6 paths); surviving explanations: cook leftover or
  convention-based runtime load. Only escalation left: exe landscape-loading disassembly.

**c. The 3 CtrlRig "errors" — diagnosed, reclassified, fixed**
The decode error is confined to the `VM` (RigVM) export: raw compiled animation-graph bytecode,
not a tagged-property bag (its first bytes would decode as `number=46080` if read as a tag —
impossible). Exactly 3 RigVM exports exist tree-wide = the 3 CtrlRig packages. Their gameplay
data already decodes complete: the CDO export consumes 82,849/82,849 bytes (weapon-control
settings — `TurnDelay_*`/`ADS_*`/`Recoil_*`/`Blocking_*` tuning values). Fix shipped:
payloads-tree now labels known-raw classes `raw_blob` instead of `error`; **v2 manifest verified
identical to v1 except `error=3` → `raw_blob=3`**.

**d. Struct/enum type definitions — better than promised**
Type definitions DO ship: **41 `UserDefinedStruct` + 63 `UserDefinedEnum`** exports (the earlier
"no enum definitions exist in cooked UE4.26" claim was wrong — corrected). Their tagged prefix
decodes (Guid / DisplayNameMap); the full field lists sit in a custom trailing serialization —
a bounded follow-up RE task, not needed for current data (CDO GUID-named fields already carry
readable name prefixes). Native struct schemas remain absent (no `.usmap`) but instance-level
tagged properties are self-describing, so all instance data decodes without them.

### 4.8 Deep-coverage pass (2026-12-18) — the four "can't extract but still useful" items closed

Worked the bounded follow-ups flagged in §4.5/§4.7 the same day, per the directive
*"cover the things we couldn't extract because they would still be useful."* All live-verified.

**a. SoundWave audio — 9,842 / 9,842 extracted (was: data located, not extracted)**
The inline waveform payloads (§4.5: 171.8 MB in `.uexp` trailing regions) are now fully
extracted to playable Ogg files: **`sounds_out/` — 9,842 `.ogg`, 161.0 MiB, 0 failures**
(`summary.json` + `manifest.jsonl`, both 9,842 rows; ffprobe-verified valid audio across a
300-file sample). **Codec is Vorbis, not Opus** (earlier "Opus-in-Ogg" label corrected).
Tooling: `scripts/extract_soundwaves.py`. A pathological bottleneck was found and fixed this
pass — the extractor re-pickled the entire ~2 GB payload-index map on every one of the 9,842
worker submissions, pinning the parent at 100% CPU (~12 files/min, ~13 h ETA); `start` offsets
are now precomputed in the parent and only the small record is sent, completing the full run in
**under 2 minutes**.

**b. UserDefinedStruct / UserDefinedEnum field lists — 41 / 41 + 63 / 63 decoded (was: bounded follow-up)**
The custom trailing serializations flagged in §4.5/§4.7d are fully decoded:
**`userdefined_out/` — `structs.jsonl` (41 pkgs, 226 fields) + `enums.jsonl` (63 pkgs, 360
values), 0 failures** (`summary.json`). Tooling: `scripts/decode_userdefined.py`. Cracked the
two non-field record types that had caused the last 8 trailer-check failures (UnderlyingType
enum-metadata records + ArrayProperty element descriptors) and the variable-stride trailer-entry
grammar. Spot-checks match known values (int 15, float 10.0/25.0/70.0, import refs -11/-4/-5).

**c. Terrain `.ubulk` (F3 files) — characterized as a custom format; pak-side decode negative**
`MoonBase_01.ubulk` (4,259,840 B = 65,536 + 1024×1024×4) + `Rebel_Base_01.ubulk` (327,680 B =
65,536 + 512×512) were rendered under ~10 interpretations (BGRA8 at 3 strides × 4 channels, i16
at 4 strides, UE4 16-bit G/B + R/B packing, 64 KB-header + 1024² block, R8 at 4 widths) and
checked with the local vision model. **None yields recognisable terrain.** `--bulkdata-scan`
re-confirms no genuine `FBulkData` owner (81 exact-size hits all false positives on
MaterialInstanceConstant/FoliageISM exports). The related `NXS\x01` collision chunks in the
`.uexp` were further characterized (CVXM/CLHL/CVHL/MESH + `ICE\x01` sub-markers, f32 height
values). **Verdict: custom game format, no pak-side decode path** — consistent with and extending
the 6 negative paths in §4.7b / `ubulk-accounting.md` §5. Evidence + reusable tooling:
`terrain_out/FINDINGS.md`, `terrain_out/renders/`, `scripts/characterize_terrain_ubulk.py`.

**d. RigVM / ControlRig bytecode — blobs + name tables extracted (was: raw_blob, optional follow-up)**
The 3 CtrlRig `VM` exports (§4.4/§4.7c) were extracted to **`rigvm_out/` — 3 `_VM.bin` blobs +
per-graph `_strings.json` name tables + `summary.json`**. The name tables are the RE payoff:
graph node names with GUIDs (`TurnDelay_*`, `Recoil_ShootShake*`, `Recoil_Kickback_114`),
targeted bones (`hand_r/l`, `lowerarm_r/l`, `foot_r`, `upperarm_r`, `ctrl_WeaponLoc`), RigUnit
types (`RigUnit_TwoBoneIKSimple_DebugSettings`), and actual hit-reaction bone transforms — so the
recoil/hit-reaction *behaviour* is recoverable without a full disassembler. A full instruction-level
disassembler (needs the UE 4.26 `ERigVMInstruction` opcode table) remains the bounded follow-up.
Details: `rigvm_out/FINDINGS.md`.

## 5. Open flags (documented, not skipped)

1. **F3 — raid-map `.ubulk` ownership.** `MoonBase_01.ubulk` (4.26 MB) + `Rebel_Base_01.ubulk`
   (0.33 MB) carry real terrain-themed data but **no standard `FBulkData` header in their packages
   references them** (exhaustive: §5.2a–e of `ubulk-accounting.md`, plus §4.7b here: zero filename
   references anywhere in the packages; `NXS\x01` custom serialization characterized — inline f32
   collision chunks, no bulk pointers). Pak-side evidence is exhausted (6 independent negative
   paths). **§4.8c (2026-12-18) adds a 7th negative path:** ~10 heightmap interpretations
   (BGRA/i16/f16/R8/16-bit-packed, multiple strides + a 64 KB-header layout) rendered and
   vision-model-checked — none is a standard heightmap; the files are a **custom game format**.
   Surviving explanations: cook leftover, or convention-based runtime load. The server-relevant
   HFHF collision is inline in the `.uexp` regardless. Only escalation left: disassemble
   landscape loading (exe work). Evidence: `terrain_out/FINDINGS.md`.
2. **19 empty `.ubulk` placeholders** (all-zero first 16 bytes) — classified in
   `ubulk-accounting.md` §6; empty texture stubs, nothing to extract.
3. **3 CtrlRig RigVM exports** — diagnosed (§4.7c): raw animation-graph bytecode, a format
   the property decoder cannot read by design; reclassified `raw_blob` (v2 manifest, error=0).
   Their gameplay CDO data decodes complete. **§4.8d (2026-12-18):** the 3 bytecode blobs +
   name tables are now extracted (`rigvm_out/`) — node names, targeted bones, RigUnit types and
   hit-reaction transforms are recovered, so the animation *behaviour* is readable without a
   disassembler. A full instruction-level decoder (UE 4.26 `ERigVMInstruction` opcode table)
   remains an optional, bounded follow-up (client-side animation logic; low server value).
   0 Function exports; censuses unaffected.

## 6. Next phase

Per the agreed sequencing (*"pak work first and the exe work"*): **exe work** — the Denuvo-protected
game binary (network/GraphQL/GameLift/AwsWs client logic, `MYTurret`/replication entry points).
Constraints and prior findings live in `Marauders_Network_RE_Assessment.md` and the Marauders-PvE
project notes. Pak-side RE inputs for that phase are all above: function listings (`functions_out/`,
`kismet_disasm.txt`), CDOs (`cdos_out/`), DataTables (`datatables/`), level actors (`level_actors/`).