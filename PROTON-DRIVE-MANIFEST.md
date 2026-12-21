# Proton Drive manifest — files too large for GitHub

GitHub rejects any single file over 100 MiB. These six RE artifacts exceed that
limit, so they live on **Proton Drive** (connected via rclone) instead of in
this repo. They are listed here so nothing is ever lost track of: what they
are, how big they are, and where their local copy sits.

| File (local path) | Size | What it is |
|---|---|---|
| `pak-extracted/misc/bulk_out/bulkdata_scan_raids.jsonl` | 417 MB | Bulk scan of raid-related pak data |
| `pak-extracted/levels/payloads_out_v2/payloads.jsonl` | 354 MB | Level payloads extraction, v2 |
| `pak-extracted/levels/payloads_out/payloads.jsonl` | 354 MB | Level payloads extraction, v1 |
| `exe-re-specs/disasm/dll-decomp/libcef.dll/decomp-all-000.jsonl` | 109 MB | Decompiled output, libcef.dll shard 0 |
| `exe-re-specs/disasm/full-decomp/decomp-all-002.jsonl` | 108 MB | Decompiled output, full-exe shard 2 |
| `exe-re-specs/disasm/dll-decomp/EOSSDK-Win64-Shipping.dll/decomp-all-000.jsonl` | 103 MB | Decompiled output, EOSSDK shard 0 |

Total: ~1.4 GB.

**Status: UPLOADED + VERIFIED 2026-12-21.** All six files are on Proton Drive
under **`protondrive:Marauders-RE/`** (rclone remote `protondrive`), mirroring
the repo paths above, and each was verified byte-for-byte against its local
copy (total 1,520,143,518 bytes ≈ 1.42 GiB). Local copies remain at the
original paths; if any of these files change, re-upload the changed one with
`rclone copy <path> protondrive:Marauders-RE/<dir>/`.

**Pull instructions for contributors:** the Drive folder carries a `README.md`
(committed here as [PROTON-DRIVE-README.md](PROTON-DRIVE-README.md)) — how to
get access, download, place the files at their repo paths, verify them with
SHA-256, and prove the workspace with the `doc-check` gate. Keep the two copies
in sync when anything changes.

**Also out-of-band (not in this repo at all):** the Ghidra databases and
scratch trees (`ghidra-db`, `ghidra-db-dlls`, `ghidra-12.2-*`, `ghidra_12.3_DEV`,
`.ghidra-cache/`, `pak-test/` 21 GB) — regenerable tooling state, excluded via
`.gitignore`. If a backup of those is ever wanted, Proton Drive is the place.

**Related repos:**
- Mod/launcher code: `github.com/Zeroradiance/Marauders-PvE` (branch `linux-launcher`)
- UE4 parser source: `github.com/selouslabs/ue4parse` (private)