# 40 — Tooling (every script in `scripts/`, what it does, how to run it)

**Purpose:** the dedicated tooling write-up — one entry per tool in `scripts/`, its language, role, exact
CLI, and where its output lands. This expands the compact table in `00-INDEX.md` §5 into a full reference.
Run conventions and the Ghidra-DB resume path live in `10-DEV-HANDOFF.md`; this doc is the per-tool detail.

**Standing rules that shape all tooling** (`20-METHODOLOGY.md` §1): all new tooling is **Rust** (the Ghidra
Java executors are the only sanctioned exception); every tool is **read-only** on the game/install; every
`--out` points at a **repo path, never `/tmp`**.

---

## 0. Build + run conventions (apply to every Rust tool)

```bash
# build (inside each tool dir)
cd ~/Projects/marauders/scripts/<tool> && cargo build --release

# run — clear the Qwen env lib path (required in this environment)
cd ~/Projects/marauders/scripts/<tool> && env -u LD_LIBRARY_PATH ./target/release/<tool> <args> --out <repo-path>
```

- **`env -u LD_LIBRARY_PATH`** is mandatory here (the Qwen env sets a lib path that breaks these binaries).
- **`--out` always targets a repo path** (`exe-re-specs/disasm/…`), never `/tmp` — evidence lives in-repo.
- Ghidra engine paths (used by `ghidra-query` / the Java executors):
  - Ghidra 12.1.4: `~/.config/craft-anything/engines/ghidra/ghidra_12.1.4_PUBLIC`
  - JDK 21: `~/.config/craft-anything/engines/jdk/jdk-21.0.12.1+1`

---

## 1. `ghidra-query/` — the DB query driver (the workhorse)

**Language:** Rust driver + `share/CraftQuery.java` Ghidra executor. **Role:** query the analysed 2.2 GB
Ghidra DB — decompile, disasm, xrefs, callers/callees, referenced strings, pointer-table dumps. Every
exe-side finding's step 2 runs through this.

**CLI (verified against source):**

| Flag | Meaning |
|---|---|
| `--db <path>` | the Ghidra DB (use the `ghidra-db` symlink → `.ghidra-cache/eae97d2fc03d…`) |
| `--query <target>` | a target: an address (`0x1417f39b0`), a name, or a ptr-dump (`ptr:<addr>:<count>`). **Repeat `--query` for multiple targets.** |
| `--out <file>` | output JSON (repo path) |
| `--program <name>` | Ghidra program (default `target-eae97d2fc03d`) |
| `--maxmem <n>` | Ghidra heap (use `10G`) |
| `--timeout <s>` | per-query timeout (seconds) |
| `--max-disasm <n>` | cap disasm lines per function |
| `--java <path>` | JDK java binary |
| `--script <path>` | override the CraftQuery.java path |
| `--analyze-headless` | run analyzeHeadless first (only if the DB needs re-analysis) |
| `--no-readonly` | allow writes (default is read-only) |
| `--print` | echo results to stdout |

**Canonical invocation:**
```bash
cd ~/Projects/marauders/scripts/ghidra-query && env -u LD_LIBRARY_PATH \
  ./target/release/ghidra-query \
  --db ~/Projects/marauders/ghidra-db \
  --query 0x1417f39b0 --query 0x1417f38b0 --query ptr:0x1445f7400:96 \
  --out ~/Projects/marauders/exe-re-specs/disasm/stageN-<topic>.json \
  --maxmem 10G --timeout 900
```

**Output:** `disasm/stageN-<topic>.json` — per-result `{name, size_bytes, decompile, disasm, callees,
callers, xrefs_to_entry, strings, signature, …}` for functions; `{entries:[{slot,value,resolution}]}` for
ptr-dumps. These are the numbered evidence files the slices cite.

---

## 2. `native_names/` — the name→VA bridge

**Language:** Rust. **Role:** locate any symbol/string (ASCII + UTF-16LE) in the PE and return its virtual
address (image base `0x140000000`). This is step 1 of every exe finding — the name→address entry point.

**CLI (verified against source):**

| Flag | Meaning |
|---|---|
| `<exe>` (positional) | the PE to scan (the shipping exe) |
| `--targets "N1,N2,…"` | comma-separated names/strings to locate |
| `--out <file>` | output JSON (repo path) |
| `--max <n>` | max hits per target |

