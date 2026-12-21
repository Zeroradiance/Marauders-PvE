# Slice 2 — Nakama / AwsN Backend Spec

**Target:** `RaidGame-Win64-Shipping.exe` (PE32+ x86-64, 246 MB, sha256 `eae97d2fc03d…b28`)
**Method:** read-only static RE. Game install untouched.
**Status:** strings-backed spec complete + targeted disassembly enrichment landed (native RPC dispatch
table, NakRPC passthrough, t17os launcher auth — cross-referenced below). Ghidra deep analysis is
complete (full exe sweep, 232,874/232,886 saved-C), so the cross-referenced anchors below ARE
disassembly-verified; the remainder of the spec stays strings-backed.
**Deliverable standard (assessment §9):** disassembly-backed spec + Rust types. This file is the spec; the Rust types live in `rust-types/`.

---

## 1. What the backend actually is (architecture)

The online backend is **multi-service**, not a single GraphQL endpoint (finding fnd_7):

| Service | Role | Transport | Client surface |
|---|---|---|---|
| **Nakama Cloud** (Heroic Labs) | Accounts (Steam auth), stash/inventory storage, custom RPCs, realtime (parties/matchmaker/notifications) | `nakama-cpp.dll` over WinHTTP | 3 hosts: `marauders.eu-west1-a.nakamacloud.io`, `marauderea2.us-east1.nakamacloud.io`, `marauderthon.us-east1.nakamacloud.io` |
| **AWS API Gateway** | REST/GraphQL game-state | exe's own HTTP stack (NOT WinHTTP — never captured) | `https://1lv5atybp2.execute-api.eu-central-1.amazonaws.com/prod/` (eu-central-1, `/prod/`) |
| **AWS DynamoDB** | Heavy game-state CRUD | aws-cpp-sdk (PutItem/GetItem/Query/TransactWrite, ~757 string lines) | direct-vs-gateway unresolved (unk_9d89ae21) |
| **AWS GameLift** | Dedicated raid sessions | aws-cpp-sdk over WinHTTP (hookable) | `GameLiftClient`, `MyGameLiftSessionID`, `GameliftSessionPlayerID` |
| **AwsWs** (custom) | Matchmaking websocket | game's own WS stack | `AwsWs_StartMatchMaking` etc. (Slice 3) |
| **t17os/t17service** | Launcher/auth token | HTTPS | `https://2-0-0.play.qa.t17os.t17service.com/auth/get-token`, `Currentt17osToken` |

**Self-host implication:** the client *already speaks Nakama* (nakama-cpp). A self-hosted Nakama (or
nakama-lite in Rust) replaces the account/stash/RPC/realtime layer. The custom game logic lands as the
78 `AwsN_*` RPCs below plus whatever the API-Gateway/DynamoDB surface turns out to be.

---

## 2. Nakama protocol surface (nakama-cpp)

The exe embeds the nakama-cpp NClient protocol surface (finding fnd_5/fnd_8). Observed Nakama strings:

- **Auth/account:** `GetMyNakamaID`, `NakamaAccountResponse`, `NakamaAccountSIG`, `UserSessionNakama`, `SteamNakamaFriend`
- **Storage:** `NakamaStorageObject`, `NakamaReadStorageObject`, `NakamaWriteStorageObject`, `NakamaDeleteStorageObject`, `NakamaStorageObjectAck`, `NakamaStorageObjectListSIG`, `GetStorageName`, `Collection`, `InitTaggedStorage`
- **RPC:** `NakamaRPCResponse`, `NakamaReturn`, `RpcFunctionName`, `SIGRPCResponse`, `SIGrpcSuccessResponse`, `OnSIGRpcSuccessResponse__DelegateSignature`, `OnSIGRpcError__DelegateSignature`, `OnAnyRpcResponse__DelegateSignature`, `ReplicateRPCNotification`
- **Social/realtime:** `NakamaFriendSIG`, `NakamaNotificationSIG`, `NakamaChatObject`, `NakamaPresenceUser`, `NakamaStatusPresenceObject`, `NakamaChannelPresenceObject`, `NakamaGift`, `NakamaGuildInfo`, `NakamaNGroup`, `NakamaNGroupBP`, `NakamaNGroupUser`, `NakamaGroupMemberBP`, `NakamaListGroupMembersResponse`, `NakamaListGroupsResponse`, `NakamaNLeaderBoardRow`, `NakamaTourn`, `NakamaErrorResponse`, `NakamaPlayerID`
- **Live RPC names observed as literals:** `masterstartfunction`, `healthcheck_rpc` (only two; the rest are struct fields / built at runtime — unk_aef62d8e).

> **Note:** nakama-cpp protocol detail lives in `nakama-cpp.dll`, not the stripped exe. The exe only shows the
> NClient *usage* surface. A replacement backend must serve this RPC+storage API.

