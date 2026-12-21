# Slice 29 — Cross-Reference / Understanding Pass (T6, consolidation)

**Scope:** tie every RE stream into one coherent model — the exe's native game logic ↔ the pak-extracted
content/blueprint surface ↔ the DLL backend layer ↔ the self-host backend target. This is the T6 board row:
the understanding pass that makes the individual slices (2–28) readable as *one* picture instead of 28
separate documents. It also (a) corrects the stale status column in `SUBSYSTEM-MAP.md` (regenerated this
pass, see §2), (b) ties the T1 recovered DLL C back to slice18's role table with symbol evidence (§3),
(c) ties slice28's naming survey into the model (§4), and (d) restates the honest residuals with their
recovery paths (§7).

**Method:** consolidation of existing slices + the T1/T3 evidence already in this repo. No new Ghidra runs,
no new decompiles. Every claim below cites the slice or evidence file it comes from.

**Status of the whole effort at this pass:**

| Surface | Coverage | Evidence |
|---|---|---|
| exe game logic | downward closure, 0 gaps (5,302 `FUN_14*` decompiled, 7 attributed failures) | slice26 §7a |
| exe total | 232,874 / 232,886 saved-C (99.99%); residual 12 = FUN_141ae8d20 parked (~86GB working set vs 62GB box) + 11 Denuvo `.xcode` fragments (static wall) | slice27 |
| DLLs | Phase 6 sweep of 50 unique DLLs + T1 failure-recovery 32/32 (pgos_client 7/7, steamclient64 2/2, libcef 23/23) + T1b engine/third-party recovery **14/19** → **584,749/584,754 (99.999%) saved-C**; residual **5** (embree 3 timeout-confirmed, d3dcompiler_47 1 memory-range, d3dcompiler_43 1 process-died) with recovery paths in slice18 §4 — **lane CLOSED** | slice18 UPDATE note + §4; `disasm/dll-decomp/*/decomp-recovery-*.jsonl` |
| paks | fully extracted: 53,383 `/Game/` object paths, 10,174 BP functions, 259 `/Script/` classes, 177,051-name census | pak-extracted + SUBSYSTEM-MAP.md |
| backend protocols | Nakama (slice2), matchmaking flow (slice3), join-bounce gate (slice4), SIGIS REST (DISASM-EVIDENCE §1–§8), AWS WS URLs (slice19) | as cited |

---

## 1. The unified model — how it all fits together

Marauders is a UE 4.26 multiplayer extraction shooter whose *client* is one stripped, Denuvo-AC-protected
exe; its *content* is pak-asset blueprints; its *online services* are a stack of third-party SDK DLLs; and
its *match/session/data* layer is AWS + Nakama + Tencent PGOS. The four layers interlock at exactly the
seams documented below:

```
┌─────────────────────────── CLIENT (this repo's RE target) ───────────────────────────┐
│                                                                                      │
│  RaidGame-Win64-Shipping.exe (246MB, UE 4.26)                                       │
│  ├─ native game logic: 5,302 FUN_14* game functions, 0 downward gaps (slice26 §7a) │
│  │   └─ RaidGame pillar: lifecycle (slice20), replication (slice21),               │
│  │      combat (slice22), AI (slice23), callgraph sweep (slice24)                   │
│  ├─ 3,886 UE classes in type metadata; 258 of them cross-ref pak /Script classes   │
│  ├─ 1,929 unique Class::method name anchors survive in assertion strings (slice28) │
│  └─ RHI: D3D11RHI + D3D12RHI + RDG all present (slice28 §7 → T9 open question)     │
│                                                                                      │
│  paks (content): 53,383 /Game/ objects, 10,174 BP funcs, 259 /Script classes        │
│  ├─ BP funcs bridge to exe: 327 pak BP names appear verbatim as exe strings         │
│  ├─ sounds bridge via meta/Cue names + asset registry (pak-exe-cross-reference)     │
│  └─ names_census (177,051) = UE4 serialization schema for the pak assets            │
│                                                                                      │
│  DLL backend layer (53 files, 50 unique — slice18):                                 │
│  ├─ nakama-cpp.dll   → accounts/stash/RPCs/realtime  ← the #1 self-host piece       │
│  ├─ pgos_client.dll  → crew/social/matchmaking      ← bypass via pgos_config.ini    │
│  ├─ aws-cpp-sdk-*    → DynamoDB/GameLift/Lambda     ← replace/stub                  │
│  ├─ vivoxsdk.dll     → voice (optional)            sentry.dll → telemetry (disable) │
│  ├─ steamclient64.dll→ Steam auth/friends          libcef.dll → CEF3 web views      │
│  └─ EOSSDK-Win64-Shipping.dll → loaded but inert (slice15 triage)                   │
│                                                                                      │
│  pvenet.dll (the PvE mod's own): rewrites WinHTTP IAT in every loaded module →      │
│  127.0.0.1, rescan every 3s — points the client at a local server WITHOUT patching  │
│  the Denuvo-protected exe (slice17). This is the self-host plug point.              │
└──────────────────────────────────────────────────────────────────────────────────────┘
                                     │  Nakama protocol / HTTP / WS
                                     ▼
┌─────────────────────────── SELF-HOST BACKEND (user's end goal) ──────────────────────┐
│  heroiclabs/nakama (open source) or Rust nakama-lite — client already speaks the    │
│  protocol (slice2); custom RPCs (masterstartfunction) become Nakama modules; stock   │
│  Steam auth needs a Web API key the project doesn't own, but the client does NOT     │
│  verify JWT signatures → small auth patch covers a private deployment (slice18 §2).  │
│  Rust client-server backend for friends' PvE = this layer, informed by every slice.  │
└──────────────────────────────────────────────────────────────────────────────────────┘
```