**Canonical invocation:**
```bash
cd ~/Projects/marauders/scripts/native_names && env -u LD_LIBRARY_PATH \
  ./target/release/native_names \
  ~/mnt/nvme1n1p1/SteamLibrary/steamapps/common/PHtest/RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe \
  --targets "ServerFireProjectile,AIWeaponLosTrace" \
  --out ~/Projects/marauders/exe-re-specs/disasm/native_names-<topic>.json --max 5
```

**Output:** `disasm/native_names-<topic>.json` — `{exe, image_base, hits:[{target, va, rva, file_offset,
section, encoding, exact}]}`. Per-pillar indexes: `native_names-{ai,audio,awsws,combat,gas,player,render,
ui,raidgame,lifecycle,replication}.json`.

---

## 3. `jsonx/` — the JSON evidence reader

**Language:** Rust (std-only). **Role:** read/query the JSON evidence files without a heavy dependency —
the lightweight companion to `jq` for one-off lookups inside this repo.

**CLI:** positional — `jsonx <file.json> <query>` where `<query>` is a dotted path (`.field`,
`results[0].name`). No flags.

```bash
cd ~/Projects/marauders/scripts/jsonx && env -u LD_LIBRARY_PATH \
  ./target/release/jsonx ~/Projects/marauders/exe-re-specs/disasm/stage52-ai-tables.json '.results[0].entries[0].resolution'
```

(`jq` is also available for one-off queries; `jsonx` is the in-repo std-only option.)

---

## 4. `subsystem_map.rs` — the subsystem coverage map builder

**Language:** Rust (std-only, read-only). **Role:** enumerate **every** subsystem surface (UE type metadata
in the exe, pak-side asset-registry object paths, Blueprint function census, name census), classify them,
cross-reference exe↔pak, and emit the coverage map. This is what builds `SUBSYSTEM-MAP.md` +
`subsystem_map.json` (the 17-bucket, 3,886-class inventory).

**CLI:** `subsystem_map [work_dir]` — `work_dir` defaults to `~/Projects/marauders`.

**Output:** `exe-re-specs/SUBSYSTEM-MAP.md` (human-readable) + `exe-re-specs/subsystem_map.json`
(machine-readable).

---

## 5. `ghidra-cache-persist/` — the DB persistence tool

**Language:** Rust. **Role:** persist/restore the analysed Ghidra `.rep` DB (2.2 GB) so deep work never
restarts from scratch. The DB is git-ignored (too large) and ships out-of-band; this tool manages it.

**Subcommands (verified against source):** `status` · `persist` · `restore` · `watch`.

See `10-DEV-HANDOFF.md` §A–§C for the DB's role, where it lives, and how a new dev resumes from it.

---

## 6. The Ghidra Java executors (`ghidra-query/share/`)

The sanctioned deep tools — Java, run inside Ghidra's JVM (the only non-Rust tooling, and that's the
standing-rule exception). Driven by `ghidra-query` or `analyzeHeadless`.

| Executor | Role |
|---|---|
| `CraftQuery.java` | per-target decompile / disasm / xref / callers / callees / strings / ptr-dumps (the engine `ghidra-query` drives). |
| `RunAIF.java` | Aggressive Instruction Finder sweep — the orphan-instruction probe (proves no code Ghidra missed). Output: `disasm/aif-scan-report.json` (clean). |
| `DecompCoverage.java` | decompiler-coverage sweep (sample / exhaustive) — statistics only, no C. Output: `disasm/decomp-coverage{,-full}.json` (sample 100% / exhaustive 99.99%). |
| `DecompAll.java` | full-binary saved-C sweep — decompiles EVERY listed function to sharded JSONL (Phase 5 exe + Phase 6 DLL). Params via `CRAFT_DECOMPALL_PARAMS` (`out_dir`, `cap_s`, resume-aware). Output: `disasm/full-decomp/decomp-all-*.{jsonl,summary.json}` + `disasm/dll-decomp/<name>/`. |
| `FixDecompFails.java` | re-lift probe — removes+recreates a function in a transaction, re-decompiles, then ABORTS (DB unchanged). Confirmed the 5 deterministic failures. Params via `CRAFT_FIX_PARAMS`. Output: `disasm/stage123-relift-probe.json`. |
| `Fix122.java` | **Ghidra 12.2 failure-recovery** — re-decompiles known-12.1.4-failed functions under standalone Ghidra 12.2 with the **internal** `DecompileOptions.setDefaultTimeout` + `setMaxPayloadMBytes` raised (the real walls; 2048 MB overflows 32-bit MB→bytes → empty-error fail, so it clamps ≤2000). Optionally emits a recovery JSONL shard in exact DecompAll format (`recovery_out`). Params via `CRAFT_FIX122_PARAMS` (`queries`, `out`, `recovery_out`, `timeout_min`, `process_timeout_secs`, `payload_mb`). Recovered 5/21 → `disasm/full-decomp/decomp-recovery-12.2.jsonl`. **Run against the 12.2 analyzeHeadless + a DB COPY** (`ghidra-12.2-scratch/`), see `slice27` §7. |

