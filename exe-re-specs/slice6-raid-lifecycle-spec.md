# Slice 6 — Raid Lifecycle / Match-Flow Spec

**Target:** RaidGame — exe native + pak Blueprint/DataTable (read-only static RE).
**Status:** BP/asset-level flow characterization COMPLETE. Native `ARaidGameMode`/`GameState`/`GameSession` lifecycle disassembly = the next layer (turret + join-bounce native already covered in Slices 4/5).
**What this is:** the "how a raid actually plays" spine — from matchmaking, through deploy, the node-based raid, evacuation, and rewards.

> **Depth note (honest):** this is a **Blueprint/asset-level** characterization — grounded in the decoded BP
> function names (`pak-extracted/functions/functions.jsonl`), the node DataTables (`pak-extracted/datatables/`), and the existing
> Slice 3/4/5 native work. The native C++ game-mode lifecycle (`ARaidGameMode`) is the next disassembly layer.

---

## The raid lifecycle, end to end

```
MENU ──► MATCHMAKING (PGOS) ──► JOIN + MATCH START ──► DEPLOY (DropPod)
                                                            │
                                                            ▼
            HANGAR/MENU ◄── REWARDS ◄── ENDMATCH ◄── EVACRAID (escape) or DEATH
                                    (XP/loot/stats)      ▲
                                                         │
                          NODE-BASED RAID: travel nodes, fight AI/players, loot
```

### 1. Matchmaking (pre-raid) — *detail in Slice 3*
- Menu → matchmaking **settings**: match **type**, **region**, **guild** (`SetMatchmakingType`, `SetMatchmakingRegion`, `MatchMakingSettingChanged`, `SwitchToMatchMakingSettings`).
- Matchmaking runs through **PGOS** (backend/launcher plugin), NOT Nakama: `StartedMatchmaking`, `StartAndRefreshMatchmaking`, `SearchForMatch_StartTimer/StopTimer`, `SearchingForMatchTimer`.
- Search variants: **solo** (`StartedSoloMatchSearch`, `SoloPlayerGoToMatch`), **team/crew**, **guild** (`StartMatchmaking_GetMyGuildID_Success/Failed`), **Cpt** (`StartedCptMatchSearch`).

### 2. Join + match start
- Join result: `TriedToJoinAMatchReturn`; state: `UpdateCurrentMatchmakingState`, `SwitchMatchmakingState`.
- **Match-start lock:** `SetMatchStartedDontLetOthersJoin` — once the match starts, no new joiners. This is the client/state half of the **join-bounce** rule; the server enforcement half is `ServerAcceptPlayer_Validate` (`FUN_140b30420`, Slice 4).

### 3. Deploy — the DropPod (entering the raid)
- Players enter the raid via **DropPod**: `PlayerReadyToDeploy`, `DropPod_Movement`, `DropPodisBreaching`, `DropPodBoosting`, `Using_DropPod01..04`, `UpdateDropPodhealth`, `SetDropPodUISpeeds`, `Analytics_DropPodUsed`.
- The DropPod docks at a node's `PlayerStartForDroppodDockedTag` (see §4).

### 4. Raid structure — the node system (`MasterNodeSpawns`, 59 rows)
A raid takes place across **nodes** (points of interest). Each row defines a node spawn:
- **Real combat/loot nodes** (non-cosmetic): `CapitalShip`, `SpaceStation`, `AsteriodMine`, `MerchantShip`, `MoonBaseWhitebox`, `NavyOutpostWhitebox`, `PrisonWhitebox`, `ColonyCruiser`, `Fortress`, `RebelBase`, `PlanetKiller`, `MiniMine`, plus AI-test nodes (`AIGYM`, `RatGYM`, `EliteGYM`, `MeleeGYM`, `CivilianGYM`, `CamperGYM`, `SASTeam`, `CommandoTeam`, `RaiderModeGYM`, `SingleDebugGYM`).
- **Cosmetic/background** (`bCosmeticOnly:true`): `DecoSpace01..19`, `Background01..08`, `WatchTower`, mine clusters — scenery only.
- **Per-node fields:** `ToSpawnHere` (node-actor Blueprint), `StreamLevelToGoTag` (level streamed in), `PlayerStartForDroppodDockedTag` (DropPod dock point), `AILoadoutsToSpawnInLevelStream` (AI loadout table), `NumberOfAIToSpawn`, `bHasToBeUnique`, `bDoesntRandomRotate`.
- AI loadout tables per node type (`NodeSystem/AiLoadoutTables/*`): MoonBase, NavyOutpost, Prison, Spaceport, MerchantShip, CapitalShip, ColonyCruiser, Fortress, BaronShip, RaiderMode, etc.

