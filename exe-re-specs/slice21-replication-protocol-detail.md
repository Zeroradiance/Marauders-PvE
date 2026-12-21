# Slice 21 — Replication Protocol Detail: custom movement RPC family + player-state registration (Pillar 2)

**Target:** the behaviour layer of replication — the *custom* movement-networking protocol, the movement
correction handshake, native movement anti-cheat RPCs, the RepLayout vocabulary, and player-state
registration. This is the detail layer beneath Slice 8's native class layer (`ARaidCharacter` /
`ARaidCharacterMovement` 0xe90 / `ASIGISPlayerState` 0x530) and Slice 5's replication *surface* (~980
`OnRep_*`/`Server_*`/`Client_*` BP tokens).

**Status:** COMPLETE for the static surface — full RPC family + signatures + validate/impl mapping, vtable
offset map, RepLayout vocabulary, packed-handler behaviour, registration chain, xref-proven call chain.
Remaining depth layer (§8.6): the real vtable handler *bodies* — blocked by the encoded class-descriptor
blocks; recoverable via registrar-decode reversal or runtime (consent-gated).

**Method:** 100% read-only. `scripts/native_names` (PE string→VA) + `scripts/ghidra-query`
(CraftQuery.java over the persisted DB, program `target-eae97d2fc03d`). Game exe never touched.

Raw evidence:
- `disasm/native_names-replication.json` — batch 1 (16 targets, 22 hits)
- `disasm/native_names-replication2.json` — batch 2 (11 targets, 19 hits)
- `disasm/stage35-replication-xrefs.json` — string→xref resolution (10 queries)
- `disasm/stage36-replication-funcs.json` — function decompiles + registry tables (12 queries)
- `disasm/stage37-replication-tables.json` — pointer-table dumps, 5 registries (10 queries)
- `disasm/stage38-replication-impls.json` — exec-thunk decompiles + RepLayout channel dump (10 queries)
- `disasm/stage39-replication-protocol.json` — protocol processors: vtable-dispatch stubs + singleton accessor (10 queries)
- `disasm/stage40-replication-handlers.json` — packed handlers + registration stub + chain xrefs (6 queries)
- `disasm/stage41-replication-descriptor.json` — class/super descriptor dumps (encoded blocks) + registrar arg stub (3 queries)

---

## 1. Headline finding: stock UE movement networking is REPLACED by a custom RPC family

The stock UE 4.26 character-movement RPCs are **absent from the exe** — zero literal-string hits anywhere
(ASCII + UTF-16, all sections incl. `.xcode`), while their peers (`ClientAdjustPosition`,
`OnRep_ReplicatedMovement`) are present. The exe's FName pool stores names as plain text (that's how the
present ones were found), so absence is meaningful:

| Stock UE movement RPC | Hits in exe |
|---|---|
| `ServerMoveToLocation` (+`_Validate`) | **0** |
| `ServerMoveUp` / `ServerMoveForward` / `ServerMoveRight` | **0** |
| `ServerMoveFinished` / `ClientMoveFinished` | **0** |
| `ServerAdjustPosition` | **0** |
| `ProcessServerMove` / `MoveAutonomous` / `ForceLocationUpdate` | **0** |
| `ShouldReplicateMovement` / `bRepMove` | **0** |
| `ClientAdjustPosition` | **2** (present) |
| `OnRep_ReplicatedMovement` | **1** (present) |

**What replaced them** — a game-specific `ServerMove*` family (full list from the exe string pool,
`disasm/exe_s.txt` lines 157246–157252 + neighbours):

```
ServerMove            ServerMoveOld           ServerMovePacked
ServerMoveDual        ServerMoveNoBase        ServerMoveDualNoBase
ServerMoveDualHybridRootMotion
CharacterMovementServerMove    bServerMoveIgnoreRootMotion    CharacterServerMovePackedBits
```

