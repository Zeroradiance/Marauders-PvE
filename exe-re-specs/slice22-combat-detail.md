# Slice 22 — Combat Deep: fire path, hit-validation/lag-compensation, turret + frigate flows (Pillar 3)

**Target:** the behaviour layer of combat — the native fire-RPC architecture, the hit-validation /
lag-compensation pipeline, projectile ballistics, the health path, turret and frigate combat flows, and
the `ARaidWeapon` class-descriptor boundary. This is the detail layer beneath Slice 9's combat *class* layer
(`ARaidWeapon` 0x960 / `ARaidWeaponAttachmentPoint(_Muzzle)` / `ARaidLootable` / `ARaidPickup`), Slice 5's
turret replication *surface* (`MYTurret`), and Slice 21 §7's player-action registry cross-link.

**Status:** COMPLETE for the static surface — nine combat registries resolved name→impl, the 3-layer
`ServerFireProjectile` fire path decompiled with per-layer vtable slot pairs, the hit-validation /
lag-compensation pipeline mapped end-to-end, ballistics + hit-box + damage-type vocabulary mapped, health
path decompiled, turret + frigate flows resolved, xref-proven chain. Remaining depth layer (§11): the real
vtable handler *bodies* — blocked by the same encoded class-descriptor wall Pillar 2 hit (§8.6 there);
recoverable via registrar-decode reversal or runtime (consent-gated).

**Method:** 100% read-only. `scripts/native_names` (PE string→VA) + `scripts/ghidra-query`
(CraftQuery.java over the persisted DB, program `target-eae97d2fc03d`). Game exe never touched.

Raw evidence:
- `disasm/native_names-combat-fire.json` — name sweep 1 (31 fire/hit/reload/turret/frigate targets, 96 hits)
- `disasm/native_names-combat-damage.json` — name sweep 2 (30 trace/damage/health/class targets, 87 hits)
- `disasm/stage43-combat-xrefs.json` — string→xref resolution (22 queries)
- `disasm/stage44-combat-tables.json` — ptr-dumps, 11 combat registry tables
- `disasm/stage45-combat-fire-funcs.json` — fire-path decompiles (7 queries)
- `disasm/stage46-combat-hit-funcs.json` — hit-validation/lag-comp/ballistics decompiles (7 queries)
- `disasm/stage47-combat-state-funcs.json` — reload/fire-mode/health/turret/frigate/status decompiles (12 queries)
- `disasm/stage48-combat-health-weapon.json` — health handler + `ARaidWeapon` registrar stub (2 queries)
- `disasm/stage49-weapon-descriptor.json` — `ARaidWeapon` class/super descriptor dumps (encoded blocks)

---

## 1. Headline finding: combat is a 3-layer native fire architecture + a bespoke hit-validation pipeline

Two structural facts define this pillar:

1. **`ServerFireProjectile` exists at three native layers** — player-action, character, and weapon — each
   with its own exec thunk, its own validate/process vtable slot pair, and its own parameter count
   (§3). The client's fire input travels player→character→weapon; each layer validates before dispatch.
   This is the fire analogue of Pillar 2's movement protocol: native, bespoke, validate-gated.

2. **Hit registration is a server-authoritative validation pipeline, not a client trust model** (§5). The
   exe carries a full lag-compensation stack: server-time sync RPCs (`Server_RequestServerTime` /
   `Client_SendServerTime`), an estimated-server-hit-time accessor, a family of eight server-side trace
   RPCs (`Server_Try{Box,Line,Sphere,Capsule}Trace{,Multi}Hit`), hit-result→"FHitToConfirm" converters, a
   large `ServerCheckClientHit` comparison routine, and hit/miss notify RPCs. The client proposes, the
   server re-traces and confirms. For self-host this is the core combat trust boundary.

## 2. The combat RPC registries — nine tables, name→impl fully resolved

All nine tables are `(name-string ptr, impl-func ptr)` descriptor pairs (the Pillar 1/2 registry pattern),
ptr-dumped in stage44:

### 2.1 Player-action registry @ `0x1445e5500` (24 entries — supersedes Slice 21 §7's 12-entry view)