The verification narrative for these lives in `exe-re-specs/disasm/DISASM-EVIDENCE.md` (§9 AIF, §10 coverage);
the failure-recovery narrative lives in `exe-re-specs/slice27-full-decomp-failure-recovery.md` (§7 = the 12.2 recovery).

---

## 7. Media / sound extraction tools

| Tool | Language | Role |
|---|---|---|
| `media_scan.rs` | Rust (std-only) | embedded-media signature scanner — read-only magic-byte scan of the exe for embedded image/media payloads (the skipped Ghidra "Embedded Media" pass equivalent). `media_scan [path]` (defaults to the PHtest shipping exe). |
| `extract_media.rs` | Rust (std-only) | verify + extract embedded media: PNG signature scan → IHDR dims → full chunk walk with CRC32 → IEND; JPEG SOI → segment walk → SOF dims → SOS → EOI. `extract_media [exe_path]`. Output: `exe-re-specs/media/` (26 CRC-verified PNGs + manifest). |
| `embedded-media-scan/` | Rust | the earlier embedded-media scan crate (Cargo project). |
| `extract_soundwaves.py`* | Python (legacy) | SoundWave audio extraction (the 9,842/9,842 Vorbis pass). Legacy — kept for provenance; new work is Rust. |

---

## 8. Legacy Python helpers (kept for provenance, not for new work)

| Tool | Role |
|---|---|
| `analyze_struct_array.py`* | early struct-array analysis helper. |
| `characterize_terrain_ubulk.py`* | terrain `.ubulk` characterization (the F3 investigation). |
| `decode_userdefined.py`* | UDS/UDE field-list decoder. |

\* **Legacy (pre-directive).** These predate the Rust-only rule. They are kept so the early extraction is
reproducible, but **all new tooling is Rust** (`20-METHODOLOGY.md` §1.3). Don't extend these; write a Rust
tool instead.

---

## 9. Tool → output → doc map (where everything lands)