---

## 3. The 78 `AwsN_*` custom operations (the real backend surface)

These are **native C++** in the exe — **0 matches in the pak `functions.jsonl`** (confirmed: not Blueprint/script).
They are the game's custom Nakama-backed RPC surface. A replacement backend must implement them, **matching the
game's own typos exactly** (the client sends these literal names).

### 3.1 Crew / Party (29) — the social/grouping core
```
AwsN_CreateCrew                          AwsN_CreateCrewRpc
AwsN_CreateCrewRpcReceaved   [sic]       AwsN_JoinCrew
AwsN_LeaveCrew                           AwsN_DestroyCrew
AwsN_UpdateCrew                         AwsN_KickCrewMember
AwsN_AttemptedToJoinCrew                AwsN_SetCrewMyLook
AwsN_CrewSearchbyName                   AwsN_CrewSearchbySteamID
AwsN_CrewSearchbyUser                   AwsN_CrewSearchFriend
AwsN_CrewSearchFriendHasCrew            AwsN_CrewSearchMyGroups
AwsN_GetCrewMeta                        AwsN_GetCrewMetaReturn
AwsN_UpdateCrewMeta                     AwsN_UpdateCrewMetaArray
AwsN_UpdateCrewMetaArrayTravelToMatch   AwsN_SendCrewChat
AwsN_JoingCrewChat          [sic]       AwsN_LeaveCrewChat
AwsN_PollCrewInfo                       AwsN_StartPollCrewInfo
AwsN_StopPollCrewInfo                   AwsN_CreateParty
AwsN_LeaveParty
```
**Typo to preserve:** `CreateCrewRpcReceaved` (should be "Received"). `JoingCrewChat` (should be "Joining").

### 3.2 Matchmaking (5) — feeds Slice 3
```
AwsN_NakStartMM            AwsN_NakStartSoloMM
AwsN_CancelMM              AwsN_SetActiveMMRegion
AwsN_RaiderMatchmade
```
Related non-AwsN: `Aws_GetActiveMMRegion`, `AwsWs_StartMatchMaking`, `AwsWs_StartSoloMatchMaking`,
`AwsWs_QueryMMTicket`, `AwsWs_CancelMatchMaking`, `ClearNakMatchmakingTicket`, `ActiveMMRegion`.

### 3.3 Friends / Groups (4)
```
AwsN_ListFriends           AwsN_AddFriendToGroup
AwsN_GetGroupInfo          AwsN_GetAllFriendsGroups
```

### 3.4 Notifications / Mailbox (5)
```
AwsN_GetNotifications      AwsN_DeleteNofications   [sic: "Nofications"]
AwsN_GetMailBoxItems       AwsN_removeMailboxitem
AwsN_MailboxReturned
```
**Typo to preserve:** `DeleteNofications`. Note the inconsistent casing `removeMailboxitem` (lowercase r).

### 3.5 Leaderboards (3)
```
AwsN_ListLeaderBoard       AwsN_ListLeaderBoardAroundUser
AwsN_WriteLeaderBoard
```

### 3.6 Tournaments (6)
```
AwsN_ListTournaments        AwsN_JoinTournament
AwsN_WriteTournament        AwsN_GetTournamentAdminItems
AwsN_listTournamentRecords  [sic: lowercase l]
AwsN_listTournamentRecordsAroundOwner  [sic]
```
**Typo to preserve:** `listTournamentRecords*` (lowercase first letter, unlike the rest).

### 3.7 Player meta / stats / campaign / gifts / notices (10)
```
AwsN_GetMetaStats          AwsN_SetMetaStat
AwsN_SetMetaStatString     AwsN_IncrementMetaStat
AwsN_IncrementMetaStatArray
AwsN_GetplayerCampaign     [sic: lowercase p]
AwsN_GetplayerGifts        [sic]
AwsN_GetplayerGiftsMega    [sic]
AwsN_GetplayerNotice       [sic]
AwsN_IsTwichCampaignActive [sic: "Twich"]
```
**Typos to preserve:** `IsTwichCampaignActive`, and the lowercase-`p` `Getplayer*` family.

### 3.8 Shop / Entitlements (3)
```
AwsN_CheckClaimEntitlements  AwsN_TestCheckEntitlements
AwsN_GetServerTimeShop
```

### 3.9 Twitch (4)
```
AwsN_CheckTwitchToken        AwsN_HasTwitchPaired
AwsN_GetTwitchPairedDisplayName  AwsN_DisconnectTwitchFromGame
```

### 3.10 Account / Version / Status (5)
```
AwsN_GetAccount   AwsN_GetVersion   AwsN_SetStatus
AwsN_BeenKicked   AwsN_ReportCheater  [reporting]
```

