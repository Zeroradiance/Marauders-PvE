# Slice 3 — Matchmaking Flow Spec

**Target:** `RaidGame-Win64-Shipping.exe` (read-only static RE).
**Status:** strings-backed spec complete + targeted disassembly enrichment landed (AwsWs/Nakama
matchmaking paths — cross-referenced below). Ghidra deep analysis is complete (full exe sweep,
232,874/232,886 saved-C), so the cross-referenced anchors below ARE disassembly-verified; the
remainder stays strings-backed.
**Companion Rust types:** `rust-types/src/lib.rs` (`MatchmakingStatus`, `MatchmakingMode`, MM request/response).

Matchmaking is the bridge from "player wants a raid" to "player is in a GameLift/dedicated session."
It is **multi-transport** and has **three distinct state machines** plus a join handshake. This spec maps
what the client sends/expects so a self-hosted backend (or the existing Lua mod bypass) can drive it.

---

## 1. The transports (three layers, not one)

| Layer | Entry points | Notes |
|---|---|---|
| **AwsWs** (custom WS) | `AwsWs_StartMatchMaking`, `AwsWs_StartSoloMatchMaking`, `AwsWs_QueryMMTicket`, `AwsWs_CancelMatchMaking` | The game's *custom* matchmaking websocket, inside the exe's own WS stack. `AwsWs_StartMatchMaking` @ `0x1440c7e20` (.xtext) has 6 xrefs. WS URL is built at runtime (unk_01ab9c25 — no hardcoded `wss://`). |
| **Nakama MM** | `AwsN_NakStartMM`, `AwsN_NakStartSoloMM`, `AwsN_CancelMM`, `AwsN_SetActiveMMRegion`, `AwsN_RaiderMatchmade`, `Aws_GetActiveMMRegion` | Matchmaking kicked off *through Nakama RPC* (the 78-op surface from Slice 2). Ticket bookkeeping: `ClearNakMatchmakingTicket`, `GetCrrentNakMatchmakingTicket` [sic]. |
| **AWS GameLift MM** | `StartMatchmakingRequest`/`Result`, `StopMatchmakingRequest`, `DescribeMatchmakingRequest`, `CreateMatchmakingConfigurationRequest`, `CreateMatchmakingRuleSetRequest`, etc. | The aws-cpp-sdk GameLift matchmaking API (over WinHTTP — hookable). Full config/rule-set CRUD present. |

> The assessment (§2) describes the live flow as: matchmaking via `AwsWs_StartMatchMaking` (solo) or PGOS
> crews (captain) → GameLift allocates a server → join is `open <ip>:7777` with URL options. The Nakama
> `NakStartMM` path is the newer/custom wrapper over the same outcome.

---

## 2. Matchmaking modes

`EMatchmakingMode` (exe string):
```
EMatchmakingMode::_Normal    // standard raid
EMatchmakingMode::_Raider    // "raider" mode — paired with AwsN_RaiderMatchmade
```
Solo vs party is selected by the entry point (`*SoloMatchMaking` vs `*MatchMaking`).

---

## 3. The three state machines (all observed as exe enums)

### 3.1 `EClientMatchmakingStatus` — the client-side lobby/MM UI state
```
Dummy, Pending, Searching, Accepting, Preparing, Starting,
Placing, Completed, Canceled, Terminated, TimedOut, Error
```
Mutex granularity: `EClientMatchmakingMutexType::{PerMatchmakingConfig, PerPlayer}`.

### 3.2 `EMMatchmakingStatus` — the session/orchestration state (high-level)
```
Inactive, WaitingForMatchmakingService, WaitingForPlayers,
WaitingForServer, MatchFound, InMatch
```

### 3.3 `EMatchMakingStatus` — the GameLift ticket state (aws-cpp-sdk)
```
NOT_SET, QUEUED, SEARCHING, REQUIRES_ACCEPTANCE, PLACING,
COMPLETED, CANCELLED, FAILED, TIMED_OUT
```

**Flow sketch (client view):**
`Pending → Searching → (MatchFound | REQUIRES_ACCEPTANCE) → Accepting → Preparing → Placing → Starting → InMatch`
with `CancelMM`/`AwsWs_CancelMatchMaking` able to drive `Canceled` from `Searching`/`QUEUED`, and
`TimedOut`/`FAILED` as terminal error states.

---

## 4. Matchmaking data fields (wire/struct names, observed)

Lowercase snake_case fields (the JSON/struct payload the MM layer carries):
```
matchmaking_creator_id      matchmaking_status        matchmaking_message
matched_players             match_attributes          match_start_time
match_end                   match_end_time            round_start_time
match_zone_end              party_id                  party_name
total_matched_lobbies_count
battle_session_id           player_battle_session_id  player_id
battle_session_info         battle_session_data       battle_session_provider
battle_created_time         battle_properties         battle_data_list
world_battle_sessions       new_world_battle_session_id
new_player_battle_sessions  cur_player_battle_session_info
```
Region/ping fields: `ActiveMMRegion`, `activeRegions`, `AmazonRegionPings`, `AvgPingMs`,
`AveragePingRound`, `BadPingThreshold`, `CurrentRegion`, `ClientPing`, `GetPingsForMatchMaking`.
Ticket fields: `MatchmakingTicket`, `MatchMakingTicket`, `MatchMakingTicketFrame`, `MMatchMakingTicket`,
`backfillTicketId`, `AddTicketIds`, `bTicketInProcess`, `construct_stateful_ticket`, `construct_stateless_ticket`.