Reading the names: **Dual** = dual-mode locomotion (two movement frames/modes at once — station vs ship vs
zero-g), **NoBase** = no reference base (free-flight/zero-g variant), **HybridRootMotion** = montage-driven
movement mixed with input, **Packed** + **CharacterServerMovePackedBits** = bit-packed movement state
(bandwidth optimisation — consistent with an extraction shooter with many networked players), **Old** =
versioned legacy protocol kept for compatibility. This is a **bespoke movement-replication protocol**, not
stock `UCharacterMovementComponent` networking — the native counterpart to Slice 8's oversized
`ARaidCharacterMovement` (0xe90 B).

**Self-host implication (major):** a custom server must implement *this* protocol (the `ServerMove*` family +
the packed bit layout), not stock UE movement replication. The protocol vocabulary is mapped in §5–6.

---

## 2. The movement RPC registry — name → implementation, fully resolved

Table @ `0x144bf5100` (ptr-dump, stage37): `(name-string ptr, impl-func ptr)` pairs — the same descriptor
pattern as Pillar 1's 53-op GameLift registry (`0x14413ec10`). The `ARaidCharacterMovement` UFunction
registry resolves the whole custom family:

| RPC name | Name-string VA | Impl function |
|---|---|---|
| `ServerMove` | 0x144bf45b8 | **FUN_14355ce80** |
| `ServerMoveDual` | 0x144bf45c8 | **FUN_14355d1c0** |
| `ServerMoveDualHybridRootMotion` | 0x144bf45d8 | **FUN_14355d650** |
| `ServerMoveDualNoBase` | 0x144bf45f8 | **FUN_14355dae0** |
| `ServerMoveNoBase` | 0x144bf4610 | **FUN_14355dee0** |
| `ServerMoveOld` | 0x144bf4628 | **FUN_14355e180** |
| `ServerMovePacked` | 0x144bf4638 | **FUN_14355e2f0** |
| `PlayAnimMontage` | 0x144bf4568 | FUN_14355ccc0 |
| `StopAnimMontage` | 0x144bf4650 | FUN_14355e6c0 |
| `RootMotionDebugClientPrintOnScreen` | 0x144bf4578 | FUN_14355cde0 |
| `UnCrouch` | 0x144bf4670 | FUN_14355e770 |
| `OnRep_RootMotion` | 0x144bf4538 | 0x14355cb00 (thunk/data) |
| `OnWalkingOffLedge` | 0x144bf4550 | 0x14355cb20 (thunk/data) |
| `StopJumping` | 0x144bf4660 | 0x14355e750 (thunk/data) |

