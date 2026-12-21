# Slice 18 — DLL Deep Pass (inventory + roles + self-host relevance)

**Target:** all 53 DLLs in the install — what each is, which are game-specific vs engine/third-party, and what
matters for self-hosting/modding.
**Status:** inventoried + role-characterized, consolidating the network RE assessment's DLL coverage into one
place. This is the **re-dlls pillar's** foundation.

> **UPDATE (2026-12-19) — §3's "on-demand only" framing is SUPERSEDED.** The full-decomp directive covers the
> DLLs too: a full saved-C DecompAll sweep of all **50 unique DLLs** (53 files deduped by sha256) is now
> **RUNNING** via the Rust driver `scripts/dll-sweep/` (two-phase import+analyze then DecompAll, separate Ghidra
> project `ghidra-db-dlls`, output `disasm/dll-decomp/<name>/`, manifest `disasm/dll-manifest.json`, log
> `disasm/dll-sweep.log`). Tracked as **Phase 6** in `RE-STEP-TRACKER.md`. The role/self-host mapping below
> (§1–2) remains valid and is unchanged; §3's "not on the critical path / on-demand only" rationale is retired —
> the per-DLL disassembly is being done in full, not deferred.

**Method:** 100% read-only. Install survey (`find`/`stat`) + network RE assessment (§1, §10, §12, §15).

---

## 1. Full DLL inventory (53 total, by role)

### 1.1 Game-specific / backend DLLs (the self-host-relevant set)

| DLL | Size | Role | Self-host relevance |
|---|---|---|---|
| `nakama-cpp.dll` | 5.4 MB | **Nakama client** (Heroic Labs) — accounts/Steam auth, stash/inventory KV, custom RPCs, realtime socket. Over WinHTTP. **ALIVE** (returns real Nakama error JSON) | **Drop-in replacement target** — open-source `heroiclabs/nakama` server; client already speaks Nakama. The #1 self-host piece |
| `pgos_client.dll` | 21.1 MB | **Tencent PGOS client** — crew/social/matchmaking UI, own sockets + TLS, CEF web views (Slice 16) | **Bypass/replace** — proprietary; PvE mod swaps `pgos_config.ini` → 127.0.0.1 |
| `aws-cpp-sdk-dynamodb.dll` | 2.4 MB | AWS DynamoDB client (GameLiftFramework) | Replace/stub — DynamoDB is the game's data store |
| `aws-cpp-sdk-gamelift.dll` | 2.7 MB | AWS GameLift client (session orchestration) | Replace/stub — GameLift is the match/session layer |
| `aws-cpp-sdk-lambda.dll` + `aws-cpp-sdk-core.dll` | — | AWS Lambda + core (GameLiftFramework) | Replace/stub |
| `vivoxsdk.dll` | 12.2 MB | **Vivox voice** (`mtu1xp.api.vivox.com`) — in-game voice chat | Optional — voice; Win64-only (unavailable on Linux host). Bypass or replace |
| `sentry.dll` | 0.5 MB | **Sentry.io** error/crash telemetry (Slice 15) | Disable/redirect for self-host |
| `EOSSDK-Win64-Shipping.dll` | 19.8 MB | Epic Online Services SDK — **integrated for online-services features** (the exe embeds ~1,036 EOS error/status codes: auth-failed / banned / cooldown / heartbeat). **NOT "inert/never used"** — that earlier label was an overclaim (corrected 2026-12-20 after the user challenged it; the exe's own string dump disproves it). Bypassed *in context* by offline/PvE/self-host (no connection to Epic's backend; game matchmaking is PGOS→localhost), not "never integrated". Whether specific funcs execute is unprovable statically — Denuvo packs the import table (imports resolve at runtime); only runtime observation would show it. | Online-services SDK — matters only if online-feature parity is wanted; offline/PvE path bypasses it |
| `turbojpeg.dll` | 0.7 MB | JPEG decode (libjpeg-turbo) | Utility — image decoding, no backend role |

