# 30 — Pak Outputs (what's in `pak-extracted/`, and how to read it)

**Purpose:** the dedicated write-up of every pak-side extraction output — what each category under
`pak-extracted/` is, how it was produced, what the key files contain, and how to query them. This expands
the compact old→new path map in `00-INDEX.md` §2 into a full reference. For *how the pak was extracted*
(the method), see `20-METHODOLOGY.md` §2; for *extraction status + audits*, see `PAK_WORK_STATUS.md`.

**Source of truth:** the unpacked Marauders pak (Steam 1789480, UE 4.26) — 60,657 files / 21 GiB. Every
output below was produced by `ue4parse` (the Rust UE4 parser, own git repo at `../ue4parse/`) in one or
more passes, then regrouped into the category folders below. Provenance is intact: each source directory
kept its original name inside its category.

---

## 1. The nine categories at a glance

| Category | Files | What it is | Key artifact(s) |
|---|---|---|---|
| `functions/` | 2 | Decoded Blueprint (Kismet) script functions — the BP/modding surface. | `functions_out/functions.jsonl` (**10,174** functions) |
| `names/` | 1 | Whole-tree unique-name census. | `names_out/names_census.jsonl` (**177,051** unique names) |
| `datatables/` | 368 | Decoded UE DataTables — the game's tuning data (AI goals/actions/loadouts, weapons, turrets, ships, loot, nodes). | `datatables/RaidGame/Content/**` + `fulltree_dt_out/**` |
| `locres/` | 132 | Localization resource files (text strings), two extractor passes. | `locres_out/`, `locres_out_rs/` |
| `config/` | 90 | Game INI / config extraction. | `config_out/`, `ini_out/`, `ini_out_rs/` |
| `media/` | 9,858 | Sound exports + asset registry + font/ICU/PNG manifests + surface census. | `sounds_out/` (**9,842** SoundWaves), `asset_registry_out*/` |
| `levels/` | 164 | Level actor/payload extraction + reports. | `level_actors/`, `payloads_out*/`, `level_reports/` |
| `plugins/` | 150 | Plugin descriptors (.uplugin), RigVM, user-defined structs. | `plugins_out/`, `uplugin_out*/`, `rigvm_out/`, `userdefined_out/` |
| `misc/` | 1,708 | CDO scans, bulk/ubulk data, terrain findings, Kismet disasm, run logs. | `kismet_disasm.txt`, `cdos_out/`, `bulk_out/`, `terrain_out/` |

> **`_rs` suffix** = the Rust re-extractor pass (vs. an earlier pass). Both are kept for cross-checking —
> never one without the other, so any discrepancy is visible.

---

## 2. `functions/` — the Blueprint script surface

- **`functions_out/functions.jsonl`** — **10,174** decoded Blueprint script functions, one JSON object per
  line. This is the **modding surface**: every BP function in the game, with its Kismet bytecode decoded
  byte-exact (0 desync — `misc/kismet_disasm.txt` holds the disassembly, 10,174 `===` sections).
- Verified complete two ways (functions ⊆ name census: 10,174/10,174 present, 0 missing — `PAK_WORK_STATUS.md`
  §4.1). This is the pak side of the BP/modding layer described in `slice17-mod-surface.md`.
- **How to query:** `scripts/jsonx pak-extracted/functions/functions_out/functions.jsonl <query>` or
  `jq -c 'select(...)' functions.jsonl`.

## 3. `names/` — the name census

- **`names_out/names_census.jsonl`** — **177,051** unique names with occurrence frequency, one per line.
  Built specifically to answer *"have we found every name?"* — it inventories the whole tree (27,100
  packages, 0 errors). This is the master name index the exe-side `native_names` tool cross-references
  (see `00-INDEX.md` §6 cross-link layer).

## 4. `datatables/` — the tuning data (most RE-relevant category)

Decoded UE DataTables — the row/column tuning tables that drive gameplay. **368 files** across two trees:

- **`datatables/RaidGame/Content/**`** + **`Plugins/SIGISPlugin/Content/**`** — the canonical per-path tree.
- **`fulltree_dt_out/**`** — a full-tree sweep (flatter layout), kept as a cross-check.
- Also here: `cdos_stats/` (Class Default Object statistics) and `data_survey_out/` (a data survey pass).

**Key tables referenced by the exe RE (cross-links into the slice specs):**

| DataTable | Path | Used by |
|---|---|---|
| `AIGoals.json` | `RaidGame/Content/AI/AIGoals.json` | slice23 §12 (55 GOAP goals — the desired-state atoms) |
| `AIActionsTable.json` | `RaidGame/Content/AI/AIActionsTable.json` | slice23 §12 (17 bot archetypes) |
| `MasterAILoadouts.json` | `RaidGame/Content/Blueprints/NodeSystem/MasterAILoadouts.json` | slice23 §11/§12 (137 squad-composition rows, Boss+Follower) |
| `WeaponStatsTable.json` | `RaidGame/Plugins/SIGISPlugin/Content/ExampleBlueprints/WeaponStats/WeaponStatsTable.json` | slice22 §12 (65 weapons: Damage/Recoil/Capacity/Mobility/FireRate/ADSSpeed) |
| `DT_Turret_Info.json` | `RaidGame/Plugins/SIGISPlugin/Content/ExampleBlueprints/ShipStats/DT_Turret_Info.json` | slice22 §8 (10 turrets) |