### 3.11 RPC / JSON plumbing (4) — how payloads are marshalled
```
AwsN_NakRPC                       AwsN_GetJsonPropFromString
AwsN_SetJsonPropMakeString       AwsN_SetJsonPropArrayMakeString
```
`AwsN_NakRPC` is the generic RPC dispatch; the `*JsonProp*` helpers build/parse the JSON payloads.
`SigNak_RPC` and `NakamaRPCResponse` are the SIG/response types.

---

## 4. What a replacement backend must serve (summary)

1. **Nakama-compatible endpoint** (account auth via Steam ticket, storage CRUD, RPC dispatch, realtime WS).
   Self-hosted Nakama or a Rust nakama-lite both work; the client does NOT verify JWT signatures
   (the existing stand-in uses unsigned JWTs), so auth is a small patch.
2. **The 78 `AwsN_*` RPCs** with exact (typo'd) names, either as Nakama runtime-module RPCs or as
   API-Gateway routes. Payload shape is JSON (built via the `*JsonProp*` helpers).
3. **The two literal RPC names** `masterstartfunction` and `healthcheck_rpc` must exist.
4. **GameLift session flow** (Slice 3) — matchmaking resolves to a GameLift session + player id.

### Open unknowns (Slice-2)
- **unk_aef62d8e** — where the Nakama RPC *names* live. Only `healthcheck_rpc` + `masterstartfunction` are
  literal; `RpcFunctionName` is a struct field. Names may be in a name table or built at runtime.
  → Study `NakamaRPCResponse` consumers + `AwsN_NakRPC`/`SigNak_RPC` callers (disassembly pending Ghidra).
- **unk_9d89ae21** — DynamoDB direct vs via gateway. Decides whether the backend needs a DynamoDB-compatible API.
  → Study `PutItemRequest` callers `sub_1405eb770` / `sub_1405ec140`.
- **unk_b218ffd1** — is ApiUrl GraphQL or REST? No literal GraphQL string found (ASCII or UTF-16).
- **unk_01ab9c25** — how the AwsWs WS URL is built at runtime (no hardcoded `wss://`). → Slice 3.

---

## 5. Rust types

See `rust-types/src/lib.rs` — the `AwsN` operation enum, Nakama storage/RPC types, and the request/response
shapes a nakama-lite backend needs. Types are string-exact (typos preserved) so a generated client/server
matches the game byte-for-byte.

---

## 6. Disassembly verification (2026-12-17)

Verified against the completed Ghidra DB via `scripts/ghidra-query` — full evidence in `disasm/DISASM-EVIDENCE.md`
(+ raw `disasm/*.json`, per-function pseudo-C in `decomp*/`). This upgrades the strings-backed findings above to
disassembly-backed (§9).

- **Native RPC registry confirmed:** the `AwsN_*` ops are registered in dispatch **Table 1 @ `0x1440d7100`**
  (16-byte `{name_ptr, handler_ptr}` stride). Each handler is a thin UE `exec` thunk that unpacks the RPC context
  and forwards to the real impl — proving the ops are 100% native (fnd_10 now disasm-backed).
- **NakRPC is a generic passthrough (resolves unk_aef62d8e):** `AwsN_NakRPC` (`FUN_140a48700`) unpacks the RPC
  name + payload (UTF-16) and calls `FUN_14093a1d0`, which invokes the Nakama client's vtable RPC fn (`+0x240`).
  The RPC *names* are runtime-supplied by the caller (pak/Blueprint); only `healthcheck_rpc` + `masterstartfunction`
  are literal in the exe. A replacement backend must serve the names the pak sends (recoverable from pak script).
- **t17os launcher auth is REST:** `FUN_1408ffad0` POSTs `https://2-0-0.play.qa.t17os.t17service.com/auth/get-token`
  (`Content-Type: application/json`), body `{displayName, platformPlayerId (Steam64), gameId:"ProjectHarlock",
  platformId:"steam", authType:"steam", coreVersion:"0.0.1", deviceId}`; token cached as `Currentt17osToken`.
- **DynamoDB is DIRECT (resolves unk_9d89ae21):** leaderboard/player ops build DynamoDB expressions locally on
  table `Leaderboard` (`#playername = :name`, `SET version=:version, score=:score`) with embedded AWS creds
  (`FUN_1408e1fb0`) + linked `aws-cpp-sdk-dynamodb`. See DISASM-EVIDENCE.md §3.
- **Stubbed ops:** `AwsWs_CancelMatchMaking`/`QueryMMTicket`, `DynoLeaderBoardSetScore`, `Ping_OnFail`,
  `GetLambdaObject` are no-ops in this build — a replacement backend must mirror live-vs-stubbed.
- **Open:** NO_HANDLER "data" slots (PollCrewInfo, RaiderMatchmade, TestCheckEntitlements, …) need a
  function-resolution pass.