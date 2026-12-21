# 10 — Dev Handoff: how to continue this project

**Audience:** a developer picking this project up — to build on the findings, improve the tooling, or dig
deeper with Ghidra. This doc answers two questions:

1. **How do I use what we've already established?** (read the findings, run the tooling, extend the specs)
2. **How do I continue the Ghidra deep analysis *without* starting from scratch?** (resume the persisted DB)

Read `README.md` and `docs/00-INDEX.md` first for the map of everything. This doc is the "how to actually
work here" layer.

---

## A. The one thing that matters most: the analysed Ghidra database

The entire exe RE (slices 1–20, every `disasm/stage*.json`, the decompiler-coverage proof) was produced from
**one completed Ghidra project**: a **2.2 GB analysed database** of `RaidGame-Win64-Shipping.exe`. That
database is **not in git** — it's far too large and is deliberately git-ignored (`.ghidra-cache/`).

**Consequence:** if you clone only this repo and try to query the exe, you will get *"db dir not found"* and
be tempted to re-run the multi-hour Ghidra analysis from scratch. **Don't.** Get the DB (section B) and you
resume instantly — the analysis is already done; you only *query* it.

### What the DB is
- A Ghidra project directory: `craft-anything-project.gpr` + `craft-anything-project.rep/` (the `.rep` is the
  real payload — ~2.2 GB of idata/user/versioned stores, holding the full auto-analysis + decompiler output for
  the whole 246 MB exe).
- Program inside the project: **`target-eae97d2fc03d`**.
- Keyed to the exe by sha256 **`eae97d2fc03db25e…`** (the first 16 hex chars appear in the project dir name
  `eae97d2fc03db25e-f2dfab6faedc84f0`). This is the pairing proof — see section C.

### Where it lives on the build machine
- Persisted copy: `~/Projects/marauders/.ghidra-cache/eae97d2fc03db25e-f2dfab6faedc84f0/`
- Symlink the tools use: `~/Projects/marauders/ghidra-db` → that directory.
- It was originally created on **tmpfs** (`/run/user/1000/.../ghidra-cache/...`), which a reboot wipes. The
  `scripts/ghidra-cache-persist` Rust watcher moved it to disk and symlinked back, so it now survives reboots.

### The 12.2 copy is on Proton Drive (hand-off ready)

The **12.2 analysed copy** (`ghidra-12.2-scratch/marauders122`, 4.4 GB — the DB the monster-5 / ae8d20
recovery run uses) is uploaded to **Proton Drive**: `protondrive:Marauders-RE/ghidra-12.2-scratch/`.
Stale `.lock*` files are excluded (Ghidra recreates them on first open). Ask the repo owner for Drive
access, then `rclone copy` it — the folder's `README.md` and
`exe-re-specs/disasm/ae8d20-relocation-runbook.md` §2.1 carry the steps. The 2.2 GB 12.1.4 DB above
stays build-machine only.

---

## B. Getting the DB onto your machine (three options)

### Option 1 — pull a copy (fastest, recommended)
**12.2 DB (4.4 GB — what the monster-5 recovery run needs):** it is on **Proton Drive**. Ask the repo
owner for access to `Marauders-RE`, then:

```
rclone copy protondrive:Marauders-RE/ghidra-12.2-scratch/ ./ghidra-12.2-scratch/
```

