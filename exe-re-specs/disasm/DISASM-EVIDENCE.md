# Marauders Exe — Disassembly-Backed Evidence (Stage 1–3)

**Method:** 100% read-only. Queried the completed 2.3 GB Ghidra DB (`target-eae97d2fc03d`) directly via
`scripts/ghidra-query` (Rust driver) + `share/CraftQuery.java` on `analyzeHeadless -readOnly -noanalysis`.
The game exe was never touched. This is the disassembly backing the §9 standard (not strings-only).

**Tooling:** `~/Projects/marauders/scripts/ghidra-query` — `--db ~/Projects/marauders/ghidra-db`
(dot-free symlink; Ghidra rejects paths with a leading `.` element), `--program target-eae97d2fc03d`,
repeatable `--query <addr>`, `--out <json>`. Run with `env -u LD_LIBRARY_PATH`.

**Raw results:** `stage1-strings-xrefs.json`, `stage2-dispatch-tables.json`, `stage3-handlers-A.json`,
`stage3-impl-B.json`, `stage3-sendpath-C.json`, `stage3-credcallers-D.json`. Per-function pseudo-C in
`decomp/`, `decomp3A/`, `decomp3B/`, `decomp3C/`.

---

## 1. The native RPC registry (two dispatch tables in `.xtext`)

Two 16-byte-stride `{name_string_ptr, handler_function_ptr}` tables are the native RPC registries — the
pak↔exe bridge map. **Table 1 @ `0x1440d7100`** (AwsN_* Nakama ops + native BP hooks), **Table 2 @
`0x1440d5300`** (AwsWs_* backend ops + Dyno* + misc). Each registered handler is a thin UE `exec` thunk
that unpacks the RPC context (`FUN_141c38c20`/`FUN_141c38bf0`) and forwards to the real implementation.

### Table 1 — AwsN_* (Nakama) + native hooks (op → thunk)
| Op | Thunk | Note |
|---|---|---|
| AwsN_NakRPC | `FUN_140a48700` | generic Nakama RPC passthrough → `FUN_14093a1d0` |
| AwsN_NakStartMM | `FUN_140a48940` | → `FUN_14093a4b0` (GameLift via Nakama) |
| AwsN_NakStartSoloMM | `FUN_140a48b30` | → `FUN_14093b080` |
| AwsN_ListLeaderBoardAroundUser | `FUN_140a48380` | |
| AwsN_ListTournaments / …AroundOwner | `FUN_140a484b0` / `FUN_140a4a690` / `FUN_140a4a980` | |
| AwsN_MailboxReturned / removeMailboxitem | `FUN_140a485e0` / `FUN_140a4aab0` | |
| AwsN_ReportCheater | `FUN_140a48cf0` | |
| AwsN_SendCrewChat / SetCrewMyLook / UpdateCrew* | `FUN_140a48f00` / `FUN_140a49070` / `FUN_140a499e0`… | |
| AwsN_SetActiveMMRegion | `FUN_140a48ff0` | |
| AwsN_SetJsonProp*MakeString / SetMetaStat* | `FUN_140a491f0`/`FUN_140a49420`/`FUN_140a495e0`/`FUN_140a49710` | |
| AwsN_SetStatus | `FUN_140a49890` | |
| AwsN_WriteLeaderBoard / WriteTournament | `FUN_140a4a430` / `FUN_140a4a560` | |
| AwsNBP_SetFirstCrewUpdate | `FUN_140a45930` | native BP hook |
| GetMyNakamaID / GetNakGuildInfo / GetCrrentNakMatchmakingTicket / GetLastServerTime / GetMailItems | `FUN_140a4be30`/`FUN_140a4beb0`/`FUN_140a4baa0`/`FUN_140a4bbd0`/`FUN_140a4bc10` | |
| GetAudioDevices / GetActiveAudioDevices / GetVivoxMicVolume / GetVivoxVoiceVolume | `FUN_140a4b930`/`FUN_140a4b640`/`FUN_140a4c810`/`FUN_140a4c840` | Vivox voice |
| GetTwitchAuthUrl / GetQRTwitchString / GenerateQrCode / GuildLevelToXp / GuildXpToLevel | `FUN_140a4c790`/`FUN_140a4c430`/`FUN_140a4b510`/`FUN_140a4c870`/`FUN_140a4c910` | |
| IsADevBuild | `FUN_140a4cca0` | build-flag helper (shared) |
| **NO_HANDLER (handler qword resolves to data)** | PollCrewInfo, RaiderMatchmade, StartPollCrewInfo, StopPollCrewInfo, TestCheckEntitlements, CaptainBackInMainMenu, ClearNakMatchmakingTicket | need function-resolution pass |

