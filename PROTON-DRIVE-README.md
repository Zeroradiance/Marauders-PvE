# Marauders-RE — Proton Drive folder README

This folder holds the RE artifacts that are **too large for GitHub** (its hard
limit is 100 MiB per file): the six data shards in §3, plus the analyzed Ghidra
database (4.4 GB, only needed for the monster-5 run — §5). Everything else in
the project — decompiled C, slice write-ups, tooling, tracker — lives in the
repo on the `reverse-engineering` branch. The folder layout here **mirrors the
repo paths**: each file goes back exactly where its path says.

**Repo:** `github.com/Zeroradiance/Marauders-PvE` → branch **`reverse-engineering`**
(the mod/launcher work lives on the separate `linux-launcher` branch — not needed for these files).

## 1. Get the repo first

```bash
git clone -b reverse-engineering https://github.com/Zeroradiance/Marauders-PvE.git marauders-re
cd marauders-re
```

The six files below are gitignored, so a fresh clone will NOT have them — that is
expected. Without them the workspace is incomplete (the consistency gate in §4
will fail).

## 2. Get access to this folder

The owner shares this folder one of two ways — check which you have:

**Public share link** (HeartCoded was given one on 2026-12-21): open it in a
browser and download the files, keeping the subfolder structure. **rclone cannot
use anonymous share links** — it needs account access — so for a public link the
web download is the route. The 4.4 GB DB downloads fine through the browser; if
the connection drops, just re-download.

**Shared with your Proton account** (owner shares the folder to your account):
test whether rclone sees it with `rclone lsd protondrive:` — the backend logs
into your account and lists your Drive, so whether a folder shared *with* you
appears depends on Proton/rclone support at the time. If it shows, rclone is the
recommended route (resumable + verifiable):

```bash
rclone config          # create a "protondrive" remote with your Proton account
                       # (backend: protondrive; options username/password)
rclone copy protondrive:Marauders-RE/ ./marauders-re/ --progress -P
```

If rclone doesn't list it, fall back to the web download. Either way, the files
themselves are identical — §3's checksums verify them regardless of route.

## 3. Place + verify the files

| Repo-relative path | Size | SHA-256 | What it is |
|---|---|---|---|
| `pak-extracted/misc/bulk_out/bulkdata_scan_raids.jsonl` | 417 MB | `a2279e98256f30bf82b36b6952eb95cdac735f29c00dd20a08c76e8c5b3b4594` | Bulk scan of raid-related pak data |
| `pak-extracted/levels/payloads_out_v2/payloads.jsonl` | 354 MB | `4884d0cb11e515849ade204ccd8446707ad7cdd2b0ca4009368bdfd1730ecff6` | Level payloads extraction, v2 |
| `pak-extracted/levels/payloads_out/payloads.jsonl` | 354 MB | `7691c2d8a44ecdf499453fb05680301784f9ae41c218de42591828e03c5b2856` | Level payloads extraction, v1 |
| `exe-re-specs/disasm/dll-decomp/libcef.dll/decomp-all-000.jsonl` | 109 MB | `8fdff0e4941f1cdb3158be4633a055d1b7036eb44ec8d8350569101bac3e7317` | Decompiled output, libcef.dll shard 0 |
| `exe-re-specs/disasm/full-decomp/decomp-all-002.jsonl` | 108 MB | `341abbee15e6b07e9b810dc6a12fff35380830f377b48502783cc8fa89d64c5e` | Decompiled output, full-exe shard 2 |
| `exe-re-specs/disasm/dll-decomp/EOSSDK-Win64-Shipping.dll/decomp-all-000.jsonl` | 103 MB | `08bf69d13ab8ad935a2858db9228572729f42f3aa5c4fef4d7788a72c199bba7` | Decompiled output, EOSSDK shard 0 |

Verify from the repo root (paste the block into a file, e.g. `checks.txt`, then
run `sha256sum -c checks.txt` — every line must say OK):

```text
a2279e98256f30bf82b36b6952eb95cdac735f29c00dd20a08c76e8c5b3b4594  pak-extracted/misc/bulk_out/bulkdata_scan_raids.jsonl
4884d0cb11e515849ade204ccd8446707ad7cdd2b0ca4009368bdfd1730ecff6  pak-extracted/levels/payloads_out_v2/payloads.jsonl
7691c2d8a44ecdf499453fb05680301784f9ae41c218de42591828e03c5b2856  pak-extracted/levels/payloads_out/payloads.jsonl
8fdff0e4941f1cdb3158be4633a055d1b7036eb44ec8d8350569101bac3e7317  exe-re-specs/disasm/dll-decomp/libcef.dll/decomp-all-000.jsonl
341abbee15e6b07e9b810dc6a12fff35380830f377b48502783cc8fa89d64c5e  exe-re-specs/disasm/full-decomp/decomp-all-002.jsonl
08bf69d13ab8ad935a2858db9228572729f42f3aa5c4fef4d7788a72c199bba7  exe-re-specs/disasm/dll-decomp/EOSSDK-Win64-Shipping.dll/decomp-all-000.jsonl
```

## 4. Prove the workspace is consistent (doc-check)

The repo ships its own consistency gate — it parses every saved-C shard (including
these six), checks coverage arithmetic, index completeness, evidence citations,
and gitignore hygiene. Build + run it from the repo root:

```bash
cd scripts/doc-check && cargo build --release && cd ../..
env -u LD_LIBRARY_PATH scripts/doc-check/target/release/doc-check .
```

**Expected result on a correctly placed tree:** exit 0, **0 FAIL, 2 WARN,
1 INFO** (the two WARNs are adjudicated: a truncated legacy record that is fully
banked elsewhere, and the six push-hazard files themselves; the INFO is an
annotated never-written evidence file). Any FAIL means a file is missing,
misplaced, or corrupted — re-check §3.

Report lands at `exe-re-specs/disasm/doc-check-report.json` (generated, gitignored).

## 5. The analyzed Ghidra DB (monster-5 run)

`ghidra-12.2-scratch/` (4.4 GB) is in this folder too — the analyzed exe database
the decompiler reads when running the monster-5 / ae8d20 job. Pull it the same
way as the shards above (`rclone copy protondrive:Marauders-RE/ ./marauders-re/`
grabs everything, or target the subfolder). You only need it for that run; the
rest of the workspace doesn't use it. The stale `.lock*` files are deliberately
not included — Ghidra recreates them on first open. Full steps:
`exe-re-specs/disasm/ae8d20-relocation-runbook.md` §2.1.

## 6. What is NOT in this folder

- **Everything else** is in the repo already — nothing to pull.
- **The game exe** (needed only to confirm you have the right binary — the DB is
  self-contained) is a copyrighted game file, kept out of repos and Drive by team
  rule. If you own Marauders on Steam, pull the identical binary from your own
  install and verify it against the checksum in the runbook §2.1.
- Local copies of these files stay at the paths above on the owner's machine;
  if any of them ever changes, the owner re-uploads it and updates this README
  plus `PROTON-DRIVE-MANIFEST.md` in the repo.