---

## 5. The join handshake (matchmaking result → server)

When MM resolves, the client gets a **GameLift session + player id** (finding fnd_6) and joins via UE
`open <ip>:7777?<opts>`. Assessment §2 lists the URL options; the exe confirms the identifiers:
```
PID, EOS, player_id, player_battle_session_id   (confirmed as exe strings)
UPN, SHIP, CREW, CPT, PNAME, NUM, GUILD, code, error   (assessment-derived; not all literal in exe)
```
Server-side acceptance: `ServerAcceptPlayer` / `ServerRemovePlayer` (on `AGameLiftPlayerController`,
per assessment §2/§6). Battle-session lifecycle strings present: `AcceptPlayerBattleSession`,
`ActivateBattleSession`, `JoinWorldBattleSession`, `ClientJoinWorldBattleSessionParams/Result`.

**Kick/bounce surface (relevant to Slice 4):** `ServerKickPlayer`, `ToKickPlayerID`, `KickPlayerId`,
`PlayerToKick`, `ServerDisconnectFromLobby`, `EPlayerSessionEvt::SessionExpired_KickoutByGame`,
`...KickoutByBan`, `...KickoutByAnotherLogin`, `...KickoutByTitleRegionClosed`,
`...KickoutByAccountCanceled`, `EWeaverSessionState::Kicked`, `EWeaverSessionErrorCode::Kickout`.

---

## 6. What a self-hosted backend must serve for MM

1. **A matchmaking ticket lifecycle** matching `EMatchMakingStatus` (QUEUED→SEARCHING→PLACING→COMPLETED,
   plus REQUIRES_ACCEPTANCE for party-accept flows).
2. **Region/ping selection** (`SetActiveMMRegion`, `GetPingsForMatchMaking`) so players land in a sensible region.
3. **A session allocator** that returns `{ ip, port, player_battle_session_id, player_id }` — the
   GameLift `CreatePlayerSession` equivalent. For self-host this is the "GameLift shim" (assessment §5):
   a small Rust service, not real AWS.
4. **The Nakama MM RPCs** (`NakStartMM`/`NakStartSoloMM`/`CancelMM`/`RaiderMatchmade`/`SetActiveMMRegion`)
   from the Slice-2 surface, OR the mod's Lua bypass (already works offline).
5. **Join acceptance** that does NOT bounce legitimate joiners (Slice 4 — the join-bounce is the native check
   that closes joiners ~3 s after login; candidate causes include a native GameLift `AcceptPlayerSession`
   check, an EAC/EOS challenge, or an engine replication failure during world load).

### Open unknowns (Slice-3)
- **unk_01ab9c25** — how the AwsWs WS URL is built at runtime (no hardcoded `wss://`). Needs disassembly of
  `AwsWs_StartMatchMaking` @ `0x1440c7e20` and its callers.
- The exact AwsWs message format (assessment §3 item 2: "protocol shape entirely unknown").
- Whether MM is driven by Nakama RPC, AwsWs, or GameLift SDK in the *current* build (all three surfaces exist).

### Disassembly verification (2026-12-17) — see `disasm/DISASM-EVIDENCE.md`

- **Nakama MM path → GameLift:** `AwsN_NakStartMM` (`FUN_140a48940` → `FUN_14093a4b0`) and `AwsN_NakStartSoloMM`
  (`FUN_140a48b30` → `FUN_14093b080`) set `region` / `FleetAlias` / `+properties.region:` — i.e. the Nakama MM
  RPCs resolve to a **GameLift** fleet/session (`aws-cpp-sdk-gamelift` linked; ARN regex
  `^arn:aws:gamelift:…::gamesession/fleet-…`; `CreatePlayerSession error:`).
- **AwsWs MM path:** `AwsWs_StartMatchMaking`/`StartSolo` (`FUN_140a4ac40`) dispatch through a **CFG-protected
  indirect call** (`_guard_check_icall`) — the real impl/vtable slot is the next static target (unk_01ab9c25).
- **Stubbed:** `AwsWs_CancelMatchMaking`/`QueryMMTicket` (`FUN_140a4ab50` → `FUN_1408d0390`) are **free-only
  stubs** in this build — cancel/query-ticket are not implemented natively here.
- **unk_01ab9c25 status:** no hardcoded `wss://`; `webSocketUrl` is a GameLift *server*-SDK field (not the client
  URL); the AwsWs URL is assembled at runtime. Next: resolve the CFG indirect target / libwebsockets connect call,
  or one runtime observation (consent-gated).
- **Ping** = per-region RTT probe (`FUN_1408f4980`), backing `GetPlayerRegionPings` — region selection for MM.