### Table 2 — AwsWs_* backend + Dyno* + misc (op → thunk)
| Op | Thunk | Note |
|---|---|---|
| AwsWs_StartMatchMaking / StartSoloMatchMaking | `FUN_140a4ac40` | CFG indirect (`_guard_check_icall`) |
| AwsWs_CancelMatchMaking / QueryMMTicket | `FUN_140a4ab50` | → `FUN_1408d0390` = **free-only stub** |
| DynamoCreatePlayer | `FUN_140a4b080` | → `FUN_1408d6750` (DynamoDB write) |
| DynoGetMyScore | `FUN_140a4b200` | → `FUN_1408d77b0` (DynamoDB Query) |
| DynoHasUser | `FUN_140a4b2f0` | → `FUN_1408d7e90` (DynamoDB Query) |
| DynoLeaderBoardSetScore | `FUN_140a4b3e0` | → `FUN_1408d8570` (**13-byte stub**) |
| GetDBObject | `FUN_140a4bb20` | → `FUN_1408e1fb0` (**AWS credential factory**) |
| GetLambdaObject | `FUN_140a4bba0` | → `FUN_1407e0420` = **`return 0` stub** |
| ReturnQuery | `FUN_140a4d0b0` | → `FUN_1408f7850` |
| Ping_OnComplete / Ping_OnFail | `FUN_140a4ce20` / `FUN_140a4cf80` | → `FUN_1408f4980` / `FUN_1408d8570` |
| GetPlatformLobbyData / SetPlatformLobbyData | `FUN_140a4c060` / `FUN_140a4d480` | |
| GetPlayerRegionPings* / GetSteamFriendsForLobbySearch / InviteFriend* | `FUN_140a4c1d0`/`FUN_140a4c310`/`FUN_140a4c4d0`/`FUN_140a4cab0`… | |
| IsAEXPOBuild / IsAFunBuild / IsAnAlphaBuild / IsASIGBuild | all `FUN_140a4cca0` | build flags |
| DevGenerateItems / ISAMarauderAPP / GetMyFriendCode | `FUN_140a4af60`/`FUN_140a4c9b0`/`FUN_140a4bd90` | |
| **NO_HANDLER** | AddKillToLeaderBoard, DynoGetAllLeaderBoard, GetAllFriendsInfo, GetAllSteamIteams, GetEOSAntiCheatState, GetKillsLeaderBoard, GetMyLeaderBoardPos, GetPlayerRegionPings, GetSteamAvatarURLandNick, GetTitleInfo, IsOnNaughtyList | |

**Stub finding (load-bearing):** several registered AwsWs ops are **not implemented** in this shipping build —
`AwsWs_CancelMatchMaking`/`QueryMMTicket` (`FUN_1408d0390` just frees), `DynoLeaderBoardSetScore` and
`Ping_OnFail` (share 13-byte `FUN_1408d8570`), `GetLambdaObject` (`FUN_1407e0420` = `return 0`). A
replacement backend must mirror which ops are live vs stubbed.

---

## 2. Backend topology (disasm-confirmed)

The client speaks to **six distinct backends**, not one endpoint:

1. **Nakama Cloud** (social/RPC/realtime) — hosts `marauders.eu-west1-a.nakamacloud.io`,
   `marauderea2.us-east1.nakamacloud.io`, `marauderthon.us-east1.nakamacloud.io` (+ obfuscated-immediate
   builds). `defaultkey`, `ePoQkk03Yow9`, `127.0.0.1` fallback present (host fn `0x1408ee0e0`).
2. **AWS API Gateway (REST/HTTP)** — `https://1lv5atybp2.execute-api.eu-central-1.amazonaws.com/prod/`
   built by `FUN_1408c08e0` (big client ctor) + `FUN_1409e09a0`. Client class `USIGISGameInstanceGraphQL`.
   Stores version strings "2.0.0"/"3.0.0"/"1.0.0".