The one-sentence version: **the exe decides how the game plays (native C++), the paks decide what the game
is made of (blueprints/content), the DLLs decide where it phones home (backend SDKs), and pvenet.dll is the
single redirect seam that lets a self-hosted backend replace all of that phoning-home without touching the
protected exe.** Every layer below has been RE'd to the depth its self-host role requires.

## 2. Per-subsystem state refresh (correcting SUBSYSTEM-MAP.md)

`SUBSYSTEM-MAP.md`'s status column was **stale**: it marked all `GAME:` buckets "PENDING (modding
priority)" even though the gameplay pillars slice20–24 had deep-RE'd them, and it predated slice15's
triage of the Sentry/Turret and Loot buckets. This pass fixed `scripts/subsystem_map.rs` (stale
`/tmp/exe_s16.txt` input path → repo path; stale `functions.jsonl` / `names_census.jsonl` paths → their
current `pak-extracted/…/*_out/` locations; status logic → honest per-bucket strings) and **regenerated
the map 2026-12-20**. All totals are unchanged (3,886 exe classes / 776 member names / 259 pak classes /
53,383 /Game objects / 10,174 BP funcs / 258 exe∩pak) — only the status column and legend changed.

Refreshed status, per bucket, with the slice that establishes it:

| Bucket | Classes | Real state | Established by |
|---|---|---|---|
| GAME:RaidGame (gameplay) | 147 exe + 10,169 BP | **DEEP-RE COMPLETE** | slice20 (lifecycle), slice21 (replication), slice22 (combat), slice23 (AI), slice24 (callgraph sweep) |
| GAME:OTHER (A* actors) | 401 | **COVERED** — game-logic downward closure 0 gaps | slice24 + slice26 §7a |
| GAME:SIGISPlugin | 40 exe + pak module | **DONE** (disasm-verified) | DISASM-EVIDENCE §1–§8 |
| GAME:PgosWeaver (PGOS/launcher) | 567 exe + pak module | **PARTIAL** — t17os auth traced; pgos_client.dll C now recovered; Pgos* names mapped | slice16 + T1 + slice28 §4–§5 |
| GAME:Turrets/Sentries | 10 | **TRIAGED** — these are Sentry.io telemetry classes, not gameplay turrets | slice15 |
| GAME:Loot/Inventory | 1 | **TRIAGED** — 1 editor class; actual loot logic is pak BP + Raid* natives | slice15 + slice20–23 |
| ENGINE:* (11 buckets) | ~2,700 | **CATALOGED** — family-characterized; individually decompilable on demand | slice26 §7b |

Two honesty notes on the buckets:
- The `Turrets/Sentries` and `Loot/Inventory` labels are **prefix-rule artifacts** of the classifier
  (`class_bucket` in subsystem_map.rs matches on substrings like "Sentry"/"Turret"/"Loot"). slice15
  triage resolved what those classes actually are. The map now says so; the classifier rules are left
  alone deliberately (they are data-grounded inventory, not claims about gameplay).
- "COVERED" for GAME:OTHER means the game-logic frontier is closed per slice26 §7a — it does **not** mean
  all 401 actors were individually spec'd; it means the callgraph sweep + downward closure account for
  them. Recovery path for per-actor depth: they are in the 99.99% saved-C DB, decompile-on-demand.

## 3. DLL roles ← recovered C (T1 evidence confirms slice18)

slice18 characterized the DLLs by role from inventory + protocol behavior. The T1 failure-recovery pass
(Ghidra 12.2 + JDK 27, `ghidra-12.2-dlls-scratch`, Fix122 per-record flush) recovered the 32 functions
that had failed in the Phase 6 sweep, and the recovered C now **confirms each role with symbol evidence**:

