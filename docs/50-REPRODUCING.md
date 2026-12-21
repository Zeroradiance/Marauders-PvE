# 50 — Reproducing this workspace

**Purpose:** how to reproduce this entire reverse-engineering workspace — either by *resuming* from the
shipped Ghidra DB (minutes, recommended) or *from scratch* (rebuild everything from the exe + paks).
This expands the pointer in `20-METHODOLOGY.md` §8 into the full procedure.

Two paths:

- **Path A — resume** (recommended): receive the analyzed Ghidra DB out-of-band, verify the pairing,
  build the tools, query. No re-analysis. This is what every contributor should do.
- **Path B — full reproduction**: rebuild the DB and re-run every sweep from zero. Only needed if the
  DB is lost, the exe changes, or you're verifying the whole chain independently.

---

## 0. Prerequisites (both paths)

| Need | Spec |
|---|---|
| OS | Linux x86_64 (same family as the build machine; the repo is portable across same-version Linux) |
| RAM | **62 GB is sufficient for everything except ae8d20** (that one function needs 128 GB+ — see `exe-re-specs/disasm/ae8d20-relocation-runbook.md`) |
| Disk | **≥ 25 GB free**: repo (~3 GiB tracked + ~1.3 GiB evidence) + DBs (2.2 G exe + 4.4 G 12.2 copy + 3.6 G DLL) + Ghidra distros (12.1.4 bundled + 12.2 `ghidra-12.2-dl/` 1.4 G) |
| Rust | `cargo` (all tooling is Rust — build per §A.4) |
| JDK | JDK 21 for Ghidra 12.1.4 (bundled at `~/.config/craft-anything/engines/jdk/jdk-21.0.12.1+1`); **JDK 25+ (system `java-27-openjdk`) for Ghidra 12.2 — it ships NO JDK** |
| Game | Marauders (Steam 1789480) install — **read-only; never modify or patch it** |
| Out-of-band artifacts | Six over-limit saved-C shards + the 4.4 GB 12.2 Ghidra DB — on **Proton Drive** (`protondrive:Marauders-RE/`); the pak AES key + 21 GB unpacked pak tree — build machine only, **never in git or Drive** |

**Verify the exe first — everything is keyed to it:**

```bash
sha256sum <install>/RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe
# expected: eae97d2fc03db25e72e4e61e009039d03346c0c2e5b869eda0612942cf281b28
```

If the hash differs, the DB is for a different exe version — do not use it (and never patch the
install to "match"). The Ghidra program name inside the DB is `target-eae97d2fc03d` (first 12 hex of
the sha256).

---

## Path A — resume from the shipped DB (recommended)

### A.1 Get the repo

`git clone -b reverse-engineering https://github.com/Zeroradiance/Marauders-PvE.git` — the fork's RE
branch. The tracked tree carries all findings (`exe-re-specs/`), docs (`docs/`), tooling (`scripts/`),
and the pak-side outputs (`pak-extracted/`).

### A.2 Get the DB (three options — `10-DEV-HANDOFF.md` §B is the detail)

1. **Pull from Proton Drive (fastest):** the six over-limit shards + the 4.4 GB 12.2 DB are on
   `protondrive:Marauders-RE/` — ask the repo owner for access, then `rclone copy` (folder `README.md`
   has the steps). The 2.2 GB 12.1.4 DB is build-machine only: rsync/tar it to
   `~/Projects/marauders/.ghidra-cache/eae97d2fc03db25e-f2dfab6faedc84f0/` (the `ghidra-db` symlink
   points there; or pass `--db <path>` explicitly).
2. **Rebuild from the exe (last resort):** re-run the Ghidra 12.1.4 analysis — expect **hours**; Deep
   runs cannot be paused/resumed (a kill = full redo) and are nearly single-threaded (slow ≠ hung).
   Run `scripts/ghidra-cache-persist watch` (detached) so the finished project is auto-copied off
   tmpfs. Full Ghidra engine only — never the built-in 50k-function fallback (standing rule).
3. **Don't touch Ghidra:** all existing findings are written up and committed; the raw evidence JSONs
   are in `exe-re-specs/disasm/`. Only *new* disassembly needs the DB.

For the 12.2 recovery copies: the **exe DB** (`ghidra-12.2-scratch/marauders122`) is on **Proton Drive**
now — pull it with rclone (lock files already excluded). The **DLL-side copy**
(`ghidra-12.2-dlls-scratch`) is build-machine only: copy it **only when no job holds it** (check
`pgrep -af analyzeHeadless`), taking the `.gpr` + `.rep/` but NOT the `.lock` files.

### A.3 Verify + smoke-test

```bash
# pairing (section 0 above), then:
cd ~/Projects/marauders/scripts/ghidra-query
env -u LD_LIBRARY_PATH ./target/release/ghidra-query \
  --db ~/Projects/marauders/ghidra-db \
  --query 0x140b30420 \
  --out ~/Projects/marauders/exe-re-specs/disasm/smoke-test.json \
  --maxmem 10G
```

`0x140b30420` (the slice20 join-gate function) is the known-good target. Decompiled C back = wired
correctly.

### A.4 Build the tools