3. **DynamoDB (DIRECT)** — see §3. Table `Leaderboard`.
4. **GameLift (DIRECT)** — `aws-cpp-sdk-gamelift` linked; `FleetAlias` + `region`; ARN regex
   `^arn:aws:gamelift:(?:local|us-east-2|…|sa-east-1)::gamesession/fleet-…`; `CreatePlayerSession error:`.
   MM impls `FUN_14093a4b0`/`FUN_14093b080` set `region`/`FleetAlias`/`+properties.region:`.
5. **AwsWs custom matchmaking websocket** — libwebsockets 3.0 (`User-agent: libwebsockets`); `127.0.0.1:7777`
   loopback present; ops in Table 2. URL not a literal (see §5 unk_01ab9c25).
6. **t17os launcher auth** — `FUN_1408ffad0`: `POST https://2-0-0.play.qa.t17os.t17service.com/auth/get-token`,
   `Content-Type: application/json`, body = `{displayName, platformPlayerId (Steam64 via SteamAPI), gameId:
   "ProjectHarlock", platformId:"steam", authType:"steam", coreVersion:"0.0.1", deviceId}`. Token cached as
   `Currentt17osToken`.

`webSocketUrl` (string @ dump line 117066) is a **GameLift Server-SDK** field (with `processId`/`hostId`/
`authToken`, `AWSGameLiftServerSDKServerParameters`) — server-side, NOT the client AwsWs URL.

---

## 3. DynamoDB is DIRECT (unk_9d89ae21 — RESOLVED)

The client embeds AWS credentials and talks to DynamoDB itself:

- **Credential factory `FUN_1408e1fb0`** (GetDBObject impl): lazily builds an AWS client (cached at
  `obj+0x2070`) from hardcoded keys — AccessKeyId `AKIATTSOFIM4F4HX224N`, a 41-char SecretAccessKey
  (full values in `decomp3B/FUN_1408e1fb0.c`). Its only caller is the GetDBObject thunk `FUN_140a4bb20`.
- **AWS SDK modules linked:** `aws-cpp-sdk-dynamodb.dll` (dump line 170797) + `aws-cpp-sdk-gamelift`;
  endpoint fragments `dynamodb.` + `.amazonaws.com`.
- **Client builds DynamoDB expressions locally:**
  - `DynoGetMyScore` (`FUN_1408d77b0`): table `Leaderboard`, KeyConditionExpression `#playername = :name`,
    attr names `#playername`→`playername`, attr values `:name`.
  - `DynamoCreatePlayer` (`FUN_1408d6750`): `Leaderboard`/`playername`/`:score`/`:version`,
    `SET version = :version, score = :score`.
  - `DynoHasUser` (`FUN_1408d7e90`): same `#playername = :name` pattern.
- **Send path:** `SendDynamoRequest` / `SendDynamoScoreRequest` (dump 112955/112956); Dyno* thunks marshal
  and call `FUN_140a44650` → vtable `+0x218`.

**Conclusion:** the leaderboard/player data lives in the game's own DynamoDB `Leaderboard` table, and the
client signs/sends those requests with embedded keys. **Self-hosting implication:** either stand up a
DynamoDB-compatible store (or a local AWS endpoint) for `Leaderboard`, or intercept/redirect the SDK.
*Caveat:* the final transport hop for Dyno* is a vtable call; the credential factory's sole direct caller is
GetDBObject. The embedded signing keys + linked `aws-cpp-sdk-dynamodb` are decisive that the client holds
direct AWS access, but the exact Dyno* hop is worth one more xref to fully pin.

---

## 4. Nakama RPC names are runtime-supplied (unk_aef62d8e — RESOLVED)

`AwsN_NakRPC` (`FUN_140a48700`) is a **generic passthrough**: it unpacks the RPC name + payload (UTF-16)
from the exec context and calls `FUN_14093a1d0`, which invokes the Nakama client's vtable RPC function
(`*(client_vtable + 0x240)`). The RPC *name* is therefore supplied by the **caller (pak/Blueprint script)**
at runtime, not hardcoded. Only `healthcheck_rpc` and `masterstartfunction` are literal in the exe. This
confirms the 78 `AwsN_*` ops are the native surface and `NakRPC` is the generic RPC bridge — a replacement
backend must serve whatever names the pak sends (recoverable from pak script, per pak-exe cross-ref).

