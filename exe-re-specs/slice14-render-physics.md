# Slice 14 — Rendering / Materials / FX + Physics / Destruction

**Target:** the render/materials/FX surface (464 engine classes) and Physics/Destruction.
**Status:** both surveyed. **Rendering/Materials/FX = engine-standard UE; Physics/Destruction = engine-standard
(ApexDestruction is a 1-class stub). The game-specific surface is data (materials/meshes/FX assets) + Blueprint
FX actors, not native code.** This is the **re-render-physics pillar's** foundation.
**Method:** 100% read-only. `scripts/native_names` + pak registry/census/bulk manifests.

Raw evidence: `disasm/native_names-render.json` (0 native hits — the key negative result).

---

## 1. Rendering / Materials / FX — engine-standard, game surface is data + BP

`native_names` scans for `RaidMaterial` / `RaidFX` / `RaidNiagara` / `RaidPostProcess` / `RaidDecal` /
`RaidParticleSystem` / `RaidRenderer` / `RaidLighting` → **0 native class hits**. The SUBSYSTEM-MAP
`ENGINE:Rendering/Materials/FX` bucket (464 classes) is all stock UE 4.26: `AMaterialInstanceActor`,
`ANiagaraActor`, `AParticleEventManager`, `UAnimNotify_PlayNiagaraEffect`, `UMaterial`, etc.

The game's render/FX surface is **content**, split into:

- **Bulk data assets** — 27,063 extracted `.uasset` files carry the materials, meshes (Static/Skeletal),
  textures, and Niagara systems. These are UE data assets rendered by the engine pipeline; the engine classes
  above (`MaterialInstanceConstant`, `NiagaraSystem`, `StaticMesh`, `SkeletalMesh`, `Texture2D`) are the
  standard framework consuming them.
- **Blueprint FX actors** — game-specific effects are BP actors, e.g.:
  - **13 projectile-explosion BP actors** under `/Game/Blueprints/Weapons/` — `ProjRocket_ExplosionLarge_C`,
    `ProjNuclear_Explosion_C`, `ProjFlak_Explosion_C`, `Proj25mm_Explosion_C`, `ProjGrenadeFire_Explosion_C`,
    `ProjGrenadeSticky_Explosion_C`, `ProjFlare_Explosion_C`, `ProjPodRifle_Explosion_C`, etc. — the visual
    payoff of each weapon (ties to Slice 9 combat weapons).
  - **Camera-shake FX** — `CamShake_Explosion_C` (Matinee camera shake on detonation).
  - **Ship damage FX** — `ShipInside_DamageExplosion_C`, `ShipInside_DamageDebrisFall_C` (frigate interior
    damage effects).

**Reading:** no native render/FX code to RE for the whole-game picture. The engine renders standard UE assets;
the game's distinctive FX are BP actors + data assets. Recoverable on demand (standard UE).

## 2. Physics / Destruction — engine-standard, minimal game surface

SUBSYSTEM-MAP `ENGINE:Physics/Destruction` = **0 exe classes**; the only game-adjacent module is pak
`ApexDestruction` with **1 class** (a stub). So physics/destruction is **engine-standard UE** (Chaos/PhysX
constraints, `UPrimitiveComponent` simulation, `UAnimNotify` physics) with essentially no custom native
destruction system. The game's "destruction" is **BP-driven visual effects** (the `ShipInside_Damage*` and
projectile-explosion actors above), not a native destruction simulation.

## 3. How this fits the whole-game picture

- **Slice 9** (combat weapons) defines the weapons; **Slice 14** shows their **visual FX** are BP explosion
  actors + Niagara/data assets fired on impact — the combat feedback layer.
- **Slice 6** (raid lifecycle) levels/stations are rendered from the 27k bulk data assets via the engine
  pipeline; the distinctive in-match FX (explosions, camshake, ship damage) are the BP actors above.
- **Mod surface:** materials/meshes/FX are **data assets** (pak), and FX actors are **Blueprint** — so reskins,
  new explosion effects, material tweaks are pak/data operations. No native render code to patch. This is the
  most mod-friendly pillar (pure content).

## Open items (Slice 14)
- **Specific Niagara/material assets** — if a particular effect needs tracing, the asset is in `pak-extracted/misc/bulk_out/` +
  the registry; resolve by asset path (data RE, not native).
- **Weapon→FX binding** — how each `ARaidWeapon` (Slice 9) selects its explosion actor — cross-ref the weapon
  BP / DataTables if the combat-feedback mapping is needed.
- No native RE required for this pillar; deep RE is on-demand data/BP only.