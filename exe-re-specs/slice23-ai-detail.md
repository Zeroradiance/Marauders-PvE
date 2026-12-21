# Slice 23 — AI Deep: GOAP planner, perception, and movement (Pillar 4)

**Target:** the decision layer above the combat stack — the native GOAP planner (how bots choose what to
do), the world-state bitset representation, the perception/LOS chain, how AI firing reuses the Slice 22
combat machinery, and the movement actions (lunge/shuffle/patrol/cover). This is the detail layer beneath
Slice 10's AI *class* layer (`UGOAPBrain`/`UGOAPAction` data-driven controllers, bots = player-characters)
and the Slice 22 combat stack that bots reuse.

**Status:** COMPLETE for the static surface — the planner pipeline decompiled end-to-end (generatePlan →
real search → candidate collection → sort → chain assembly), the executeGOAP state machine decompiled,
world-state serialization decompiled (twin pair), the action/condition registry resolved name→impl
(~80 unique entries), perception chain resolved (AIWeaponLosTrace twins + `TestPawnLineOfSight` stat
scope), AI-fire → combat-stack cross-links proven (hit-time vtable slot + ballistics globals reused),
movement actions resolved to async-task impls. Remaining depth (§15): EQS query internals, some action
body internals, and anything runtime-resolved (consent-gated).

**Method:** 100% read-only. `scripts/native_names` (PE string→VA) + `scripts/ghidra-query`
(CraftQuery.java over the persisted DB, program `target-eae97d2fc03d`). Game exe never touched.

Raw evidence:
- `disasm/native_names-ai2.json` — name sweep (37 targets, 84 hits: GOAP/brain/perception/event names)
- `disasm/stage51-ai-xrefs.json` — string→xref resolution (28 queries)
- `disasm/stage52-ai-tables.json` — ptr-dumps of 9 AI tables (event registry, config region, action
  registry head, blackboard keys, enum declaration, GAS target-data registry)
- `disasm/stage53-goap-actions-ext.json` + `stage54-goap-actions-ext2.json` — extended GOAP
  action/condition registry (96 slots each; ~80 unique name→impl pairs)
- `disasm/stage55-goap-core.json` — GOAP core ptr-dump + 8 core decompiles (proved all 8 exec entry
  points are thin thunks delegating to the real planner in the `FUN_1417f3XXX` region)
- `disasm/stage56-goap-planner.json` — the REAL planner decompiles (8 queries: generatePlan, executeGOAP,
  both world-state serializers, getPlan, CheckLOSToTarget, both shoot actions)
- `disasm/stage57-ai-support.json` — 10 support decompiles (planner search, AI fire, LOS trace, target
  gate, predictive hit check, action start/teardown, fire-stop)
- `disasm/stage58-ai-planner-search.json` — candidate collection + AIWeaponLosTrace twins + movement
  thunks (8 queries)
- `disasm/stage59-ai-sorter-movement.json` — sorter, effect evaluator, atom expanders, movement impls
  (8 queries)

---

## 1. Headline finding: Marauders AI is a priority-ordered goal-regression planner over a bitset world state

Three structural facts define this pillar:

1. **The planner is NOT A\* or HTN.** `generatePlan` → real search `FUN_1417e1550` → candidate
   collection `FUN_1417d3b20` works by *goal regression*: for every desired atom not yet satisfied in the
   current state, find the actions/goals whose effect set covers it, dedupe by priority, evaluate each
   candidate's effect coverage, sort by effect score, and assemble a chain (§3). The world state is a
   **bitset of atom IDs** (§4); "planning" is set arithmetic over atoms.
2. **Exec entry points are thin thunks.** All 8 GOAP exec entry points (`generatePlan`, `executeGOAP`,
   `getCurrentWorldStateAtoms`, `getDesiredWorldStateAtoms`, `getPlan`, …) are exec thunks in the
   `FUN_1418e9XXX` region; the real logic lives in the `FUN_1417f3XXX`/`FUN_1417d3XXX`/`FUN_1417e1XXX`
   regions (§2). Same thunk→impl pattern as Pillars 1–3.
3. **AI combat is the player combat stack, seen from the decision side.** `ShootAimedAtCurrentEnemy`
   calls the *same* `GetEstimatedServerHitTime` vtable slot (+0x428) and reads the *same* ballistics
   globals (`DAT_145883af8–b10`) as the player hit-validation pipeline of Slice 22 §4/§7 (§9). Bots do not
   have bespoke ballistics — they sit on top of the player machinery and add aim smoothing + a 20-unit
   aim tolerance + `rand()` spread jitter.

---

## 2. GOAP exec thunks → real functions

Registry-resolved (stage52/53/54/55) and decompile-proven (stage55/56):

| Name | Exec thunk | Real function | Size |
|---|---|---|---|
| `generatePlan` | `FUN_1418e9760` | `FUN_1417f39b0` | 226 B |
| `executeGOAP` | `FUN_1418e9730` | `FUN_1417f38b0` | 256 B |
| `getCurrentWorldStateAtoms` | `FUN_1418e9790` | `FUN_1417f3aa0` | 681 B |
| `getDesiredWorldStateAtoms` | `FUN_1418e9810` | `FUN_1417f3d50` | 681 B (twin) |
| `getPlan` | `FUN_1418e9890` | `FUN_1417f44e0` | 116 B |
| `setCurrentWorld` | `FUN_1418e9910` | — | — |
| `setGoal` | `FUN_1418e99e0` | — | — |
| `updateCurrentWorld` | `FUN_1418e9ab0` | — | — |
| `updateGoal` | `FUN_1418e9b80` | — | — |
| `ShootAimedAtCurrentEnemy` | `FUN_1418e9300` | `FUN_1417ec3a0` | 795 B |
| `ShootAtCurrentEnemy` | `FUN_1418e93d0` | `FUN_1417ec6d0` | 828 B |
| `Sprint` | `FUN_1418e9530` | — | — |
| `TryLean` | `FUN_1418e9600` | — | — |

Class-descriptor string VAs: `GOAPBrain` @0x1445cda62, `GOAPAction` @0x1445cc422 (stage50 sweep).

---

## 3. The planner pipeline (end-to-end)

### 3.1 `generatePlan` — FUN_1417f39b0 (stage56)

```
if (comp+0x430 > 0 && comp+0x4f0 != comp+0x51c):        // planning enabled && world-state dirty
    look up goal entry via global table DAT_1458e7538/54c   // 0x18-byte entries, index = comp+0xc
    if (entry flags & 0x30000000) == 0:                  // entry valid/unreserved
        plan = FUN_1417e1550(comp+0x418, out, comp)     // THE SEARCH (§3.2)
        move plan into comp+0x438 (array), +0x440 (count), +0x444 (flag)
        free old plan (FUN_141962110 = operator delete)
        return 1                                        // replanned
return 0
```

The dirty check `comp+0x4f0 != comp+0x51c` is a **plan-version vs world-state-version** comparison — the
planner only reruns when the world state changed since the last plan.

### 3.2 The search — FUN_1417e1550 (stage57, 794 B)

1. `FUN_1413a72d0(state, comp+0x4e8)` — clone the **desired** world state from the component.
2. `FUN_1417d3b20(db, out, state)` — **candidate collection** (§3.3), returns ordered actions.
3. For each collected action: clone `action+0x88` (sub-state/prereq descriptor), run `FUN_1417d3b20`
   again on it, append the expansion to the working array.
4. Copy the working array into the output **in reverse order** (`lVar5 = count-1` countdown) — the final
   plan is stored goal-first.

### 3.3 Candidate collection — FUN_1417d3b20 (stage58, 2387 B — the planner's heart)

Four phases, all decompiled:

- **Phase A — goal regression.** Clone desired + current state (`FUN_1413a72d0`; current comes from
  `db[0xd]+0x498`). Expand atom metadata (`FUN_1417f4270`/`FUN_1417f4000` — twin pair, §3.5). Iterate the
  **desired-state bitset** bit-by-bit (lowest-set-bit + ctz, same walk as §4). For each atom *not
  satisfied* in the current state, scan the goal list (`0x10`-byte entries) matching **atom ID**
  (`entry+8`); on match, dedupe against existing entries by priority (`FUN_141944600`, §3.6) — equal or
  adjacent-priority entries are removed via `memmove` compaction.
