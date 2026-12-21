# ae8d20 (Monster 5) — 128GB Relocation Runbook

**Task:** finish decompiling `FUN_141ae8d20` (`0x141ae8d20`) — the last of the 5 `.data2`
"monsters" — to saved pseudo-C, then bank it. This closes exe coverage
**232,874 → 232,875 / 232,886** and completes the monster set **5/5**.

**Why relocate:** the decompiler's working set for this one function is **~80–86 GB+** (RSS +
swap; stage131 peaked at 86 GB logical, stage135 sitting ~78 GB). The local box has **62 GB
physical RAM** — it only survives on zram compression fighting for the *same* 62 GB, which is
why it's on the edge (OOM risk) and slow (kswapd thrash). A **128 GB** machine fits the working
set with ~1.5× headroom **and** runs faster (no swap thrash). This is a hardware-capacity move,
not a decompiler fix — Ghidra has no low-memory mode and no resume (verified, slice27 §8f).

**Honest ceiling note:** 128 GB is a strong bet, not a guarantee. The *final* working set is not
known — it grew ~60→86 GB across stage131's 12 h. If it OOMs even at 128 GB, the next step is a
larger instance (192/256 GB). Do not present 128 GB as certain.

---

## 1. Provision the target machine

| Need | Spec | Notes |
|---|---|---|
| RAM | **128 GB+** (recommended) | Observed peak 86 GB; may grow. 128 GB = comfortable, not guaranteed. |
| OS | Linux (same family as local) | Ghidra repo is portable across same-version Linux. |
| Disk | ≥ 20 GB free | Ghidra ~0.6 GB + DB 4.4 GB + logs/headroom. |
| Ghidra | **12.2** (exact version) | Must match the DB's format version. |
| JDK | **25+** (local uses OpenJDK 27) | **Ghidra 12.2 does NOT bundle a JDK** — you must supply `JAVA_HOME`. |

A pay-by-the-hour 128 GB Linux instance (e.g. Hetzner-class cloud) is sufficient; budget for the
job duration (local runs exceeded 12 h without finishing; on 128 GB expect comparable or faster —
plan for 24–48 h of instance time to be safe).

---

## 2. Artifact manifest (what to transfer, with checksums)

All paths below are on the **local** machine (`~/Projects/marauders/`). Verify each transfer with
`sha256sum`.

| # | Artifact | Local path | Size | sha256 |
|---|---|---|---|---|
| 1 | **Analyzed DB (the key artifact)** | `ghidra-12.2-scratch/marauders122.gpr` + `ghidra-12.2-scratch/marauders122.rep/` | **4.4 GB** | the DB is idle (stage135 killed 2026-12-20); verify a transferred copy against Proton Drive with `rclone check` — see §2.1 |
| 2 | Ghidra 12.2 distro | `ghidra-12.2-dl/ghidra_12.2_PUBLIC_20261016.zip` | 569,712,708 B | `2c2cd776db3c1f6a097ba418922378ac3649cadd5e844a6f5f088ae628a7be67` |
| 3 | Executor script | `scripts/ghidra-query/share/Fix122.java` | 9,271 B | `d94c1e76b60f39d4f18a5c64c292a5d20a3f918622db4c88b5c14089a3c6d995` |
| 4 | Param file (template — adjust paths) | `exe-re-specs/disasm/.fix122-ae8d20-24h-params.json` | 368 B | `4124717cc03638ca77def7b475ca32522643acd8abd6ad139c7b808ff2790ce5` |
| 5 | Target exe (for verification only — **not** needed to decompile once you have the DB) | `…/PHtest/RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe` | 245,972,992 B | `eae97d2fc03db25e72e4e61e009039d03346c0c2e5b869eda0612942cf281b28` |

The exe's sha256 maps to Ghidra program name **`target-eae97d2fc03d`** (first 12 hex digits). The
DB is self-contained (program bytes live inside `.rep/idata/`), so **#1 alone is sufficient** to
decompile; #5 is only to confirm you grabbed the right binary.

### 2.1 Where these artifacts live — read this first if you came from the GitHub fork