### 1.2 The `aws-c-*` CRT stack (11 DLLs in `RaidGame/Binaries/Win64`)
`aws-c-auth`, `aws-c-cal`, `aws-c-common`, `aws-c-compression`, `aws-c-event-stream`, `aws-checksums`,
`aws-c-http`, `aws-c-io`, `aws-c-mqtt`, `aws-crt-cpp`, `aws-c-s3` — the **AWS CRT (C runtime) foundation** the
aws-cpp-sdk DLLs sit on. All backend-support; replaced/stubbed together with the SDK DLLs for self-host.

### 1.3 Engine / third-party DLLs (not game-specific)
- **PhysX/Apex (10+):** `PhysX3*.dll`, `APEX_*.dll`, `NvCloth_x64.dll` — engine physics/cloth (Slice 14).
- **CEF3 (6):** `libcef.dll`, `chrome_elf.dll`, `d3dcompiler_4x.dll`, `libEGL/libGLESv2` — Chromium Embedded
  (web views, used by PGOS UI + in-game browser widget).
- **Audio:** `xaudio2_9redist.dll`, `libogg_64.dll`, `libvorbis*.dll` — engine audio codecs (Slice 13).
- **Steam:** `steam_api64.dll`, `steamclient64.dll` — Steamworks (auth, overlay).
- **Perf/debug:** `tbb.dll`, `tbbmalloc.dll` (Threading Building Blocks), `tier0_s64.dll`, `vstdlib_s64.dll`
  (Source-engine debug), `dbghelp.dll`, `embree.2.14.0.dll` (raytracing), `GFSDK_Aftermath_Lib.x64.dll` (NVIDIA).
- **Vorbis/Ogg/DbgHelp/XAudio2** — engine media/debug.

## 2. How the DLLs fit the self-host picture (consolidated)

The self-host target architecture (network assessment §13) maps onto the DLL set:

1. **Nakama (`nakama-cpp.dll`)** → run real open-source `heroiclabs/nakama` (Docker) or a Rust `nakama-lite`;
   the client already speaks the protocol. Custom RPCs (`masterstartfunction`) become Nakama modules. **Caveat:**
   stock Steam auth needs a Steam Web API key for app 1789480 (not owned) — but the client does *not* verify JWT
   signatures, so a small auth patch covers a private deployment.
2. **PGOS (`pgos_client.dll`)** → bypass (mod already does: config → 127.0.0.1, crews/matchmaking in Lua).
3. **AWS (`aws-cpp-sdk-*`, `aws-c-*`)** → DynamoDB/GameLift/Lambda replaced or stubbed by the local backend.
4. **The redirect mechanism** — `pvenet.dll` (Slice 17) rewrites the **WinHTTP import table** in every loaded
   module (`*.nakamacloud.io` → 127.0.0.1:7350, other hosts → `/_ext/<host>/<path>`, TLS dropped), re-scanning
   every 3 s. This is how the client is pointed at a local server **without patching the Denuvo-protected exe**.
5. **Voice/telemetry/EOS** — Vivox (optional/bypass), Sentry (disable), EOS (inert) — none block self-host.

## 3. Why no deeper native DLL RE is on the critical path

The DLLs are **well-understood third-party SDKs** (Nakama, AWS, PGOS, Vivox, Sentry, EOS) — their *protocols*
are either open (Nakama) or already bypassed (PGOS) or inert (EOS). The game-specific logic lives in the **exe +
paks** (Slices 6–16), not in these DLLs. A deeper per-DLL disassembly would only matter if:
- re-implementing a *specific* proprietary protocol (PGOS — not needed, bypassed), or
- confirming an exact import/redirect surface (pvenet already characterizes this).

So the DLL deep pass is **complete at the role/inventory level**; per-DLL disassembly is on-demand only.

