# Slice 5 — Game-Logic / Replication Spec (MYTurret + replication)

**Target:** `RaidGame-Win64-Shipping.exe` + pak artifacts (read-only static RE).
**Status:** strings-backed spec complete + targeted disassembly enrichment landed (native replication
entry points — cross-referenced below). Ghidra deep analysis is complete (full exe sweep,
232,874/232,886 saved-C), so the cross-referenced anchors below ARE disassembly-verified; the
remainder stays strings-backed.
**This is the "game-logic pillar"** of the two-pillar scope (PAK_WORK_STATUS.md §6): the native replication
entry points, cross-referenced against the pak's Blueprint/script turret data.

---

## 1. The turret system — two sides of one system

The turret logic is split across the **exe (native C++)** and the **pak (Blueprint/Script)**. This is the
clearest example of the pak↔exe connection the user asked about: the pak holds the *assets and Blueprint
wiring*, the exe holds the *native replication and authoritative state*.

### 1.1 EXE side — native replication surface (`MYTurret` and friends)
Confirmed exe strings (native C++, the replicated actor `MYTurret`):
```
MYTurret                          bTurretDestroyed
OnRep_TurretDestroyed            OnTurretDestroyed
GetTurretDestroyed               ServerReloadTurret
ClientFiredTurret                OnClientFiredTurret
DrivingTurret                    GunnerTurret
IsPlayerAimingTurret             TurretControl / TurretControlUsing
GetCurrentTurretDetails          TurretDestroyed
Client_EvacRaidTurret            SpawnedTurretArray / SpawnedCameraTurretArray
TurretArray / TurretBP / TurretCameraBP / SecondaryTurretBPs
```
Turret **transform/aim replication properties** (replicated fields on the actor):
```
TurretLocalRot  TurretMinYaw  TurretMaxYaw  TurretYawSpeed
TurretMinPitch  TurretMaxPitch TurretPitchSpeed
TurretOneSocket TurretTwoSocket TurretNumber TurretOut
TurretBarrelMesh TurretHullMesh
TurretFriendlyName TurretFriendlyExtraDesc
```
**UE replication convention observed:** `OnRep_TurretDestroyed` is the property-change callback for
`bTurretDestroyed`/`TurretDestroyed`; `ServerReloadTurret` / `ClientFiredTurret` / `OnClientFiredTurret`
are the Server/Client RPCs. `ServerReloadTurret_Validate` also present (RPC validation thunk).
`EPlayerTranisitionState::TurretControl` [sic: "Tranisition"] is the player-state enum value for manning a turret.

### 1.2 PAK side — Blueprint/Script turret assets
Pak turret packages (62 turret functions across these):
- **AI actions:** `AI/Actions/AllActions/A_Turret`, `A_TurretQuick` (AI manning: `StartAction`,
  `CleanupAction`, `checkProceduralPrecondition`, `LookWiggle`, `MoveInfo`).
- **Node-system sub-actors:** `NodeSystem/SubNodeActors/SubNodeActorTurret` (`FiredTurrentEvent` [sic:
  double-r], `OnDeathEvent`, `ReceiveDestroyed`, `ReceiveTick`), `Radar_NodeTurret` (damage/timeline),
  `RocketArtillery_NodeTurret`.
- **In-game turret Blueprints:** `Ships_Extras/Turrets/InGame_Turret_*` — 75mm, Dual25mm, DualRocket,
  FlakCannon, Howitzer, NuclearLauncher, RocketArtillery, SingleTurret, TorpedoLauncher, TrippleTurret.
- **Turret actor Blueprints:** `Ships_Extras/01_LargeTurret01` … `13_75mmTurret` + their `AnimBP_*`.
- **Camera turret:** `Ships_Extras/CameraTurret/Base_CameraTurret01`.
- **HUD:** `HUD_TurretAmmoCounter_SubWidget`, `RefreshTurretAmmoCounter`, `HUD_Turret_NoAmmo`,
  `HUD_Turret_Reloading`, `RefreshTurretInfo`.

### 1.3 The connection (pak↔exe)
- `DrivingTurret` and `OnClientFiredTurret` appear on **BOTH** sides (pak Blueprint fn == exe string) —
  the direct pak↔exe link points for turrets.
- The exe's `MYTurret` native class is the **replicated authority**; the pak's `InGame_Turret_*` Blueprints
  are the **assets/views** bound to it. The exe plays/replicates; the pak renders and wires events.
- Turret **ammo/health** HUD refresh (`RefreshTurretAmmoCounter`, `PartHealthChange_Turret`,
  `Frigate_Damage_Turret`, `HasTurretBecomeDamaged`) is pak-side UI reacting to exe-side replicated state.

---

## 2. The broader replication surface (not just turrets)

The exe carries the full UE 4.26 replication surface for the raid. Key `OnRep_*` property callbacks
(exe strings) group into subsystems:

