# Slice 9 — Combat Native Class Layer (weapons, attachments, loot, pickups)

**Target:** native combat/loot classes — `ARaidWeapon`, `ARaidWeaponAttachmentPoint(_Muzzle)`, `ARaidLootable`,
`ARaidPickup` (exe side).
**Status:** native class-registration layer mapped via the name→VA bridge (same method as Slices 7/8). This is
the **re-combat pillar's** native-class foundation. Turret natives are already covered in Slice 5
(`MYTurret` replication + server-authoritative reload).
**Method:** 100% read-only. `scripts/native_names` + `scripts/ghidra-query`.

Raw evidence: `disasm/native_names-combat.json` (name→VA), `disasm/stage11-combat-names-xref.json` (xrefs),
`disasm/stage12-combat-stubs.json` (stub decompiles).

---

## 1. The native combat/loot class family

| Native class | `StaticClass()` stub | cached UClass global | instance size | flags | `arg13` (super ref) |
|---|---|---|---|---|---|
| `ARaidWeapon` | `FUN_141905f50` | `DAT_145838d78` | **0x960** | 0x10000005 | `&LAB_1408a4a40` (common base) |
| `ARaidWeaponAttachmentPoint` | `FUN_14a7cf210` | `DAT_1458391f0` | **0x4a0** | 0x10000005 | `thunk_FUN_14353b600` |
| `ARaidWeaponAttachmentPoint_Muzzle` | `FUN_141909d70` | `DAT_145839220` | **0x4b0** | 0x10000004 | **`thunk_FUN_14a7cf210` = `ARaidWeaponAttachmentPoint`** |
| `ARaidLootable` | `FUN_1418eb4a0` | `DAT_145836d00` | **0x2c0** | 0x10000004 | **`thunk_FUN_1419067a0` = `ARaidUseable`** |
| `ARaidPickup` | `FUN_14a4ef3b0` | `DAT_145837280` | **0x260** | 0x10000005 | `&LAB_1408a4a40` (common base) |

## 2. `arg13` = superclass — now confirmed by clean child→parent cases

Slices 7/8 inferred that the registrar's `arg13` is the per-class **superclass** reference. Slice 9 supplies
two unambiguous confirmations (child size ≥ parent size, and the child's `arg13` resolves to the parent's own
`StaticClass()` stub):

- `ARaidWeaponAttachmentPoint_Muzzle` (0x4b0) → `arg13` = `ARaidWeaponAttachmentPoint::StaticClass` (0x4a0).
- `ARaidLootable` (0x2c0) → `arg13` = `ARaidUseable::StaticClass` (0x2a0) — the **same base** as
  `ARaidDropPodControl` (Slice 7). So DropPod, Lootable are both world "useable" objects.

Together with Slice 7/8 (`RaidGameMode→SIGISGameMode`, `RaidCharacter→SIGISCharacter`, sizes all child≥parent),
the native class hierarchy is now solidly characterized: **a small set of bases** (`ARaidUseable`,
`ASIGISCharacter`, `ASIGISGameMode`, `ARaidWeaponAttachmentPoint`, a common `&LAB_1408a4a40` base for
weapons/pickups) **with the RaidGame/SIGIS classes deriving from them.**

## 3. What this tells us (whole-game picture)

### 3.1 Weapons are a large native authority
`ARaidWeapon` is **0x960 bytes** (2,400 B) — the biggest combat object so far. It is the native weapon
authority: the C++ side that owns fire/ammo/reload/state and replicates it. The pak's `InGame_Turret_*` /
weapon Blueprints are the assets/views bound to it (the same pak=views / exe=authority split Slice 5 proved
for turrets). Weapon *behavior* (fire, ballistics, damage) lives behind this class's vtable — see Open items.

### 3.2 Weapon attachments / muzzle system
`ARaidWeaponAttachmentPoint` + `_Muzzle` — a native attachment-point hierarchy (muzzle = a kind of attachment
point). This is the native model for weapon mods/attachments (sights, muzzles, rails) that the replication
surface references (`OnRep_CurrentMuzzleSlot`, `OnRep_CurrentSightSlot`, `OnRep_CurrentUpperRailSlot`, …,
Slice 5 §2). Attachment slots replicate; the native attachment-point classes back them.

### 3.3 Loot + pickups are "useable" world objects
`ARaidLootable : ARaidUseable` and `ARaidPickup`. Loot containers and world pickups are native actors derived
from `ARaidUseable` (interact/use base — the same base as DropPod). The *contents* (which items, rarities) are
the pak-side loot DataTables (Slice 6 §5, `Data/Loot/*`); the native side is the actor that holds/replicates
them. `ARaidPickup` (ammo/health/etc.) is the spawned pickup actor.

### 3.4 Turrets (Slice 5) complete the combat picture
Turret native authority (`MYTurret`) + server-authoritative reload (Slice 5) + now the weapon/attachment/loot
class structure = the combat pillar's native foundation.

## 4. Not yet covered (honest depth note)

This slice is the **class-structure layer**. It does not yet disassemble weapon *behavior* (fire/damage/
ballistics functions behind `ARaidWeapon`'s vtable) or the damage/health path (`TakeDamage`, `DamageType`).
Those are the next layer down and are recoverable via the same bridge. Projectile (`ARaidGrenadeProjectile`)
and inventory (`USIGISInventoryComponent`) class stubs were located by name but their name-string xrefs didn't
resolve to a registrar stub on the first pass (see Open items).

## Open items (Slice 9)
- **`ARaidWeapon` behavior RE** — resolve the class vtable (via `FUN_141905f50`'s cached UClass `DAT_145838d78`)
  and disassemble the fire/damage/reload overrides. Highest-value remaining combat target.
- **Damage/health path** — locate `TakeDamage`/`ARaidDamageType` natives and the health replication
  (`OnRep_Health`, Slice 5).
- **`ARaidGrenadeProjectile` / projectile natives** — the name-string xref at `0x1445bd1fc` returned no
  registrar stub; re-locate via the `Raid`-prefixed class name or the exec-thunk registry.
- **`USIGISInventoryComponent`** — name located (`0x144095ac4…`) but no registrar xref on first pass; it is a
  `UObject` component (not an `AActor`), so it registers differently — follow the SIGIS inventory RPCs instead.
- Scale the bridge to AI controllers / GAS next.