| RPC | Impl | | RPC | Impl |
|---|---|---|---|---|
| `ServerEquipWeapon` | FUN_1418d8f40 | | `ServerSetFrigate` | FUN_1418d9930 |
| `ServerFireProjectile` | **FUN_1418d9000** | | `ServerSetHead` | FUN_1418d99f0 |
| `ServerHeadX` | FUN_1418d9180 | | `ServerSetRunning` | FUN_1418d9ab0 |
| `ServerHeadY` | FUN_1418d9230 | | `ServerSetTargeting` | FUN_1418d9bc0 |
| `ServerLean` | FUN_1418d9330 | | `ServerStartMantle` | FUN_1418d9c80 |
| `ServerMoveItemInInventory` | FUN_1418d93f0 | | `ServerStartSprint` | FUN_1418d9db0 |
| `ServerPlayVoiceSound` | FUN_1418d9540 | | `ServerStopAim` | FUN_1418d9e00 |
| `ServerReloadTurret` | **FUN_1418d9650** | | `ServerStopSprint` | FUN_1418d9e50 |
| `ServerSaveItemInventory` | FUN_1418d96a0 | | `ServerUpDateCharacterStat` | FUN_1418d9ea0 |
| `ServerSellFrigate` | FUN_1418d96f0 | | `ServerUse` | FUN_1418d9ef0 |
| `ServerSetBag` | FUN_1418d97b0 | | `SetCamerRotation` | FUN_1418da130 |
| `ServerSetChest` | FUN_1418d9870 | | `SetCamerRotationPitch` | FUN_1418da1e0 |

(Sic: `UpDate`, `Camer`. Dump window was 48 qwords = 24 pairs; the table may continue — noted, not load-bearing.)
Combat-relevant subset: `ServerFireProjectile`, `ServerReloadTurret`, `ServerEquipWeapon`, `ServerUse`,
`ServerSetTargeting`/`ServerStopAim` (ADS state), `ServerHeadX/Y` + `SetCamerRotation(Pitch)` (aim state).

### 2.2 Weapon fire registry @ `0x14461f800` (the `ARaidWeapon` UFunction registry)

| RPC / hook | Impl | | RPC / hook | Impl |
|---|---|---|---|---|
| `OnRep_CurrentUpperRailSlot` | 0x1419085b0 (data) | | `ServerAIMultiFireProjectile` | FUN_141908b90 |
| `OnRep_MyPawn` | 0x1419085d0 (data) | | `ServerFireProjectile` | **FUN_141908cd0** |
| `OnRep_Reload` | 0x1419085f0 (data) | | `ServerHandleFiring` | **FUN_141908e10** |
| `OnRep_TTrace_HitLocation` | 0x140894b90 (data) | | `ServerMultiFireProjectile` | FUN_141908e60 |
| `OnRep_WeaponHasBroken` | FUN_141908610 | | `ServerMultiSimulateWeaponFire` | FUN_141908fa0 |
| `PysDamageDel` | FUN_141908a10 | | `ServerSimulateWeaponFire` | FUN_1419090a0 |
| | | | `ServerStartFire` / `ServerStopFire` | FUN_1419090f0 / FUN_141909200 |
| | | | `ServerStartReload` / `ServerStopReload` | FUN_141909140 / FUN_141909250 |
| | | | `ServerToggleFireMode` | FUN_1419092a0 |
| | | | `ServerTraceFireProjectile(s)` | FUN_1419092f0 / FUN_141909510 |
| | | | `ServerTraceMultiFireProjectile` | FUN_141909770 |

The 0x141908XXX region is the `ARaidWeapon` class neighbourhood (Slice 9's `ARaidWeapon::StaticClass` stub
is FUN_141905f50). `PysDamageDel` (FUN_141908a10, 380 B) is a damage-delegate broadcast handler (reads
parameters through the buffered reader, manages a local delegate pointer — no vtable dispatch). The
`OnRep_Reload` / `OnRep_WeaponHasBroken` / `OnRep_TTrace_HitLocation` hooks are the weapon's RepNotify
surface (reload state, weapon breakage, traced-hit location).

### 2.3 Character / health registry @ `0x144615000`

| RPC / hook | Impl |
|---|---|
| `GetTheRequiredrotation` (sic) | FUN_141904320 |
| `NetMultiFire` | FUN_141904360 |
| `NetOnDeathEvent` | 0x1418fede0 (data) |
| `OnRep_Health` | **FUN_1419043f0** |
| `ServerFireProjectile` | **FUN_1418de3e0** (character-layer thunk) |
| `ServerMultiFireProjectile` | FUN_141904720 |

Table trailer: `_guard_check_icall` + registrar helpers (the CF-guard + registrar trailer pattern from
Pillar 2 §8.5). `NetOnDeathEvent` = the death broadcast; `NetMultiFire` = a net-multicast fire event.

### 2.4 Hit-notify registry @ `0x144627300`

