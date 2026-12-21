# Slice 20 — RaidGame Native Match Lifecycle (behaviour layer)

**Target:** native `ARaidGameMode` / `ARaidGameState` / `ARaidGameSession` — behaviour-level disassembly,
the join-gate flow, and the native matchmaking chain.
**Status:** behaviour layer LANDED on top of Slice 6 (BP/asset flow) and Slice 7 (class-registration layer).
This slice answers Slice 6's open item ("native ARaidGameMode lifecycle disassembly") and Slice 7's open
items ("per-class lifecycle overrides" partially, "scale the name→VA bridge").
**Method:** 100% read-only static RE. `scripts/native_names` (PE string→VA) + `scripts/ghidra-query`
(CraftQuery.java) against the completed Ghidra DB (`target-eae97d2fc03d`). Game exe never touched.

Raw evidence: `disasm/native_names-lifecycle.json`, `disasm/native_names-lifecycle2.json`,
`disasm/stage29-raidgame-lifecycle.json`, `disasm/stage30-raidgame-lifecycle2.json`,
`disasm/stage31-raidgame-lifecycle3.json`, `disasm/stage32-descriptors.json`,
`disasm/stage33-gamelift-table-back.json`, `disasm/stage34-gamelift-table-gap.json`.

---

## 1. Native class registration — the full chain (deepens Slice 7 §1–3)

Every RaidGame native class is wired through **three layers**, all verified by decompile:

1. **StaticClass stub** (lazy cached UClass):
   | Class | Stub | cached global | instance size | flags |
   |---|---|---|---|---|
   | `ARaidGameMode` | `FUN_14a382c80` | `DAT_1458364e8` | 0x580 | 0x1000000c |
   | `ARaidGameState` | `FUN_1418e5720` | `DAT_145836668` | 0x2e0 | 0x10000004 |
   | `ARaidGameSession` | `FUN_14a3e49d0` | `DAT_145836658` | 0x340 | 0x10000004 |

   All three decompiled this slice — each is `if (cached == 0) FUN_141ae4140("/Script/RaidGame", "<Name>",
   &cached, …, size, …, flags, …, arg13=superclassStub, …); return cached;` exactly as Slice 7 §2 described.
   `ARaidGameMode` passes `arg13 = FUN_140a5b7d0` (→ `ASIGISGameMode`), `ARaidGameState` passes
   `FUN_140a5bfe0` (→ `ASIGISGameState`); `ARaidGameSession` passes the unwired `0x1418e5e50` (Slice 7 §4).

2. **Registration hooks** (NEW this slice): the class-name strings (`ARaidGameMode` @ `0x1445ec360`,
   `ARaidGameState` @ `0x1445f3390`, `ARaidGameSession` @ `0x1445f2eb8`, all UTF-16 in `.xtext`) are each
   referenced by exactly one small hook function that calls the UE native-class declaration registrar:
   | Hook | Registers | Calls |
   |---|---|---|
   | `FUN_140682f90` | ARaidGameMode | `FUN_141c39500(FUN_1418df6d0, thunk_FUN_14a382c80, "ARaidGameMode", "/Script/RaidGame", 0,0,0)` |
   | `FUN_140683520` | ARaidGameSession | `FUN_141c39500(&LAB_1418e6140, thunk_FUN_14a3e49d0, "ARaidGameSession", …)` |
   | `FUN_140683560` | ARaidGameState | `FUN_141c39500(&LAB_1418e6170, FUN_1418e5720, "ARaidGameState", …)` |

   `FUN_141c39500` is the shared UE "native class declaration" registrar (descriptor + StaticClass thunk +
   package + name). All three hooks are referenced from a **module registration table at `0x14401d080`**
   (mixed function/data pointer array — the module's native-class manifest; the Mode hook sits at slot
   `0x14401d0b0`, Session at `0x14401d110`, State at `0x14401d120`) and from an engine-side class list at
   `0x14ecbb908/9a4/9b0`.

3. **Class descriptor / metadata** (NEW): `ARaidGameMode`'s descriptor accessor `FUN_1418df6d0` lazily
   builds `DAT_1458364e0` via `FUN_141c47050(&DAT_1458364e0, &descriptor@0x1445ebfe0)`. The descriptor
   struct at `0x1445ebfe0` = { StaticClass thunk ptr, 5 data ptrs, flags `0x300000002`, `0x2b`, `0x8002ac`,
   **embedded FName strings** }. Decoded embedded names:

   **`BotPawnClass`, `ControllerAI`, `BotGuardPawnClass`, `ControllerGuard`, `BotMilitaryPawnClass`,
   `ControllerMilitary`, `ISASpaceGameMode`, `ISASpaceStationMode`, `AllowAI`**

   Reading: `ARaidGameMode` natively references the **bot/AI pawn + controller class set** (the raid's
   AI spawn surface — feeds Pillar 4 / the node `AILoadoutsToSpawnInLevelStream` system), **two additional
   game-mode classes** (`ISASpaceGameMode`, `ISASpaceStationMode` — reconciles part of Slice 6's
   "game-mode set" open item alongside `ARaidGame_Menu/Space/FreeForAll/TeamDeathMatch`), and an
   **`AllowAI`** flag/property (the mode-level AI enable switch).