| DLL | Recovered-C evidence | Confirms slice18 role |
|---|---|---|
| `pgos_client.dll` (7/7) | `pgos::client::CMatchmakingRaw::Impl::{AcceptMatchedBattle, CancelMatchmaking, RejectMatchedBattle, RejectMatchmaking}`; `rds::foundation::ThreadPool::InitWorkThreads`; ticket_id/reason strings | "Tencent PGOS client — crew/social/matchmaking" — the recovered matchmaking entry points tie directly to slice28 §5's 218 `PgosClientAPI*` endpoints (same surface seen from both sides) |
| `steamclient64.dll` (2/2) | `IClientFriends`; `OpenClanChatWindowInSteam` / `CloseClanChatWindowInSteam` / `IsClanChatWindowOpenInSteam` / `GetFriendSteamLevel`; `steammessages_clientserver.proto` / `.pb.cc` | "Steamworks (auth, overlay)" — friends/clan-chat/social surface, Steam's own clientserver protobufs embedded |
| `libcef.dll` (23/23) | CEF3 build **3071** (`e:\dev\cef3_3071\d_x64\chromium\src\v8\src\wasm\wasm-interpreter.cc`); `chrome://` URL handlers; `chromeWebViewInternal`; V8 WASM | "CEF3 web views" — the embedded-Chromium surface used by the PGOS UI + in-game browser widget (slice16) |

Evidence files: `exe-re-specs/disasm/dll-decomp/{pgos_client,steamclient64,libcef}.dll/decomp-recovery-12.2.jsonl`,
stage logs `disasm/stage13{2,3,4}-dll-*-12.2.log`, manifest `disasm/dll-manifest.json`.
(Note: stage133 logged one non-fatal WARN — "Unable to read bytes at ram:3b020100" on FUN_38366060; the
function completed OK regardless. Recorded so it is never re-investigated as a new failure.)

**What this means for self-host:** the PGOS matchmaking surface is now readable end-to-end (exe-side
`PgosClientAPI*` endpoints in slice28 §5 ↔ DLL-side `CMatchmakingRaw` impl). If a future PvE build ever
needs to *replace* PGOS rather than bypass it, the contract is documented from both sides. The bypass
(path of record) remains `pgos_config.ini` → 127.0.0.1 + pvenet.dll IAT redirect (slice17/slice18 §2).

## 4. Naming (slice28) tied into the model

slice28 established that ~2,808 saved-C records (1,929 unique `Class::method` anchors, ≈1.2% of 232,874)
carry original names via three surfaces: UE4 assertion strings, UClass/reflection descriptors, and engine
module source paths. Naming does not change coverage (the DB was already 99.99%) — it changes **legibility**,
and it is the glue between the layers:

- **129 `Raid*` names** ↔ the slice20–23 native class specs — the native gameplay classes now have
  original spellings at known addresses (slice28 §9 worked examples).
- **636 `Pgos*` + 218 `PgosClientAPI*` names** ↔ slice16's weaver trace ↔ §3's recovered
  `pgos_client.dll` C — the PGOS surface is now named on the exe side, mapped in slice16, and recovered in
  native on the DLL side.
- **Engine module tree** (`U:\Unreal\RaidEngine\Engine\Source\Runtime\*`) ↔ the ENGINE:* buckets'
  family characterization (slice26 §7b) — engine code is identifiable by module even where unnamed.
- **pak bridge** (slice28 §10): names_census 177,051 + functions.jsonl 10,174 blueprint — the pak-side
  name space and the exe-side name anchors meet at the 258 exe∩pak classes (SUBSYSTEM-MAP totals).

## 5. exe ↔ pak interlock (consolidated from pak-exe-cross-reference.md)

- **78 `AwsN_*` operations are 100% native** — checked against all 5,484 pak script function names: 78 in
  exe, 0 in pak. The AWS-facing ops never cross the BP boundary; they are pure native (slice2 + evidence B).
- **327 pak BP function names appear verbatim as exe strings** — the BP↔native bridge is real and counted.
- **Sounds bridge** via meta/Cue names + asset registry (no native dependency).
- **names_census (177,051)** = the UE4 serialization schema for pak assets — it is why pak content can be
  read without the exe, and why the exe∩pak class match (258) is meaningful.

## 6. Self-host architecture view (the user's end goal, RE-backed)

Every piece of the self-host target architecture now has a documented, RE'd counterpart:

1. **Nakama layer** — `nakama-cpp.dll` speaks Nakama over WinHTTP (slice18); protocol spec = slice2; run
   `heroiclabs/nakama` (Docker) or a Rust `nakama-lite`; custom RPCs become Nakama modules; JWTs unsigned
   client-side → private-deployment auth patch (slice18 §2).
