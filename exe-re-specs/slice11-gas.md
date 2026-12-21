# Slice 11 — GAS / AbilitySystem Native + Blueprint Layer

**Target:** the gameplay-ability surface — `RaidAbilitySystemComponent`, `RaidGameplayAbility`, the engine
GameplayAbilities framework, and the pak-side `Ability_*` Blueprint abilities.
**Status:** GAS pillar surveyed end-to-end (exe natives + pak BPs + input wiring). This is the **re-gas pillar's**
foundation.
**Method:** 100% read-only. `scripts/native_names` + `scripts/ghidra-query` + `scripts/jsonx` (Rust evidence reader).

Raw evidence: `disasm/native_names-gas.json` (name→VA), `disasm/stage16-gas-xref.json` (xrefs),
`disasm/stage17-gas-stub.json` (RaidASC stub), `disasm/stage18-gas-superclass.json` (engine ASC base).

---

## 1. The native ability-class chain

| Native class | `StaticClass()` stub | cached UClass global | instance size | flags | `arg13` (super) |
|---|---|---|---|---|---|
| `URaidAbilitySystemComponent` | `FUN_1418caa10` | `DAT_1458351d8` | **0x1330** | 0x10000004 | `UAbilitySystemComponent` (GameplayAbilities) |
| `UAbilitySystemComponent` (engine) | `FUN_1408889e0` | `DAT_1457f07d8` | **0x1308** | 0x10000004 | `&LAB_14088af20` (UActorComponent) |
| `URaidGameplayAbility` | (native, `/Script/RaidGame`) | — | — | — | (BP-side base) |

Both stubs register through the same native registrar `FUN_141ae4140` (Slice 7). The two key facts:

- **`RaidAbilitySystemComponent` is a `UAbilitySystemComponent` subclass** (stage17 `arg13` = `FUN_1408889e0`;
  stage18 confirms `FUN_1408889e0` registers `/Script/GameplayAbilities.AbilitySystemComponent`, 0x1308).
- **The custom ASC is *larger* than the engine base** — 0x1330 vs 0x1308 = **+0x28 bytes (40 bytes)** of
  game-specific state bolted onto the standard UE GAS component.

```
UAbilitySystemComponent (engine, 0x1308, /Script/GameplayAbilities)
  └── URaidAbilitySystemComponent (0x1330, /Script/RaidGame)   [+0x28 game state]
```

## 2. The engine GAS framework is stock UE 4.26

The exe carries the **standard GameplayAbilities module** class names (`GameplayAbility`, `GameplayEffect`,
`AbilitySystemComponent`, `AbilitySystemBlueprintLibrary`, `AbilityTask_*`, `EGameplayAbilityNetExecutionPolicy`)
as reflection strings in `.xtext` — i.e. UE's built-in GAS, not a hand-rolled ability system. There is **no
game-specific `AttributeSet` / `GameplayEffect` native class** in the census (0 hits for `*AttributeSet`,
`GameplayEffect`, `GameplayAttribute` as class names). So:

- **Framework = engine GAS** (AbilitySystemComponent, GameplayAbility, GameplayEffect, AttributeSet, cues,
  tasks) — recoverable on demand, standard UE.
- **Game-specific layer = thin**: one custom ASC component (+0x28) and one native ability base
  (`RaidGameplayAbility`). The actual abilities are **Blueprints**, not C++.

## 3. The pak-side abilities are locomotion / interaction verbs — not combat powers

19 ability Blueprint classes, all under `/Game/Blueprints/Player/Abilities/` (plus one useable). Every one is a
**movement / interaction / vehicle-stationing verb**, confirmed 1:1 against the `EGSAbilityInputID` input enum:

| BP ability class | Input ID | What it does |
|---|---|---|
| `Ability_Droppod_C` | `DROPPOD` | Deploy from drop pod |
| `Ability_DroppodFromLevel_C` | `DROPPODFROMLEVEL` | Re-deploy mid-level |
| `Ability_DroppodFromRaiderMode_C` | `DROPPODFROMRAIDERMODE` | Deploy from raider mode |
| `Ability_DropPod_Launch_C` | `DROPPODSPAWN` | Launch the drop pod |
| `Ability_DropPod_BoardStation_C` | `DROPPODDOCK` | Board a station from pod |
| `Ability_DropPod_Breach_C` | `DROPPODBREACH` | Breach with the pod |
| `Ability_Frigate_BoardStation_C` | `FRIGATEDOCK` | Dock frigate to station |
| `Ability_Frigate_ExitStation_C` | `FRIGATEUNDOCK` | Undock frigate |
| `Ability_Gunner_C` / `Ability_GunnerOffChair_C` | `GUNNERSEAT` / `GUNNERSEATOFF` | Man / leave gunner seat |
| `Ability_Pilot_C` / `Ability_PilotOffChair_C` | `PILOTSEAT` / `PILOTSEATOFF` | Fly / leave pilot seat |
| `Ability_HangerFromShip_C` / `Ability_HangerFromBase_C` | `HANGERFROMSHIP` / `HANGERFROMBASE` | Hangar transfer |
| `Ability_Mantle_C` | `MANTLE` | Mantle / vault terrain |
| `Ability_CameraON_C` / `Ability_CameraOFF_C` | `CAMERAON` / `CAMERAOFF` | Toggle camera mode |
| `Ability_HumanBreachedIn_C` | `MANBREACHED` | Human breach insertion |
| `StationAirlockDockingAreaAbility_C` | (useable) | Airlock docking interaction |

**Reading:** GAS here is the **verb dispatcher for the raid's interaction/vehicle layer** — it is how a player
boards a drop pod, docks a frigate, mans a turret, takes the pilot seat, mantles, or breaches. It is **not** the
combat/damage system (that is weapons + `ARaidCharacter` health, Slices 8/9). This ties the ability surface
directly back to the raid lifecycle (Slice 6): DropPod deploy, station/frigate docking, turret manning.

## 4. How this fits the whole-game picture

- **Slice 6** (raid lifecycle) named the verbs — DropPod deploy, node raid, EvacRaid — but not *how* they're
  triggered. **Slice 11** shows they are **GAS abilities** dispatched through `RaidAbilitySystemComponent`.
- **Slice 8** (player character `ARaidCharacter`) owns the ASC; the custom `URaidAbilitySystemComponent` is the
  component instance that carries the raid's ability state (+0x28).
- **Input wiring:** `EGSAbilityInputID` (18 values) → `Ability_*` BP classes, 1:1. The input enum is the
  authoritative list of every player-triggerable ability verb.
- **Mod surface:** abilities are **Blueprints** (data), not native code — so adding/tuning an ability is a
  pak/BP operation, consistent with the GOAP-data finding (Slice 10). The native side only provides the ASC
  component + ability base.

## Open items (Slice 11)
- **`RaidGameplayAbility` base** — confirm its parent (likely engine `UGameplayAbility`) and any native
  overrides, if the pillar needs the exact ability base chain.
- **`URaidAbilitySystemComponent` +0x28 state** — resolve what the 40 extra bytes hold (via the cached UClass
  `DAT_1458351d8` vtable / field RE) if ability-state semantics matter.
- **AttributeSet / health-as-attribute** — confirm whether health/damage ride GAS attributes or the
  `ARaidCharacter` replication path (Slice 8 `OnRep_Health`); census shows no game `AttributeSet` class, so
  health is likely **not** a GAS attribute.
- Scale the bridge to UI (re-ui) next.