| Artifact | On the fork? | How to get it |
|---|---|---|
| This runbook, `Fix122.java`, param files, all slices + tracker | **Yes** — clone the `reverse-engineering` branch | already in hand |
| Ghidra 12.2 distro (#2) | No (public software) | download the identical public release; verify sha256 |
| **Analyzed DB (#1, 4.4 GB)** | **No** (too big/churny for git) | **On Proton Drive** (uploaded 2026-12-21): `protondrive:Marauders-RE/ghidra-12.2-scratch/`. Ask the owner for Drive access — see `PROTON-DRIVE-README.md` in that folder — then `rclone copy` it. Stale `.lock*` files are excluded; Ghidra recreates them on first open. Direct scp/rsync from the owner also works. Fallback: re-import the exe per §3.1 (costs hours) |
| Target exe (#5) | **No** — copyrighted game file (team rules keep game files out of repos) | the owner's copy matches sha256 `eae97d2f…`; if you own Marauders on Steam, pull the identical binary from your own install and verify the checksum |

In short: **everything runnable is on the fork; the analyzed DB (#1) is on Proton Drive; the game
exe (#5) comes from the owner or your own Steam install.**

---

## 3. Set up the target machine

### 3.1 Copy the analyzed DB — **only when it is idle**

The DB (`ghidra-12.2-scratch/marauders122`) is a Ghidra project repository. **Do not copy it while
a Ghidra job holds it** — a torn copy is inconsistent and may fail to open.

- **As of 2026-12-21 the lock is FREE** (stage135 was halted and killed 2026-12-20; no Ghidra job
  holds the DB). Still verify before copying: `pgrep -af analyzeHeadless` returns nothing and no
  `decompile` child process is running.
- Copy the **whole project**: `marauders122.gpr` **and** the `marauders122.rep/` directory. Do
  **NOT** copy `marauders122.lock` / `.lock~` (lock files — the VPS makes its own).
- After copying, **compute `sha256sum` of the `.rep` tree on the VPS** and record it (this is the
  real transfer checksum; do it there, not locally).
- **Alternative if you must start before stage135 frees up:** the original `ghidra-db` (12.1.4) is a
  separate, older copy — Ghidra 12.2 will auto-upgrade it on first open. Only use this if the
  scratch copy isn't available; prefer the 12.2-native scratch.
- **Last-resort fallback (no DB transfer):** re-import the exe on the VPS
  (`analyzeHeadless <proj> -import <exe>`) and let it analyze — but that costs **hours** of
  analysis on the VPS. The DB copy avoids this entirely.

### 3.2 Install Ghidra + JDK

```bash
# JDK 25+ (example: OpenJDK 27). Ghidra 12.2 ships NO JDK — this is mandatory.
sudo apt install openjdk-27-jdk   # or your distro's equivalent; verify: java -version

# Ghidra 12.2 — either upload artifact #2, or download the identical public release
unzip ghidra_12.2_PUBLIC_20261016.zip -d ~/ghidra      # -> ~/ghidra/ghidra_12.2_PUBLIC
sha256sum ~/ghidra/ghidra_12.2_PUBLIC_20261016.zip      # must match #2 above
```

### 3.3 Lay out the project + executor

```bash
mkdir -p ~/marauders/{db,scripts/ghidra-query/share}
# place the copied DB so that ~/marauders/db/marauders122.gpr and .../marauders122.rep/ exist
cp Fix122.java ~/marauders/scripts/ghidra-query/share/
sha256sum ~/marauders/scripts/ghidra-query/share/Fix122.java   # must match #3
```

### 3.4 Write the VPS param file

Copy artifact #4 and **adjust `out` + `recovery_out` to VPS paths**. Use a **FRESH**
`recovery_out` (Fix122's `FileWriter` has no append — reusing a shard wipes banked records).

```json
{
  "queries": ["0x141ae8d20"],
  "out": "/root/marauders/stage-ae8d20-vps.json",
  "recovery_out": "/root/marauders/decomp-recovery-ae8d20-vps.jsonl",
  "timeout_min": 60,
  "fn_timeout_secs": 172800,
  "process_timeout_secs": 172800,
  "payload_mb": 1024
}
```

**Timeout gotchas (verified from Fix122 source):**
- `timeout_min` is **inert** when `fn_timeout_secs` is set — ignore it.
- Effective budget = **min(`fn_timeout_secs`, `process_timeout_secs`)** — set both to the same
  value or the smaller one binds. Above uses 172800 s (48 h) for headroom; on 128 GB it should
  finish well inside that.
- `fn_timeout_secs` is **per-function**; with a single query it is effectively the whole budget.
- `payload_mb` must stay **≤ 2000** (2048 overflows 32-bit MB→bytes and makes *every* decompile
  fail instantly). 1024 is the safe value.

---

## 4. Run the decompile

**Run it inside `tmux`/`screen` (or `nohup`)** — an SSH disconnect must NOT kill the job, and a
huge decompile **cannot resume** (kill = start over from zero).

```bash
tmux new -s ae8d20
JAVA_HOME=/usr/lib/jvm/java-27-openjdk \
GHIDRA_HEADLESS_MAXMEM=12G \
CRAFT_FIX122_PARAMS=/root/marauders/params-ae8d20.json \
~/ghidra/ghidra_12.2_PUBLIC/support/analyzeHeadless \
  ~/marauders/db marauders122 \
  -process target-eae97d2fc03d -noanalysis \
  -scriptPath ~/marauders/scripts/ghidra-query/share \
  -postscript Fix122.java \
  > ~/marauders/stage-ae8d20-vps.log 2>&1
# detach: Ctrl-b d   ·   reattach: tmux attach -t ae8d20
```

Notes:
- `GHIDRA_HEADLESS_MAXMEM` caps **only the Ghidra JVM** (which uses <1 GB). The native `decompile`
  subprocess is a **separate, unconstrained** process — that's the one eating ~86 GB. The env var
  is harmless headroom, not the memory source.
- `-noanalysis` is correct — the DB is already analyzed; you only want the decompile pass.

---

## 5. Monitor + verify

**Monitor** (the decompiler is a separate process; watch its RSS + swap):
```bash
watch -n 60 'pgrep -af "linux_x86_64/decompile"; \
  for p in $(pgrep -f "linux_x86_64/decompile"); do \
    grep -E "VmRSS|VmSwap" /proc/$p/status; done; free -g'
```
True demand = **RSS + VmSwap**. On 128 GB you should see it climb to ~80–90 GB and **stay under
the physical ceiling with swap near 0** (no thrash). If swap starts climbing hard, the working set
is exceeding RAM — note it honestly.

**Verify success** — the job writes a JSONL shard record. It succeeded iff:
```bash
cat ~/marauders/decomp-recovery-ae8d20-vps.jsonl
```
- a record with `"status":"ok"` for `0x141ae8d20`,
- a **non-trivial C char count** (the other monsters were 287k–503k chars; expect similar order),
- the C is **genuine decompiled text** (not an error string).

The log line `-> OK 0x141ae8d20` is necessary but **not sufficient** — confirm the shard record
(a past stage lost a record to a buffer-flush bug; Fix122 now flushes per record, but still verify).

---

## 6. Bank the result (fold back into the repo)

1. Transfer `decomp-recovery-ae8d20-vps.jsonl` back to the local repo
   (`exe-re-specs/disasm/full-decomp/`) and verify its sha256 survived transit.
2. Confirm the record parses + `status=ok` + genuine C (same check as §5).
3. Update coverage: exe **232,874 → 232,875 / 232,886**; monsters **4/5 → 5/5**.
4. Record the **actual wall-clock decompile time** on 128 GB (completes the monster time-set:
   cedc70 ~8 min, c65ac0 ~22 min, b90620 ~7 min, 48f70 ~90 min, ae8d20 = ???).
5. Characterize ae8d20 from the recovered C (expected: the 5th name/registry builder — verify,
   don't assume; see `reference/marauders-five-monsters-name-registries.md`).
6. Fold into `RE-STEP-TRACKER.md`, slice27 §8, and state memory.

---

## 7. Relationship to the local run (do not conflate)

- The **local `stage135`** (24 h, fired 02:17 2026-12-20) was **halted and killed by explicit user
  decision ~11:35 2026-12-20** — the 62 GB machine was unusable during the run (~78–82 GB logical).
  ae8d20 is **not banked** and stays an honest residual; the local run is no longer a "free option"
  unless relaunched (needs user go-ahead).
- The local **monster-watchdog** was stopped at that halt. DLL recovery (stage132/133/134) was run
  separately and is **DONE** — it was not auto-fired by the watchdog.
- The **VPS / 128 GB relocation** below is the path for ae8d20 whenever the user provisions it; the
  DB lock is **free** (stage135 released it when killed).

---

## 8. Gotchas summary

- **JDK is not bundled** with Ghidra 12.2 — supply `JAVA_HOME` (25+). This is the #1 setup failure.
- **Copy the DB only when idle** — a torn copy won't open.
- **FRESH `recovery_out`** every run (FileWriter truncates, no append).
- **`payload_mb` ≤ 2000** (2048 = instant empty-error fail on every function).
- **Effective timeout = min(fn, process)** — set both equal.
- **No resume** — run in tmux/screen; a dropped SSH or OOM kill restarts from zero.
- **`-> OK` in the log ≠ banked** — always confirm the shard record parses with `status=ok` + real C.
- **128 GB is a bet, not a guarantee** — report the working-set trajectory honestly either way.