---

## 5. Remaining unknowns (partial — concrete next targets)

### unk_b218ffd1 — ApiUrl GraphQL or REST? (LEAN REST, not fully pinned)
- Transport is **AWS API Gateway** `…execute-api.eu-central-1.amazonaws.com/prod/` (`FUN_1408c08e0`/`FUN_1409e09a0`).
- Client class is named `USIGISGameInstanceGraphQL` (handlers `Ping_OnComplete`/`Ping_OnFail`).
- **No GraphQL protocol tokens** anywhere in the exe (no `operationName`/`__schema`/`query{`/`mutation{`).
- Sibling t17os auth is plainly REST (`/auth/get-token`, application/json). `Ping` = region-latency probe.
- **CLOSED 2026-12-18 — REST/JSON confirmed; "GraphQL" is internal class naming only.** Body-builder trace:
  - The API GW URL string (`0x14408e160`) has exactly **two xrefs**: the SIGIS game-instance constructor
    (`FUN_1408c08e0`, ~10KB object, vtable `PTR_FUN_14408afa8`) and a second URL-holder constructor
    (`FUN_1409e09a0`, vtable `PTR_LAB_14409de08`). Both only *store* the URL; neither is a wire builder.
  - Every HTTP body builder reachable in the binary is **flat JSON REST**: t17os auth `FUN_1408ffad0`
    (`displayName`/`platformPlayerId`/`gameId`/`deviceId`/`authType` keys + `Content-Type: application/json`),
    plus four leftover test/admin helpers — `FUN_140901270` (`/login`), `FUN_1408d06a0` (`/users`),
    `FUN_1409ffed0` (`/adminlogin`), `FUN_140900a00` (signup) — all JSON bodies + Content-Type headers.
  - Token sweep re-run on **both** encodings: ASCII dump has zero `graphql`/envelope tokens
    (`operationName`/`__typename`/`introspection`/`variables`/`query{`/`mutation{`); UTF-16 dump has 3 hits,
    all UE reflector metadata (`USIGISGameInstanceGraphQL` class name + `Ping_OnComplete`/`Ping_OnFail`
    delegate names) — not wire protocol.
  - A runtime-built GraphQL body is ruled out for practical purposes: GraphQL operation text needs string/char
    literals (`query`, field names, braces); none exist in either encoding.
- **Verdict:** wire transport = API Gateway REST/JSON; `USIGISGameInstanceGraphQL` is an internal class name
  (SIGIS ping/health surface), not a protocol. **unk_b218ffd1 RESOLVED.**

### unk_01ab9c25 — AwsWs WS URL construction — **RESOLVED to structure** (slice19, 2026-12-18)
- No hardcoded `wss://`. `webSocketUrl` is a GameLift **server**-SDK field, not the client URL.
- `AwsWs_StartMatchMaking` thunk (`FUN_140a4ac40`) dispatches through a **CFG-protected indirect call**
  (`_guard_check_icall`) — hard to trace statically. libwebsockets 3.0 is the WS stack.
- **Structure recovered (slice19):** the URL = **`<base host:port>` + `?` + identity query string**. The query
  fragments (concatenated by builder `FUN_1409daeb0`): `player_battle_session_id`, `player_id`, `GUILD`, `EOS`,
  `PNAME`, `NUM`, `CPT`, `CREW`, `SHIP`, `UPN`, `PID`. The base is **environment-selected** — `FUN_1409ccd40`
  builds `127.0.0.1:7777` tagged `L"local"` (the local-env base); the builders have no direct caller (CFG env
  table). **No hardcoded non-local (qa/prod) AwsWs host literal exists** — the production base is
  **runtime-resolved** (t17os token / region ping / MM response; `Currentt17osToken`, `PlayableRegions`,
  `OnMatchMakeFailed`). Matchmaking rides on **GameLift** (`StartMatchmaking error:` etc.); `player_battle_session_id`
  ties to the crew **world battle-session** (`world_battle_session_id` lobby fields). **Detail: `slice19-awsws-url.md`.**