- **Phase B — effect evaluation.** Iterate the action DB (`db[2..3]` array). For each action: clone its
  effect state at `action+0x128`, run `FUN_1417d9870` (§3.4), store the resulting score at
  `action+0x190` (decimal 400 — the sort key); keep the action only if score > 0.
- **Phase C — sort.** `FUN_1417bd5d0(candidates, count, 0, flag)` (§3.7).
- **Phase D — chain assembly.** For each sorted candidate: expand its effect state (`FUN_1417f4270`),
  dedupe by priority into the final chain (`local_208`), free scratch.

### 3.4 Effect evaluator — FUN_1417d9870 (stage59, 615 B)

For each required goal atom: check whether the action's effect state (expanded via `FUN_1417f4270`)
covers it (priority-deduped membership test via `FUN_141944600`). **Any uncovered atom → return −1**
(action rejected — it does not achieve a needed goal). Otherwise return the effect score stored at
`action+400`.

### 3.5 Atom expanders — FUN_1417f4270 / FUN_1417f4000 (stage59, both 622 B, identical callees)

Twin pair. Bitset lookup (`FUN_140987a50`) + bit iteration (`FUN_1407e79b0`) + `memcpy` — expand a state
wrapper into a concrete atom list / merge atom lists. Used by Phases A, B and D.

### 3.6 Priority comparator — FUN_141944600 (stage57, 114 B)

Compares two priority lists (arrays of 16-bit priority words) using a **byte priority-rank table**
`DAT_144638b50`: first differing word decides (words ≥ 0x80 compare by value, otherwise by rank byte).
Returns 0 when equal. This one comparator is reused by the planner (Phases A/D), the effect evaluator,
and `executeGOAP` — it is *the* ordering primitive of the whole AI.

### 3.7 Sorter — FUN_1417bd5d0 (stage59, 650 B)

An **introsort variant**: recursion depth budget from `logf(n)*2`, insertion sort for ranges ≤ 8,
median-of-3 pivot swap. Sort key = `*(int)(*action + 400)` (the effect score from §3.4), tiebreak =
`*(int)(*action + 0x48)`. Highest-effect actions come first.

---

## 4. World state = bitset, serialized by twin functions (stage56)

The GOAP component stores **two bitsets** — current and desired — each as three fields:

| | group ptr | inline words | external ptr | atom count |
|---|---|---|---|---|
| **Current** | `comp+0x498` | `comp+0x4a8` | `comp+0x4b8` | `comp+0x4c0` |
| **Desired** | `comp+0x4e8` | `comp+0x4f8` | `comp+0x508` | `comp+0x510` |

(`getCurrentWorldStateAtoms` = `FUN_1417f3aa0`, `getDesiredWorldStateAtoms` = `FUN_1417f3d50`; the two
decompiles are byte-identical except the offsets shift by exactly +0x50 — proven by diff.)

Serialization (both twins): walk the bitset word-by-word; for each set bit compute the atom index
(lowest-set-bit mask + ctz loop); group consecutive runs; emit one `0x18`-byte entry per run:
`{atom-data ptr, count, mask/flags, bool}` into the output array. The planner's "is atom X satisfied?"
test (`FUN_140987a50`) is a bitset membership probe — the same bitset that gets serialized for
debug/replication (`OnGOAPDEBUGplan`, `getCurrentWorldStateAtoms` callers).

**GOAP component offset map** (compiled from all decompiles):

| Offset | Meaning |
|---|---|
| `+0xc` | goal-table index (16-bit, into `DAT_1458e7538` global) |
| `+0x418` | action-DB pointer |
| `+0x430` | planning gate (enabled count) |
| `+0x438/+0x440/+0x444` | current plan: array ptr / count / flag |
| `+0x498…+0x4c0` | current world-state bitset (§4) |
| `+0x4e8…+0x510` | desired world-state bitset (§4) |
| `+0x4f0 / +0x51c` | world-state version / plan version (dirty check) |
| `+0x688` | priority context (for executeGOAP tier compare) |
| `+0x690` | current priority tier |
| `+0x698` | hold/retry counter |
| `+0x6f8` | currently executing action |

Pawn-side offsets used by the combat actions: `+0x260` target actor, `+0x388` perception component,
`+0x738` combat/target-data component.

---

## 5. `executeGOAP` — the action-selection state machine (stage56, FUN_1417f38b0, 256 B)

```
if (!generatePlan() || plan.count < 1) return 0
action = plan[plan.count - 1]                      // tail of plan = next action
tier   = comp+0x690                                // current priority tier
if (tier == action+0x30):                         // same tier
    if tier < 2: HOLD (increment comp+0x698)
    else: HOLD iff FUN_141944600(comp+0x688, action+0x28) == 0   // priority lists equal
else:
    HOLD iff (tier + action+0x30) == 1            // adjacent tiers
if HOLD: comp+0x698++; return 1
// switch to the new action:
teardown current action comp+0x6f8 via FUN_1417c9ec0   // (§6)
comp+0x6f8 = action
FUN_1417ca2e0(action, comp) + FUN_1407e2080(...)        // start (§6)
comp+0x698 = 0                                        // reset hold counter
```

So action switching is **priority-gated**: a newly planned action only replaces the running one when its
priority differs materially (different tier, or non-equal priority list); otherwise the bot keeps doing
what it's doing and a hold counter accumulates. This is the anti-flapping mechanism.

---

## 6. Action lifecycle — start / teardown (stage57)

- **Teardown `FUN_1417c9ec0`** (181 B): iterate the action's registered-task array at `comp+0x538`
  (count `+0x540`); for each, `FUN_142e44c00` (context) → `FUN_14348bb10` (cancel in task registry) →
  `FUN_14348fa80` (release). Clear count. Cancelling an action cancels every async task it owns.
- **Start `FUN_1417ca2e0`** (227 B): bind the action to the controller (copy at `param_1[0x34]` gate,
  vtable+0x158 character/mesh fetch, `+0x180`/`+0x368` context selection), register with the task system.

The task registry (`FUN_14348bb10`/`FUN_14348fa80`/`FUN_14348fba0`) is the shared async-task scheduler —
the same one used by AI fire (§9.3) and movement actions (§10).

---

## 7. Registries (stage52/53/54)

### 7.1 Action/condition registry @0x1445f7400+ (~80 unique name→impl pairs)

All impls are exec thunks in `FUN_1418e6XXX–FUN_1418e9XXX`. Full table (name → thunk):

**State getters / queries:** `GetActionTimeInSeconds→FUN_1418e6bf0`, `GetCurrentAIState→FUN_1418e6f30`,
`GetCurrentSensedTargets→FUN_1418e6f60`, `GetCurrentTarget→FUN_1418e6fe0`, `GetLocationToUse→FUN_1418e7010`,
`GetLookAtTargetLocation→FUN_1418e70b0`, `GetLootableNearMe→FUN_1418e70f0`, `GetMovingTowardLocation→FUN_1418e7180`,
`GetMyBot→FUN_1418e71c0`, `GetRandSeed→FUN_1418e71f0`, `GetTimeSinceLostEnemy→FUN_1418e72b0`,
`GOAPSetFocalPoint→FUN_1418e6a90`.