## 4. DLL saved-C accounting + honest residual (the 19 engine/third-party functions)

**Correction (2026-12-20, verification pass):** the earlier "DLL side 100% recovered / the 32 former failures
were the only gap" claim was an **overclaim**. The Phase 6 sweep actually produced **51 non-ok entries
(41 failed + 10 timeout) across 9 DLLs**. T1's runbook scoped recovery to the 3 **game-relevant** DLLs
(pgos_client 7, steamclient64 2, libcef 23 = 32) — those are recovered, all `status=ok`. The other
**19 functions across 6 engine/third-party DLLs remain unrecovered.**

**Accurate DLL figure: 584,749 / 584,754 functions saved-C (99.999%); residual 5** — updated 2026-12-20 (evening).
(sweep ok 584,703 + T1-recovered 32 = 584,735; **+ 12 recovered in stages 136–141** = 584,747;
**+ 2 EOSSDK forced-merge recovered on Ghidra 12.3_DEV (R3, the #9700 fix)** = 584,749;
584,754 − 584,749 = 5.) The 5 residual = **embree ×3** (all timeout — **stage137 COMPLETE**: fn-1 + fn-2 + fn-3
each hit the 2-hour cap; confirmed residual, will not bank) **+ d3dcompiler_47 memory-range ×1
+ d3dcompiler_43 process-died ×1** (both likely-hard, with recovery paths). The 2 EOSSDK forced-merge — the
last known-bug failures — are now **✅ RECOVERED on 12.3_DEV** (Ghidra #9700 fix built from master); they are
no longer failures and were never structural walls.

### 4.1 The 19 residual functions (per-DLL, error class, recovery path → **result, stages 136–141 2026-12-20**)

| DLL | Function | Error class | Recovery path → **result** |
|---|---|---|---|
| EOSSDK-Win64-Shipping.dll | FUN_18005d870, FUN_18005f870, FUN_18006638a, FUN_180cbabd0, FUN_180cbaefc, FUN_180cc9010, FUN_180cc9508 (7) | varnode-hash | 12.2 fixes this class → **✅ RECOVERED 7/7** (stage136, all `status=ok`, 17–135 KB each) |
| EOSSDK-Win64-Shipping.dll | FUN_1806f1230, FUN_1807198c0 (2) | forced-merge intersection | **✅ RECOVERED 2/2 on Ghidra 12.3_DEV (R3)** — the **known upstream bug Ghidra #9700** (x86-64, 16-byte RDX:RAX return trigger), fixed on master but **not in released 12.2**. Built 12.3_DEV from master (carries the #9700 fix) and both decompiled OK (11,005 + 20,423 chars; `decomp-recovery-12.3.jsonl`, ok=2 fail=0). EOSSDK now **9/9**. **Not a structural wall** — confirmed recoverable. |
| embree.2.14.0.dll | FUN_1808991f0, FUN_18089e3a0, FUN_1808b6500 (3) | timeout | Raised `fn_timeout_secs` (7200s) → **❌ STILL FAILS (stage137 COMPLETE)**: fn-1 `FUN_1808991f0`, fn-2 `FUN_18089e3a0`, and fn-3 `FUN_1808b6500` **each hit the 2-hour cap** (`process: timeout`; `stage137-12.2-recovery.json` ok=0 fail=3). Confirmed residual — these exceed even a 2-hour budget; an honest decompiler limit on huge vendor functions. Intel ray-tracing library, zero game code; banked as documented residual |
| d3dcompiler_47.dll | FUN_180002f00 | response-buffer | Fix122 payload cap (1024 MB) → **✅ RECOVERED** (stage138, 88,667 chars / 27 s) |
| d3dcompiler_47.dll | FUN_180205f80 | timeout | Longer per-fn budget → **✅ RECOVERED** (stage138, 720,810 chars / 117 s) |
| d3dcompiler_47.dll | FUN_1800c2450 | memory-range beyond end of address space | **❌ STILL FAILS** (`Trying to construct memory range beyond end of address space`) — matches the "possibly a genuine disasm boundary (reference past image end)" prediction; attribute honestly as likely non-statically-recoverable |
| d3dcompiler_43.dll | FUN_1011d4b0 | timeout | Longer per-fn budget → **✅ RECOVERED** (stage139, 273,715 chars / 78 s) |
| d3dcompiler_43.dll | FUN_101c68b0 | decompiler process died | **❌ STILL FAILS** (`Decompiler process died`) — d3dcompiler_43 is **not** packed, so this needs investigation (OOM vs. other); runbook R2/R3 path |
| APEX_Destructible_x64.dll | FUN_18009b8a0 | response-buffer | Fix122 payload cap → **✅ RECOVERED** (stage140, 290,537 chars / 55 s) |
| dbghelp.dll | FUN_103002ba0 | response-buffer | Fix122 payload cap → **✅ RECOVERED** (stage141, 94,744 chars / 30 s) |

**Result summary (updated 2026-12-20 evening):** **14 of 19 RECOVERED** (verified shard records, `status=ok`,
genuine C): **EOSSDK ×9** (7 varnode on 12.2 + 2 forced-merge on 12.3_DEV via the #9700 fix), d3dcompiler_47 ×2,
d3dcompiler_43 ×1, APEX ×1, dbghelp ×1. **Residual 5**: embree ×3 (all timeout — **stage137 COMPLETE**: fn-1 + fn-2 + fn-3
each hit the 2-hour cap; confirmed residual) + d3dcompiler_47 memory-range ×1 (likely genuine boundary) + d3dcompiler_43
process-died ×1 (investigate). The ~15 "proved recoverable" prediction held for every varnode/buffer/timeout/
bug-fix function attempted; the only survivors are the predicted-hard classes + the embree timeouts. **None are
packed-section walls.**

### 4.2 Recovery staging (user-approved 2026-12-20: "Correct docs + recover the 19")

Recovery of the 6 DLLs ran as **stages 136–141** (one per DLL) on the `ghidra-12.2-dlls-scratch` copy of
`ghidra-db-dlls`, Ghidra 12.2 + JDK 27, `GHIDRA_HEADLESS_MAXMEM=12G`, Fix122 per-record flush. **Done
2026-12-20: 14/19 banked** — later split across two parallel 12.2 DB lanes (RAM gate passed) plus the
EOSSDK forced-merge pair on a Ghidra 12.3_DEV built from master via the #9700 fix. Counts folded into
the tracker + this section (§4.1) + memory; the DLL figure is **final at 584,749/584,754**, with honest
per-function attribution for the 5 that stayed failed (§4.1 table).

**Self-host relevance of the 19:** all 6 DLLs are engine/third-party, none is game logic. EOSSDK is an
**online-services SDK integrated for Epic online features** (not "inert" — see §1.1 correction: the exe
embeds ~1,036 EOS error codes); its online code paths are *bypassed* by offline/PvE/self-host (no Epic
backend connection; matchmaking is PGOS→localhost), not "never integrated". embree = Intel raytracing;
d3dcompiler_43/47 = Microsoft D3D shader compiler; APEX_Destructible = PhysX/Apex destruction; dbghelp =
Windows debug helper. So the residual does **not** block self-hosting — but per the standing recoverability
rule it is listed here with paths, never labeled "optional" or "we don't need it".

## Open items (Slice 18)
- **`nakama-cpp.dll` protocol detail** — if building `nakama-lite`, the exact RPC/socket surface (the network
  assessment §14 already designs the nakama-lite data model; this DLL is the client reference).
- **`pvenet.dll`/`pvepatch.dll`** — the mod's own DLLs (not in the clean install); their IAT-redirect mechanics
  are the self-host plug point (Slice 17).
- **Vivox voice protocol** — only if voice is wanted in a self-host (otherwise bypass).