- **Remaining (consent-gated runtime, parked):** one live MM connect to read the production base + exact query
  values. Statically the CFG env table could be enumerated, but the production value is data, not code.

---

## 6. Other disasm-confirmed facts
- **Game modes:** `EMarauderGameMode::{Normal, Raider, Escape, Guild}`.
- **Ping** (`FUN_1408f4980`) = per-region RTT probe: echoes a ping string, matches it against a server list,
  stores latency into a 0x18-stride array (`obj+0x1c08`) — backs `GetPlayerRegionPings`.
- **SIGIS plugin surface:** `USIGISGameInstanceGraphQL`, `ASIGISPlayerController::HandleOnUrlChanged`,
  `USIGISInventoryComponent` (Loot*/inventory RPCs), `/Script/SIGISPlugin`.
- **`SigNak_RPC`** (dump 114167) — pak-side Nakama RPC entry.
- **Build flags** all funnel to `FUN_140a4cca0` (IsADevBuild/IsAEXPOBuild/IsAFunBuild/IsAnAlphaBuild/IsASIGBuild).

---

## 7. NO_HANDLER slots (registered-but-unwired)
~17 dispatch-table ops resolve to handler qwords that point at addresses with **no function and no defined data**
in the completed analysis (`ghidra-query` returns `kind=no_data`). These are **registered-but-unwired / placeholder
ops**, not live RPC handlers.

- **Probed (all `no_data`):** `0x140894b90`, `0x140a4bb50`, `0x140a48cd0`, `0x140a499c0`
  (`stage3-nohandler-F.json`, 4 probes).
- **Shared-target evidence:** `DynoGetAllLeaderBoard` and `GetAllFriendsInfo` **both** point at `0x140894b90` —
  two distinct op names wired to the same unwired qword, consistent with placeholder/unused registration rather
  than two independent live handlers.
- **Named NO_HANDLER ops of interest** (carried in slice specs / unknowns): `GetEOSAntiCheatState`,
  `RaiderMatchmade`, `TestCheckEntitlements`, `PollCrewInfo`.
- **Interpretation:** matches the stub pattern already established (stubs: `AwsWs_CancelMM`/`QueryMMTicket`,
  `DynoLeaderBoardSetScore`, `Ping_OnFail`, `GetLambdaObject`). The client registers these op names but the
  backend call is not wired in this build — a replacement backend should treat them as **no-op / not-implemented**
  rather than expecting live traffic.
- **Follow-up (not blocking):** raw-bytes inspection of the target qwords and/or a cross-build comparison to confirm
  they are genuinely unwired vs. resolved at runtime via a path ghidra-query's function analysis didn't reach.

---

## 8. Embedded media scan (the skipped Ghidra "Embedded Media" pass, done in Rust)
`scripts/media_scan.rs` (signature scan) + `scripts/extract_media.rs` (CRC-verified extract), read-only over the
246MB shipping exe. **Result: 26 valid PNGs extracted, 0 valid JPEGs, 5 false-positive signature hits rejected.**
Artifacts + manifest: `exe-re-specs/media/` (`media_manifest.tsv`).

- **PNG:** 29 signature hits → 26 fully valid (IHDR→IEND chunk walk, every chunk CRC32-verified); 3 hits are
  signature bytes inside non-image data (rejected).
- **JPEG:** 16 raw SOI hits → 0 valid. After filtering (SOI + valid following marker) only 2 survive, and neither
  parses SOF→EOI. The 16 were false positives (mostly `FF D8 FF FF` fill patterns). **No embedded JPEGs.**
- **Structure of the 26 PNGs:**
  - **3 byte-identical copies of the same 8-icon set** (16/20/24/32/36/48/64/256 px; sizes 728/878/1028/1394/1542/
    2189/2933/48927 B) at `0xc70c6ec`, `0xc9eb5f7`, `0xca05b40` — `cmp` confirms identical bytes across all three.
  - **1 standalone 256x256** (123,095 B) at `0x58169e8`.
  - **1 wide banner 200x83** (19,652 B) at `0xc9f9edf`.
