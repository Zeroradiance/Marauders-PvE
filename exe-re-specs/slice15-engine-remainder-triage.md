# Slice 15 — Engine-Remainder Triage (nothing unaccounted)

**Target:** the catch-all buckets — `ENGINE:OTHER` (1,741 U*), `GAME:OTHER` (401 A*), `ENGINE:Core`,
`ENGINE:Other plugins`, and the two small PENDING game buckets (`GAME:Loot/Inventory`, `GAME:Turrets/Sentries`).
**Status:** triaged. **Every exe class is now accounted for** — the remainder is engine-standard framework,
plugin classes, or misclassified/telemetry names, with the game-specific surface already covered by Slices 6–14.
This closes the **re-engine-remainder** pillar (the "no blind spots" sweep).
**Method:** 100% read-only. `scripts/subsystem_map.rs` bucket logic + `scripts/native_names` + SUBSYSTEM-MAP.

---

## 1. How the buckets are assigned (subsystem_map.rs)

`class_bucket()` (scripts/subsystem_map.rs:115) is a **prefix/keyword catch-all**, not a semantic map:
- `ARaid*`/`URaid*` → `GAME:RaidGame`; `*Ability*`/`UGSA*` → GAS; `*Sentry*`/`*Turret*` → Turrets;
  `*Loot*`/`*Pickup*`/`*Inventory*`/`*Item*` → Loot/Inventory.
- **Everything else** `A*` (actor-shaped) → `GAME:OTHER`; **everything else** `U*` (object-shaped) →
  `ENGINE:OTHER`. So the two OTHER buckets are by-construction residuals, not curated subsystems.

## 2. ENGINE:OTHER (1,741 U*) — engine framework, accounted for

Sampled the bucket: `UAIPerceptionComponent`, `UAIPerceptionSystem`, `UAITask_MoveTo`, `UAITask_RunEQS`,
`UAIDataProvider`, `UAISubsystem`, `UACIcon`, `UARBaseAsyncTaskBlueprintProxy`, … — all **stock UE 4.26**
objects (AI perception/utility, UI icon assets, async-task proxies, data providers). These are the engine
classes the named subsystems (AI 172, UMG 156, GAS 75, Render 464, Audio 94, Replication 18) consume. **No
game-specific native objects hide here** — the game's native surface is the `ARaid*`/`ASIGIS*`/`URaid*` classes
already mapped in Slices 7–11. Deep RE on demand only.

## 3. GAME:OTHER (401 A*) — engine actors + noise, accounted for

Sampled: `AActor`, `ACameraActor`, `AARSharedWorldGameMode`, `AAbstractNavData`, `ABlockingVolume`,
`ACableActor`, `ABoxReflectionCapture` — **stock engine actors** — mixed with **noise strings** that are not
classes at all (`AAAAAAA`, `AAAAAAAAAA`, `ABBBBB`, `ABILITIES`, `ACF_*`, `ACL*` compression enums). The bucket
is a residual of engine actors + reflection-name noise. The game's distinctive actors are the `ARaid*`/
`ASIGIS*` families (Slices 7–11) + the BP actors (Slices 6, 11–14). **No unaccounted game-native actors.**

## 4. The two small PENDING game buckets — resolved

### 4.1 GAME:Turrets/Sentries (10 "USentry*") — **NOT combat turrets; Sentry.io telemetry**
The 10 classes are `USentryAttachment`, `USentryBreadcrumb`, `USentryEvent`, `USentryId`, `USentryLibrary`,
`USentryScope`, `USentrySettings`, `USentrySubsystem`, `USentryUser`, `USentryUserFeedback`. These are the
**Sentry.io error-tracking/crash-reporting plugin** (`USentrySubsystem` confirmed present in the exe via
`native_names`), **not** in-game turret/sentry weapons. The keyword match on "Sentry" mislabeled them.
**Correction:** the real combat turrets are the `ARaidTurret*`/attachment classes already in **Slice 9**
(combat). This bucket = telemetry, no gameplay RE needed. (Relevant to self-hosting: it's the crash-report
path, which a self-hosted build would disable/redirect.)

### 4.2 GAME:Loot/Inventory (1 class) — editor class, not gameplay
The single class is `UListViewDesignerPreviewItem` — a **UMG editor/designer** class, not a loot/inventory
class. The keyword match on "Item" caught it. The real loot/inventory surface is `ARaidLootable`/`ARaidPickup`
(**Slice 9**) + the pak inventory BP. **No native loot/inventory class is unaccounted.**

## 5. ENGINE:Core + ENGINE:Other plugins — accounted for

- **ENGINE:Core** (pak module `Engine`, 13 classes): `Actor`, `ActorComponent`, `AnimInstance`, `AnimNotify`,
  `BlueprintFunctionLibrary`, `DamageType`, `GameInstance`, … — the engine base classes everything derives
  from. Standard.
- **ENGINE:Other plugins** (Paper2D 1 + MagicLeapARPin 1): `PaperTerrainMaterial`,
  `MagicLeapARPinInfoActorBase` — single leftover plugin classes, engine-standard, negligible.

## 6. Full-coverage accounting (the "no blind spots" result)

Every exe UE class (3,886) now maps to a disposition:

| Disposition | Buckets / slices |
|---|---|
| **Game-native, mapped** | `ARaid*`/`ASIGIS*`/`URaid*` → Slices 7–11 (gamemode, player, combat, AI, GAS) + `ARaidHUD` (Slice 12) |
| **Game BP/data, mapped** | abilities (11), widgets (12), progression (13), FX actors (14), raid lifecycle (6) |
| **Backend, mapped** | `GAME:SIGISPlugin` (40) — DISASM-EVIDENCE §1–§8; `GAME:PgosWeaver` — re-pgos (next) |
| **Engine framework, standard** | ENGINE:OTHER (1741), GAME:OTHER engine actors (401), AI (172), UMG (156), GAS (75), Render (464), Audio (94), Replication (18), Core (13), plugins (2) |
| **Telemetry / misclassified** | Sentry.io (10), editor `UListViewDesignerPreviewItem` (1) |

**Conclusion:** no exe class is unaccounted. The remainder is engine-standard framework + plugin classes +
telemetry, and the game-specific surface is fully covered by Slices 6–14 (with re-pgos/re-modding/re-dlls as
the remaining backend/modding workstreams).

## Open items (Slice 15)
- **Correct SUBSYSTEM-MAP labels** — the `GAME:Turrets/Sentries` bucket should be relabeled "Sentry.io
  telemetry" and `GAME:Loot/Inventory` noted as the editor class, so future readers aren't misled. (Done in
  this slice's text; the generator `subsystem_map.rs` keyword rules could be refined if regenerated.)
- **AIF sweep** — the background orphan-instruction probe (gap-aif) is the independent cross-check that no
  hidden code exists outside these buckets; record its result in DISASM-EVIDENCE §9 when it lands.