(Impl addresses live in `.data2` — which carries `CNT_CODE|EXECUTE|READ` flags: this exe has **two code
sections**, `.data2` ~64 MB + `.xtext` ~21 MB. The registry itself sits in `.xtext`'s string/table region.)

## 3. Movement correction handshake + native movement anti-cheat

A second registry table @ `0x144bf4f40` (stage37) resolves the server→client correction path **and a native
cheat-detection RPC trio**:

| RPC name | Impl function | Role |
|---|---|---|
| `ClientAckGoodMove` | **FUN_14355b0d0** | client acks a server position (handshake) |
| `ClientAdjustPosition` | **FUN_14355b150** | server position correction (stock-named, custom impl) |
| `ClientAdjustRootMotionPosition` | FUN_14355b3e0 | correction for montage/root-motion movement |
| `ClientAdjustRootMotionSourcePosition` | FUN_14355b710 | correction for root-motion sources |
| `ClientMoveResponsePacked` | **FUN_14355bc50** | packed client move response (counterpart of `ServerMovePacked`) |
| `ClientVeryShortAdjustPosition` | **FUN_14355bd40** | custom delta-compressed correction ("very short") |
| `ClientCheatFly` | 0x14355bbf0 | **anti-cheat: fly detection** |
| `ClientCheatGhost` | 0x14355bc10 | **anti-cheat: ghost/no-clip detection** |
| `ClientCheatWalk` | 0x14355bc30 | **anti-cheat: walk-through-geometry detection** |
| `CacheInitialMeshOffset` | FUN_14355af50 | mesh offset caching |
| `CanCrouch` / `CanJump` / `CanJumpInternal` | FUN_14355b040 / b070 / b0a0 | movement predicates |
| `Crouch` | FUN_14355c0c0 | crouch action |
| `GetAnimRootMotionTranslationScale` | FUN_14355c150 | root-motion scale |
| `GetBaseRotationOffsetRotator` | FUN_14355c180 | base-frame rotation |

**Finding:** movement cheat detection is **native and server-driven** — the server calls `ClientCheatFly` /
`ClientCheatGhost` / `ClientCheatWalk` on the client (or validates and flags). For self-host this is part of
the trust model: the custom server owns movement validation and can enforce/replace these RPCs. (The
`ClientCheat*` impl slots resolved as `data` not `function` in the dump — likely thin thunks; §8 note.)

## 4. Actor-level RepNotify registry

Table @ `0x144bafcc0` (stage37) — the `AActor`-family RepNotify/exec registry that carries movement
replication notifications:

| Name | Target |
|---|---|
| `OnRep_ReplicatedMovement` | **0x1435237b0** (handler; §8) |
| `OnRep_ReplicateMovement` | 0x142794230 |
| `OnRep_AttachmentReplication` | 0x142793eb0 |
| `OnRep_Instigator` | 0x143523790 |
| `OnRep_Owner` | 0x142c873b0 |
| `MakeNoise` | FUN_1435235f0 |
| `PrestreamTextures`, `SetActorHiddenInGame`, `SetActorScale3D`, `SetActorTickEnabled/Interval`, … | FUN_1435237d0 … |

This is the engine-side RepNotify surface the custom movement protocol plugs into: `FRepMovement` arrives →
`OnRep_ReplicatedMovement` (0x1435237b0) → the custom component applies it.

## 5. RepLayout descriptor block — the protocol vocabulary

Block @ `0x144bef700` (stage37, 64 qwords) — **not** a name+func registry but a replication-property
descriptor array (header qwords + name ptr + flag qwords per property), with an **8-channel index array** @
`0x144bef7b0–7e8` pointing at the descriptors. Property names resolved in-block:

| Property / field | Note |
|---|---|
| **`bHasBase`** | movement has a reference base (station/ship/planet frame) |
| **`bBaseRelativePosition`** | position is stored base-relative (reference-frame movement — zero-g/station/ship switching) |
| **`ServerMovementMode`** | movement mode over the wire (4 descriptor refs: 0x144bef780/9f8/cf8/f28) |
| **`TimeStamp`** | movement packet timestamp (0x144bef858 → string @0x144104d18) |
| **`ServerMontageTrackPosition`** | montage position sync (root-motion coherence) |
| **`ServerLoc`** | packed location field |
| **`ServerRotation`** | packed rotation field |
| `NewLoc` / `NewVel` / `NewBase` (string pool adjacent) | correction-packet fields |

Header qwords (`0x4500000014`, `0x2800000001`, `0x10000000000080`, `0x3200000001`, `0x38`, …) recur per
descriptor — consistent with UE property/RepLayout type-flag-offset encoding, exact semantics not yet
confirmed (honest depth note, §10). Two function pointers appear in-descriptor: `0x140a23eb0` (ServerMovementMode
descriptor) and `0x140a79bd0` (bBaseRelativePosition descriptor) — getter/setter or exec thunks (§8).

**Protocol shape (synthesis):** client sends packed movement (`ServerMovePacked` / `CharacterServerMovePackedBits`)
carrying loc/rot/timestamp/montage-position + base-frame flags (`bHasBase`, `bBaseRelativePosition`,
`ServerMovementMode`); server validates (anti-cheat RPCs §3) and replies with corrections
(`ClientAdjustPosition` / `ClientVeryShortAdjustPosition` / `ClientMoveResponsePacked`) or acks
(`ClientAckGoodMove`). "Dual"/"NoBase"/"HybridRootMotion" variants select the movement frame/mode mix.

## 6. Player-state registration chain (native, confirmed)

`FUN_1405cef70` (58 B, fully decompiled, stage36):

```c
void FUN_1405cef70(void) {
  FUN_141c39500(FUN_140a854c0, FUN_140a7a4d0, L"ASIGISPlayerState", L"/Script/SIGISPlugin", 0, 0, 0);
  return;
}
```

- `FUN_141c39500` = the shared registration hook Pillar 1 mapped (registration table @0x14401d080).
- `FUN_140a7a4d0` = `ASIGISPlayerState::StaticClass` (Slice 8).
- Package string: **`/Script/SIGISPlugin`** — player state is a native SIGISPlugin class, registered through
  the same chain as every RaidGame class. The SIGIS (backend/session) and RaidGame (gameplay) layers meet
  here at the native class level, consistent with Slice 8 §2.1.

`ARaidCharacterMovement`'s name string (`0x1445e80a2`, UTF-16) is referenced by `FUN_1418db240` — its
Slice-8 `StaticClass` stub (stage36 xref) — and its cached UClass global `DAT_145835e90` has 3 xrefs, all
from that stub (lazy-init pattern; global is 0 at rest, filled on first use).

## 7. Player-action RPC registry (cross-link → Pillar 3 combat)

Table @ `0x1445e5500` (stage37) — the player-character server-RPC registry. Located now; decompiles are
Pillar 3's job, but the map is recorded here so combat work starts from resolved addresses:

| RPC | Impl | | RPC | Impl |
|---|---|---|---|---|
| `ServerEquipWeapon` | FUN_1418d8f40 | | `ServerMoveItemInInventory` | FUN_1418d93f0 |
| `ServerFireProjectile` | **FUN_1418d9000** | | `ServerPlayVoiceSound` | FUN_1418d9540 |
| `ServerHeadX` | FUN_1418d9180 | | `ServerReloadTurret` | **FUN_1418d9650** |
| `ServerHeadY` | FUN_1418d9230 | | `ServerSaveItemInventory` | FUN_1418d96a0 |
| `ServerLean` | FUN_1418d9330 | | `ServerSellFrigate` | FUN_1418d96f0 |
| | | | `ServerSetBag` / `ServerSetChest` | FUN_1418d97b0 / FUN_1418d9870 |

`ServerHeadX`/`ServerHeadY`/`ServerLean` = aim/lean state over the wire (companion to the movement protocol);
`ServerReloadTurret` confirms Slice 5's turret RPC at the native registry level.

## 8. Implementation internals

### 8.1 The exec-thunk layer (stage38 — PROVEN)

Every movement RPC entry in §2–3 is a **UE exec thunk** (`UFunction::ProcessInternal` shape): deserialize
params from the RPC buffer (`FUN_141c38c20`/`FUN_141c38bf0` readers, per-param type setup via the
`FUN_141c2xxxx` family) → **validate** → dispatch to the impl. The thunks leak their `_Validate` names as
wide-string literals, confirming the validation variants exist:

| RPC | Thunk | Params | Validate | Impl (exec body) |
|---|---|---|---|---|
| `ServerMove` | FUN_14355ce80 (826 B) | **9** (byte, 8B+4B pair, 8B, byte, byte, 4B, 8B, 8B, byte) | FUN_142f4ad40 → logs `ServerMove_Validate` | **FUN_142f4aca0** |
| `ServerMovePacked` | FUN_14355e2f0 (240 B) | **1** (128 B packed buffer) | FUN_1407e0320 → logs `ServerMovePacked_Validate` | **FUN_142f4ac90** |
| `ServerMoveDualNoBase` | FUN_14355dae0 (1011 B) | **11** | FUN_142f4a850 → logs `ServerMoveDualNoBase_Validate` | **FUN_142f4a770** |
| `ClientAdjustPosition` | FUN_14355b150 (652 B) | **8** (incl. two 4B via FUN_141c29280) | — (no literal) | **FUN_142f37b20** |
| `ClientMoveResponsePacked` | FUN_14355bc50 (240 B) | **1** (128 B packed buffer) | FUN_1407e0320 → logs `ClientMoveResponsePacked_Validate` | **FUN_142f37e80** |
| `ClientVeryShortAdjustPosition` | FUN_14355bd40 (568 B) | **7** | — (no literal) | **FUN_142f37e90** |

Param-type setup helpers (FFrame deserialization): `FUN_141c2a300` (8B field), `FUN_141c29330` (byte/bool),
`FUN_141c2a460` (4B float), `FUN_141c29f90`/`FUN_141c29d80` (8B), `FUN_141c29280` (4B), `FUN_141c295f0`
(frame start). The packed RPCs carry a **128-byte buffer** — the bit-packed movement state
(`CharacterServerMovePackedBits`), versus the unpacked 9/11-param forms.

**Handshake shape (from signatures):** client→server movement = `ServerMove*` (9–11 params unpacked, or
1×128 B packed) + `_Validate` gate; server→client = corrections (`ClientAdjustPosition` 8 params,
`ClientVeryShortAdjustPosition` 7 params, `ClientMoveResponsePacked` 1×128 B) + acks
(`ClientAckGoodMove`). The packed/unpacked duality = bandwidth mode selection.

### 8.2 The protocol processors — vtable dispatch (stage39 — PROVEN)

Every "impl" function is a **vtable-dispatch stub**: it reads the object at `param_1+0x288`, derefs its
vtable, and calls a slot with the repacked args. The **movement-component vtable offset map** falls out:

| RPC body (stub) | Stub size | Dispatches to |
|---|---|---|
| ServerMove — FUN_142f4aca0 | 146 B | **vtable+0xa60** |
| ServerMove_Validate — FUN_142f4ad40 | 146 B | **vtable+0xa68** |
| ClientAdjustPosition — FUN_142f37b20 | 135 B | **vtable+0xa20** |
| ClientVeryShortAdjustPosition — FUN_142f37e90 | 98 B | **vtable+0xa28** |
| ServerMoveDualNoBase — FUN_142f4a770 | 218 B | **vtable+0xa78** |
| ServerMoveDualNoBase_Validate — FUN_142f4a850 | 218 B | **vtable+0xa80** |
| ServerMovePacked — FUN_142f4ac90 | 12 B | tail-call → **FUN_142f8c7e0** |
| ClientMoveResponsePacked — FUN_142f37e80 | 12 B | tail-call → **FUN_142f82440** |

Findings:
- **Validate slot = process slot + 8** (0xa60/0xa68, 0xa78/0xa80) — the same pairing as Pillar 1's join-gate
  (+0xdd8 validate / +0xde0 process). Consistent vtable layout convention across the game's native classes.
- The real protocol handlers live **in the `ARaidCharacterMovement` vtable** at +0xa20…+0xa80 (the gap
  0xa28→0xa60 = 7 further slots — other movement virtuals). Locating the vtable itself is the next depth
  layer (stage40 xrefs in flight); the offset map is proven regardless.
- The **packed** RPCs bypass the vtable: 12-byte tail-call stubs straight to dedicated handlers
  (`FUN_142f8c7e0` / `FUN_142f82440`, §8.5) — the packed path is a separate, faster code path.
- Args are repacked before dispatch (8B/4B field splits recombined) — the wire format is normalized into
  the component's internal calling convention at the thunk boundary.

### 8.3 RepLayout channels resolved (stage38+39 ptrdumps — PROVEN)

The 8-channel index array @0x144bef7b0 resolves to descriptors: **TimeStamp** (×2 — 0x144bef600/630),
**NewLoc** (0x144bef658), **NewVel** (0x144bef688), **NewBase** (0x144bef6b8), **NewBaseBoneName**
(0x144bef6e8), **bHasBase** (0x144bef710), **bBaseRelativePosition** (0x144bef748), **ServerMovementMode**
(0x144bef780).

- **`NewBaseBoneName`** — the reference base can be a **skeleton bone**: base-relative movement anchored to
  a bone (station/ship interior movement where the frame rides animated geometry). Completes the
  reference-frame picture: `bHasBase` + `bBaseRelativePosition` + `NewBase` + `NewBaseBoneName` =
  frame-anchored movement replication.
- The three `New*` fields (Loc/Vel/Base) share accessor **FUN_141c5b740** — which decompiles (stage39) to a
  **lazy singleton initializer** (`if (DAT_1458e7c38 == 0) init; return DAT_1458e7c38` — UE TStaticSingleton
  pattern), i.e. the shared movement-protocol context object these fields resolve through, not a per-field
  hook. (Reinterpreted from the first-pass "post-serialize callback" guess.)
- Type qwords: `0x450000000a` (TimeStamp), `0x4500000012` (NewBaseBoneName), `0x4500000019` (NewLoc/NewVel),
  `0x4500000014` (bHasBase), `0x450000002c` (bBaseRelativePosition/ServerMovementMode region) — consistent
  per-field type encoding under one header scheme; exact enum semantics not field-verified (§10).

### 8.4 Thunk/data slots (honest note)

`OnRep_ReplicatedMovement` handler (0x1435237b0), `0x140a23eb0`, `0x140a79bd0`, and the `ClientCheat*`
slots resolved as **data, not function** in Ghidra — thin thunks/property hooks or code Ghidra hasn't
functionized at those exact addresses. Their behavior is inferred from the registry pattern, not decompiled;
marked as such rather than asserted.

### 8.5 The packed handlers + registration + the proven call chain (stage40 — PROVEN)

**`ARaidCharacterMovement` registration (StaticClass stub FUN_1418db240, 178 B, fully decompiled):**

```c
if (DAT_145835e90 == 0) {
  FUN_141ae4140(L"/Script/RaidGame", L"RaidCharacterMovement", &DAT_145835e90, &LAB_1418dd250, 0xe90,
                0x10, 0x10000004, 0, L"Engine", &LAB_1418dc950, FUN_1407e0420, _guard_check_icall,
                thunk_FUN_14a1eb810, &LAB_14087ff00, 0, 0);
}
return DAT_145835e90;
```

- Registrar `FUN_141ae4140` = the shared registrar (Slice 7/8/Pillar 1). Package **`/Script/RaidGame`**,
  name **`RaidCharacterMovement`**, cached UClass `&DAT_145835e90`, instance size **0xe90** (Slice 8),
  flags `0x10000004`, super side `L"Engine"` + descriptor `&LAB_1418dc950` (→ engine
  `UCharacterMovementComponent`), class descriptor **`&LAB_1418dd250`** (the vtable-bearing block — §8.6),
  CFR guard `_guard_check_icall` present (Control Flow Guard on the registration path).

**The packed RPC handlers (FUN_142f8c7e0 server / FUN_142f82440 client-response — 178 B each, mirror pair):**

Both follow the same shape (decompiled, stage40):
1. **Gate**: `vtable+0x5d8` virtual check (role/can-process gate).
2. **Flag**: component byte `+0x8a & 1` must be set (replication-enabled flag).
3. **Replay/latency guard**: packet field `+0x88` (int) must be `<= DAT_145609264` — a **global bound**
   (sequence/timestamp ceiling; stale or out-of-range packets are dropped).
4. **Ingest**: `FUN_141a50d60` copies the packed buffer (with a `+0x80` indirection fallback) into the
   component at `+0x6C8` (server move) / `+0x8C8` (client response) — the two packed-state fields.
5. **Related-object update**: pointer at `+0x5F8`/`+0x7F8` (the pawn/character), field `+0x780`/`+0x980`
   set from packet `+0x90`, then `vtable+0x10` call on it.
6. **Conditional follow-up**: if component byte `+0x6F1`/`+0x8F1 & 1 == 0` → `vtable+0xa40` / `vtable+0xa50`
   — **another validate/process-style pair sitting mid-vtable** (between the 0xa20 correction slots and the
   0xa60 ServerMove slots), i.e. the packed path has its own paired slots too.

**The full call chain is xref-proven** (stage40): registry table entry `0x144bf5148` → exec thunk
`FUN_14355ce80` (ServerMove) → impl stub `FUN_142f4aca0` (UNCONDITIONAL_CALL from the thunk) → vtable
`+0xa60` → real handler. Same for ClientAdjustPosition: `0x144bf4f98` → thunk `FUN_14355b150` → stub
`FUN_142f37b20` → vtable `+0xa20`. (Two further DATA xrefs per function sit in the 0x14eedxxxx region —
runtime-filled tables/BSS-adjacent; noted, not load-bearing.)

### 8.6 The class descriptor — encoded, not a pointer table (stage41 — honest negative)

The registrar args `&LAB_1418dd250` (class) and `&LAB_1418dc950` (super) were ptr-dumped (stage41). They are
**not readable pointer tables**: 48-byte groups separated by `0xCC` (int3) padding, qword values that are not
valid pointers but **encoded fields** — middle segments increment sequentially (`…08a6a5…`, `…08a6ad…`,
`…08a6b0…`, `…08a6b2…`, `…08a701…`), consistent with an encoded sequential pointer array (Denuvo-era
protection or a custom registration encoding). `FUN_1407e0420` (another registrar arg) is a 3-byte
`return 0` stub.

**Consequence:** the registrar `FUN_141ae4140` receives *encoded* class metadata; the UClass and its vtable
are constructed **at runtime** from it. Static vtable-address resolution through the descriptor path is
therefore blocked by the encoding — recorded as the remaining depth layer, **recoverable** via (a) reversing
the registrar's decode of these blocks, or (b) runtime observation (parked, consent-gated). The **vtable
offset map** (§8.2: +0xa20/+0xa28/+0xa60/+0xa68/+0xa78/+0xa80, +0x5d8 gate, +0xa40/+0xa50 pair) is proven
independently of the vtable address, via the dispatch stubs.

This is the same class of boundary Pillar 1 hit with runtime-resolved code: the static surface is mapped to
the encoding wall; everything past it is either decodable-from-registrar or runtime-only.

## 9. Excluded / attributed

- **`FUN_141ae8d20`** (393,799 B, decompile timeout) — its 587 strings are the **UE legacy engine name
  table** (`WorldInfo`, `GameInfo`, `InterpActor`, `FloatingPawnMovement`, `NavArea*`, `RB_*`, …): an
  engine-wide legacy-name resolution function, NOT movement logic. The `CharacterMovementComponent.MaxAcceleration`
  reference that surfaced it is part of that engine registry. It is one of the 5 monster functions attributed
  in `DISASM-EVIDENCE.md` §10. Excluded from the replication core.
- `GetLifetimeReplicatedProps` (0x144661d9c) / `SafeMoveUpdatedComponent` (0x144abb6f0) / `RepLayout`
  (0x144b6cbae, 0x144b6f35a) — odd-address UTF-16 hits inside the property-path table region
  (0x14466xxxx); Ghidra resolved no_data / no xrefs. Low-value fragments of engine property paths; noted,
  not pursued (the property vocabulary came from the RepLayout block instead, §5).

## 10. Honest depth notes

- Registry resolution (name→impl VA) is **proven** (ptr-dumps, stage37); the exec-thunk → stub → vtable-slot
  chain is **xref-proven** (stage40). Implementation *bodies* behind the vtable slots are the one layer not
  decompiled — blocked by the encoded class descriptors (§8.6), recoverable, and marked as such.
- The RepLayout header qwords' exact semantics (type/flag/offset encoding) are inferred from UE conventions +
  recurrence, not yet field-verified.
- `ClientCheat*` slots resolved as `data` (thunk-like, §8.4); their behavior is inferred from the registry
  pattern, not decompiled.
- Absence claims (§1) are literal-string absences across the whole file; a runtime-resolved (Denuvo-moved)
  implementation could exist without its name string — but UE keeps UFunction names for replication/BP, and
  every *present* RPC family was found by name, so the replacement conclusion is sound for the static surface.
- The two DATA xrefs per RPC function in the `0x14eedxxxx` region (stage40) are runtime-filled tables /
  BSS-adjacent — noted, not load-bearing.

## 11. How this fits the pillars

- **Slice 5** (replication surface, BP tokens) → **Slice 8** (native player classes) → **this slice**
  (the actual wire protocol: custom `ServerMove*` family, correction handshake, anti-cheat RPCs, RepLayout
  vocabulary, player-state registration).
- **Pillar 1** (join-gate `ServerAcceptPlayer`) is the *entry* to a session; this slice is what happens
  *after* joining — how player movement/state synchronises.
- **Pillar 3** (combat) starts from §7's resolved player-action RPC addresses.
- **Self-host:** the custom server must speak this protocol. Mapped pieces: RPC names + impls (§2–3), packet
  vocabulary (§5), correction/ack handshake (§3), RepNotify path (§4), cheat-enforcement points (§3).