```bash
# 7 cargo projects — build inside each dir:
for t in dll-sweep embedded-media-scan ghidra-cache-persist ghidra-query jsonx monster-watchdog native_names; do
  (cd ~/Projects/marauders/scripts/$t && cargo build --release)
done
# 3 single-file tools (no Cargo.toml):
cd ~/Projects/marauders/scripts && rustc -O subsystem_map.rs extract_media.rs media_scan.rs
```

Run convention (mandatory in this environment):
`env -u LD_LIBRARY_PATH ./target/release/<tool> … --out <repo-path>` — never `/tmp`.

---

## Path B — full reproduction from scratch

Rebuild the whole chain. Each phase has a **gate** — the verified numbers the original run hit; your
run is only "done" when it matches (or you attribute every difference honestly).

### B.1 Phase 1 — pak extraction (original gate: 60,657 files; 10,174/10,174 Kismet byte-exact)

Needs: the game paks + the **pak AES key** (out-of-band — never in git) + `ue4parse/` (embedded repo).
The outputs are already committed under `pak-extracted/` (see `30-PAK-OUTPUTS.md`), so this phase is
only re-run if the paks change or you're independently verifying. Original tooling: the Rust
re-extractor passes (`_rs` suffixed dirs) + legacy Python (provenance only).

### B.2 Phase 2 — exe analysis + full saved-C sweep

1. Get the analyzed DB (Path A.2 — receive it; rebuilding is Path B's own multi-hour cost).
2. **Full-binary sweep** (`DecompAll.java` via Ghidra 12.1.4 headless): params file
   `exe-re-specs/disasm/.decomp-all-full-params.json` —
   `{"out_dir": "…/full-decomp", "timeout_s": 60, "shard_size": 50000, "resume": true}` via
   `CRAFT_DECOMPALL_PARAMS`. Original run: 232,886 functions in 9,719 s (~2 h 42 m), sharded JSONL.
   **Gate:** `decomp-all-summary.json` must satisfy `ok + empty + failed = 232,886` with
   `empty = 0`, and the failure set **byte-identical** (same addresses + reasons) to
   `decomp-coverage-full.json`. Original: ok=232,865, failed=21 (kept).
3. **Verification passes:** `DecompCoverage.java` exhaustive (original: 99.99%) and `RunAIF.java`
   orphan-instruction probe (original: clean — `aif-scan-report.json`).

### B.3 Failure recovery (Ghidra 12.2)

The 21 kept failures → `Fix122.java` under standalone Ghidra 12.2 (`ghidra-12.2-dl/`,
`JAVA_HOME`=java-27) against a **copy** of the DB. Param templates:
`exe-re-specs/disasm/.fix122-*.json`. Gotchas (verified from Fix122 source):
fresh `recovery_out` per run (FileWriter truncates); `payload_mb` ≤ 2000 (2048 overflows 32-bit
MB→bytes → instant fail); effective timeout = min(`fn_timeout_secs`, `process_timeout_secs`).
Original result: 5 quick failures + 4 of 5 ".data2 monsters" recovered
(`decomp-recovery-12.2*.jsonl`) → 232,874. The 5th (`FUN_141ae8d20`, ~394 KB, working set ~86 GB)
needs the 128 GB relocation runbook. The 11 Denuvo `.xcode` fragments are a static wall (no recovery
path offline).

### B.4 Phase 6 — DLL sweep (original gate: 53 install DLLs → 50 unique binaries, all swept)

`scripts/dll-sweep` (Rust) dedups the install DLLs and runs the same saved-C sweep per binary against
the DLL DB (`ghidra-db-dlls`; program name = **full filename incl `.dll`** — Ghidra import-naming
gotcha). Outputs: `exe-re-specs/disasm/dll-decomp/<name>/`. End-to-end verified on
aws-c-compression.dll (64/64 ok). The 32 failure funcs recover via the 12.2 runbook
(`dll-recovery-runbook.md`, stages 132/133/134).

### B.5 Write-up discipline (what makes it a *workspace*, not a pile of JSON)

Every finding follows **name → VA → xref → decompile → write-up**:
`native_names` → `ghidra-query` → `disasm/stageN-<topic>.json` → `exe-re-specs/sliceN-<topic>.md`
(citing evidence + honest depth note) → `RE-STEP-TRACKER.md` + `docs/00-INDEX.md`. Coverage/protection
claims are proven against actual binary data, never restated as inference. The full methodology is
`20-METHODOLOGY.md`; per-tool CLI is `40-TOOLING.md`.

---

## Where everything lives

| Data | Location | In git? |
|---|---|---|
| Findings, specs, evidence JSON, saved-C shards, tooling, docs | the repo | **yes** |
| Ghidra DBs (2.2 G / 4.4 G / 3.6 G), Ghidra 12.2 distro (1.4 G) | `.ghidra-cache/`, `ghidra-*-scratch/`, `ghidra-db-dlls/`, `ghidra-12.2-dl/` | no (git-ignored; out-of-band via Proton Drive) |
| Unpacked pak tree (21 GB) | `pak-test/` on the build machine | no (regenerable from paks) |
| Pak AES key | out-of-band (Proton Drive) | **never** |
| The game install | Steam library, read-only | n/a |