## 2. The join-gate flow — behaviour level (deepens Slice 4 §1 candidate B)

`FUN_140b30420` fully decompiled (stage29). It is a **UE server-RPC exec thunk** for
`ServerAcceptPlayer_Validate`, and its descriptor block is now mapped:

**RPC descriptor block @ `0x144159c98`** (stage32 ptr dump):
```
0x144159c98  UTF-16 "ServerAcceptPlayer_Validate"   (validate fn name)
0x144159cd0  → "ServerAcceptPlayer"  (ASCII, @0x144159058)
0x144159cd8  → FUN_140b30420         (the validate/exec thunk)
0x144159ce0  → "ServerRemovePlayer"  (ASCII, @0x144159070)
0x144159ce8  → FUN_140b304f0         (ServerRemovePlayer thunk — sibling RPC)
0x144159cf0+ EAcceptanceTypeFrame enum:
             NOT_SET (=0), ACCEPT (=1), REJECT (=2)   [name strings + values]
```

**Thunk behaviour** (`FUN_140b30420`, 202 B):
1. Unpacks one RPC param from the params frame (`param_2+0x18/0x20/0x80` — the same UE param-marshalling
   shape used by every exec thunk; see §3).
2. Calls **vtable `+0xdd8`** on the target object = the real `ServerAcceptPlayer_Validate` implementation.
3. Validate returns 0 (reject) → routes to `FUN_141ae7e20(L"ServerAcceptPlayer_Validate")` (reject/log path).
4. Validate returns non-zero (accept) → calls **vtable `+0xde0`** = the real `ServerAcceptPlayer` RPC.
5. Frees the unpacked param.

Adjacent vtable slots (`+0xdd8` validate / `+0xde0` process) = the UE generated validate→process RPC pair.
The `EAcceptanceTypeFrame` enum (NOT_SET/ACCEPT/REJECT) is **GameLift's player-acceptance vocabulary** —
this hardens Slice 4 candidate B (GameLift `AcceptPlayerSession` validation) as the join-gate mechanism:
the server-side accept decision is expressed in GameLift session-acceptance terms, not EAC terms.

**Name survey:** standalone `InitGame` does NOT exist in the exe (the only hit is `InitGamePhys` @
`0x144042610`, referenced by `FUN_1407ec930`). `PostLogin`, `HandleStartingNewPlayer`, `RestartPlayer`,
`StartPlay`, `EndMatch`, `EvacRaid`, `ServerAcceptPlayer`, `ServerRemovePlayer` exist only as
**FName-table entries** (clustered in the `0x144c2xxxx`/`0x14415xxxx` name regions) — engine/BP dispatch
names, not native-string-referenced overrides. (`PostLogin` UTF-16 @ `0x1440e8fe0` has one xref from
`0x14661e196` inside `.xcode` — EAC-packed noise, not a live code reference.) The native lifecycle
overrides are dispatched via vtable/UFunction pointers, consistent with Slice 7 §5.

## 3. The native matchmaking chain (AwsWs / GameLift) — NEW

### 3a. GameLift operation registry (the client's full backend surface)

A contiguous, alphabetically-sorted **(API-name string → handler function)** pair table at
**`0x14413ec10`–`0x14413ef58`** (53 ops; stages 31/32/34 dumps). This is the native GameLift/AwsWs
operation registry — what the client can ask the backend to do:

| API | Handler | API | Handler |
|---|---|---|---|
| DescribeGameServerInstances | FUN_140b0aa50 | ListGameServers | FUN_140b10520 |
| DescribeGameSessionDetails | FUN_140b0af30 | ListScripts | FUN_140b10940 |
| DescribeGameSessionPlacement | FUN_140b0b3c0 | ListTagsForResource | FUN_140b10d10 |
| DescribeGameSessionQueues | FUN_140b0b8d0 | PutScalingPolicy | FUN_140b11050 |
| DescribeGameSessions | FUN_140b0be00 | RegisterGameServer | FUN_140b11420 |
| DescribeInstances | FUN_140b0c380 | RequestUploadCredentials | FUN_140b11950 |
| DescribeMatchmaking | FUN_140b0c860 | ResolveAlias | FUN_140b11d00 |
| DescribeMatchmakingConfigurations | FUN_140b0ccd0 | ResumeGameServerGroup | FUN_140b12020 |
| DescribeMatchmakingRuleSets | FUN_140b0d290 | SearchGameSessions | FUN_140b12470 |
| **DescribePlayerSessions** | FUN_140b0d700 | StartFleetActions | FUN_140b12a40 |
| DescribeRuntimeConfiguration | FUN_140b0dc60 | **StartGameSessionPlacement** | FUN_140b12e30 |
| DescribeScalingPolicies | FUN_140b0dfa0 | **StartMatchBackfill** | FUN_140b13620 |
| DescribeScript | FUN_140b0e400 | **StartMatchmaking** | FUN_140b13d30 |
| DescribeVpcPeeringAuthorizations | FUN_140b0e7e0 | StopFleetActions | FUN_140b143d0 |
| DescribeVpcPeeringConnections | FUN_140b0ead0 | StopGameSessionPlacement | FUN_140b147c0 |
| GetGameSessionLogUrl | FUN_140b0ee70 | StopMatchmaking | FUN_140b14cd0 |
| GetInstanceAccess | FUN_140b0f170 | SuspendGameServerGroup | FUN_140b14fc0 |
| ListAliases | FUN_140b0f570 | TagResource / UntagResource | FUN_140b15410 / FUN_140b15790 |
| ListBuilds | FUN_140b0f980 | UpdateAlias / UpdateBuild | FUN_140b15b60 / FUN_140b160b0 |
| ListFleets | FUN_140b0fd10 | UpdateFleetAttributes / …Capacity / …PortSettings | FUN_140b164f0 / 169d0 / 16da0 |
| ListGameServerGroups | FUN_140b10140 | UpdateGameServer / …Group / …Session / …Queue | FUN_140b17280 / 17700 / 17c20 / 18110 |
| | | UpdateMatchmakingConfiguration / …RuntimeConfiguration / …Script | FUN_140b189f0 / 19250 / 19630 |
| | | ValidateMatchmakingRuleSet | FUN_140b19cf0 |