| RPC / hook | Impl |
|---|---|
| `OnRep_HitNotifMeleey` (sic) | 0x14190f960 (data) |
| `OnRep_HitNotify` | 0x14190f980 (data) |
| `ServerHitGenActor` | FUN_1419105d0 |
| `ServerNotifyHit` | **FUN_141910690** |
| `ServerNotifyMeleeHit` | FUN_141910870 |
| `ServerNotifyMiss` | **FUN_1419109f0** |
| `ServerFireProjectilFe` (sic — typo variant, own handler) | FUN_141910490 |

The embedded UTF-16 `ServerTraceFireProjectile_Validate` string sits in-table (the validation-variant
naming convention, as in Pillar 2 §8.1).

### 2.5 Projectile ballistics registry @ `0x144629400` (projectile component)

| RPC / hook | Impl |
|---|---|
| `GetInitialConditions` | FUN_14190e510 |
| `GetPredictedTrajectory` / `…ForSettings` / `…Full` | FUN_14190e670 / FUN_14190ea90 / FUN_14190ef40 |
| `HasStoppedSimulation` | 0x14190f480 (data) |
| `PositionAtTime_LinearDrag` | **FUN_14190fa30** |
| `ScaleTracerMesh` / `ScaleVisualEffect` | FUN_14190fc30 / FUN_14190fe40 |
| `ServerCheckClientHit` | **FUN_141910010** |
| `SetInitialConditions` | FUN_141910b60 |
| `SetVelocityInLocalSpace` | FUN_141910cc0 |
| `ShouldBounce` | FUN_141910d50 |

### 2.6 Lag-compensation / hit-confirm registry @ `0x1445d8f00`

| RPC / hook | Impl |
|---|---|
| `Client_SendServerTime` | FUN_1418cdb10 |
| `Debug_DisplayFrameHistory` / `Debug_DisplayServerTime` | 0x1418cde40 / 0x141621f00 (data) |
| `DoShapeSnapShot` | 0x1418cde60 (data) |
| `GetEstimatedServerHitTime` | **FUN_1418ce460** |
| `Server_RequestServerTime` | **FUN_1418cf710** |
| `Server_TryBoxTraceHit` | FUN_1418cf7a0 |
| `Server_TryBoxTraceMultiHit` | FUN_1418cf9c0 |
| `Server_TryCapsuleTraceHit` | FUN_1418cfbf0 |
| `Server_TryCapsuleTraceMultiHit` | FUN_1418cfe60 |
| `Server_TryLineTraceHit` | FUN_1418d00e0 |
| `Server_TryLineTraceMultiHit` | FUN_1418d02a0 |
| `Server_TrySphereTraceHit` | FUN_1418d0460 |
| `Server_TrySphereTraceMultiHit` | FUN_1418d0670 |
| `Conv_FHitResultsToFHitToConfirms` | **FUN_1418cdd10** |
| `Conv_FHitResultToFHitToConfirm` | FUN_1418cdbe0 |

### 2.7 Frigate combat registry @ `0x1445f0a00`

| RPC / hook | Impl | | RPC / hook | Impl |
|---|---|---|---|---|
| `GetHullHealth` | FUN_1418e26a0 | | `Server_ChangeTurnByte` | FUN_1418e3cd0 |
| `GetLifeSupportDestroyed` | FUN_1418e2780 | | `Server_ChangeUpByte` | FUN_1418e3d80 |
| `GetShipName` | 0x1418e27e0 (data) | | `ServerDockingToNode` | FUN_1418e3a60 |
| `GetSystemsHealth` | FUN_1418e2860 | | `ServerDockingToPlanet` | FUN_1418e3b20 |
| `GetTurnByte` / `GetUpByte` | FUN_1418e28e0 / FUN_1418e2940 | | `ServerFireFrigate` | **FUN_1418e3b70** |
| `GetTurretDestroyed` | FUN_1418e2910 | | `ServerOnSalvage` | FUN_1418e3bc0 |
| | | | `ServerReloadFrigate` | **FUN_1418e3c80** |
| | | | `ShipDocking` | FUN_1416007c0 |
| | | | `WizzVolumeOverlapped` | FUN_1418e3f00 |
| | | | `GetInteraction{Location,LookAtRotation,Mesh}` | FUN_1418e26d0 / e2710 / e2750 |

### 2.8 Client raid-event registry @ `0x144605c00` (combat feedback subset)

| Event | Impl | | Event | Impl |
|---|---|---|---|---|
| `Client_EvacRaidTurret` | **FUN_1418f3c40** | | `ClientBodyshot` | FUN_1418f2c80 |
| `ClientBeenBreached` | 0x1418f2c60 (data) | | `ClientBulletWizzPastHead` | FUN_1418f2d10 |
| `ClientFiredTurret` | **FUN_1418f2ec0** | | `ClientCantLandEmemyOnBoard` (sic) | 0x1418f2d90 (data) |
| `ClientEnteringPlanetSpaceVolume` | FUN_1418f2e10 | | `ClientEvactriggered` | 0x1418f2ea0 (data) |

