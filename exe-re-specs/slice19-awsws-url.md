# Slice 19 — AwsWs WebSocket URL Assembly (unk_01ab9c25 RESOLVED to structure)

**Target:** `unk_01ab9c25` — the last backend unknown: **how the AwsWs custom-matchmaking WebSocket URL is
assembled** (prior verdict: "assembled at runtime, not a literal" — this slice recovers the *structure*).
**Status:** URL structure recovered; production base confirmed **not a static literal** (runtime-resolved).
This closes the **fu-wsurl** item at static-RE depth.
**Method:** 100% read-only. `scripts/native_names` + `scripts/ghidra-query` + `scripts/jsonx` + `dd` string context.

Raw evidence: `disasm/native_names-awsws.json`, `native_names-awsws-host.json`, `native_names-awsws-tmpl.json`,
`stage22-awsws-startmm.json` (StartMM thunk), `stage23-loopback-xref.json`, `stage25-loopback-fn.json`,
`stage26-loopback-consumer.json`, `stage27-ccd40.json`, `stage28-websocket-fn.json`.

---

## 1. The URL structure: base host:port + identity query string

The AwsWs URL is **not one opaque string** — it is assembled as **`<base host:port>` + `?` + a query string of
player/session identity params**. The query-param fragments live adjacent in `.xtext` and are concatenated by the
URL builder `FUN_1409daeb0`:

| Query param fragment | Meaning |
|---|---|
| `?player_battle_session_id=` | the crew/match **battle-session** id |
| `?player_id=` | the player id |
| `?GUILD=` | guild id |
| `?EOS=` | Epic Online Services id |
| `?PNAME=` | player name |
| `?NUM=` | slot/number |
| `?CPT=` | cpt (checkpoint/caption — TBD) |
| `?CREW=` | crew id |
| `?SHIP=` | ship id |
| `?UPN=` | UPN (Xbox/online-player-name — TBD) |
| `?PID=` | platform id |

So the client connects to the matchmaking WS carrying its **session + identity context** in the query string.
`player_battle_session_id` ties directly to the crew/group-lobby concept (see §3).

## 2. The base is environment-selected; `127.0.0.1:7777` is the LOCAL base

- `FUN_1409d99c0` and `FUN_1409ccd40` each build the literal **`"127.0.0.1:7777"`** (15 chars) and pass it to
  `FUN_1409daeb0` (the URL builder). `FUN_1409ccd40` tags it **`L"local"`** — so `127.0.0.1:7777` is the
  **local-environment** base.
- **Neither builder has a direct caller** (ghidra-query returns no callers) — they are invoked through the
  **CFG-protected indirect dispatch** (`_guard_check_icall`) noted in the prior verdict, i.e. an environment
  table selects which base-builder runs. This is why the URL "isn't a literal" at any single call site.
- **There is no hardcoded non-local (qa/prod) AwsWs host literal in the exe.** Scans for `wss://`, host
  templates (`intlgame`/`ws.`/`t17os` host forms), and `MatchMakingUrl`/`wsUrl`/`connect_url` found **no AwsWs
  production host**. The production base is therefore **supplied at runtime** — consistent with the prior
  verdict (from the t17os token response / MM-backend response / region data).

## 3. What the session identity ties to (cross-links)

- **`battle_session`** appears as `old_world_battle_session_id`, `new_world_battle_session_id`,
  `cur_player_battle_session_info`, `battle_session_data` — these are **crew/group-lobby event fields**
  (`ClientLobbyInfoUpdatedEvt`, `ClientGroupNameChangeEvt`, `InvitePlayersToGroupRsp`,
  `ClientGetGroupDiscoveryList`). So the AwsWs `player_battle_session_id` is the **crew's world battle-session**
  — the matchmaking WS carries the crew identity established in the lobby (PGOS-side, Slice 16).
- **Matchmaking is layered on GameLift:** the error strings `StartMatchmaking error:`, `StartMatchBackfill
  error:`, `StartGameSessionPlacement error:`, `StopFleetAction` and fields `matchmakingTicket`,
  `matchmakingConfigurationArn`, `getInstanceAccessRequest/Result`, `CreateFleetLocations`,
  `DESIRED/MINIMUM/MAXIMUM/PENDING/ACTIVE` are the **aws-cpp-sdk-gamelift** surface. So AwsWs matchmaking
  rides on GameLift fleet/session infra (Slice 3 / network assessment §2.4).
- **Region/token resolution:** `Currentt17osToken`, `OnMatchMakeFailed`, `PlayableRegions`, `PingRegions`,
  `MotherRegions`, `AveragePingRound` show the MM endpoint/region is resolved from the **t17os token + region
  ping data** (Slice 16 auth + §6 ping). This is the runtime path that supplies the production base.

## 4. Side findings from this pass (backend-adjacent)

- **Twitch integration:** `https://6k5kfs3jyewaiy22mlavb7senq0iqhjt.lambda-url.eu-west-1.on.aws/` +
  `https://id.twitch.tv/oauth2/authorize?response_type=...&scope=channel:manage:redemptions` — a **Twitch
  OAuth + AWS Lambda** surface for channel redemptions/drops. A backend integration not previously cataloged;
  relevant to "the whole game" (third-party account linkage), not to the raid server.
- **Title/region config surface:** `amazonaws.com` near `titleType`, `titleVersion`, `titleNews`,
  `activeRegions`, `us-east`, `contractstarttime`, `chapterprogressions` — the backend title/config feed.

## 5. Verdict + what would close it further

**Resolved (static):** the AwsWs WS URL = **per-environment base host:port + identity query string**
(`player_battle_session_id`, `player_id`, `GUILD`, `EOS`, `PNAME`, `NUM`, `CPT`, `CREW`, `SHIP`, `UPN`, `PID`).
Local base = `127.0.0.1:7777`. Production base = **runtime-resolved** (t17os token / region / MM response), not
a static literal. Matchmaking rides on **GameLift**; session identity ties to the **crew battle-session**.

**To fully close (needs consent-gated runtime, parked):** capture one live MM connect to read the production
base host the client actually dials, and the exact query values. Statically, the CFG-indirect env table could be
traced to enumerate all base-builders, but the production value is data, not code.

**Self-host implication:** a self-hosted AwsWs replacement listens on a base host:port (the mod's redirect or a
local listener) and accepts the identity query string; it must issue/accept the `player_battle_session_id` +
player identity the client sends, and mirror the GameLift-backed MM ticket flow.