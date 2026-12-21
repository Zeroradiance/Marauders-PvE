# Slice 8 — Player / Character Native Class Layer (movement + player-state replication foundation)

**Target:** native player-side classes — `ARaidCharacter`, `ARaidCharacterMovement`, `ASIGISPlayerState`, and
friends (exe side).
**Status:** native class-registration layer mapped via the name→VA bridge (same method as Slice 7). This is the
**re-replication pillar's** native-class foundation: the C++ classes whose state replicates (player state,
movement) — the exe counterpart to Slice 5's replication *surface* (~980 `OnRep_*`/`Server_*`/`Client_*`
tokens) and turret replication.
**Method:** 100% read-only. `scripts/native_names` (Rust PE string→VA locator) + `scripts/ghidra-query`.

Raw evidence: `disasm/native_names-player.json` (name→VA), `disasm/stage9-player-names-xref.json` (xrefs),
`disasm/stage10-player-stubs.json` (StaticClass stub decompiles).

---

## 1. The native player/character class family

Each player-side class has the same lazy `StaticClass()` registration shape as Slice 7, funneling into the
shared registrar `FUN_141ae4140`:

| Native class | `StaticClass()` stub | cached UClass global | instance size | class flags | `arg13` (related/super ref) |
|---|---|---|---|---|---|
| `ARaidCharacter` | `FUN_1418d2230` | `DAT_145835af8` | **0xbe0** | 0x10000005 | **`FUN_140a33cd0` = `ASIGISCharacter`** |
| `ARaidCharacterMovement` | `FUN_1418db240` | `DAT_145835e90` | **0xe90** | 0x10000004 | `thunk_FUN_14a1eb810` |
| `ARaidCharacterAnimInstance` | `FUN_14a30a090` | `DAT_145835dd0` | **0xbc0** | 0x10000008 | `&LAB_1413a21d0` |
| `ARaidCharacterTurrent` | `FUN_1418dbb70` | `DAT_145835ee8` | **0x3b0** | 0x10000004 | `&LAB_1408a4a40` |
| `ASIGISPlayerState` | `FUN_140a7a4d0` | `DAT_1457f6bb8` | **0x530** | 0x10000004 | `&LAB_140a82230` |
| `ASIGISCharacter` | `FUN_140a33cd0` | `DAT_1457f3b40` | **0x520** | 0x10000004 | `&LAB_140a349c0` |

(instance sizes = one object's footprint, per the registrar's `instance_size` argument; the UClass *metadata*
object is the shared 0x230/0x2b0 allocation.)

## 2. What this tells us (the whole-game picture)

### 2.1 The player character is a SIGIS character, specialized for raid
`ARaidCharacter`'s `arg13` resolves to **`ASIGISCharacter::StaticClass`** (`FUN_140a33cd0`). Combined with
Slice 7 (`ARaidGameMode → ASIGISGameMode`, `ARaidGameState → ASIGISGameState`), the pattern is consistent:
**the RaidGame gameplay classes are built on the SIGISPlugin base classes.** The gameplay (raid) layer and the
backend/session layer (SIGIS) are wired together at native class-registration time — the C++ anchor for the
Slice 2/3/5 finding that backend and gameplay are one integrated client.

*(Honest note: `arg13` is the registrar's per-class "related/superclass" reference — the value attached to the
new UClass via vtable `+0x2d0`. The RaidGame→SIGIS pairing is strongly consistent with inheritance/base-class
linking; the per-class vtables would confirm the exact relationship. Child sizes are ≥ parent sizes in every
resolved case — e.g. `ARaidCharacter` 0xbe0 ≥ `ASIGISCharacter` 0x520 — as inheritance requires.)*

### 2.2 Movement is a large CUSTOM component — the movement-replication class
`ARaidCharacterMovement` is **0xe90 bytes** (3,728 B) — far larger than a stock UE `UCharacterMovementComponent`
override would need. For a space/station extraction shooter this is where the game-specific locomotion lives
(zero-g / jetpack / station-vs-ship movement, etc.). Movement state is what UE replicates as `FRepMovement`
(position/velocity/rotation); this custom component is the game's authority over it. **This is the single most
interesting native replication target in the player stack** — and it's now located (`StaticClass` stub
`FUN_1418db240`, cached global `DAT_145835e90`).

### 2.3 Player state that replicates
`ASIGISPlayerState` (0x530) is the replicated player-state object — the natural home for the per-player
replicated stats (kills, score, ping, crew/guild, loadout) that the EndMatch/rewards screens (Slice 6) read.
The `OnRep_*` callbacks Slice 5 enumerated (`OnRep_Health`, `OnRep_CurrentState`, `OnRep_IsCrouched`,
`OnRep_CurrentWeapon`, `OnRep_InventoryChanged`, …) hang off `ARaidCharacter`/`ASIGISPlayerState`; this slice
supplies the native classes they attach to.

### 2.4 Supporting player natives
- `ARaidCharacterAnimInstance` (0xbc0) — the player animation instance (locomotion/aim anim state).
- `ARaidCharacterTurrent` [sic] (0x3b0) — the character↔turret-manning attachment (ties to Slice 5's turret
  system and `EPlayerTranisitionState::TurretControl`).

## 3. How this fits the replication pillar

- **Slice 5** mapped the replication *surface*: ~980 `Server_*`/`Client_*`/`NetMulticast_*`/`OnRep_*` tokens +
  disasm-verified `MYTurret` replication registration + server-authoritative turret reload.
- **Slice 7/8** map the native *class structure* that carries that replicated state: game-mode classes
  (7) and player/character/movement/player-state classes (8).
- **Movement replication** = `ARaidCharacterMovement` (custom, 0xe90) over UE's `FRepMovement`.
- **Player-state replication** = `ASIGISPlayerState` + `ARaidCharacter`'s `OnRep_*` set.
- The UE **engine** replication internals (FRepLayout/UActorChannel — the "18 engine classes") are stock UE
  4.26 and recoverable on demand, but carry game-agnostic behavior; the game-specific replication is what's
  mapped above.

## Open items (Slice 8)
- **`ARaidCharacterMovement` deep RE** — resolve its vtable/overrides (via `FUN_1418db240`'s cached UClass →
  vtable) to characterize the game-specific locomotion (zero-g/jetpack) and its replication hooks. Highest-value
  remaining native replication target.
- **Confirm `arg13` = superclass** — resolve a couple of the `&LAB_…`/thunk targets (`thunk_FUN_14a1eb810` for
  movement, `&LAB_140a82230` for player state) to the engine base classes, locking the inheritance chain.
- **`ASIGISPlayerState` field map** — what per-player state it replicates (cross-ref the pak PlayerState BP).
- Scale the name→VA bridge + this stub pattern to the remaining pillars (combat weapons, AI controllers, GAS).