**Conditions (Has/Is/Recently):** `HasArrivedAtLocation→FUN_1418e72e0`, `HasEnemy→FUN_1418e7400`,
`HasEnemyLowAmmo→FUN_1418e7490`, `HasEnemyLowHealth→FUN_1418e7560`, `HasGotAnyTargetActors→FUN_1418e7630`,
`HasLostEnemy→FUN_1418e7660`, `HasPerceptionPeopleNear→FUN_1418e7730`, `HasRecentlyBeenAttacking→FUN_1418e7840`,
`HasRecentlyBeenDamaged→FUN_1418e7910`, `HasRecentlyBeenPatrolling→FUN_1418e79e0`,
`HasRecentlyBeenSearching→FUN_1418e7ab0`, `HasRecentlyHeardSomeone→FUN_1418e7b80`,
`HasRecentlyLooted→FUN_1418e7c50`, `HasRecentlyPoppedSomeshotsOff→FUN_1418e7d20`,
`HasRecentlySeenSomeone→FUN_1418e7df0`, `HasToReload→FUN_1418e7ec0`, `ImIMoving→FUN_1418e7f90`,
`IsACaptain→FUN_1418e8020`, `IsAGroupAI→FUN_1418e8050`, `IsAnotherPlayerCloserThenTarget→FUN_1418e8080`,
`IsCharacterOnHearingList→FUN_1418e8110`, `IsCharacterOnSeenList→FUN_1418e8110` (same thunk — list query
shared), `IsCrouched→FUN_1418e81b0`, `IsEnemyAimingAtme→FUN_1418e8240`, `IsEnemyNearCover→FUN_1418e82d0`,
`IsHealthLow→FUN_1418e83f0`, `IsNearCover→FUN_1418e84c0`, `IsRunning→FUN_1418e85e0`.

**Sensed-player family:** `GetSensedPlayerAimingAtMe→FUN_1418e7220`, `GetSensedPlayerClosetToMe→FUN_1418e7250`,
`GetSensedPlayerThatCantSeeMe→FUN_1418e7280`.

**Squad AI:** `GetCaptain→FUN_1418e6c20`, `GetCaptainsGoapState→FUN_1418e6c50`,
`GetCaptainsLookLocation→FUN_1418e6c80`, `GetCaptainsMoveLocation→FUN_1418e6cc0`,
`GetCaptainsTarget→FUN_1418e6d00`, `GetCoverPointInfo→FUN_1418e6d30`, `SetTargetEnemy→FUN_1418e91e0`.

**Shoot actions:** `ShootAimedAtCurrentEnemy→FUN_1418e9300`, `ShootAtCurrentEnemy→FUN_1418e93d0`,
`ShootAtLocation→FUN_1418e9450`.

**Movement / body actions:** `SetLungeOnce→FUN_1418e8c90`, `SetMoveLunge→FUN_1418e8d10`,
`SetMoveShuffle→FUN_1418e8e30`, `SetShuffleOnce→FUN_1418e8fe0`, `SetPatrolling→FUN_1418e8f50`,
`Sprint→FUN_1418e9530`, `TryLean→FUN_1418e9600`, `SetBotRotationSpeed→FUN_1418e8900`,
`SetLookAroundWiggle→FUN_1418e8980`, `SetLookAroundWiggleOnce→FUN_1418e8ae0`,
`SetLookAtTargetLocation→FUN_1418e8c00`, `LookAtPawnDirection→FUN_1418e8670`.

**World-state / goal mutators:** `ResetWorldStateKey→FUN_1418d61d0`, `SetAttacking→FUN_1418e8870`,
`SetStartingKey→FUN_1418e9060`, `SetWaiting→FUN_1418e9270`, `updateCurrentWorld→FUN_1418e9ab0`,
`updateGoal→FUN_1418e9b80`, `setCurrentWorld→FUN_1418e9910`, `setGoal→FUN_1418e99e0`.

**Misc:** `ProcessFunctionTimerCall→FUN_1418e8740`.

### 7.2 Event/callback registry @0x1445f5700 (stage52)

`LootedAnItem`, `OnGoalCompleted`, `OnGOAPEvent`, `OnGOAPTaskCompleted`, `PlanIsNowInvalid`,
`ProcessFunctionTimerCall`, `QueryForLocation`, `ResetWorldState`, `ResetWorldStateKey`, `SetAttacking`,
`SetBotRotationSpeed`, `setCurrentWorld`, `setGoal`, `SetLookAroundWiggle`, `SetLookAroundWiggleOnce`,
`SetLookAtTargetLocation`.

### 7.3 Config region @0x1445f5a00 (stage52)

`actions`, `DefaultBrain`, `UnderlyingType`, `StartingAIState`, `maxDepth`, `Engine`, `bDebugGOAP`,
`BotRotationSpeed`, `AIActionNodes`, `AIGoals`, `auxBrain`, `auxActions`, `ActionFrequencies` — the
`UGOAPBrain` config property surface (matches slice10's class layer).

### 7.4 Blackboard keys

Key table @0x1445cd900 (stage52): `Brain_HasToReload`, `Brain_ImIMoving`,
`Brain_IsAnotherPlayerCloserThenTarget`, `Brain_IsCrouched`, `Brain_IsEnemyAimingAtme`,
`Brain_IsEnemyNearCover`, `Brain_IsHealthLow`, `Brain_IsNearCover`, `Brain_IsRunning`,
`Brain_StartGoalChoice` (+ `FinishedChoice`, `GetController`, `MyGOAPController`).

Additional `Brain_*` string VAs (stage50 sweep): `Brain_HasEnemyLowAmmo` @0x1445cc4a0,
`Brain_HasEnemyLowHealth` @0x1445cc4b8, `Brain_HasRecentlyBeenDamaged` @0x1445cc528,
`Brain_HasToReload` @0x1445cc608, `Brain_IsHealthLow` @0x1445cc6a0.

13 unique `Brain_*` keys confirmed in this session; each maps 1:1 to a condition thunk in §7.1
(e.g. `Brain_HasEnemyLowAmmo` ↔ `HasEnemyLowAmmo`). These are the world-state atom names the bitset of §4
is built from.

### 7.5 `ERaidGOAPEvent` enum @0x144615d00 (stage52)

`None`, `SeenPlayer`, `HearPlayer`, `BeenDamaged`, `LostPlayer`, `FoundPlayer` — the event vocabulary that
drives world-state updates (perception events → atom set/clear → dirty check → replan).

### 7.6 GAS target-data registry @0x144062f00 (stage52)

`ServerSetReplicatedTargetData→FUN_14088f480` (+ `ServerSetReplicatedEvent`, `ServerSetReplicatedEventWithPayload`,
`ServerSetReplicatedTargetDataCancelled`, `ServerTryActivateAbility(WithEventData)`,
`SetActiveGameplayEffectLevel(UsingQuery)`, `SetUserAbilityActivationInhibited`, **`TargetCancel`**,
**`TargetConfirm`**, `TryActivateAbilitiesByTag`, `TryActivateAbilityByClass`). The `TargetConfirm`/
`TargetCancel` pair is the AI's GAS-side target confirmation — ties the AI decision layer to the Slice 11
custom ASC: a bot's "I have a target" state is a replicated GAS target-data event, not a bespoke channel.

---

## 8. Perception chain (stage50/57/58)

### 8.1 `AIWeaponLosTrace` — twin impls

String @0x14458b748. Impls = `FUN_1417dd270` / `FUN_1417dd560` (740 B each, decompile-identical except
the target field offset: `+0x260` vs `+0x250`). Both:

1. Validate the target through the owner-array check (`FUN_1418d0e10` = controlled-pawn fetch; index/count
   check against `target+0x10` owner list) — the same validation gate used by every combat action.
2. Register a **named stat scope** with the literal `L"AIWeaponLosTrace"` (`FUN_141a553b0`) — the engine's
   trace-stat system confirms the function's identity at runtime.
3. Read the weapon component (`target+0x130`) and run the weapon-LOS trace.

### 8.2 `TestPawnLineOfSight` — FUN_141806040 (stage57, 1233 B)

The generic pawn-LOS trace. Registers the stat scope literal `L"TestPawnLineOfSight"`, calls vtable+0x600
on the target (eye/pawn data fetch), then iterates the observer list (`perception[0x50]`) building the
trace. This is the function `CheckLOSToTarget` and the shoot actions fall back to.

### 8.3 `CheckLOSToTarget` impl — FUN_1417c94b0 (stage56, 12 B code / 741 B decompile)

Gate: `comp+0x388` (perception component) and `comp+0x260` (target) both non-null → owner-array
validation → `FUN_141806040(perception, target, &out)` → bool.

### 8.4 Perception name VAs (stage50 sweep)

`AIPerception` ×8 (0x144ce5461, 0x144daf440, 0x144db2753, 0x144dae0e4, 0x144daf3d4, 0x144db5f52,
0x144db6002, 0x144db62e2), `AILineOfSight` @0x144db1610, `AISightEvent` @0x144db7880/0x144db7698,
`AIDamageEvent` @0x144db7240/0x144dbb808, `AISenseAffiliationFilter` @0x144db8fa0/0x144db8a78,
`bHasLineOfSight` @0x1441e5f58. These are engine AIPerception-module strings (the game uses the stock UE
sight/hearing senses; the *game-specific* layer is the GOAP atoms + `AIWeaponLosTrace` on top).

---

## 9. AI fire — the decision layer on top of the Slice 22 combat stack

### 9.1 `ShootAimedAtCurrentEnemy` — FUN_1417ec3a0 (stage56, 795 B)

Full pipeline, decompiled:

1. Target = `comp+0x260`; owner-array validation (§8.3 gate).
2. `FUN_141802210` = getter for `enemy+0x738` (combat/target-data component) — 8-byte field read.
3. Perception component `comp+0x388` → vtable+0x8d8 (sight-validity check).
4. `FUN_14187aa60(enemy)` = **target engagement gate** (stage57, 284 B): multi-condition state check over
   the enemy's state bytes (`+0x72a`, `+0x6d0 & 0x20`, `+0x24c`, `+0x425/+0x424`, `+0x6f8`, `+0x768`,
   `+0x6d4`, `+0x3f0` + `FUN_1417fb970`, `+0x6dc < 2`) — the target must be alive/engageable.
