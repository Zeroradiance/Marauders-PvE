# RigVM / ControlRig bytecode — findings (2026-12-18)

Exactly **3 RigVM exports** exist tree-wide (confirmed prior session), all in
the player character's ControlRig packages under
`Content/Characters/MainPlayer/`:

| package | VM export size | gameplay role |
|---|---|---|
| `RaiderChar01_CtrlRig.uasset`          | 19,807 B | main control rig (turn-delay, recoil nodes) |
| `RaiderChar01_CtrlRig_HitReacts.uasset`| 16,403 B | hit-reaction logic (bone transforms) |
| `RaiderChar01_Recoil_CtrlRig.uasset`   |  3,536 B | weapon recoil (two-bone IK, kickback) |

Class `/Script/CoreUObject/RigVM`, manifest kind `raw_blob` (the property
decoder cannot parse compiled animation-graph bytecode by design — see
`PAK_WORK_STATUS.md` §4.7c). Their gameplay CDO data
(`Default__…_CtrlRig_*_C`) decodes complete.

## What was extracted this pass (2026-12-18)

- **Raw bytecode blobs** → `rigvm_out/<name>_VM.bin` (payload tiled from the
  `.uexp` at the export's cumulative offset, `size` bytes).
- **Name/string tables** → `rigvm_out/<name>_strings.json` (offset + text for
  every printable run ≥ 4) and `rigvm_out/summary.json` (categorized).

## What the name tables reveal (the RE payoff)

These are the player's ControlRig animation graphs. The embedded strings give:

- **Graph node names (with GUIDs)** — e.g.
  `TurnDelay_Delay_Strength_ADS_16_2CBBEF2B…`,
  `TurnDelay_Roll_ADS_MinMax_103_7F568AED…`,
  `Recoil_ShootShakeADS_MaxAngle_129_BEDA2AFF…`,
  `Recoil_Kickback_114_E193D55F…`.
- **Skeleton bones / controls targeted** — `hand_r`, `hand_l`, `lowerarm_r`,
  `lowerarm_l`, `foot_r`, `upperarm_r`, `ctrl_WeaponLoc`.
- **RigUnit types** — `RigUnit_TwoBoneIKSimple_DebugSettings` (two-bone IK),
  plus `ControlRigExecuteContext`, `CRSimPoint`, `CachedRigElement`,
  `RigElementKey`.
- **Type refs** — `/Script/CoreUObject.{Quat,Rotator,Vector,Transform}`,
  `/Script/ControlRig.*`.
- **Actual bone transforms** — quaternion rotations + translation vectors for
  the hit-reaction poses (e.g. hand/lowerarm/foot rest transforms).

So the recoil/hit-reaction *behaviour* (which bones move, the IK units used,
the node parameter names) is recoverable from the name tables even without a
full instruction disassembler.

## Structure of the blobs

- Common header: `01 00 00 00` (u32 version = 1), then per-graph size/count
  fields that vary between the three files.
- The body alternates **low-printable bytecode/metadata regions** (~75% zero
  bytes) with **high-printable name-table / serialized-property regions**
  (~60–90% printable) — a compiled-graph + embedded-string layout.

## Status / follow-up

- **Done:** bytecode + name tables extracted and documented; the animation
  graphs' targeted bones, RigUnit types, and node names are recovered.
- **Open (bounded follow-up, as previously scoped):** a full instruction-level
  disassembler. This requires the UE 4.26 `ERigVMInstruction` opcode table and
  operand encoding from the RigVMEngine/RigVMCompiler modules — a separate,
  larger effort. The extracted blobs + name tables are the input for it.