Per-location AI spawner tables (`AIGYM_*`, CapitalShip, Fortress, MoonBase, Prison, …) also live here —
they feed slice23 §12. These data tables are the pak-side half of the AI/combat picture; the exe-side
registries (slice22/23 §7) are their native execution.

## 5. `locres/` — localization

- **`locres_out/`** + **`locres_out_rs/`** — localization resource files (the game's text strings), from the
  two extractor passes. Used for naming/label cross-referencing (what a BP class or item is *called* in
  game). Produced by `ue4parse --locres`.

## 6. `config/` — INI / config

- **`config_out/`**, **`ini_out/`**, **`ini_out_rs/`** — game INI / config extraction (`ue4parse --ini`).
  Engine + game settings; relevant to self-hosting (rendering/net/client settings) and to understanding
  what the client expects at startup.

## 7. `media/` — sounds + asset registry + surface manifests

- **`sounds_out/`** — **9,842** SoundWave audio exports (Vorbis, 161 MiB), extracted after fixing a
  pickling bottleneck that had a ~13 h ETA (`PAK_WORK_STATUS.md` §4.8). Manifest `sounds_out/manifest.jsonl`
  + `summary.json`. Sounds interact with the exe via meta names (see `pak-exe-cross-reference.md` §4).
- **`asset_registry_out/`** + **`asset_registry_out_rs/`** — the asset registry (class/object paths) —
  the map of every asset's object path. Produced by `ue4parse --asset-registry`.
- **`misc_surface_out/`** — font/ICU/PNG manifests (3,463 ICU + 144 fonts + 290 PNG = 3,897 lines, all
  verified as plain standard data). `surface_out/` — the surface census manifest.

## 8. `levels/` — level actors + payloads

- **`level_actors/`**, **`level_payloads/`**, **`level_reports/`** — level actor/payload extraction + reports.
- **`payloads_out/`**, **`payloads_out_v2/`**, **`payloads_engine_out/`** — package payload extraction
  (the engine pass `payloads_engine_out/` closed a coverage gap: 398 pkgs / 602 exports / 0 errors).
- **`planet_killer_payloads.json`** — a targeted payload extraction.
- These underpin the level/geometry understanding (and the self-host world state). The two `payloads_out*`
  files are among the three >100 MiB files flagged for GitHub (`00-INDEX.md` §7).

## 9. `plugins/` — plugin descriptors + RigVM + UDS

- **`plugins_out/`**, **`uplugin_out/`**, **`uplugin_out_rs/`** — plugin descriptors (.uplugin) — which
  plugins the game ships (SIGISPlugin, etc.).
- **`rigvm_out/`** — RigVM bytecode blobs + name tables (bones/node-names/RigUnit types recovered).
- **`userdefined_out/`** — user-defined structs (UDS/UDE field lists: 41/41 + 63/63 decoded, 226 fields,
  360 values — `PAK_WORK_STATUS.md` §4.8).

## 10. `misc/` — CDOs, bulk data, terrain, Kismet, logs

- **`kismet_disasm.txt`** — the 10,174-function Kismet bytecode disassembly (0 DESYNC).
- **`cdos_out/`** — Class Default Object scans (`content/`, `engine/`, `plugins/` subtrees) — the CDO
  property surface.
- **`bulk_out/`** — bulk/ubulk data: `ubulk_types.jsonl` (2,314 lines — 2,312 texture_bulk + 2 level_bulk),
  `bulk_manifest.jsonl`, `bulkdata_scan_raids.jsonl` (417 MiB — the largest >100 MiB file, `00-INDEX.md` §7).
  This is where the F3 terrain-`.ubulk` open flag lives (`PAK_WORK_STATUS.md` §5.2).
- **`terrain_out/`** — terrain findings/renders (the custom `.ubulk` format characterization).
- **Run logs** (`*.log`, `*.err`, `*.txt`) — extraction run logs kept for reproducibility/provenance.

---

## 11. How to read these outputs

- **JSONL files** (functions, names, censuses, manifests): one JSON object per line. Query with
  `scripts/jsonx <file> <path.query>` (std-only Rust reader) or `jq -c 'select(...)' <file>`.
- **Decoded DataTables** (`.json`): row/column tables — read the header + rows directly, or `jq` the rows.
- **Cross-checking:** when two passes exist (`_rs` vs original, `fulltree_dt_out` vs `datatables/`), compare
  them — a discrepancy is a finding, not a nuisance.
- **Provenance:** every output traces to a `ue4parse` mode; the run logs in `misc/` record the invocations.

## 12. Relationship to the exe side

The pak side (this doc) and the exe side (`exe-re-specs/`) are two halves of one picture, tied together by
the cross-link layer (`pak-exe-cross-reference.md` + `00-INDEX.md` §6):
- **functions ↔ names:** `functions.jsonl` (BP surface) ↔ `names_census.jsonl` (name index).
- **names ↔ exe:** `scripts/native_names` maps a name to an exe VA; `disasm/native_names-*.json` are the
  per-pillar name→address indexes.
- **datatables ↔ exe registries:** the AI/weapon/turret tables above (§4) are the data; the exe's GOAP/
  combat registries (slice22/23) are their native execution.

For the self-host goal: the pak side gives the **data + BP logic** (decoded), the exe side gives the
**native C++** — a custom backend only needs to carry what both sides imply.