| Tool | Output location | Documented in |
|---|---|---|
| `ghidra-query` | `exe-re-specs/disasm/stageN-*.json` | `00-INDEX.md` §3/§4, each slice's evidence list |
| `native_names` | `exe-re-specs/disasm/native_names-*.json` | `00-INDEX.md` §6, each slice's evidence list |
| `jsonx` | (reads, no output) | this doc §3 |
| `subsystem_map.rs` | `exe-re-specs/SUBSYSTEM-MAP.md` + `subsystem_map.json` | `SUBSYSTEM-MAP.md` |
| `ghidra-cache-persist` | `.ghidra-cache/…` (git-ignored) | `10-DEV-HANDOFF.md` §A–§C |
| `RunAIF.java` | `exe-re-specs/disasm/aif-scan-report.json` | `DISASM-EVIDENCE.md` §9 |
| `DecompCoverage.java` | `exe-re-specs/disasm/decomp-coverage{,-full}.json` | `DISASM-EVIDENCE.md` §10 |
| `DecompAll.java` | `exe-re-specs/disasm/full-decomp/` + `dll-decomp/` | `RE-STEP-TRACKER.md` Phase 5/6 |
| `FixDecompFails.java` | `exe-re-specs/disasm/stage123-relift-probe.json` | `slice27` §2–3 |
| `Fix122.java` | `exe-re-specs/disasm/full-decomp/decomp-recovery-12.2.jsonl` + `stage124/125/126-*.json` | `slice27` §7 |
| `dll-sweep/` (Rust) | `exe-re-specs/disasm/dll-decomp/<name>/` + `dll-sweep-summary.json` | `RE-STEP-TRACKER.md` Phase 6 |
| `extract_media.rs` / `media_scan.rs` | `exe-re-specs/media/` | `SUBSYSTEM-MAP.md` / media docs |
| `monster-watchdog/` | `exe-re-specs/disasm/monster-watchdog.log` (+ stage132/133/134 outputs when run) | this doc §11, `dll-recovery-runbook.md` |
| `auto-relaunch-stage135.sh` | `exe-re-specs/disasm/auto-relaunch-stage135.log` | this doc §11, `slice27` §8e |
| `sweep-watch.sh` | (status line only; cursor `disasm/.sweep-watch-cursor`, git-ignored) | this doc §11 |
| `doc-check/` | `exe-re-specs/disasm/doc-check-report.json` | this doc §11, `60-COLLABORATION.md` §5 |
| `build-ghidra-master.sh` | Ghidra master build → `ghidra-master-src/build/dist/ghidra_12.3_DEV_*.zip` + extracted `ghidra_12.3_DEV/` (binary NOT committed — regenerable) | `AGENTS.md` Ghidra DB section, `decompiler-failure-recovery-runbook.md` R3 |

---

## 10. Adding a new tool (conventions)

1. **Rust**, std-only where possible, `cargo build --release` inside `scripts/<tool>/`.
2. **Read-only** on the game/install and the DB (writes only to a `--out` repo path).
3. **`--out` defaults to a repo path**; never `/tmp`.
4. **Clear `LD_LIBRARY_PATH`** at invocation (`env -u LD_LIBRARY_PATH`).
5. Add an entry to this doc + the `00-INDEX.md` §5 table so the map stays true.

---

## 11. Watchers, automation + repo-consistency gate

Long-running RE jobs are wrapped in small watchers so unattended runs chain correctly, and the repo
stays self-checking. All are committed; all write only to repo paths.

| Tool | Language | Role |
|---|---|---|
| `auto-relaunch-stage135.sh` | Bash | Armed auto-firer for the ae8d20 (monster 5) 24 h re-run: watches the stage131 wrapper pid; on exit without banking ae8d20, fires stage135 once (24 h Fix122 budget, user-approved 2026-12-19). **Sole firer** — do not also fire stage135 manually. History: `slice27` §8e. |
| `monster-watchdog/` | Rust | Post-stage131/135 automation: waits for the ae8d20 chain to terminate (banked OR exhausted), then runs the DLL failure-recovery pipeline (stage132/133/134) per `dll-recovery-runbook.md`. The runbook precondition is a RAM/contention gate, not ae8d20 success. Currently **PAUSED** (user decision 2026-12-20 — do not relaunch without go-ahead). |
| `sweep-watch.sh` | Bash | Read-only gate for the periodic decomp-sweep status cron: prints a concise status line only when something meaningful changed (a DLL completed, a sweep finished, a new failure) or every 3rd tick (heartbeat); empty stdout + exit 0 = skip the fire. Cursor: `disasm/.sweep-watch-cursor` (git-ignored). |
| `doc-check/` | Rust (std-only) | **Repo-consistency gate** — the fnv_decomp `match` equivalent (there is no source tree to rebuild against here, so the repo self-checks instead): 8 checks over saved-C shard integrity, recovery-shard adjudication, doc coverage numbers, DLL sweeps, index completeness, evidence citations, gitignore hygiene, push-readiness. Build: `cd scripts/doc-check && env -u LD_LIBRARY_PATH cargo build --release`; run from repo root: `env -u LD_LIBRARY_PATH ./scripts/doc-check/target/release/doc-check`. Exit 1 on any FAIL; report: `exe-re-specs/disasm/doc-check-report.json` (generated — git-ignored; machine-specific paths/timestamps, the gate is reproducible). **Run before every commit** (deposit protocol: `60-COLLABORATION.md` §4–5). |