### 2.9 Status-effect registry @ `0x1445e4f00` (combat subset)

| RPC | Impl |
|---|---|
| `ApplyBleed` | **FUN_1418d6300** |
| `ApplySlow` | **FUN_1418d63d0** |
| `Client_HealStaminaBurn` | FUN_1418d65c0 |
| `Client_WeaponHit` | 0x1418d6650 (data) |

(Also `AddRemoveShip` / `BuyFrigate` / `BuyShip` — shop/logistics side; and the embedded UTF-16
`ServerTraceFireProjectile_Validate` + `ServerRestartTrace_Validate` strings.)

A parallel table @ `0x1445ddb00` mirrors the player-action names (`ServerSetRunning`…`SetFrigate`,
`SetIsEquippingFalse`) with **data** (not function) slots at 0x1418d2XXX — the same thin-thunk/property-hook
pattern as Pillar 2 §8.4 (resolved as data; behaviour inferred, not decompiled).

## 3. The fire path — 3-layer `ServerFireProjectile`, decompiled (stage45 — PROVEN)

All three `ServerFireProjectile` thunks share one shape: deserialize params from the RPC frame → call the
**validate** vtable slot → on success call the **process** slot (validate+8); on failure log the
`_Validate` name via `FUN_141ae7e20` (the rejection logger — same convention as Pillar 2 §8.1):

| Layer | Thunk | Params | Validate slot | Process slot |
|---|---|---|---|---|
| Player-action (§2.1) | FUN_1418d9000 (374 B) | **3** (8B, 8B, bool) | **vtable+0xb58** | **vtable+0xb60** |
| Character (§2.3) | FUN_1418de3e0 (374 B) | **3** (8B, 8B, bool) | **vtable+0x638** | **vtable+0x640** |
| Weapon (§2.2) | FUN_141908cd0 (309 B) | **2** (8B, 8B) | **vtable+0x6f0** | **vtable+0x6f8** |

- **validate = process + 8** holds at every layer — the game-wide vtable convention (Pillar 1 join-gate
  +0xdd8/+0xde0; Pillar 2 movement +0xa60/+0xa68). Combat follows it exactly.
- Parameters are repacked at the thunk boundary (8B/4B field splits recombined; validate and process
  receive the same argument layout — proven by the stack-reuse pattern in all three decompiles).
- The three layers are three different vtables (player controller/character vs weapon object): the client
  fire input enters at the player-action layer (3 params — origin/direction pair + a bool flag), the
  character layer re-validates and forwards, the weapon layer (2 params) executes the fire.
- Param semantics are inferred from registry context (fire = a vector pair + bool), not field-verified
  (§14 honest note).

**Trigger-state pair** (weapon vtable): `ServerStartFire` +0x730/+0x738 and `ServerStopFire`
+0x720/+0x728 (0 params each) — held-trigger start/stop; `ServerHandleFiring` +0x660/+0x668 (0 params) —
the per-tick firing handler (automatic-weapon fire cadence); `ServerToggleFireMode` +0x650/+0x658 —
burst/auto/semi toggle (`EFireMode` enum present in the string pool).

