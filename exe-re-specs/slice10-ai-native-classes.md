# Slice 10 — AI Native Class Layer (controllers, bots, GOAP)

**Target:** native AI classes — `ARaidAIController`, `ARaidAIShipController`, `ARaidGOAPController`, `ARaidBot`,
`ARaidNodeBot`, `UGOAPBrain`, `UGOAPAction` (exe side).
**Status:** native class-registration layer mapped via the name→VA bridge (same method as Slices 7/8/9). This
is the **re-ai pillar's** native-class foundation.
**Method:** 100% read-only. `scripts/native_names` + `scripts/ghidra-query`.

Raw evidence: `disasm/native_names-ai.json` (name→VA), `disasm/stage13-ai-names-xref.json` (xrefs),
`disasm/stage14-ai-stubs.json` (stubs), `disasm/stage15-ai-bases.json` (base resolution).

---

## 1. The native AI class family

| Native class | `StaticClass()` stub | cached UClass global | instance size | flags | `arg13` (super) |
|---|---|---|---|---|---|
| `ARaidAIController` | `FUN_1418d2510` | `DAT_145835538` | **0x3b8** | 0x10000004 | `AAIController` (engine) |
| `ARaidAIShipController` | `FUN_14a2d5850` | `DAT_145835588` | **0x378** | 0x10000004 | `AAIController` (engine) |
| `ARaidGOAPController` | `FUN_14a444030` | `DAT_145836a78` | **0x700** | 0x10000004 | **`ARaidAIController`** |
| `ARaidBot` | `FUN_1418d0e10` | (`DAT_145836…`) | **0xce0** | 0x10000004 | **`ARaidCharacter`** |
| `ARaidNodeBot` | `FUN_1418ea010` | `DAT_145836df8` | **0xd50** | 0x10000004 | **`ARaidBot`** |
| `UGOAPBrain` | `FUN_14a152570` | `DAT_145834a00` | **0x30** | 0x10000000 | `&LAB_14087ff00` |
| `UGOAPAction` | `FUN_14a174220` | `DAT_145834918` | **0x1a8** | 0x10000000 | `&LAB_14087ff00` |

Base resolutions (stage15): `thunk_FUN_14381f9b0` = **`AAIController::StaticClass`** (`/Script/AIModule`,
0x328 — the engine AI controller); `FUN_1418d0e10` = **`ARaidBot::StaticClass`** (0xce0), whose own `arg13` =
`FUN_1418d2230` = **`ARaidCharacter::StaticClass`** (Slice 8).

## 2. The two clean hierarchies (and what they mean)

### 2.1 Bots ARE player characters
```
ARaidNodeBot (0xd50) → ARaidBot (0xce0) → ARaidCharacter (0xbe0) → ASIGISCharacter (0x520)
```
The AI bot is a **subclass of the player character**. Bots and players share the same character base —
movement (`ARaidCharacterMovement`), health, replication (`OnRep_Health`, etc.), weapon attachment. The bot
specialization (`ARaidBot`, `ARaidNodeBot`) adds AI-specific state on top. **This is the native-class anchor for
how the game runs AI and players through the same simulation/replication path** — a joiner and a bot are both
`ARaidCharacter`s in the world.

### 2.2 AI controllers drive bots via GOAP
```
AAIController (engine, 0x328)
  ├── ARaidAIController (0x3b8)
  │     └── ARaidGOAPController (0x700)
  └── ARaidAIShipController (0x378)   (ship/frigate AI)
```
The game's AI controllers derive from the engine `AAIController`. `ARaidGOAPController` (the GOAP driver) is a
`ARaidAIController`. `ARaidAIShipController` is a separate ship-AI controller. So a bot's brain =
`ARaidGOAPController` (think) + `ARaidNodeBot`/`ARaidBot` (body), both attached through the engine AI
controller.

### 2.3 GOAP is data-driven — the natives are thin
`UGOAPBrain` is only **0x30 bytes** and `UGOAPAction` **0x1a8** — both `UObject`s (flags 0x10000000, not
actors). They are lightweight containers; the actual GOAP *content* is the pak-side **DataTables** (Slice 6 §5:
`AIActionsTable` 17 rows, `AIGoals` 55 rows, per-node `AILoadoutsToSpawnInLevelStream`). The native side
provides the brain/action objects + the controller that plans; the goals/actions/blackboard data live in the
DataTables and Blueprint (`GOAPAction`/`GOAPBrain`/`RaidGOAPController` are exe∩pak, SUBSYSTEM-MAP). **AI
behavior is therefore data-mod-friendly** — changing a GOAP table or a node loadout changes AI behavior without
touching native code.

## 3. How this fits the whole-game picture

- **Slice 6** mapped the raid lifecycle + the node system that *spawns* bots per node (from AI loadout tables).
- **Slice 8** mapped the player character (`ARaidCharacter`) — the base bots inherit.
- **Slice 10** maps the AI side: bots are characters (2.1), driven by GOAP controllers (2.2), with data-driven
  behavior (2.3).
- **Perception / pathing** (the rest of the re-ai pillar): UE's AI Perception + Navigation systems are
  engine-side (`UAIPerceptionComponent`, NavMesh) — stock UE 4.26, recoverable on demand; the game-specific
  layer is the GOAP planning + the per-node loadouts, now characterized.

## Open items (Slice 10)
- **`ARaidGOAPController` behavior RE** — resolve its vtable (via `FUN_14a444030`'s cached UClass
  `DAT_145836a78`) to see the planning loop (goal selection / action execution) if needed.
- **Perception / pathing** — confirm the engine AI Perception/Navigation usage (game-specific stimuli/sources)
  if the pillar requires it.
- **`ARaidAIShipController`** — the ship/frigate AI (how frigates are crewed/fought) — a distinct sub-surface.
- Scale the bridge to GAS / UI next.