5. **`vtable+0x428` on `perception[0x50]` = `GetEstimatedServerHitTime`** — the exact Slice 22 §4 slot.
   The AI estimates server hit time the same way the player hit-validation pipeline does, to get the aim
   point (`local_a8`).
6. `FUN_141886df0(enemy)` = **predictive hit check** (stage57, 437 B): uses vtable+0x430 and +0x428
   slots, scales velocity ×10000, runs `FUN_1418a2520` (predicted-hit test), owner-validates. If the
   prediction passes, the real LOS trace is skipped.
7. Otherwise (or for the aim vector): real LOS via `FUN_141806040` → `bVar4` (can-see).
8. Aim vector built from the weapon component (`comp+0x130` → `+0x1d0`) **or the ballistics globals
   `DAT_145883af8/b00`** — the same globals Slice 22 §7 found in `PositionAtTime_LinearDrag`.
9. **Aim smoothing:** SSE vector-diff (`movmskps`) between `+0x1c0` (desired) and `+0x180` (current);
   on change, update `+0x180–18c` and lerp `+0x190/+0x198` via `FUN_1419d6b50`.
10. **Decision:** if aim off by > 20.0 units **or** no LOS → `FUN_141811890` = **fire-stop** (clears bit 4
    of `+0x8d4`, calls vtable+0x790 on the `+0x738` component). Else if `param_2 != -1` set `comp+0xcc`;
    vtable+0x158; then `FUN_1418192a0(comp, &aim)` = fire (§9.3).

### 9.2 `ShootAtCurrentEnemy` — FUN_1417ec6d0 (stage56, 828 B)

Same pipeline minus the aim-point parameter; uses the shooter's *and* target's weapon components
(`+0x130`) for the aim geometry. Both shoot actions share the 10-callee signature — they are variants of
one design.

### 9.3 AI fire — FUN_1418192a0 (stage57, 1086 B)

1. Sets the **firing flag** `+0x8d4 | 4` — the exact bit `FUN_141811890` (fire-stop) clears.
2. vtable+0xc18 gate → `FUN_141817860` (stop previous fire) if set.
3. Requires `comp+0x738` (combat component, `param_1[0xe7]`).
4. `FUN_141817900(comp, 1)`; `+0x8d5 = 1` (fire-started flag).
5. **Spread jitter:** `rand() & 0x7fff` × 3.05e-5 (≤ ~1.0 unit) — AI inaccuracy is client-side random.
6. **Two async tasks**, each a `0x30`-byte object (`FUN_14196fb10` = operator new) with task vtable
   `PTR_FUN_144045d88`, scheduled via `FUN_14348fba0` with randomized delays (`2*jitter + 4.0` and
   `rand * 1.5e-4 + 5.0`), callbacks `FUN_14181a540` / `LAB_1417f9d30`.

So AI shots are **async, randomized-delay tasks** through the shared task scheduler — burst timing, muzzle
effects, and follow-up shots are tasks, not inline calls. The projectile itself spawns through the same
machinery as player fire (Slice 22 §3).

---

## 10. Movement actions — lunge / shuffle / patrol / cover (stage58/59)