### 5. Raid gameplay (what you do at nodes)
- **Combat:** weapons + **turrets** (`MYTurret` native authority, Slice 5) + ships/frigates. Player-state enum `EPlayerTranisitionState::TurretControl` [sic].
- **AI:** GOAP-driven (`AIActionsTable` 17 rows, `AIGoals` 55 rows, `GOAPAction`/`GOAPBrain`/`RaidGOAPController`), spawned per node from the loadout tables.
- **Loot:** large loot-table system (`Data/Loot/*` — AILoot, BasicLootTable, AmmoLootTable, ship/base-specific tables).
- **Replication:** all of the above replicates via the UE surface mapped in Slice 5 (~980 `Server_*`/`Client_*`/`NetMulticast_*`/`OnRep_*` tokens).

### 6. Raid end — EvacRaid → EndMatch → Rewards
- **Escape:** `EvacRaid`, `EvacSpawnTriggeredEvent` (also `Client_EvacRaidTurret` on the native side). Evacuate = extract from the raid.
- **End-match screen:** `SwitchToEndMatchScreen`, `Switch_EndMatch_State`, `Refresh_EndMatchInfo`, `SetEndMatchTime`, `LeaveMatch_FadeOutHUD`; UI = `SIGIS_EndMatch`, `SIGIS_EndMatch_Statistics_Row`, `SIGIS_EndMatch_Kills_Row`, `SIGIS_EndMatch_MissionResult_SubWidget`, `SIGIS_EndMatchReportPlayer`.
- **Rewards:** `RunReward`, `SetupRewardRow`, `CalculateEndMatchXP`, `Analytics_CoreMissionCompleted`; UI = `SIGIS_RewardPannel`, `CoreMissionReward_SubWidget`, `ContractRewardRow/Item`, `TournReward_SubWidget`.
- Then back to hangar/menu.

### Game modes (grounded — what's actually in the artifacts)
- Native game-mode classes (SUBSYSTEM-MAP): `ARaidGame_Menu`, `ARaidGame_Space`, `ARaidGame_FreeForAll`, `ARaidGame_TeamDeathMatch`.
- **RaiderMode** is a distinct mode (`RaiderMode/RaiderModeStartingItems`, `RaiderMode_Spawner_Table`, `RaiderModeGYM` node).
- BP cast target `Station_Game_Mode` (seen in `Guide_Widget`).
- Note: the earlier "Normal/Raider/Escape/Guild" shorthand maps loosely — "Raider" = RaiderMode; "Escape" = the EvacRaid extraction loop; "Guild" = guild matchmaking. The concrete mode classes are the four `ARaidGame_*` above. Flag if a different canonical mode list is wanted.

---

## What this means for self-host / modding
1. **The raid loop is engine-side (UE 4.26), client-hosted listen-server.** A self-hosted *backend* doesn't reimplement it — it must satisfy the join/session path (Slice 4) and let the replication run (Slice 5).
2. **Mod surface:** nodes, AI loadouts, loot tables, and game-mode behavior are all **data (DataTable/Blueprint)** — the most mod-friendly layer. Changing `MasterNodeSpawns`, an AI loadout table, or a loot table alters raid content without touching native code.
3. **The join-bounce gate sits at match-start** (§2) — the single choke point for "friends join my server."

## Open items (Slice 6)
- **Native `ARaidGameMode`/`GameState`/`GameSession` lifecycle disassembly** — the authoritative start/run/end logic + how it drives the DropPod/node/evac flow. (Next Ghidra target.)
- Confirm the **evac/escape trigger** (what starts `EvacRaid` — reach a ship? a timer? an extract zone?) at the BP/native level.
- Reconcile the exact **game-mode set** against the native `ARaidGame_*` vtables.