**Fire variants** (all in the weapon registry): `ServerSimulateWeaponFire` /
`ServerMultiSimulateWeaponFire` (client-side prediction simulation), `ServerTraceFireProjectile(s)` /
`ServerTraceMultiFireProjectile` (server-side traced fire — hitscan-style resolution),
`ServerAIMultiFireProjectile` (AI firing), `ServerPodFireProjectile` (drop-pod firing), `NetMultiFire`
(character-layer multicast), `ServerFireProjectilFe` (typo variant with its own handler FUN_141910490 —
kept for compatibility, like Pillar 2's `ServerMoveOld`).

## 4. Hit-validation + lag-compensation pipeline (stage46 — PROVEN)

The bespoke hit-registration stack, end to end:

1. **Server-time sync**: `Server_RequestServerTime` (FUN_1418cf710) / `Client_SendServerTime`
   (FUN_1418cdb10) — client and server exchange clock state; `Debug_DisplayServerTime` /
   `Debug_DisplayFrameHistory` are the debug surface.
2. **Estimated server hit time**: `GetEstimatedServerHitTime` (FUN_1418ce460, 49 B) = a single
   **vtable+0x428** accessor — the lag-compensated rewind target time.
3. **Server-side traces**: the eight `Server_Try*Trace*Hit` RPCs (box/line/sphere/capsule × single/multi)
   re-run the client's claimed traces **on the server**. Representative decompile — `Server_TryBoxTraceHit`
   (FUN_1418cf7a0, 538 B): ~7 params deserialized (box geometry + trace config), dispatched to
   **vtable+0x4b8**.
4. **Hit-result conversion**: `Conv_FHitResult(s)ToFHitToConfirm(s)` (FUN_1418cdd10, 292 B) — converts an
   array of hit results into a "FHitToConfirm" array; the copy loop uses **0x8c-byte entries**
   (`memcpy(dst, src, n * 0x8c)`) — the hit-result entry size — via the shared helpers FUN_141962110
   (array append/resize) and FUN_1418ab580 (alloc).
5. **Client-hit check**: `ServerCheckClientHit` (FUN_141910010, 1152 B) — deserializes ~12–14 params
   (incl. a 24 B inline buffer, a 4 B float defaulting to 1.0, two bools, a hit array copied as qword
   pointers), then calls the core comparison routine **FUN_1418962c0** with the claimed-hit array +
   server-trace state; writes a bool result. This is the acceptance/rejection decision point.
6. **Notify**: `ServerNotifyHit` (FUN_141910690, 4 params → **vtable+0x838/+0x840**),
   `ServerNotifyMiss` (FUN_1419109f0, 3 params → **vtable+0x808/+0x810**), `ServerNotifyMeleeHit`
   (FUN_141910870) — the server tells the client its shot hit/missed; `Client_WeaponHit`, `ClientBodyshot`
   (FUN_1418f2c80), `ClientBulletWizzPastHead` (FUN_1418f2d10), `ClientSideHitLeeway` are the client-side
   feedback/leeway hooks.

**Self-host implication (major):** the custom server owns hit validation. It must (a) run the server-time
sync, (b) re-trace client-claimed shots via the trace RPC shapes, (c) apply the FHitToConfirm comparison,
and (d) resolve hit/miss to the client. The client's `ServerCheckClientHit` + trace params define the wire
contract. This is combat's trust boundary — the analogue of Pillar 2's movement anti-cheat.

## 5. Hit-box + damage-type vocabulary (string-pool — PROVEN)

- **`ERaidHitBoxArea`** enum (8 string hits, declaration block @0x144616080): `None`, `Head`, `Body`,
  `LeftArm`, `RightArm`, `LeftLeg`, `RightLeg` — 7 hit regions (head/body/4 limbs). Matches the
  `ClientBodyshot` feedback event and the limb-damage model (BleedDamage/ArmorDamageReduction fields).
- **EOS anti-cheat damage logging** (integration point): `EEOSEAntiCheatCommonPlayerTakeDamageType`
  (`None`/`PointDamage`/`RadialDamage`/`DamageOverTime`), `…Source` (`None`/`Player`/
  `NonPlayerCharacter`/`World`), `…Result` (`None`/`Downed`/`Eliminated`) — every damage event is logged
  to EOS anti-cheat with type + source + result. `EOSAntiCheatServerLogPlayerUseWeapon` /
  `EOSAntiCheatCommonLogPlayerUseWeaponData` log weapon use. Combat anti-cheat = native RPC validation
  (§4) + EOS logging surface.
- **Damage UFunction descriptor block @ `0x144c32e00`** (stage44, same header-qword encoding family as
  Pillar 2 §5): properties `EventInstigator`, `DamageCauser`, `DamageTypeClass`, `bAutoDestroy`,
  `ReturnValue` ×2 — the damage-event parameter layout (instigator + causer + damage type + auto-destroy
  = a UE damage/delegate signature). Type qwords `0x450000000a/11/12/2c` recur.
- **Damage taxonomy fields** (string pool): `DamageType`, `DamageTypeClass`, `KillerDamageType`,
  `KillerWeapon`/`KilledbyWeapon`, `KillZDamageType` (out-of-bounds), `LifeSupportDamageType` (ship),
  `BreachImpactInsideDamageType`, `BaseDamage`, `ActualDamage`, `ArmorDamageReduction`, `BleedDamage`,
  `ApplyPointDamage`/`ApplyRadialDamage`/`ApplyRadialDamageWithFalloff`/`ApplyRadiusDamage`.
- **Status effects**: `ApplyBleed` (+0xc58) / `ApplySlow` (+0xc60) — direct vtable dispatch (2 params each;
  adjacent slots, not a validate pair — client-side effect handlers); `Client_HealStaminaBurn`;
  `bHealthRegen`, `HealthBurn`/`MaxHealthBurn` fields.

## 6. Health path (stage47/48 — PROVEN)

`OnRep_Health` (FUN_1419043f0, 127 B): reads one int param → **FUN_1418b51c0** (FUN_1418b51c0, 196 B):
- resolves the health component at `object+0x10` (lazy-init via vtable+0x398 when null),
- reads **max health at component offset +0x28c** (consistent field for current + max),
- computes **normalised ratios** and calls **FUN_141902510(owner, current/max, incoming/max)** — the
  health-UI/effect driver works in normalised health percent, not raw HP.
- `NetOnDeathEvent` (§2.3) is the death broadcast; `HealthChanged`/`HealthPercent`/`LockHealth`/
  `LockMaxHealth` are the replication/lock surface.

## 7. Projectile ballistics (stage46 — PROVEN)

The projectile component registry (§2.5) is a full ballistic solver:
- `GetInitialConditions` / `SetInitialConditions` — launch state (pos/vel);
- `GetPredictedTrajectory` / `…ForSettings` / `…Full` — predicted flight path (3 variants);
- **`PositionAtTime_LinearDrag`** (FUN_14190fa30, 497 B) — iterative position solver with **linear drag**;
  reads physics-config globals **DAT_145883af8/b00/b08/b10** (drag/gravity constants) — projectiles have
  drag, not straight hitscan;
- `ShouldBounce` — ricochet/bounce projectiles (grenade-like);
- `SetVelocityInLocalSpace`, `ScaleTracerMesh`, `ScaleVisualEffect` — velocity + visual scaling;
- `ServerCheckClientHit` (§4.5) ties ballistics into hit validation.
- BP-side corroboration: `Blueprint_PredictProjectilePath_*` + `BlueprintSuggestProjectileVelocity`
  (UE projectile-prediction BP nodes present in the string pool) — the native solver backs BP prediction.

## 8. Turret flow (Pillar 3 tracker focus; cross-links Slice 5)

Slice 5 mapped the `MYTurret` replication surface (TurretLocalRot/Yaw/Pitch/Speeds, OnRep_TurretDestroyed,
server-authoritative reload). This slice resolves the native flow:

- **`ServerReloadTurret`** — player-action layer (§2.1, FUN_1418d9650) → **vtable+0xb28/+0xb30**
  (`ServerReloadTurret_Validate` rejection logger). Confirms Slice 5's server-authoritative turret reload
  at the registry + vtable level.
- **`ClientFiredTurret`** (§2.8, FUN_1418f2ec0) → **vtable+0x1218** (1 param) — turret-fired event to
  clients; `OnClientFiredTurret` is the BP hook.
- **`Client_EvacRaidTurret`** (§2.8, FUN_1418f3c40) → **vtable+0x11b8** — turret evacuation.
- **`ClientNoAmmoForTuret`** (sic) — out-of-ammo turret event; `OnRep_TurretDestroyed` /
  `TurretDestroyed` / `GetTurretDestroyed` (§2.7 frigate registry) — turret destruction state.
- **`DrivingTurret` / `GunnerTurret` / `IsPlayerAimingTurret` / `TurretControlUsing`** (Slice 5) — the
  mount/gun state.
- **Pak side**: `DT_Turret_Info` (10 turrets — TurretSingular "100mm Single Turret, 5 shots / 3.5 s
  reload", TurretRocketArtillery, TurretTorpedoLauncher, …), `75mm_Turret_*` meshes/skeletons,
  `SecondaryTurretBPs`, `SpawnedTurretArray` / `SpawnedCameraTurretArray` / `bACameraTurret`.
- Turret aim limits replicate: `TurretMinYaw/MaxYaw/MinPitch/MaxPitch/YawSpeed/PitchSpeed` (Slice 5).

## 9. Frigate combat (stage47 — PROVEN)

Ship-scale combat resolved to vtable slots:
- **`ServerFireFrigate`** (FUN_1418e3b70) → **vtable+0xd98/+0xda0**; **`ServerReloadFrigate`**
  (FUN_1418e3c80) → **vtable+0xd88/+0xd90** — ship-weapon fire/reload, validate-gated like everything else.
- **Hull/system health**: `GetHullHealth`, `GetSystemsHealth`, `GetLifeSupportDestroyed`, `MainHullHealth`,
  `MaxNodeHealth` — frigate damage is multi-system (hull + subsystems + life support).
- **Ship control bytes**: `GetTurnByte`/`GetUpByte` + `Server_ChangeTurnByte`/`Server_ChangeUpByte` —
  ship manoeuvre state over the wire.
- **Docking/salvage**: `ServerDockingToNode`/`ServerDockingToPlanet`/`ShipDocking`/`ServerOnSalvage`/
  `AddRemoveShip`/`BuyShip`/`BuyFrigate` — the logistics loop.
- **Breaching**: `ServerSetFrigateBreaching` / `ClientBeenBreached` / `BreachImpactInsideDamage(Type)` —
  boarding/breach combat.
- **Near-miss**: `WizzVolumeOverlapped` (FUN_1418e3f00) + `ClientBulletWizzPastHead` — bullet-whiz feedback
  volumes.
- `ServerSellFrigate` (§2.1) closes the buy→use→sell loop.

## 10. Weapon/attachment class layer (Slice 9 cross-link)

- `ARaidWeapon` (0x960) is the native weapon authority; its UFunction registry is §2.2.
- Attachment slots: native `ARaidWeaponAttachmentPoint` + `_Muzzle` (Slice 9) ↔ BP `RaidWeaponAttachment_
  Magazine/Muzzle/Sight/Special` (pak census) ↔ RepNotify `OnRep_CurrentUpperRailSlot` /
  `OnRep_CurrentMuzzleSlot` / `OnRep_CurrentSightSlot` (Slice 5 §2) + `OnRep_CurrentUpperRailSlot` (§2.2).
  Four slot types (magazine/muzzle/sight/special) + rail slots.
- `Server_AddAttachmentToWeaponInMatch` / `Server_InMatchRemoveAttachmentFromWeapon` /
  `ServerEquipAttachment` / `Client_EquipAttachment` — in-match attachment RPCs.
- Weapon breakage: `OnRep_WeaponHasBroken` (+0x758) / `BrokenWeaponEvent` / `FailWeapon` — weapons degrade.
- Melee: `ServerNotifyMeleeHit` (§2.4), `bIsMeleeAttack`/`bIsMeleeDamage`, `MeleeWeapon`,
  `Att_MeleeWpnAttacks` (BP), `Client_WeaponHit`.

## 11. The `ARaidWeapon` class descriptor — encoded, same wall as Pillar 2 (stage48/49 — honest negative)

`ARaidWeapon::StaticClass` stub FUN_141905f50 (178 B, fully decompiled):

```c
if (DAT_145838d78 == 0) {
  FUN_141ae4140(L"/Script/RaidGame", L"RaidWeapon", &DAT_145838d78, &LAB_141907030, 0x960, 0x10,
                0x10000005, 0, L"Engine", &LAB_1419062d0, FUN_1407e0420, FUN_142e36480, &LAB_1408a4a40,
                &LAB_14087ff00, 0, 0);
}
return DAT_145838d78;
```

The class descriptor `&LAB_141907030` and super descriptor `&LAB_1419062d0` were ptr-dumped (stage49):
**not readable pointer tables** — 48-byte groups separated by `0xcccccccccccccccc` (int3 padding),
non-pointer encoded qwords (sequential-field patterns like `0x…e7912be9` / `0x…e78fbbe9`). This is the
**same encoding family** as Pillar 2 §8.6 (`RaidCharacterMovement`'s `LAB_1418dd250`/`LAB_1418dc950`).

**Consequence:** the real weapon-vtable *address* is blocked by the encoding wall — as is the movement
vtable's. But the **vtable offset map is proven independently** via the dispatch stubs (§3–4, §8–9):
weapon slots +0x650…+0x758, character combat slots +0x428…+0xc60, frigate +0xd88…+0xda0, turret events
+0x11b8/+0x1218. Everything past the offset map (the handler bodies) is recoverable via (a) reversing the
registrar's decode of these blocks, or (b) runtime observation (parked, consent-gated). Note the registrar
arg `FUN_142e36480` sits in `.data2` (the second code section) for this class — a per-class init/guard
hook variant.

## 12. Pak-side cross-links (BP surface bound to the native combat layer)

- **`WeaponStatsTable`** (65 weapons; `pak-extracted/datatables/.../SIGISPlugin/.../WeaponStats/`):
  fields `Damage`, `Recoil`, `Capacity`, `Mobility`, `FireRate`, `ADSSpeed` — the pak-side stat vocabulary
  the native `ARaidWeapon` consumes (Capacity ↔ `AmmoInMag`/`AmmoClips`, FireRate ↔ firing cadence
  (`ServerHandleFiring`), ADSSpeed ↔ `ServerStopAim`/targeting, Recoil ↔ `AverageSpreadDistance`).
- **`DT_Turret_Info`** (10 turrets with reload times), `WeaponModStats`, `DefaultWeaponAttachmentTable`,
  `DT_Weapon_ControlRigSettings`, `DT_MM_PlayerWeapon_Offsets`.
- **Grenade damage classes** (pak census): `00_UA_GrenadeFire_DamageArea_C`, `00_UA_GrenadeImpact_Damage_C`,
  `00_UA_GrenadeScrap_Damage_C`, `00_UA_GrenadeSticky_Damage_C` — grenade damage-type BP classes bound to
  the native projectile/explosion path (`bIsHomingProjectile`, `ApplyRadialDamage`).
- **Weapon AnimBPs**: `AnimBP_Wpn_BrenMk2/Mac10/Mat49/MP40/Uzi`, `ABP_Wpn_GreaseGun`, fire-mode anims
  (`A_BurstFire_C`, `A_BackPedalFire_C`, `AimFireAnim`) — `EFireMode` ↔ anim binding.
- **Loot tables**: `WeaponCommonLootTable`/`WeaponRareLootTable`/`AmmoLootTable`/`AIWeaponTable` etc.
  (Slice 6 §5 loot DataTables) — the `ARaidLootable`/`ARaidPickup` contents (Slice 9 §3.3).
- **Scale**: 14,845 BP combat-token names in `pak-extracted/names/names_out/names_census.jsonl`
  (fire/weapon/turret/damage/health/reload/hit/ammo/grenade/projectile/melee/equip/heal/revive/knock/down
  filter) — the BP views the native authorities back.

## 13. What this tells us (whole-game picture)

- **Combat is fully native and server-authoritative.** Every fire/reload/mode/aim RPC is validate-gated;
  hit registration is a server re-trace + confirm pipeline (§4); health is normalised-ratio replicated
  (§6); damage is typed/source/result-logged to EOS anti-cheat (§5). The pak provides stats/views
  (WeaponStatsTable, turret info, anim BPs, loot tables); the exe provides authority.
- **The trust model is explicit and self-hostable.** A custom server must implement: the 3-layer fire
  path, the server-time sync + trace + FHitToConfirm pipeline, the health normalisation, the damage-type
  taxonomy, and the EOS-logging surface (or replace it). The wire contract is the RPC param shapes
  (§3–4) — mapped, not guessed.
- **Combat + movement + match lifecycle = the three native pillars.** Pillar 1 (match entry), Pillar 2
  (movement sync), Pillar 3 (combat) now cover the core gameplay loop. Pillar 4 (AI) is the remaining
  depth pillar (bots use the same fire/health/movement RPCs — `ServerAIMultiFireProjectile`,
  `Brain_*` GOAP fields, Slice 10's class layer).

## 14. Honest depth notes

- Registry resolution (name→impl VA) is **proven** (ptr-dumps, stage44); the exec-thunk → vtable-slot
  chain is **decompile-proven** (stage45–48). The validate=process+8 convention is proven at 10+ sites
  across three pillars.
- The real vtable handler *bodies* (behind +0x650…+0x1218) are the one layer not decompiled — blocked by
  the encoded class descriptors (§11), recoverable, marked as such.
- Param *semantics* (e.g. which 8B field is origin vs direction) are inferred from registry context +
  UE conventions, not field-verified — the param *counts/types* are proven.
- `ClientCheat*`-style slots and the 0x1418d2XXX data-slot table (§2.9) resolved as data — behaviour
  inferred from the registry pattern, not decompiled (Pillar 2 §8.4 convention).
- `ServerFireProjectilFe` / `ClientNoAmmoForTuret` / `OnRep_HitNotifMeleey` / `ServerUpDateCharacterStat`
  / `SetCamerRotation` / `ClientCantLandEmemyOnBoard` — in-exe typos, kept verbatim (they are real FName
  pool entries; a self-host server must speak these exact names).
- Absence/presence claims are literal-string results across the whole file (native_names sweeps);
  runtime-resolved (Denuvo-moved) implementations could exist without name strings — but UE keeps
  UFunction names for replication/BP, and every present RPC family was found by name.

## 15. How this fits the pillars

- **Slice 5** (replication surface) → **Slice 9** (combat class layer) → **this slice** (the actual combat
  protocol: 3-layer fire path, hit-validation/lag-comp pipeline, ballistics, health, turret/frigate flows).
- **Pillar 1** (match entry) + **Pillar 2** (movement) + **this pillar** (combat) = the core gameplay loop
  native layer. **Pillar 4** (AI) next: `ServerAIMultiFireProjectile`, `Brain_*` GOAP fields, AI perception
  (`AILineOfSight`, `AISightEvent`, `AIWeaponLosTrace`), `AIDamageEvent` — bots reuse the player combat
  stack; the AI pillar maps the decision layer above it.
- **Self-host:** the combat server contract = RPC names + param shapes (§2–4), the FHitToConfirm
  validation pipeline (§4), health normalisation (§6), damage taxonomy (§5), turret/frigate flows (§8–9).