**Key architectural fact:** the registry contains **no `Create*` / `Delete*` / `Claim*` / `Terminate*`
operations** — the client's GameLift surface is a read/manage/placement subset. The client never creates
or destroys fleet/session resources; that is the backend's job. For a self-hosted Rust backend this is
the contract surface it must satisfy (search/describe/start/stop matchmaking + session placement +
player-session describe).

### 3b. Exec thunks → impl

`StartMatchmaking`'s registry handler `FUN_140b13d30` is a **UE UFunction exec thunk** (identical
param-marshalling shape to the join gate: unpack from `param_2+0x18/0x20/0x38/0x80`, UTF-16→FString via
`FUN_1407f0780`+memcpy, ~7 params). It delegates to the real native impl **`FUN_140acf050`**.
`StartMatchBackfill`'s handler is `FUN_140b13620` (same shape).

### 3c. Error/result marshalling twins

`FUN_140abaf40` and `FUN_140ac2cc0` are near-identical AwsWs result callbacks (stage30 decompiles):
each reads the AWS response struct (`+0x330` flag, `+0x220` enum→bool via `FUN_140ad2990`, `+0x268` msg
length, `+0x258/0x270` cstr), builds `"StartMatchmaking error: "` / `"StartMatchBackfill error: "` +
message via `aws_mem_acquire`, converts to FString, stores to the out-param, sets the success flag.
This is the native error path of the Slice 3/19 AwsWs matchmaking flow.

## 4. ARaidGameState caller census

`ARaidGameState::StaticClass` (`FUN_1418e5720`) has exactly **17 direct call sites** (stage29):
`FUN_1417bf810, FUN_1417cbff0, FUN_1417cc720, FUN_1417d2780, FUN_1417db140, FUN_1417db4f0,
FUN_1417db5c0, FUN_1417ddab0, FUN_1417eefd0, FUN_141803b40, FUN_14181fa40, FUN_141826900,
FUN_141835c40, FUN_1418421e0, FUN_1418645c0, FUN_141864e90, FUN_141864f40` (+ indirect via
`FUN_1418e4720`). The raid gameplay code touches game state pervasively — consistent with the
state-driven raid flow in Slice 6.

## 5. What this closes / what remains (honest depth note)

**Closes:** Slice 6 open item #1 (native lifecycle disassembly) at behaviour level for the
registration + join-gate + matchmaking chain; Slice 7 open items "scale the name→VA bridge" (done for
the lifecycle names) and partially "resolve the full native inheritance chain" (arg13 superclasses
re-confirmed; `ISASpace*` mode classes found).

**Remains (recoverable on demand via the same bridge — none asserted unnecessary):**
- Full vtable override enumeration per class (vtables are built at runtime by `FUN_141adacb0` inside the
  registrar; static vtable hunting = the next layer down).
- `FUN_140acf050` (StartMatchmaking impl) + `FUN_140b304f0` (ServerRemovePlayer thunk) decompiles.
- Native `EvacRaid`/`EndMatch`/reward flows (currently BP-name-level only, Slice 6 §6).
- Full registration-table manifest (`0x14401d080` continues past the 24 slots dumped) — a docs-pass item.

## 6. Self-host implications

1. **The join-gate contract is now concrete:** a Rust GameLift shim must satisfy the
   `ServerAcceptPlayer_Validate` → `ServerAcceptPlayer` pair with an `EAcceptanceTypeFrame::ACCEPT`
   decision; the reject path (`REJECT`/validate-fail) is where the ~3 s bounce closes the connection
   (Slice 4). Runtime confirmation still PARKED pending consent + AC ground rules.
2. **The backend surface is the 53-op registry (§3a)** — a self-hosted Rust backend implements this
   subset; no Create/Delete operations are expected from the client.
3. **The raid loop itself stays engine/BP-side** (Slice 6 §"self-host" #1) — the native side is
   registration + RPC + matchmaking plumbing, exactly as this slice mapped.