2. **Match/session layer** — matchmaking flow = slice3; GameLift/DynamoDB/Lambda replaced or stubbed by
   the local backend (slice18 §1.1); AWS WS URLs = slice19.
3. **PGOS layer** — bypass of record (config → 127.0.0.1); replace path now documented from both sides (§3).
4. **Redirect seam** — pvenet.dll IAT rewrite → 127.0.0.1, 3s rescan, no exe patch needed (slice17). This
   is what keeps the Denuvo-protected exe pristine — aligned with the standing guardrail that the game
   install stays read-only/playable.
5. **Voice/telemetry/EOS** — Vivox optional/bypass, Sentry disable, EOS inert (slice15/slice18) — none
   block self-host.
6. **Friends/social** — steamclient64 surface recovered (§3); in a fully-offline PvE build this is either
   stubbed or left to Steam if the host runs with Steam present.

The Rust backend the user wants to build maps onto items 1–3; slices 2, 3, 16, 18, 19 and DISASM-EVIDENCE
§1–§8 are its protocol sources.

## 7. Honest residuals (never labeled "optional" — each has a recovery path)

Carried from slice26 §7d and the current board state:

1. **exe residual 12 functions** (232,886 − 232,874): `FUN_141ae8d20` parked (~86GB working set vs 62GB
   box — a 128GB-runbook is staged; the Discord channel has volunteers who may help with the RAM wall) +
   11 Denuvo `.xcode` fragments (static wall — encrypted at rest; recovery path is runtime-only and gated
   on consent + AC ground rules).
2. **COM interface name** for CLSID {9A5EA990-…} / IID {E7B2FB72-…} — unresolved offline (no Windows SDK
   headers on this host); recovery path = GUID-string search of MS docs / SDK headers (slice26 §6). The
   subsystem itself (Windows GameExplorer integration) is already established from strings.
3. **Runtime join-bounce observation** — parked pending user consent + anti-cheat ground rules (Denuvo AC +
   EAC present). Not a static-RE gap.
4. **~126k broader upward-frontier engine functions** — characterized by band/family (slice26 §7b),
   individually recoverable on demand from the 99.99% DB; they are UE engine, not game logic. Listed so
   "complete" is never misread as "every function in the image individually decompiled".
5. **GAME:PgosWeaver bucket PARTIAL** — exe-side weaver classes traced (slice16) but not exhaustively
   decomposed; recovery path = on-demand decompile from the DB + the now-recovered DLL-side C (§3).

## 8. Forward pointer — T9 (upscaling: DLSS / XeSS / FSR)

T6's graphics recon (slice28 §7) already seeds T9: shard-1 RHI reference counts are **RDG 580, RDG_EVENTS
290, D3D11RHI 139, D3D12RHI 124, D3D11Texture 55, RHIThreadTotal 48** — both D3D11 and D3D12 RHI are
present in the shipping exe. T9's opening questions:
1. Which RHI does the shipping build actually present through (launch flag / device probe)?
2. Would an upscaler hook the **swapchain** (frame generation / resolution scaling, FSR2/XeSS-DLSS-style)
   or the **post-process chain** (FSR1-style spatial)?
3. User GPU = RX 7900 XT (AMD): FSR is native-viable, XeSS runs on AMD via DP4a/Sync, DLSS needs an
   NVIDIA GPU or a wrapper (DLSSG-style frame gen is NVIDIA-only hardware-wise).

T9 is sequenced **after** T6 (this slice) per the board; it starts from slice28 §7 and the saved-C DB.

## 9. Evidence index

| Claim area | Evidence |
|---|---|
| exe coverage / residuals | slice26 §7a–§7d; slice27 (failure recovery); `disasm/full-decomp/` shards 000–004 |
| DLL recovery | `disasm/dll-decomp/*/decomp-recovery-12.2.jsonl`; `disasm/stage13{2,3,4}-*.log`; `disasm/dll-manifest.json` |
| DLL roles | slice18 §1–§2 (+ this slice §3 symbol confirmation) |
| Naming | slice28 §1–§10 |
| exe↔pak interlock | pak-exe-cross-reference.md (78 AwsN native, 327 BP bridges, names_census) |
| Subsystem inventory | SUBSYSTEM-MAP.md (regenerated 2026-12-20, `scripts/subsystem_map.rs`); subsystem_map.json |
| Backend protocols | slice2 (Nakama), slice3 (matchmaking), slice4 (join-bounce), slice19 (AWS WS), DISASM-EVIDENCE §1–§8 |
| Self-host plug point | slice17 (pvenet.dll IAT redirect); slice18 §2 |
| Graphics / T9 | slice28 §7 (RHI counts) |