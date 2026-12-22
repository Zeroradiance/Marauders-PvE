# MOD-AUDIT — the mod against the decomp/pak truth (board #15)

The mod authors reconstructed the game from the outside (Lua overrides, guesses where they couldn't see). We hold the
inside: ~232k decompiled exe functions, the paks 100% with real names, the decoded AI DataTables (55 goals with
polarity conditions, 17 archetypes with action lists, 137 `MasterAILoadouts` rows, 66 action-blueprint CDO rule bags)
and the `nakama-ai` port of the game's GOAP raid AI. This doc audits the mod item-by-item and turns each "mod guesses
here" into "real code/data + fix". Fixes only ever come from the game's own code or data — never from patch-guesses.

**Increment 1 (2026-12-22): the AI / soldier lane** (`PvEDirector`: `bots.lua`, `ai.lua`, `cover.lua`, `rivals.lua`
adoption, `conditions.lua`). Evidence: the mod source on this branch; `exe-re-specs/slice2` (op names), `slice10`/
`slice23` (the GOAP AI mechanics); the decoded tables under `pak-extracted` (outside the repo); the `nakama-ai` port;
the mod's own measured notes (#123, #317, #557, #609).

## Findings

### 1. The native GOAP brain doesn't run offline, so the mod replaced it — and we now hold the real brain

- **Mod:** the director adopts the level's sleeping AI actors and drives them with its own brain: `rivals.lua`
  (adoptQueue/garrison), `bots.lua:99` `arm()` (UnPossess+Possess, `RunBehaviorTree(BotBehavior)`, blackboard keys),
  `ai.lua` (SAIN-derived profiles/personalities + perception). `bots.lua:227-231`: "Every station you enter adds its
  guards to raid.bots".
- **Game truth:** the mod says it itself — `rivals.lua:712`: "the soldiers the level spawns there were never adopted
  (their GOAP brains don't run offline, so they stood idle or stuck)". The game's AI is the data-driven GOAP brain
  (`GOAPNodeBot_Raider` — `female.lua:137`, `crewlobby.lua:18`), ported to `nakama-ai` on `rust-backend` and
  live-verified against the real tables (goal selection + action execution with effects).
- **Verdict:** the mod's director brain is a faithful-feeling reconstruction of *something* but not the game's brain;
  the idle-native-bots problem it works around is now solvable with the real port.
- **Action (backlog B1):** run `nakama-ai` server-side over the PvEBridge wire and let it drive adopted/native pawns:
  the daemon already queues fresh starts into `steps.txt` and the mod now consumes them (`PVE_STEPS.dispatch`,
  branch `pvebridge-steps-consumer`); dispatch hooks in once the exe-side action execution surface (the
  `executeGOAP` switch — what "start A_Fire" does on a pawn) is RE'd. The director keeps the added content (rival
  crews, banter, stations, civilians). Gate: exe-side RE.

### 2. Roster / gear / team facts are rolled; the game's loadout data defines them

- **Mod:** `bots.lua:28-45` KINDS (weights 5/2/1 over three BotPawn classes) + `ai.lua` `AI.power`/`GUN_POWER`
  (invented gun-power table) + personalities rolled from gear power. Nothing reads the game's bot roster data.
- **Game truth:** `MasterAILoadouts` (137 rows) carries per-bot hardness, team, captain, boss group, max health,
  respawn and the archetype's `actions_row`; archetypes (17) carry the real action-blueprint lists.
- **Verdict:** reconstruction; the real facts sit in a DataTable the game loads in raids.
- **Action (backlog B2):** read the *loaded* `MasterAILoadouts` DataTable at runtime through UE4SS (no game data
  ships in the repo) and drive roster composition, health/respawn and team from it. Gate: runtime verification.

### 3. Difficulty dials are SAIN-derived; the game's difficulty facts are `hardness` + the tier table

- **Mod:** `ai.lua` PROFILES (type modifiers 1.0/0.75/0.55/0.3, miss/strafe/reaction) adapted from SAIN, measured
  against `AIMissRate`/`MaxMoveBackAndStrafeSpeed` (good measurements, invented composition).
- **Game truth:** `MasterAILoadouts.hardness` is the game's per-row difficulty column; the executor's tier table
  lives in the exe's `executeGOAP` switch (honest gap: not in the CDO bags, so `nakama-ai` runs everything tier 0).
- **Action (backlog B3):** once B2 lands, key profile/personality weights on `hardness`; the tier gap stays honest
  until the exe switch is RE'd.

### 4. Perception: two valid models, and the feed wire half-built

- **Mod:** `ai.lua` `perceive()` — SAIN-style sight-gain + heard-noise dispersion, measured constants. It never
  appends to `feed.txt`.
- **Game truth:** the GOAP brain's perception is the `Brain_*` blackboard atoms + `K_*` keys (slice10/23); the
  return-half wire (`feed.txt` → pve-bridge → backend `/raid-ai`) is live-verified (`34d9def`).
- **Action (backlog B4):** the mod appends `atom`/`event` lines to `feed.txt` from its perceive results, behind a
  default-off CFG flag, so the server-side brain can share perception while the director brain runs. Gate: in-game
  verification.

### 5. Cover: the mod's LoS-probe bake is the correct offline stand-in

- **Mod:** `bots.lua:410-416` + `cover.lua`: the game's cover (CoverGenerator / cover EQS) is server-side content
  that doesn't exist offline, so cover is baked from line-of-sight probes; lean via `ServerLean` 1/2 = left/right.
- **Game truth:** confirms the gap is real (server-side content), not a mod bug.
- **Verdict:** keep as-is; divergence recorded. No fix.

### 6. Grounded and good — no action

Live `Health`/`MaxHealth` reads (`bots.lua:587`), equip-on-arm so shots go through weapon fire effects, hit-zone
capsules (#123), calibre gunshot radii (#317), decal-mesh hide fix, dead-bot reaping (#557 crash fix), parking
far-off bots. These read the game's own values — exactly what the audit wants more of.

### 7. Missing doc references

`ai.lua:1` cites `AI_DESIGN.md` and `CREDITS.md`; neither is in the repo. Noted; a later increment writes the
design doc from the audit (not before — the doc must describe the *real* brain, see B1).

## Backlog (ordered by what unblocks what)

| # | Fix | Gate |
|---|---|---|
| B1 | Real GOAP brain drives adopted pawns over the PvEBridge wire | exe-side `executeGOAP` execution surface RE |
| B4 | Mod appends perception to `feed.txt` (default-off flag) | in-game verification |
| B2 | Roster/health/respawn/team from loaded `MasterAILoadouts` | runtime verification |
| B3 | Difficulty keyed on `hardness` | B2 |

Increment 2 picks the first un-gated item; increments after that walk the lane until every "mod guesses here" in the
AI lane is real code or a recorded, justified divergence.

## Increment 2 (2026-12-22): the gear / stash / loadout lane

(`PvEDirector`: `itemdata.lua`, `gear.lua`, `loadout.lua` (ammo rows, floor loot, extraction), `rivalbodies.lua` kit
drops). Evidence: the mod source; `exe-re-specs/disasm/exe_s.txt` lines 115280-115293 (the `EBulletType` enum);
`tools/offline-audit/itemsizes.py` + `tools/offline-audit/gearrows.txt` (provenance of the derived tables);
`assets/saves/items.json` (the snapshot itself).

### Findings

### 8. The gear/stack tables are the game's own DataTable, not invention — provenance holds

- **Mod:** `itemdata.lua` reads `assets/saves/items.json` (`I.get`/`I.max`/`I.capStack`); `gear.lua`'s guns/helmets/
  heads/FIT tables come from `tools/offline-audit/gearrows.txt`.
- **Game truth:** both derive from the game's `SIGIS_ExampleItemData` DataTable — `itemsizes.py` parses the live
  process memory at the table (per row: type, stackable, max stack, durability, grid w/h, price); `gearrows.txt` is
  the same table's rows. `itemdata.lua:3-4` states why a snapshot is needed at all: UE4SS 3.0.1 has no DataTable row
  access, so the Lua side cannot read rows in-process.
- **Verdict:** grounded. The snapshot is the only available path under UE4SS 3.0.1 and is exact for a frozen client.
  It goes stale only if the client updates → backlog B5.

### 9. `AMMO_ROWS` verified 13/13 against the exe's `EBulletType` enum

- **Mod:** `loadout.lua:35-36` hardcodes the enum→ammo-row map `[0]=12GaugeAmmo … [12]=DartAmmo`.
- **Game truth:** `exe_s.txt` 115280-115293: `AMMO_12Gauge, AMMO_300Magnum, AMMO_32ACP, AMMO_45ACP, AMMO_9mm,
  AMMO_10mm, AMMO_762mm, AMMO_54R, AMMO_556mm, AMMO_40mm, FLARE, FUEL, SPACEROUND, None`. The mod's order matches
  exactly, entry by entry; `None` (13) is correctly left unmapped; `SPACEROUND`→`DartAmmo` is consistent (darts are
  spacerounds).
- **Verdict:** grounded-good. This is the mod's only hardcoded enum-order claim and it is correct. No action.

### 10. `AMMO_STACK = 60` is a cap, not the stack truth — the game's own row maxima apply

- **Mod:** `loadout.lua:37` uniform `AMMO_STACK = 60` ("rounds per pocket stack (the 2x2 pocket takes four)"), used
  as `capStack(row, AMMO_STACK)` (`loadout.lua:238`, rival-body kits `rivalbodies.lua:134`).
- **Game truth:** `capStack` is `min(n, I.max(row))` (`itemdata.lua`), and `I.max` comes from the game's own per-row
  stack maxima in items.json — which are *not* uniform: 12Gauge 20, 40mm 3, Flare 5, FlameFuel 100, Dart 40, the rest
  60. The code comment even cites the measured fix "#102 (12 gauge stacks at 20)".
- **Verdict:** grounded-good. The 60 is only a pocket-cap ceiling; the effective stack is the game's own row value.
  No action.

### 11. Floor loot: the game's spawners roll the game's tables; the mod only repairs the missing server-side pool

- **Mod:** `loadout.lua:140-176` `spawnFloorLoot`: spawns a `SIGISResourceManager` (server-only content, so offline
  `TriggerSpawn` found no pool), assigns the game instance's *own* `DefaultDropItem` (`SIGIS_ExamplePickUP_C`, the
  class dropped items use) to `ActorForSingleSpawns`, then calls the game's `TriggerSpawn()` on every
  `SIGISLootSingleSpawner`.
- **Game truth:** the loot roll itself (which item, "null" roll) is the game's own spawner/table code — untouched.
  The density knob `CFG.FLOOR_LOOT` (0-3, #325) re-rolls nulls; at 1 it is "exactly the old single pass with no extra
  random draws" (the code's words).
- **Verdict:** justified divergence, opt-in extra; default path is the native one. No action.

### 12. Extraction hooks the game's own RPC; the mod only finishes the offline tail

- **Mod:** `loadout.lua:183-189, 294-296`: hooks `Client_GetOutWithLoot` (the live server's call that copies carried
  items into `SIGISGameInstanceNakama.ExtractedLoot`); offline the hook only adds the missing last step (back to the
  main menu after `EXTRACT_SECONDS`, ship-loss tell).
- **Verdict:** grounded. The loot-copy and stash-save path is the game's; no reimplementation. No action.

### 13. Gear-pick constants are documented gameplay choices, not wrong facts

- `gear.lua:323-341` `helmetFor` picks among the `NEAREST = 4` fitting rows in price (comment: always taking the
  single nearest made everyone wear the Baron Cap); `gear.lua:346-348` `botGuns` excludes `LPOFlamethrower` (bots with
  flamethrowers read badly). Row indices/prices are grounded in gearrows.txt; the pick rule is the mod's own content
  design.
- **Verdict:** recorded divergences with stated reasons. No action.

### 14. Tooling predates the Rust-only directive

`tools/offline-audit/itemsizes.py` (+ `scripts/procmem.py`, `gbase.py`) and `launcher/saves.py` are Python — they
predate the 2026-12-18 all-Rust tooling directive. They work and are the provenance record, so they stay; a later
increment ports them to Rust (backlog B6). Noted so the directive isn't read as "these files are wrong".

### Backlog (additions)

| # | Fix | Gate |
|---|---|---|
| B5 | Regenerate `items.json` / `gearrows.txt` if the client ever updates | a new client build |
| B6 | Port `tools/offline-audit` + `launcher/saves.py` Python helpers to Rust | none (directive alignment) |

Increment 2 verdict: the gear/stash/loadout lane is the mod's best lane — every load-bearing claim (item tables,
stack maxima, ammo enum order, loot rolls, extraction RPC) traces to the game's own code or data; the only gaps are a
stale-snapshot risk (B5) and the tooling-language note (B6).

## Increment 3 (2026-12-22): the executeGOAP execution surface — B1's static gate lifts, one audit claim corrected

Evidence: `exe-re-specs/slice23-ai-detail.md` §2/§5/§6/§7; the raw `disasm/stage56-goap-planner.json` (executeGOAP =
`FUN_1417f38b0`, 256 B — re-read at decompile level this increment, not just the slice prose); stage57 (action
start/teardown); stage52/53/54 (registries); `stage64-goap-real-impls-3.json` (priority-list serializers); the
`nakama-ai` mirror on `rust-backend` (`planner.rs` tier/hold gate).

### Findings

### 15. The execution surface is fully decompiled — B1's gate narrows from "RE" to "runtime verify"

- **The state machine, verified raw:** `generatePlan()`; tail of the plan = next action; priority-gated switch with
  an anti-flap hold counter (`comp+0x698`): same tier and tier < 2 → hold; same tier ≥ 2 → hold iff the priority
  lists compare equal (`FUN_141944600`); different tier → hold iff `(tier + action_tier) == 1` (adjacent). On switch:
  teardown `FUN_1417c9ec0` (cancels every async task the action owns) → start `FUN_1417ca2e0` → copy the priority
  list → reset the hold counter. No plan, no switch.
- **The dispatch vocabulary is in hand:** the §7.1 registry (~80 name→thunk entries: conditions, state getters,
  shoot/movement setters, world-state mutators, squad AI) and the §7.4 `Brain_*` blackboard keys are UFunction
  names / atom names. `PVE_STEPS.dispatch` can drive an adopted pawn by name through UE4SS with zero new RE — the
  mod already holds UE4SS UFunction calling; the step lines carry `name=` (ec4af70).
- **The port mirrors it:** `nakama-ai` `planner.rs` implements the same tier+hold gate (including the sentinel
  start-the-first-action rule). The anti-flap semantics are therefore ported, not guessed.
- **Verdict:** the B1 gate ("exe-side `executeGOAP` execution-surface RE") is statically satisfied. What remains is
  only runtime verification — driving real pawns on the game machine (same class of gate as B2/B4).

### 16. Correction: there is no "tier table" inside executeGOAP — tier is two data fields

- Increment 1 finding 3 (and the `nakama-ai` `session.rs` comment) said the executor's tier table "lives in the
  exe's `executeGOAP` switch". The raw decompile has **no switch**: tier is the controller field `+0x690` compared
  against the per-action field `+0x30`, with list equality via `FUN_141944600` (the byte-rank comparator over
  `DAT_144638b50`, slice23 §3.6). The per-action priority list (`action+0x28`, 16-bit priority words) is what the
  stage64 serializers copy per action.
- **Open (honest, low-value):** where the per-action tier *value* originates (blueprint config vs constructor
  hardcode) is unresolved — it paces anti-flapping only, not behavior correctness. Backlog B7.
- **Verdict:** the audit claim is corrected here; `nakama-ai`'s sentinel-tier start remains the correct mirror of
  the exe's "tier starts unset" behavior.

### Backlog (update + additions)

| # | Fix | Gate |
|---|---|---|
| B1 | Real GOAP brain drives adopted pawns over the PvEBridge wire | **was "exe-side RE" — statically lifted; now: runtime verification on the game machine** |
| B7 | Resolve per-action tier origin (`action+0x30`) so ported anti-flap pacing matches exactly | runtime dump or constructor trace; low value |

Increment 3 verdict: the last static-RE gap on the AI lane is closed — planner, executor, lifecycle, registries,
perception chain and the port's mirror all line up against raw decompiles. The AI lane now has one gate class left
(runtime, game-machine) and the corrected tier story.

## Increment 4 (2026-12-22): defuse/objective, inventory QoL, lobby label + space FX, crew — every game-side object these lanes touch is in the game's own registries, and the mine CDO numbers match verbatim

Evidence: `mods/PvEDirector/Scripts/defuse.lua`, `invqol.lua`, `lobbylabel.lua`, `spacefx.lua`, `crew.lua`,
`rivalcrews.lua`, `census.lua`; `pak-extracted/names/names_out/names_census.jsonl` (name registry),
`media/asset_registry_out/names.json` (asset registry), `functions/functions_out/functions.jsonl` (UFunction
registry), `misc/cdos_out/.../SubNodeActorMine.json` + `Nuclear_NodeMine.json` + `MineStaticActor.json` (class
default-object dumps), `assets/saves/items.json`; exe side: `exe-re-specs/disasm/exe_s.txt` (string table: the
`Server_*` RPCs, `MyShipInside`, `NetOnDeathEvent`, `ServerFireFrigate`, `ControllerHere`),
`disasm/strings/AwsN_.json`; `docs/internals/SPACE_OBJECT_DEATH.md`; `exe-re-specs/slice23-ai-detail.md`.

### Findings

### 17. Defuse lane: mine classes, functions, properties and loot rows all exist in the game's registries; the space/nuclear blast CDO numbers match the mod's prose verbatim

- **Classes:** `MineStaticActor_C`, `UA_Mine_Spawner_C`, `SubNodeActorMine_C` in the name registry; `Small_NodeMine_C`,
  `Nuclear_NodeMine_C` in the asset registry. The native parents census.lua watches (`RaidRepActor`,
  `RaidSubNodeActor`) are in the name registry too — the defuse scans ride on them.
- **CDO numbers, verbatim:** the `SubNodeActorMine` default CDO carries `Base Damage` 500, `Damage Radius_Inner` 400,
  `Damage Radius_Maximum` 1500 — the mod's "radial damage 500 within 4 m, falling off to 15 m". `Nuclear_NodeMine`'s
  CDO: 1000 / 1000 / 2500 — "Base Damage 1000 within 10 m, falling off to 25 m". `MineStaticActor`'s CDO:
  `Active` = true (the armed default the mod reads and writes), plus `bReplicates`, `MaxLightIntensityAmount`.
- **Functions:** MineStaticActor has `MultiExpo` (the mod's fail path), `Stop_LightEffect`/`Run_LightEffect`, its two
  trigger binds (`ProjMine` BeginOverlap + ComponentHit — the two paths the header says both check Active first) and
  `ExecuteUbergraph_MineStaticActor`. SubNodeActorMine has `ExecuteUbergraph_SubNodeActorMine`, its two trigger binds
  (Box BeginOverlap + StaticMesh Hit), `ReceiveRadialDamage` + `OnTakeAnyDamage_Event` (the chain-detonation path the
  header describes), and the `PulsingLight__*`/`MineRotation__*` timeline functions for the components the mod quiets.
  Property names `Active?`, `Damage Radius_Maximum/Inner`, `PL_Top`, `PL_Bot`, `PointLight`, `SpaceshipToPairTo`,
  `SalvageSpawn` are all in the name registry; `MyShipInside` is in the exe string table.
- **Loot rows:** all seven in items.json with dimensions matching the prose — `AP_Mine` 2×1, `Gunpowder` 1×1 max 5,
  `Fuse` 2×1, `HiGunpowder` 1×2 max 5, `Chemicals` 1×1 max 3, `ToolKit` 1×2, `NuclearMaterial` 3×3 (the "too big for
  a pocket" gift-box claim). `Server_AwsN_EquippedItemsReturned` is the exe-side RPC debuggive.lua already uses — the
  give-loot path is the game's own.
- **Not in the registries (honest note):** the station mine's descriptive numbers (30 cm trigger sphere, 0.25 s delay,
  60 damage within 2-5 m) and the level-placed counts (33 spawners on Spaceport_01, 15% each) are component/level
  values the CDO export doesn't carry; their provenance is the mod's own bytecode/runtime notes (2026-11-20). They
  are descriptive only — the mod reuses the mine's own explosion paths (`MultiExpo`,
  `ExecuteUbergraph_SubNodeActorMine(15)`, radius stretch) and never reimplements damage. The entry-15 number itself
  is likewise a prior bytecode read's provenance; `spacefx.lua` records the same flow decompiled 2026-11-18 (kdis.py)
  in `docs/internals/SPACE_OBJECT_DEATH.md`, and the calls are pcall-wrapped.
- **Verdict:** grounded. No action. The descriptive numbers get a low-value re-derivation note (B8).

### 18. Inventory QoL rides entirely on the game's own exe-native RPCs; the slot map is a stated assumption

- `Server_MoveItem`, `Server_MergeStack`, `Server_SellItem`, `Server_CtrlClickItem`, `Server_DropInHud`,
  `Server_RemoveItem` are all in the exe string table (native `UFunction`s on `SIGISInventoryComponent` — the
  component class is in the name registry); none is in the pak function registry, consistent with exe-native like the
  AwsN RPCs. The positive claims were verified by hooking a real drag (2026-11-17) and by probing (2026-11-19); the
  negative claims (`Server_MoveLobbyItem` crashes, `Server_MenuMoveLobbyItem` no-ops) are recorded as don't-use.
- Widget classes (`InventoryContainerWidget`, `DraggableItemWidget`, `DraggableItemsCanvas`) and `IsShopOpen`/
  `GetItemType` are in the name registry. The observed enum values (Loot 3, LootEquipment 4, SlotMasterType 0) are
  runtime observations; the `SLOTS` table mapping items.json types to equipment slots is stated in the file as "an
  assumption, not seen in game for every type".
- **Verdict:** grounded. The sort/pack algorithm is the mod's own design over the game's calls (the 300-stash
  simulation is documented in the file). No action.

### 19. Lobby label + space FX: widget/function claims registry-backed; member names and the native hook have runtime/exe provenance

- `lobbylabel.lua`: widget classes `Crew_LaunchToMatchBtn_SubWidget_C`, `Guide_Widget_C`, `MM_CoreMM_TabBtns_Loadout`,
  `SIGIS_MainOverlay_C` in the name registry; UFunctions `CoreMM_Tab_Pressed`, `PressedARow`,
  `ForceCloseTheGuideWidget` in the function registry. `TextBlock_31` is an editor-auto-named widget-tree member — not
  enumerated in the registries; the mod resolves it at runtime via `StaticFindObject` and logs each relabel, and the
  "UWidgetTree::Find isn't callable from Lua" workaround matches the UE4SS surface.
- `spacefx.lua`: the role-gated client-side effect flow is documented in `docs/internals/SPACE_OBJECT_DEATH.md`
  (kdis.py decompile, 2026-11-18). `Exploder Class` + `Sound_Explode`/`Sound_Triggered` properties are in the
  SubNodeActorMine CDO; `Mine_Exploder_Child`/`NuclearMine_Exploder_Child` CDOs exist; the native hook target
  `NetOnDeathEvent` is in the exe string table.
- **Verdict:** grounded. No action.

### 20. Crew lane: AI orchestration is the mod's own over the game's AI surface; the content lane is design with registry-backed assets

- `crew.lua`: `MoveToLocation`/`StopMovement` in slice23's AI native surface; the navigation calls
  (`K2_ProjectPointToNavigation`, `K2_GetRandomReachablePointInRadius`) and `BrainComponent`/`LineOfSightTo` are
  engine natives; `TeamNumber` and `MainHullHealth` in both exe strings and the name registry; `ServerFireFrigate`
  and the turret's `ControllerHere` (the helm-fire claim's objects) in the exe string table. The gunner/turret logic,
  nametags and HUD are the mod's own UI over the same `DebugInfo_Widget` host pattern as defuse/debugmenu.
- `rivalcrews.lua`: content design (crew composition, gear scaling, the Baron streak file). Its asset claims are
  grounded: `StrikeFrigate_Ship` in items.json; `Ship_CapitalShipFrigate01_Pawn`, `Baron_Head_Skel_01`,
  `Baron_Body_Skel_01` in the asset registry.
- **Verdict:** grounded/design. No action.

### Backlog (additions)

| # | Fix | Gate |
|---|---|---|
| B8 | Re-derive the station mine's blast numbers / spawner counts from a runtime CDO+component dump, if they ever become load-bearing | only if they become load-bearing (descriptive today) |

Increment 4 verdict: the four lanes audited here — defuse/objective, inventory QoL, lobby label + space FX, crew
content — have every game-side object they touch (classes, UFunctions, properties, RPCs, item rows) present in the
game's own registries, and where the game's data is statically extractable (the mine CDOs) the mod's descriptive
numbers match verbatim. The remaining un-grounded items are component/level values and editor-auto-named widget
members with documented runtime provenance; none is load-bearing for correctness, because the mod reuses the game's
own explosion, inventory and movement paths rather than reimplementing them.