- **Interpretation:** UI iconography (likely cursor/HUD icon ladder + a logo/banner), embedded directly in the exe
  rather than the paks — triple-copied, consistent with build/packaging duplication. Not load-bearing for the
  backend surface; recorded for completeness of the media pass.

---

## 9. AIF extended code sweep — the hidden-code hunt (COMPLETED 2026-12-18)

**Question:** did we miss any hidden code in the executable? This is the Aggressive Instruction Finder pass that CraftAnythingFastAnalysis skips, run over the *entire* executable surface as the no-blind-spots check.

**Method:** `scripts/ghidra-query/share/RunAIF.java` v2, headless on a fresh scratch copy (`ghidra-aif-scratch`), params `/tmp/aif_params.json`:
- **Scope:** every executable block — `.data2` (67.1 MB) + `.xcode` (144.6 MB) + `.xtext` (21.7 MB, **forced executable**: a PE-characteristic quirk — the block is not flagged executable but contains real functions) + tiny `.sdata`/`.data1`/`.xpdata` = **233,411,072 addresses**.
- Pure-data blocks (`.rdata`/`.reloc`/…) deliberately out of scope: AIF-on-data is the documented "flood of bad code" failure mode, and those blocks are already fully characterised as data.
- AIF run with its own default options (hashing on, bookmarks off), then function/instruction listings diffed before→after; an orphan probe counts defined instructions with no containing function.

**Result (`disasm/aif-scan-report.json`, 2026-12-18 01:49):**

| metric | value |
|---|---|
| **new functions** | **0** |
| new instructions | **+3** (residue; not promoted to any function) |
| functions before → after | 236,820 → 236,820 |
| instructions before → after | 36,093,027 → 36,093,030 |
| orphan instructions (defined, no function) | 18,360,831 |
| analyzer run | 9 s, no errors, no messages |

**Interpretation:**
1. **No missed functions.** The aggressive hidden-code hunt over the whole executable surface recovered zero functions. As far as Ghidra's static detection can determine, the analysed surface is complete.
2. **The 18.36 M orphan-instruction slots** are *defined disassembly belonging to no function* — predominantly `.xcode` packed/protected content disassembled as byte-noise, plus genuine code fragments at low `.data2` addresses (report sample: function epilogues, SIMD loops, stubs at `0x140002491`–`0x140011590`). Those fragments are consistent with Denuvo-moved code (slice17) and CRT/runtime stubs — isolated pieces with no promotable entry point, not undiscovered game logic; AIF promoted none of them (new_functions=0).
3. **Known boundary:** code that is decrypted/moved *at runtime* is invisible to any static pass by design. This sweep proves **static** completeness, not runtime completeness. Runtime capture is the only way to see runtime-resolved code — consent-gated (parked join-bounce item), not an oversight.
4. **Count note (minor, open):** this sweep's function-manager count = 236,820 vs the listing-API count in §10 = 232,886 (Δ3,934). Counting discrepancy between the two APIs/DB copies, unresolved; it changes neither conclusion. Recovery path if ever needed: diff the two function-entry sets with a listing script on a third DB copy.
5. `ghidra-aif-scratch` now differs from the base DB (AIF saved the forced-`.xtext` + 3-instruction residue into it). Kept as evidence of this pass; do not treat it as a pristine copy.

**Verdict:** the no-blind-spots check is DONE — statically, the analysis covers the executable surface; the only surface still invisible is runtime-resolved (Denuvo) code, which is a known, consent-gated item.

---

## 10. Decompiler coverage — full-Ghidra verification (2026-12-18)

**Question:** can the full Ghidra decompiler actually produce C for this binary's function population, i.e. is every RE target recoverable at C level?

**Method:** `scripts/ghidra-query/share/DecompCoverage.java` — headless (`-noanalysis -readOnly`) on a fresh scratch copy of the DB (`ghidra-decomp-scratch`), params via `disasm/decomp-params.json`. Deterministic seeded shuffle (seed `0x4D415244`) over the address-sorted function list; each sampled function decompiled with a 10 s timeout; classified **ok** (non-empty C) / **empty** (thunk) / **failed** (timeout/error/null). Ghidra 12.1.4 API verified against the installed `Decompiler.jar` with `javap` (`DecompileResults.isTimedOut/isCancelled/failedToStart/getErrorMessage/getDecompiledFunction` — note `getJobError()` does not exist in this version).