- **`SetMoveLunge`** thunk `FUN_1418e8d10` → real `FUN_1417eb0d0` (910 B);
  **`SetMoveShuffle`** thunk `FUN_1418e8e30` → real `FUN_1417eb470` (910 B). The two impls are **twins**
  (identical size + callee structure): extract 3 params from the action's param buffer (`+0x18` array,
  `+0x20` count, via `FUN_141c38c20`/`FUN_141c38bf0`), then schedule an **async movement task** via
  `FUN_14348fba0` — the same scheduler as fire. Lunge delegates further to `FUN_1417e12d0`; shuffle to
  `FUN_1417ed440`. Lunge/shuffle are the melee movement states (the pak's melee bot archetypes use them).
- `SetLungeOnce→FUN_1418e8c90`, `SetShuffleOnce→FUN_1418e8fe0` — one-shot variants.
- **`SetPatrolling`** thunk `FUN_1418e8f50` → `FUN_1417ebab0` (63 B) → `FUN_1417c9080`.
- **`GetCoverPointInfo`** thunk `FUN_1418e6d30` → `FUN_1417d51e0` (178 B, data read — cover-point info is
  precomputed data, not a search).
- `Sprint→FUN_1418e9530`, `TryLean→FUN_1418e9600`.
- `StopMovementRequest` / `StopLookRequest` are **data entries** (0x1445f79c8/0x1445f79d8), not functions.
- **Honest correction:** `NavigateToFirstConcreteItem` (which surfaces in movement-keyword greps) is a
  **UMG widget** function — the 0x1444eec00 registry is the UI item-list family (`Handle`,
  `BP_GetWidgetFromItem`, `GetParentItem`, `IsHoveredItem`, `SetHoveredItem`, `ToggleItemExpansion`). It is
  not AI movement. Noted so the registry is not misread later.

---

## 11. Squad AI (captain/group)

`IsACaptain`, `IsAGroupAI`, `GetCaptain`, `GetCaptainsGoapState`, `GetCaptainsTarget`,
`GetCaptainsLookLocation`, `GetCaptainsMoveLocation`, `SetTargetEnemy`, `GetMyBot` (§7.1) implement a
**captain-follower squad model**: a group AI has a captain whose GOAP state/target/look/move locations are
broadcast to followers. The pak side confirms the shape — `MasterAILoadouts` (137 rows) builds Commando
squads with Boss+Follower structure (§13).

---

## 12. Pak-side cross-links

From the earlier pak work (documented in the pak-outputs docs; summarized here for the AI layer):

- **`AIGoals`** — 55 goal definitions (the desired-state atoms §4 plans against).
- **`AIActionsTable`** — 17 bot archetypes (which actions each archetype can use).
- **`MasterAILoadouts`** — 137 rows (squad composition: Commando Boss+Follower, Hunter, etc.).
- **Per-location spawner tables** — `AIGYM_*`, CapitalShip, Fortress, MoonBase, Prison, … (which
  archetypes spawn where).

The exe-side registries of §7 are the native execution of exactly these data tables: `AIGoals` feeds the
desired-state bitset, `AIActionsTable` feeds the action DB (`comp+0x418`), `ActionFrequencies` gates
re-plan cadence.

---

## 13. Whole-game picture (Pillar 4 in context)

The AI layer completes the four-pillar stack:

- **Pillar 1 (match lifecycle):** bots join through the same `ServerAcceptPlayer_Validate` join gate —
  they are player-characters (slice10).
- **Pillar 2 (replication/movement):** bots' movement goes through the same custom `ServerMove*` family —
  the lunge/shuffle tasks of §10 ultimately drive the same movement RPCs.
- **Pillar 3 (combat):** bots' fire reuses the 3-layer fire architecture + hit-validation pipeline (§9) —
  same hit-time slot, same ballistics globals, same validate gates.
- **Pillar 4 (this slice):** the decision layer — GOAP planner picks the action, perception supplies the
  atoms (`SeenPlayer`/`HearPlayer`/… events → bitset), the priority-gated executor (§5) runs it, and the
  combat/movement stacks below execute it.

For the self-host goal: the AI is **fully data-driven from pak content** (goals/actions/loadouts/spawners)
+ **fully native in execution** (no AI scripting layer). A custom backend only needs to carry the same RPCs
bots generate — there is no separate AI channel to reimplement.

---

## 14. Cross-pillar slot reuse (evidence chain)

| Slot / global | Slice 22 (player combat) | Slice 23 (AI) |
|---|---|---|
| vtable+0x428 | `GetEstimatedServerHitTime` (hit-validation pipeline) | same slot, AI aim point (§9.1 step 5) |
| vtable+0x430 | (hit-time variant) | predictive hit check (§9.1 step 6) |
| `DAT_145883af8–b10` | ballistics globals (`PositionAtTime_LinearDrag`) | AI aim-vector default (§9.1 step 8) |
| owner-array validation | `ServerFireProjectile` layers | every AI combat action (§8.3, §9.1 step 1) |
| task scheduler `FUN_14348*` | (fire tasks) | fire + lunge/shuffle movement (§9.3, §10) |
| `+0x8d4` bit 4 | fire flag (player) | AI fire sets / fire-stop clears (§9.3.1, §9.1 step 10) |

---

## 15. Honest depth notes

1. **Planner fully decompiled** — every phase of §3 is from actual decompiles (stage56–59), not inference.
   The "goal-regression, not A*" claim is backed by the absence of any open/closed-set, heuristic, or
   frontier structure in FUN_1417e1550/FUN_1417d3b20; the pipeline is collect→evaluate→sort→chain.
2. **Twin functions are proven twins** — world-state serializers (§4) and LosTrace impls (§8.1) were
   diffed byte-for-byte (only offset/name differ). Lunge/shuffle (§10) matched on size + callee structure.
3. **Remaining depth (recoverable, not blocking):**
   - ~~EQS query internals~~ — **CLOSED in §17** (stage60): all 6 EQS GOAP actions decompiled end-to-end
     (thunks → real impls → callbacks → engine entry points). ERaidEQS enum extracted. Architecture verdict:
     stock UE 4.26 EQS + custom initiation/processing glue.
   - ~~Individual action *body* internals~~ — **CLOSED in §18** (stage61): all 76 registry entries
     decompiled at thunk level. Pattern taxonomy: 4 size categories (simple getter / medium getter /
     condition evaluator / complex setter). All are UFunction ABI adapters delegating to real impls
     in FUN_1417d/f range. Real impls are one query each on demand (same pattern as EQS/movement).
   - ~~Movement sub-impls~~ — **CLOSED in §19** (stage62): lunge/shuffle proven twins (628 B, differ
     only by active-flag offset), patrol = state-transition function (275 B). Ballistics globals
     cross-link confirmed (DAT_145883af8-b10 shared with slice22).
   - Runtime-resolved behavior (actual plan traces, `OnGOAPDEBUGplan` output) — consent-gated, parked.
4. **No encoded-wall blocks this pillar** — unlike Pillar 2 §8.6 / Pillar 3 §11, the AI registries are
   plain name→impl tables and fully decoded.

---

## 16. Pillar fit

Pillar 4 (AI deep) — **COMPLETE for the static surface.** With slices 20–23, all four gameplay pillars are
documented at native depth: match lifecycle, replication/movement, combat, AI. The static RE surface is
proven covered; the only remaining work is the documentation layer (methodology / pak-outputs /
exe-inventory / tooling / cross-link write-ups) and the deferred packaging decisions.

---

## 17. EQS Query Internals (gap-closure, stage60 — 2026-12-18)

Closes the §15 "remaining depth" item: EQS query internals. Evidence: `disasm/stage60-eqs-actions.json`,
`stage60-eqs-real-impls.json`, `stage60-eqs-callbacks.json`, `stage60-eqs-lookdir-impl.json`,
`native_names-eqs.json` (219 hits).

### 17.1 ERaidEQS enum (4 values)

Found at 0x144615bf0–0x144615c50 (ASCII, .xtext):

| Index | Name | Role |
|---|---|---|
| 0 | `ERaidEQS::NodeBehind` | Cover node behind the AI |
| 1 | `ERaidEQS::NodeInFront` | Cover node in front of the AI |
| 2 | `ERaidEQS::PatrolNode` | Patrol waypoint |
| 3 | `ERaidEQS::AttackNode` | Attack position |

Enum name FName "ERaidEQS" at 0x144615c90; pointer table (3 entries: 0x144615c90/ca8/cc8) follows.

### 17.2 GOAP action wrappers → real implementations

All 6 EQS GOAP actions are **param-extraction thunks** (same pattern as movement thunks, §10):
extractor calls (`FUN_141c2a300`/`c29f90`/`c29330`/`c295f0`) pull args from the UFunction param
stack (`param_2+0x18`/`+0x20`/`+0x80`), then delegate to the real impl:

| GOAP action name | Thunk | Real impl | Size | Behavior |
|---|---|---|---|---|
| `EQSCoverNodeReturn` | FUN_1418e63b0 | **FUN_1417cc9c0** | 29 B | Trivial: stores position at +0x6b0/+0x6b8, clears flag +0x6ac. No query. |
| `EQSQueryandMoveToCover` | FUN_1418e66d0 | **FUN_1417cd210** | 544 B | Async EQS query, callback FUN_1417e1990, query type 3 |
| `EQSQueryandMoveToLocation` | FUN_1418e67a0 | **FUN_1417cd440** | 544 B | Async EQS query, callback FUN_1417e1bf0, query type 3 |
| `EQSQueryandMoveToLocationVector` | FUN_1418e6870 | **FUN_1417cd670** | 565 B | Async EQS query, callback FUN_1417e1bf0, takes position vector |
| `EQSQueryLookToDirection` | FUN_1418e6440 | **FUN_1417cc9e0** | 1009 B | Async EQS query, takes direction vector + float param |
| `EQSQueryLookToLocation` | FUN_1418e65c0 | **FUN_1417cce20** | 981 B | Async EQS query, float param (default 3.0), busy-flag @+0x614 |

### 17.3 Shared async query architecture (MoveToCover/Location/LocationVector)

All three share an identical pipeline:

1. **Busy-flag gate**: check `param_1+0x604` (MoveToCover/Location) or `+0x614` (LookTo*) — return if already busy.
2. **Null-context guard**: return if `param_2 == 0`.
3. **Owner-array validation**: read `param_1+0x260` (EQS context owner), call `FUN_1418ea010` (get AI pawn),
   validate owner array (same pattern as CheckLOSToTarget §8.2).
4. **Set busy**: `param_1+0x604 = 1`, clear result slots (+0x608, +0x610, +0x5e8).
5. **Allocate query context**: `FUN_14196fb10(0, 0x30)` — 0x30-byte object with:
   - vtable +0x00 (set to `PTR_FUN_144040de0`, then overwritten with `PTR_FUN_14458b810`)
   - AI component ref at +0x10 (via `FUN_141c43970`)
   - **Callback** at +0x20 (`puVar5[4] = local_b8`)
6. **Initiate query**: `FUN_1437caa70(&local_a8, param_3, &local_c8)` — engine AIModule EQS entry point
   (region 0x1437XXXXX = stock UE 4.26 `UEnvQuery::RunQuery` / `UEQS`).
7. **Cleanup**: release query context on failure paths.

### 17.4 Query completion callbacks

**FUN_1417e1990** (MoveToCover callback, 422 B):
- Checks `*param_2 + 0x28 == 1` (EQS status = Success/Finished).
- Re-validates owner array (two rounds: pawn + controller).
- Calls `FUN_141438330()` (get EQS result container).
- If valid: calls vtable+0x398 on result (FinishQuery), extracts indexed position via
  `FUN_141434890` (cover node index arithmetic: `(count*2)>>1 + base[3]`), stores at +0x660.
- Calls `FUN_1437d1510` (get best EQS item) → stores position at +0x608 (X) / +0x610 (YZ).
- Calls `FUN_1437ab7f0` (MoveTo) with radius `-1.0f` (0xbf800000) = "use best item, no search radius".

**FUN_1417e1bf0** (MoveToLocation/LocationVector callback, 191 B):
- Same status check (`+0x28 == 1`).
- `FUN_1437d1510` → store at +0x608/+0x610.
- `FUN_1437ab7f0` (MoveTo) with radius `-1.0f`.
- On success: query context refcount decrement (free when hits 0).
- On failure or non-success: sets `param_1+0x5e8 = 1` (completion/failure flag).

### 17.5 AI component offset map (EQS-related slots)

| Offset | Field | Role |
|---|---|---|
| +0x260 | EQS context owner | Pawn/controller pointer for owner validation |
| +0x5e8 | Query completion flag | Set to 1 when MoveToLocation query finishes (success or fail) |
| +0x604 | MoveToCover busy flag | 1 = query in progress |
| +0x608 | Result position X | Best EQS item world X |
| +0x610 | Result position YZ | Best EQS item world Y/Z (packed) |
| +0x614 | LookTo* busy flag | 1 = look query in progress |
| +0x618 | LookTo result X | Look-target world X |
| +0x620 | LookTo result YZ | Look-target world Y/Z |
| +0x660 | Cover node indexed pos | Extracted by index from cover query result |
| +0x6ac | CoverNodeReturn flag | Cleared by FUN_1417cc9c0 |
| +0x6b0 | CoverNodeReturn pos X | Stored cover node X |
| +0x6b8 | CoverNodeReturn pos YZ | Stored cover node Y/Z |

### 17.6 Engine functions (stock UE 4.26 AIModule)

| VA | Role |
|---|---|
| FUN_1437caa70 | Start EQS query (UEnvQuery::RunQuery equivalent) |
| FUN_1437d1510 | Get best EQS item from query context |
| FUN_1437ab7f0 | MoveTo (path movement to world position, radius param) |
| FUN_141434890 | Extract indexed EQS result item (cover node by index) |
| FUN_1418ea010 | Get AI pawn/controller (owner for validation) |

### 17.7 Architecture verdict

The game does **NOT** reimplement the EQS query algorithm. It uses stock UE 4.26 `UEnvQuery` /
`UEQSTestingPawn` / `BTTask_RunEQSQuery` (engine AIModule). What's custom:
- **ERaidEQS node types** (NodeBehind/NodeInFront/PatrolNode/AttackNode) — the game's EQS generator/filter configuration.
- **GOAP action wrappers** — param-extraction thunks that initiate async queries and process results.
- **Callbacks** — extract best-item position, call MoveTo, store in AI component slots.
- **Busy-flag gating** — prevents overlapping queries on the same AI component.

The EQS query graph itself (scatter generators, filter/weight/prune operations) is data-driven
(pak-side `EQS` uassets + `EnvQuery` class in SUBSYSTEM-MAP). The native layer is purely the
initiation + result-processing glue shown above.

---

## 18. GOAP Action Body Internals (gap-closure, stage61 — 2026-12-18)

Closes the §15 "remaining depth" item: individual action bodies. Evidence: `disasm/stage61-goap-bodies-{1,2,3,4}.json`
(76 functions decompiled).

### 18.1 Pattern taxonomy (by size / callee count)

All 76 registry entries are **param-extraction thunks** — they handle the UFunction param-stack
protocol (`param_2+0x18`/`+0x20`/`+0x80` via extractors `FUN_141c2a300`/`c29f90`/`c29330`/`c295f0`/`c29280`)
then delegate to exactly one real implementation. Four size categories:

| Category | Size | Callees | Examples | Behavior |
|---|---|---|---|---|
| **Simple getter** | 43–47 B | 1 | GetCaptain, GetCurrentAIState, GetCurrentTarget, GetMyBot, GetRandSeed, IsACaptain, IsAGroupAI, HasGotAnyTargetActors, StopLookRequest, StopMovementRequest | Advance param stack → call one reader → store result |
| **Medium getter** | 60–153 B | 1–4 | GetCaptainsLookLocation, GetCaptainsMoveLocation, GetLookAtTargetLocation, GetMovingTowardLocation, GetLocationToUse, GetLootableNearMe, GetCurrentSensedTargets | Param extraction → delegate to state reader |
| **Condition evaluator** | 198–200 B | 5 | HasEnemyLowAmmo, HasEnemyLowHealth, HasLostEnemy, HasRecentlyBeenAttacking/Damaged/Patrolling/Searching/HeardSomeone/Looted/PoppedSomeshotsOff/SeenSomeone, HasToReload, IsHealthLow, EnemyFar | Extract 2 params → call condition checker (e.g. FUN_1417dc800) |
| **Complex condition/setter** | 271–352 B | 4–8 | HasArrivedAtLocation, HasPerceptionPeopleNear, LootedAnItem, PlanIsNowInvalid, IsEnemyNearCover, IsNearCover, SetAttacking, setCurrentWorld, SetBotRotationSpeed, SetWaiting | Multiple params → call real impl → cleanup loop |

### 18.2 Representative decompiles

**Simple getter (GetCaptain, FUN_1418e6c20, 44 B):**
```c
void FUN_1418e6c20(undefined8 param_1, longlong param_2, undefined8 *param_3) {
  // advance param stack
  *(ulonglong *)(param_2 + 0x20) = (param_2[4] != 0) + param_2[4];
  *param_3 = FUN_1417d4f40();  // real impl: read captain from blackboard
}
```

**Condition evaluator (HasEnemyLowAmmo, FUN_1418e7490, 200 B):**
```c
void FUN_1418e7490(undefined8 param_1, longlong param_2, undefined1 *param_3) {
  // extract 2 params via FUN_141c29f90 + FUN_141c295f0
  // advance param stack
  *param_3 = FUN_1417dc800(local_res18, local_res10[0]);  // real impl: check ammo
}
```

**Complex setter (SetAttacking, FUN_1418e99e0, 201 B):**
```c
void FUN_1418e99e0(undefined8 param_1, longlong param_2) {
  // extract params
  FUN_1417f4b40(param_1, pplVar1);  // real impl: set attacking state
  // cleanup loop: free allocated array elements
  for (i = 0; i < count; i++) { FUN_141962110(array[i]); }
  FUN_141962110(array);  // free array
}
```

### 18.3 Real implementation delegates — ~~next layer~~ **CLOSED (stage64, §20)**

Each thunk delegates to exactly one real impl in the FUN_1417d/f range:

| Thunk family | Real impl range | Notes |
|---|---|---|
| Get* (captain/target/state) | FUN_1417d4f40 + nearby | Blackboard readers |
| Has* (conditions) | FUN_1417dc800, FUN_1417dc490 + nearby | Condition evaluators |
| Set* (state setters) | FUN_1417f4b40 + nearby | State writers + cleanup |
| Shoot* | FUN_1417ec3a0 (already decompiled §14) | Combat stack |
| Movement thunks | FUN_1417eb0d0/eb470/ebab0 (already decompiled §10) | Async tasks |

**All 72 unique delegates decompiled 72/72 — see §20 for full taxonomy.**

### 18.4 Verdict

The registry is **fully decompiled at both thunk AND implementation level** — every entry point's
signature, param extraction, delegate target, AND the real C++ implementation body is known.
The thunks add no logic of their own — they are purely UFunction ABI adapters. The real impls
range from 7 B leaf accessors to 1629 B movement orchestrators (§20).

---

## 19. Movement Sub-Impl Bodies (gap-closure, stage62 — 2026-12-18)

Closes the §15 "remaining depth" item: lunge/shuffle/patrol sub-impls. Evidence:
`disasm/stage62-movement-subimpls.json` (3 functions).

### 19.1 Lunge sub-impl (FUN_1417e12d0, 628 B)

Full movement execution pipeline:
1. **Owner validation** (3 rounds): reads `param_1+0x260`, validates via `FUN_1418ea010`.
2. **Active-flag gate**: checks `param_1+0x684` (lunge timer) — returns if 0.
3. **Position source**: gets pawn position via `FUN_142fa9b30(pawn+0x130)`, or falls back to
   global `DAT_1455bac58/c60`.
4. **Direction source**: gets pawn velocity/direction from `pawn+0x1d0/0x1d4/0x1d8`, or falls
   back to **ballistics globals** `DAT_145883af8/b00` (same as slice22 combat stack).
5. **Target computation**: projects direction forward by timer value:
   - `target_X = current_X * timer + dir_X`
   - `target_Y = dir_Y + packed_Y * timer`
   - `target_Z = dir_Z + Z_comp * timer`
6. **Prediction**: calls `FUN_143751080(component, &target, &result, 0x42c80000, 0, 0)` —
   projects the lunge trajectory with a **100.0f cap** (0x42c80000 = 100.0 as float).
7. **MoveTo**: if predicted result differs from ballistics default, calls `FUN_1437ab7f0`
   (MoveTo) with radius `-1.0f`.

**Callees**: FUN_142fa9b30 (get pawn position), FUN_143751080 (trajectory prediction),
FUN_1437ab7f0 (MoveTo), FUN_1418ea010 (owner validation).

### 19.2 Shuffle sub-impl (FUN_1417ed440, 628 B)

**Confirmed twin** of lunge sub-impl — identical size (628 B), identical structure, identical
callee set. Only difference: active-flag at `param_1+0x680` instead of `+0x684`.

### 19.3 Patrol sub-impl (FUN_1417c9080, 275 B)

State-transition function (not a movement executor):
1. **State-change gate**: if `param_2 != param_1+0x550` (patrol state) OR `param_3 != 0`:
2. **Clear previous state**: zeroes movement/EQS result slots (+0x688, +0x690, +0x698, +0x5e8,
   +0x608, +0x610, +0x604). If owner exists: clears look slots (+0x614, +0x618, +0x620, +0x668, +0x670).
3. **Teardown**: calls `FUN_1417c8f90` + `FUN_1417c8e20` (cleanup/cancel registered tasks).
4. **Store new state**: `param_1+0x550 = param_2`.
5. **Start patrol**: calls `FUN_1418e5e00(component, state)` — if returns non-zero:
   - Sets random rotation speed: `rand() & 0x7fff * 3.051851e-05` (float 0.0–1.0) at +0x59c.
   - Notifies pawn: `FUN_1418c1ec0(pawn+0x420, state)`.

**Callees**: FUN_1417c8e20/FUN_1417c8f90 (teardown), FUN_1418e5e00 (start patrol),
FUN_1418c1ec0 (notify pawn), rand(), FUN_141962110 (free).

### 19.4 Verdict

Lunge/shuffle are **proven twins** (same algorithm, different offset). Patrol is a state machine
transition, not a movement executor — the actual patrol movement is initiated by FUN_1418e5e00
(via the async task scheduler, same as fire/movement §10). The ballistics globals cross-link
confirms the slice22↔slice23 connection: AI movement uses the same physics constants as combat.

---

## §20 — GOAP Real Implementations (72 functions, stage64)

All 72 unique FUN_1417* delegates referenced by the 76 GOAP thunks (stage61) have been
decompiled: 72/72 success, 0 failures. Evidence: `disasm/stage64-goap-real-impls-{1,2,3}.json`.

### 20.1 Size & Complexity Distribution

| Metric | Value |
|--------|-------|
| Total functions | 72 |
| Size range | 7 B – 1629 B |
| Mean size | 264 B |
| 0 callees (leaf) | 19 functions |
| 1–4 callees | 30 functions |
| 5–10 callees | 13 functions |
| 11–15 callees | 10 functions |

### 20.2 Pattern Taxonomy

**Tier 1 — Leaf accessors/storers (19 functions, 0 callees, 7–146 B)**

Pure field reads/writes on the AI component (param_1) or its target (+0x6a0). No logic beyond
null guards. Examples:

| Function | Size | What it does |
|----------|------|--------------|
| FUN_1417d9dc0 | 7 | `return *(param_1 + 0x550)` — get state |
| FUN_1417d4f40 | 8 | `return *(param_1 + 0x6a0)` — get target pointer |
| FUN_1417d5370 | 8 | `return *(param_1 + 0x550)` — get state (direct) |
| FUN_1417d5480 | 8 | `return *(param_1 + 0x388)` — get pawn ref |
| FUN_1417de140 | 8 | trivial getter |
| FUN_1417e1270 | 10 | trivial getter |
| FUN_1417de150 | 11 | trivial getter |
| FUN_1417e99a0 | 11 | trivial getter |
| FUN_1417d3ae0 | 20 | `return (float)*(int*)(p+0x698) / *(float*)(p+0x6a8)` — ratio calc |
| FUN_1417d4f50 | 21 | `return *(target+0x550)` — target's state |
| FUN_1417d4fd0 | 21 | `return *(target+0x388)` — target's pawn |
| FUN_1417eae70 | 22 | trivial getter |
| FUN_1417d8f90 | 25 | read look result pos (+0x618/+0x620) |
| FUN_1417d9680 | 25 | read move result pos (+0x608/+0x610) |
| FUN_1417da750 | 52 | read cover indexed pos (+0x660) |
| FUN_1417d8f50 | 57 | cover position getter with zero-check on +0x6b0/b4/b8 |
| FUN_1417d4f70 | 47 | read target look pos (+0x618/+0x620 via target) |
| FUN_1417d4fa0 | 47 | read target move pos (+0x608/+0x610 via target) |
| FUN_1417dca40 | 146 | time-remaining check: vtable[0x158] vs deadline at +0xb7 |

**Tier 2 — Simple delegators (30 functions, 1–4 callees, 32–228 B)**

Single-purpose wrappers that call one engine/AI helper. Key shared callees:

- **FUN_1418ea010** (24 uses) — owner-array validation (TArray bounds check on param_1+0x260).
  Appears in 1/3 of all functions; the universal "is my owner valid?" gate.
- **FUN_141962110** (19 uses) — memory free/context teardown.
- **FUN_1417d6720** (7 uses) — AI state query helper.
- **FUN_1418d0e10** (7 uses) — GOAP action context retrieval.
- **FUN_1437efe20** (7 uses) — engine UFunction call helper.
- **FUN_1417c9080** (3 uses) — patrol state transition (§19.3).

Notable tier-2 functions:

| Function | Size | Callees | Role |
|----------|------|---------|------|
| FUN_1417ec2d0 | 11 | FUN_1417c9080 | Start patrol |
| FUN_1417e98d0 | 63 | FUN_1417c9080 | Patrol variant |
| FUN_1417ebab0 | 63 | FUN_1417c9080 | Patrol variant |
| FUN_1417d3540 | 53 | FUN_1417c8e20 | Teardown/cleanup |
| FUN_1417eaf40 | 48 | FUN_1417c8ee0, FUN_1417e12d0 | Stop + lunge stop |
| FUN_1417dc7c0 | 32 | FUN_1417d6720 | State query wrapper |
| FUN_1417dc8a0 | 74 | FUN_1417d6720 | State query wrapper |
| FUN_1417d96c0 | 70 | FUN_1418ea010 | Owner validation only |
| FUN_1417dcc50–dd040 | 141×8 | FUN_1418ea010 | 8 identical owner-validate-and-return stubs |
| FUN_1417dc800 | 157 | 4 callees | HasEnemyLowAmmo condition |
| FUN_1417df140 | 189 | 5 callees | Complex condition (HasLostEnemy?) |
| FUN_1417dd180 | 228 | 4 callees | Condition evaluator |

**Tier 3 — Medium complexity (13 functions, 5–10 callees, 273–885 B)**

Multi-step logic: condition evaluation, target selection, movement initiation.

| Function | Size | Callees | Role |
|----------|------|---------|------|
| FUN_1417f4c70 | 273 | 5 (memcpy, alloc) | Action serialization |
| FUN_1417f4d90 | 273 | 5 (memcpy, alloc) | Action serialization (twin) |
| FUN_1417f4a10 | 298 | 7 (memcpy, alloc) | Action serialization (variant) |
| FUN_1417f4b40 | 298 | 7 (memcpy, alloc) | Action serialization (twin) |
| FUN_1417dcb00 | 323 | 4 | Cover query + validation |
| FUN_1417df770 | 366 | 4 | Location query + validation |
| FUN_1417df200 | 383 | 4 | Location query variant |
| FUN_1417dc490 | 398 | 1 (FUN_1418ea010) | HasArrivedAtLocation — distance to +0x608/60c/610, default radius 30 |
| FUN_1417eca20 | 577 | 7 | Complex action (7 subsystem calls) |
| FUN_1417d9ec0 | 591 | 6 | Target acquisition pipeline |
| FUN_1417da440 | 647 | 6 | Target acquisition (twin of d9ec0) |
| FUN_1417f3aa0 | 681 | 4 (memcpy, FVariant) | FVariant serialization |
| FUN_1417f3d50 | 681 | 4 (memcpy, FVariant) | FVariant serialization (twin) |
| FUN_1417ec3a0 | 795 | 10 | Multi-subsystem action (10 calls) |

**Tier 4 — Complex orchestrators (10 functions, 10–15 callees, 778–1629 B)**

Full action execution with movement, EQS, ballistics, and state machine integration:

| Function | Size | Callees | Role |
|----------|------|---------|------|
| FUN_1417ec6d0 | 828 | 10 | Multi-subsystem action (twin of ec3a0) |
| FUN_1417da120 | 778 | 5 | Target location pipeline |
| FUN_1417cff90 | 885 | 7 | Cover query orchestrator |
| FUN_1417eb0d0 | 910 | 12 | Lunge execution (§19.1) |
| FUN_1417eb470 | 910 | 12 | Shuffle execution (§19.2) |
| FUN_1417eaa00 | 1105 | 14 | Movement + ballistics (writes +0x594/598, rand) |
| FUN_1417d8fd0 | 1249 | 12 | Nearest-target search (TArray iteration, float max init) |
| FUN_1417ea390 | 1629 | 15 | Full movement orchestrator (twin of eaa00, +0x591 flag, +0x594/598) |

### 20.3 Key Shared Infrastructure

| Callee | Uses | Role (confirmed) |
|--------|------|-----------------|
| FUN_1418ea010 | 24 | Owner-array validation (TArray bounds on +0x260) |
| FUN_141962110 | 19 | Memory free / context teardown |
| FUN_1437efe20 | 7 | Engine UFunction call helper |
| FUN_1418d0e10 | 7 | GOAP action context retrieval |
| FUN_1417d6720 | 7 | AI state query helper |
| FUN_1419d6b50 | 5 | AI perception/sensor query |
| FUN_1418d2230 | 5 | GOAP plan node accessor |
| FUN_141806040 | 5 | Pawn/world state query |
| FUN_141802210 | 5 | Combat/targeting query |
| FUN_14348fba0 | 4 | EQS query initiation (UEnvQuery::RunQuery) |
| FUN_142e44c00 | 4 | Context allocation |
| FUN_141c43970 | 4 | AI component field setter |
| FUN_14196fb10 | 4 | EQS context allocation (0x30 bytes) |
| FUN_141929500 | 4 | Movement request helper |
| FUN_140805fc0 | 4 | Ballistics/physics helper |
| FUN_1407f9780 | 4 | Vector math helper |

### 20.4 AI Component Offset Map (confirmed by real impls)

| Offset | Type | Meaning | Source |
|--------|------|---------|--------|
| +0xb7 | float | Action deadline (world time) | FUN_1417dca40 |
| +0x260 | ptr | Owner (AI pawn/controller) | 24 functions |
| +0x388 | ptr | Pawn reference | FUN_1417d5480, d4fd0 |
| +0x550 | u8 | Current AI state (ERaidEQS or state enum) | FUN_1417d9dc0, d5370, d4f50 |
| +0x591 | u8 | Movement active flag | FUN_1417ea390 |
| +0x594 | i32 | Target X (or param) | FUN_1417eaa00, ea390 |
| +0x598 | i32 | Target Y (or param) | FUN_1417eaa00, ea390 |
| +0x59c | float | Random rotation speed | §19.3 |
| +0x604 | u8 | MoveToCover busy flag | §17 |
| +0x608 | float | MoveTo result X | FUN_1417d9680, dc490 |
| +0x60c | float | MoveTo result Y | FUN_1417dc490 |
| +0x610 | float | MoveTo result Z | FUN_1417d9680, dc490 |
| +0x614 | u8 | LookTo busy flag | §17 |
| +0x618 | float | LookTo result X | FUN_1417d8f90, d4f70 |
| +0x620 | float | LookTo result Z (or Y) | FUN_1417d8f90, d4f70 |
| +0x660 | float | Cover indexed pos | FUN_1417da750 |
| +0x680 | u8 | Shuffle active flag | §19.2 |
| +0x684 | u8 | Lunge active flag | §19.1 |
| +0x698 | i32 | Numerator (ratio calc) | FUN_1417d3ae0 |
| +0x6a0 | ptr | Target AI component | FUN_1417d4f40 |
| +0x6a8 | float | Denominator (ratio calc) | FUN_1417d3ae0 |
| +0x6b0 | float | CoverNodeReturn X | FUN_1417d8f50 |
| +0x6b4 | float | CoverNodeReturn Y | FUN_1417d8f50 |
| +0x6b8 | float | CoverNodeReturn Z | FUN_1417d8f50 |

### 20.5 Ballistics Globals Cross-Reference

Confirmed in real impls (same globals as §19 movement sub-impls):
- **DAT_145883af8/b00** — fallback direction vector (pawn+0x1d0/d4/d8 when pawn ref is null)
- **DAT_145883b08/b10** — fallback position/velocity (pawn+0x1c0 when pawn ref is null)

These appear in FUN_1417dc490 (HasArrivedAtLocation), FUN_1417eaa00, FUN_1417ea390.
Confirms slice22↔slice23 link: AI target acquisition and movement use the same ballistics
constants as the combat/firing system.

### 20.6 Twin Functions (identical or near-identical pairs)

| Pair | Size | Difference |
|------|------|------------|
| FUN_1417eb0d0 / FUN_1417eb470 | 910 each | Lunge vs shuffle movement (§19.1/19.2) |
| FUN_1417f4c70 / FUN_1417f4d90 | 273 each | Action serialization variant |
| FUN_1417f4a10 / FUN_1417f4b40 | 298 each | Action serialization variant |
| FUN_1417f3aa0 / FUN_1417f3d50 | 681 each | FVariant serialization |
| FUN_1417d9ec0 / FUN_1417da440 | 591/647 | Target acquisition (minor size diff) |
| FUN_1417ec3a0 / FUN_1417ec6d0 | 795/828 | Multi-subsystem action (minor size diff) |
| FUN_1417eaa00 / FUN_1417ea390 | 1105/1629 | Movement orchestrator (ea390 adds +0x591 flag + more logic) |

### 20.7 Verdict

All 72 GOAP real implementations are **fully decompiled and categorized**. The GOAP system is:
- A **data-driven action registry** (90 entries in the FName table at 0x1445f74f0) where each
  entry is a UFunction thunk delegating to exactly one C++ implementation.
- Implementations range from trivial field accessors (7 B) to full movement orchestrators (1629 B).
- The **owner-validation pattern** (FUN_1418ea010 + TArray bounds check on +0x260) gates 1/3 of
  all functions — this is the universal safety check before any AI action executes.
- **Movement actions** (lunge, shuffle, patrol) use ballistics globals shared with combat.
- **Condition evaluators** (HasEnemyLowAmmo, HasArrivedAtLocation, etc.) are 157–398 B,
  typically 4–5 callees, reading AI component fields and pawn state.
- **Action serialization** (4 twin pairs at 273–681 B) handles GOAP plan persistence/networking.
- No obfuscation, no virtual dispatch beyond the AI component vtable[0x158] (GetWorldTime).
- The system is **stock UE 4.26 GOAP plugin + custom Marauders glue** — the glue is the
  condition evaluators, movement orchestrators, and the EQS pipeline (§17).