- **Ship/frigate:** `OnRep_ShipHullHealthChange`, `ShipHullHealthChangeEvent`, `TotalShipHullHealth`,
  `OnRep_EngineDestroyed`, `OnRep_HelmGunDestroyed`, `OnRep_HangerDocked`, `OnRep_HangerInUse`,
  `FrigateDocking`/`ShipDocking`/`ClientFrigateDockingToStation`, `MyDockedShip`, `DockedShips`,
  `KeyCardRejectedShipNotinDock`, `MaxShipPlayerBreachDamage`, `ShipDock{One..Eight}PlayerStart`.
- **Weapon:** `OnRep_CurrentWeapon`, `OnRep_CurrentMagSlot`, `OnRep_CurrentMuzzleSlot`,
  `OnRep_CurrentSightSlot`, `OnRep_CurrentUpperRailSlot`, `OnRep_CurrentLowerRailSlot`,
  `OnRep_CurrentStockSlot`, `OnRep_CurrentSpecialSlot`, `OnRep_BurstCounter`, `OnRep_InventoryChanged`,
  `Server_PredictUseAmmo`, `OnRep_BulletHit`, `OnRep_Exploded`.
- **Player/ability:** `OnRep_ActivateAbilities`, `OnRep_CurrentState`, `OnRep_IsCrouched`,
  `OnRep_Health`, `OnRep_InLobby`, `OnRep_Controller`, `OnRep_Instigator`, `OnRep_Bodyshot` (ClientBodyshot),
  `OnRep_HitNotify` / `OnRep_HitNotifMeleey` [sic].
- **Engine-level:** `OnRep_AttachmentReplication`, `OnRep_AttachParent`, `OnRep_AttachChildren`,
  `OnRep_AttachSocketName`, `OnRep_EnableColiision` [sic], `OnRep_GameModeClass`.

RPC prefixes present: `Server_*`, `Client_*`, `NetMulticast_*`, `OnRep_*`, plus `*_Validate` thunks
(e.g. `ServerReloadTurret_Validate`). ~980 distinct Server/Client/NetMulticast/OnRep tokens total.

---

## 3. What this means for the self-host / Rust goal

1. **Turret + replication are engine-side (UE 4.26), not backend-side.** A self-hosted *backend* does not
   reimplement these — they run in the game process (client-hosted listen server model, per assessment §6).
   The value of mapping them here is: (a) understanding what a joiner must receive to render/simulate a
   turret correctly, and (b) identifying the native join-bounce check candidates (Slice 4).
2. **The join-bounce candidates (Slice 4)** intersect this surface: a joiner's world load triggers
   replication of `MYTurret`, ship hull, weapons, etc. A native check that closes the joiner ~3 s in could
   be a GameLift `AcceptPlayerSession` verification, an EAC/EOS challenge, or a replication failure during
   this actor spawn/replicate burst.
3. **Pak↔exe validation:** the turret system proves the two artifact sets interlock (shared `DrivingTurret` /
   `OnClientFiredTurret`; pak assets bound to exe native class). This is the model for how the whole game
   is structured: **pak = assets/Blueprints/views, exe = native/replication/authority.**

### Open items (Slice-5)
- Disassembly of `MYTurret`'s replication registration + `ServerReloadTurret`/`ClientFiredTurret` RPC
  marshalling (pending Ghidra) — to confirm the RPC parameter shapes.
- Whether turret fire/reload uses Server RPC + client prediction (like `Server_PredictUseAmmo`) or
  server-authoritative multicast.

### Disassembly verification (2026-12-17) — see `disasm/DISASM-EVIDENCE.md`

- **MYTurret replication registration confirmed:** `FUN_141802e70` / `FUN_1418d5840` register the replicated
  property set — `MYTurret`, `TurretControlUsing`, `HelmControlUsing`, `bIsTargeting`, `bIsAIControlled`,
  `bIsAiming`, `bIsStunned`, `bIsVaulting`, `CurrentVaultMarker`, `CurrentWeapon`, `Health`, `IsFlyingShip`,
  `Inventory`, and mesh `DoRep_HeadMesh`/`R_HeadMesh` (+Chest/Bag) pairs. This is the exe-native authority the
  pak Blueprints drive.
- **Turret reload is server-authoritative:** `ServerReloadTurret_Validate` (`FUN_1418d9650`) gates the reload
  RPC via **vtable `+0xb28`** check → **`+0xb30`** handler (fail → `FUN_141ae7e20(L"ServerReloadTurret_Validate")`).
  Confirms reload is a validated **Server RPC**, not client-authoritative.
- **Remaining:** `ClientFiredTurret`/`OnClientFiredTurret` RPC marshalling + whether fire uses client prediction
  vs server multicast (the `_Validate` pattern above is the template to follow).