**Result — sample (`disasm/decomp-coverage.json`):**

| metric | value |
|---|---|
| total functions (listing API) | **232,886** |
| sampled | 500 (seeded, spread across whole address space) |
| decompile ok / empty / failed | **500 / 0 / 0** |
| coverage | **100 %** |
| avg decompile time | 40 ms (whole 500-function sweep: 20.1 s) |

Note: AIF v2 logged 236,820 functions pre-pass (Δ3,934 vs the listing API count — counting-method difference between the two passes; does not affect the coverage conclusion; tracked as an open minor item in §9.4 with a recovery path).

**Exhaustive result (`disasm/decomp-coverage-full.json`, completed 2026-12-18):**

| metric | value |
|---|---|
| functions swept | **232,886 / 232,886 (100 % of the listing)** |
| decompile ok | **232,865 (99.99 %)** |
| empty | 0 |
| failed | **21 (0.009 %)** |
| elapsed / avg | 2 h 21 m (8,436 s) / 36 ms |

**The 21 failures — full attribution (every one classified):**

| class | n | addresses (section) | nature / recoverability |
|---|---|---|---|
| "Decompiler process died" | 11 | `0x146485d5d` … `0x14e727651` (all **`.xcode`**) | packed/protected byte-noise disassembled as pseudo-functions — not code (AIF §9 characterises `.xcode` the same way); nothing to recover |
| timeout @ 30 s | 5 | `0x141ae8d20`, `0x141b48f70`, `0x141b90620`, `0x141c65ac0`, `0x141cedc70` (all **`.data2`**) | **monster functions: 394 / 293 / 174 / 141 / 136 KB each** (vs typical few-KB functions). 300 s CraftQuery retry (2026-12-18) → all 5 still time out: decompiler complexity wall on monster functions, not an analysis defect. **Manual disassembly reading COMPLETE (2026-12-19, slice25 §4; disasm/strings in stage77 + stage103): all 5 are compiler-unrolled engine/editor descriptor-registry table builders** — huge `__chkstk` stack frames (33–71 KB), ~60–70% MOV, 1:1 string-LEA ↔ alloc-hub-call correlation; content = engine/AI/anim-blueprint/UMG/input property-node name tables (fully captured). **No gameplay logic**; auto-decomp stays blocked by the decompiler's data-volume wall, but nothing gameplay-relevant is lost |
| "Unable to find unique hash for varnode" | 3 | `0x140563900`, `0x140565900`, `0x14056853a` (all **`.data2`** low-address fragments) | deterministic pcode error on obfuscated/moved-code fragments (Denuvo territory, slice17); disassembly fully available; these fragments contain no functions (AIF §9) |
| "Response buffer size exceeded" | 1 | `0x1410a78a0` (**`.data2`**) | single function larger than the decompiler response buffer; recoverable via buffer raise / function split; disassembly available |
| "Conditional execution: Illegal op in iblock" | 1 | `0x1439d73c0` (**`.data2`**) | one-off low-level pcode error on an unusual instruction sequence; disassembly available |

**Section attribution:** **0 failures in `.xtext`** (`0x144000000`–`0x1454b9fff` — where the backend/native targets live); 10 in `.data2`; 11 in `.xcode`. **None of the 21 addresses is any investigated target** — registrar `FUN_141ae4140`, join gate `FUN_140b30420`, `AwsWs_StartMatchMaking` `0x1440c7e20`, `AwsN_NakRPC` `0x1440d3e28`, embedded AWS creds `FUN_1408e1fb0` all decompiled cleanly.

**Verdict:** exhaustive decompiler coverage confirmed — 99.99 % of the whole function population decompiles to C, 100 % of `.xtext`, and 100 % of every investigated RE target. The 21 failures are concentrated in protected/packed/runtime regions; each has a documented recovery path or is non-code by nature. Recoverability proven twice over: statistically (500/500 sample) and exhaustively (232,886-function sweep).

**Interpretation:** the decompiler is not a bottleneck for any planned RE work — every sampled function across the entire analysed image decompiles cleanly to C. (This is a statement about decompilation capacity only; protection boundaries are documented separately in slice17 — Denuvo Anti-Cheat, verified strings there.)