(Stale `.lock*` files are excluded; Ghidra recreates them on first open. Steps: the folder's `README.md`.)

**12.1.4 DB (2.2 GB):** build-machine only — ask whoever has the build machine for the project directory
and drop it at the same path:

```
~/Projects/marauders/.ghidra-cache/eae97d2fc03db25e-f2dfab6faedc84f0/
```

A simple `rsync -a`/`tar` of that one directory is enough. Then verify the pairing (section C) and
run a smoke query (section D). No analysis needed — the DB is already fully analysed.

> The repo's `ghidra-db` symlink points at that path. If your layout differs, pass `--db <path>` explicitly
> (every tool accepts it); the default is baked for the build machine.

### Option 2 — rebuild it from the exe (only if you can't get the copy)
You can re-run the analysis, but **expect hours** and be aware of the constraints:
- The exe is EAC/Denuvo-protected; a huge RWX `.xcode` blob makes the Deep crawl slow. The real code is in the
  small `.xtext` section. Deep runs are nearly single-threaded — slow ≠ hung.
- A Deep run **cannot be paused/resumed** (killing it = full redo). It must complete in one go.
- Craft Anything hardcodes its Ghidra work dir to tmpfs; a reboot mid-run loses everything. Run
  `scripts/ghidra-cache-persist watch` (detached) so the finished project is auto-copied to disk.
- Use the **full Ghidra engine** (bundled Ghidra 12.1.4 + `analyzeHeadless`), never the built-in 50k-function
  fallback. This is a standing rule.

Rebuild is a last resort. Prefer Option 1.

### Option 3 — don't touch Ghidra at all
If your task doesn't need new disassembly (e.g. working on pak data, the PvE server, docs), you never need the
DB. All *existing* findings are already written up and committed; the raw evidence JSONs are in
`exe-re-specs/disasm/`. Only *new* disassembly needs the DB.

---

## C. Verify the DB matches your exe (do this first)

The DB is only valid for the exact exe it was built from. Confirm before trusting any query:

```
sha256sum <path>/RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe
```

Expected (the DB was built from this):
```
eae97d2fc03db25e72e4e61e009039d03346c0c2e5b869eda0612942cf281b28
```

If your hash differs, the DB is for a *different* exe version — do not use it; you'd need Option 2 against
your exe. (The game install must stay **read-only/pristine** — never modify or patch it to "match".)

---

## D. Smoke-test the setup

Once the DB is in place, confirm the query path works (read-only, never analyses):

```
cd ~/Projects/marauders/scripts/ghidra-query
env -u LD_LIBRARY_PATH ./target/release/ghidra-query \
  --db ~/Projects/marauders/ghidra-db \
  --query 0x140b30420 \
  --out ~/Projects/marauders/exe-re-specs/disasm/smoke-test.json \
  --maxmem 10G
```

`0x140b30420` is the join-gate function from slice20 — a known-good target. If that returns decompiled C, your
DB + toolchain are wired correctly. (Always point `--out` at a **repo path**, never `/tmp` — standing rule.)

---

## E. The standard workflow for new disassembly

Every finding in this repo follows the same chain. Replicate it:

1. **Find the name → VA.** Use `scripts/native_names` to locate a symbol/string in the PE:
   ```
   cd ~/Projects/marauders/scripts/native_names
   env -u LD_LIBRARY_PATH ./target/release/native_names <exe> \
     --targets "ServerReloadTurret,MYTurret" \
     --out ~/Projects/marauders/exe-re-specs/disasm/native_names-<topic>.json --max 5
   ```
   (image base `0x140000000`; finds ASCII + UTF-16LE.)
2. **Query the DB at that VA.** `scripts/ghidra-query` resolves it — decompile / disasm / xrefs / callers /
   callees / referenced strings. Multiple targets = repeat `--query`.
3. **Save the evidence** as `exe-re-specs/disasm/stageN-<topic>.json` (numbered, in-repo).
4. **Write it up** as a new `exe-re-specs/sliceN-<topic>.md`, citing the evidence, with an honest depth note.
5. **Update** `RE-STEP-TRACKER.md` and `docs/00-INDEX.md`.

The three Ghidra Java executors in `scripts/ghidra-query/share/` are the sanctioned deep tools:
- `CraftQuery.java` — per-target decompile/disasm/xref (driven by `ghidra-query`).
- `RunAIF.java` — aggressive instruction-finder sweep (orphan-instruction probe).
- `DecompCoverage.java` — decompiler-coverage sweep (sample / exhaustive).

---

## F. Where the work currently stands (so you know what "continue" means)

| Area | State | What's next |
|---|---|---|
| Pak extraction | **100% complete** | Done — `pak-extracted/` |
| Exe static verification | **Complete** (99.99% exhaustive decomp coverage, AIF clean) | Done — `disasm/DISASM-EVIDENCE.md` |
| Slice specs 1–23 | **Written** | Done — `exe-re-specs/` |
| **Pillar 1** — RaidGame native match lifecycle | **Complete** (slice20) | Done |
| **Pillar 2** — replication deep (player-state/movement) | **Complete** (slice21) | Done |
| **Pillar 3** — combat deep (combat-RPC / turret flow) | **Complete** (slice22) | Done |
| **Pillar 4** — AI deep (behaviour/perception/pathing, GOAP) | **Complete** (slice23) | Done |
| Docs layer | **Complete** (`20-METHODOLOGY`, `30-PAK-OUTPUTS`, `40-TOOLING` + this handoff + index) | Done |
| Join-bounce runtime | **Parked** | Needs explicit user consent + anti-cheat ground rules. Do NOT run the game or attach a debugger without live consent. |
| Ghidra DB packaging / repo push | **Done for the 12.2 DB** | The 4.4 GB analysed 12.2 DB is on Proton Drive (`Marauders-RE/ghidra-12.2-scratch/`, 2026-12-21, byte-verified) — the monster-5 hand-off is self-service. The 21 GB pak tree + AES key stay build-machine only. |

See `RE-STEP-TRACKER.md` for the live, itemised version.

---

## G. Ground rules (non-negotiable)

1. **Game install stays read-only / pristine / playable.** Never run the game or attach a debugger without
   explicit live user consent (Denuvo Anti-Cheat + EAC present). Runtime steps are parked until consent + AC
   ground rules are set.
2. **All new tooling/scripting is Rust.** (Ghidra-internal Java executors are the only sanctioned exception.)
3. **Deep RE uses the full Ghidra engine** (analyzeHeadless + the Java executors over the persisted DB). Never
   present the built-in 50k-function engine as a substitute.
4. **Evidence lives in the repo, never `/tmp`.** Point every tool's `--out` at a repo path from the start.
5. **Verify coverage/protection claims against actual binary data** before restating them; never propagate an
   inference as fact.
6. **Everything reverse-engineered gets documented** — nothing excluded as minor.

---

## H. Quick reference — paths & commands

| What | Where / how |
|---|---|
| Master index | `docs/00-INDEX.md` |
| Live progress | `RE-STEP-TRACKER.md` |
| Findings (specs) | `exe-re-specs/sliceN-*.md` |
| Raw evidence | `exe-re-specs/disasm/` |
| Ghidra DB (out-of-band) | `~/Projects/marauders/.ghidra-cache/eae97d2fc03db25e-f2dfab6faedc84f0/` |
| DB symlink | `~/Projects/marauders/ghidra-db` |
| DB persistence tool | `scripts/ghidra-cache-persist` (`status` / `persist` / `restore` / `watch`) |
| Query the DB | `scripts/ghidra-query` (see section D) |
| Name → VA | `scripts/native_names` (see section E) |
| Read JSON evidence | `scripts/jsonx` |
| Bundled Ghidra | `~/.config/craft-anything/engines/ghidra/ghidra_12.1.4_PUBLIC` |
| Bundled JDK | `~/.config/craft-anything/engines/jdk/jdk-21.0.12.1+1` |
| Exe sha256 (pairing) | `eae97d2fc03db25e72e4e61e009039d03346c0c2e5b869eda0612942cf281b28` |

> **Run convention:** clear the Qwen env lib path — `env -u LD_LIBRARY_PATH <tool> …`. Build tools with
> `cargo build --release` inside each `scripts/<tool>/` dir.