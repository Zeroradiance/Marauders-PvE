# Pak ↔ Exe Cross-Reference

**Question this answers (user):** "we did all this work with the pak files, functions, names etc — is this
going to be checked with the exe? because sound files interact with the exe etc."
**Answer:** Yes — the pak artifacts and the exe interlock, and this doc proves it with numbers.

**Method:** read-only comparison of pak-extracted artifacts (`pak-extracted/functions/functions.jsonl` = 10,174 script
functions / 5,484 unique names; `pak-extracted/names/names_census.jsonl`; `pak-extracted/media/sounds_out/manifest.jsonl` = 9,842 exports)
against the exe string dumps (`disasm/exe_s.txt` ASCII, `disasm/exe_s16.txt` UTF-16).

---

## 1. The structural model (what each side holds)

| | **Pak** (assets/Blueprints) | **Exe** (native C++) |
|---|---|---|
| Holds | Blueprint scripts, UMG widgets, AnimBPs, sound assets, level data, AI actions | Native classes, replication, RPC marshalling, network/backend logic, audio engine |
| Example | `InGame_Turret_*` Blueprints, `HUD_TurretAmmoCounter`, `A_Turret` AI action | `MYTurret` native class, `OnRep_TurretDestroyed`, `ServerReloadTurret`, the 78 `AwsN_*` ops |
| Role | **Assets / views / Blueprint wiring** | **Authority / replication / native impl** |

The two are bound by **name**: a pak Blueprint function or asset name that the native code needs to call or
reference appears as a literal string in the exe (and vice-versa).

---

## 2. Evidence A — the backend ops are 100% NATIVE (not pak script)

The 78 `AwsN_*` operations (Slice 2) were checked against all 5,484 pak script function names:

```
AwsN ops in exe:            78
AwsN ops also in pak:        0   → NATIVE CONFIRMED
```

**Conclusion:** the entire custom backend surface is native C++ in the exe. None of it is Blueprint/script.
A replacement backend talks to the exe's native RPC layer, not to anything in the pak.

---

## 3. Evidence B — 327 pak script functions bridge to exe strings

327 pak Blueprint function names (excluding `ExecuteUbergraph_*` glue) appear **verbatim** as exe strings.
These are the script↔native bridge points — the pak's Blueprint VM calls into (or is called by) native code
by name. Examples by subsystem:

| Pak function | Pak package | Subsystem |
|---|---|---|
| `DrivingTurret`, `OnClientFiredTurret` | turret BPs / MainPlayerController | **turret (Slice 5)** |
| `CancelMatchmaking` | SIGIS_MenuMain | matchmaking (Slice 3) |
| `BackEndConnected` | SIGIS_LoginWidget | backend/login (Slice 1/2) |
| `Bodyshot`, `BulletWizzPastHead`, `CantFireWeaponBroken` | MainPlayerController | combat replication |
| `BurstStartFireEvent`, `BurstStopedFireEvent`, `BrokenWeaponEvent` | Weapon_Master | weapon replication |
| `Breached`, `BeenBreached` | FrigateInside_VIP / MainPlayerController | ship/breach |
| `BuyShip`, `CantBuyShipNoSpaceInHanger` | SIGIS_InventoryWidget | shop/entitlements |
| `ApplyResolutionSettings`, `ApplySettings` | WB_Options_Video | engine/settings |
| `BlueprintUpdateAnimation`, `BlueprintInitializeAnimation` | AnimBP_* / rc_FPS_AnimBP | animation |

**Conclusion:** the pak and exe are not separate worlds — they share a name space at the boundary. The pak
drives gameplay through these bridged functions; the exe provides the native authority they bind to.

---

## 4. Evidence C — sounds interact with the exe via meta names, not asset names

The user's specific concern: "sound files interact with the exe." Verified:

- **9,842 pak sound exports** (e.g. `Pistol_Shell_Dropping_On_Cement__1_`, `Ambience_HeavyMachineLoop01`).
- **0 of them appear verbatim** in the exe strings (exact, case-insensitive, or ≥10-char substring).
- **But** the exe carries sound **meta/Cue** names that resolve to pak assets at runtime, e.g.:
  - `BulletDropSound`, `BulletDropSound_Shotgun` (exe) → resolved via the asset registry to pak
    `Content/Sounds/Bullets/BulletDrops/...` SoundWave assets.
  - The exe's audio engine (`AudioComponent`, `AudioMixer`, `AudioBus`, `SoundGroup` strings) plays pak
    `SoundWave`s **by name/registry path**, grouped by `sound_group` (the pak manifest records
    `sound_group` 26/27/33/34 per asset).

**Conclusion:** sounds do interact with the exe — but through **SoundCue/SoundGroup meta names + the asset
registry**, not by embedding the raw `.uasset` names. The pak supplies the samples; the exe supplies the
audio engine and the meta names that point at them. A mod that wants to swap/replace a sound targets the
**meta name / sound_group**, or replaces the pak asset under the same registry path.

---

## 5. Evidence D — names_census confirms the pak is UE4 script/object metadata

Top `names_census.jsonl` entries are UE4 reflection names (`/Script/CoreUObject` 27,100; `Class`, `None`,
`Package` 27,100; `ObjectProperty` 22,641; `FloatProperty` 22,183; `ByteProperty` 20,976). This is the
pak's **object/property name table** — the schema the exe's UE4 runtime uses to serialize/deserialize pak
objects. It is the glue that lets the exe load pak Blueprints/assets at all.

---

## 6. What this means going forward

1. **The pak work is not orphaned.** Every pak artifact class (functions, names, sounds, levels) has a
   defined relationship to the exe: backend ops are native (no pak), gameplay functions bridge by name,
   sounds bridge by meta name + registry, and the name table is the serialization schema.
2. **For the self-host/Rust goal:** the backend pillar (Slice 2/3) is exe-native and does NOT need the pak.
   The game-logic pillar (Slice 5) is exe-native replication that *renders* through pak assets. A
   client-hosted listen-server model (assessment §6) keeps both in the game process — the pak stays as-is,
   the exe stays as-is, and only the *backend* is replaced.
3. **Validation loop:** if a future RE step finds a native function whose name matches a pak Blueprint
   function (like `DrivingTurret`), that's a confirmed bind point — useful for hooking/modding and for
   understanding what a joiner must receive.