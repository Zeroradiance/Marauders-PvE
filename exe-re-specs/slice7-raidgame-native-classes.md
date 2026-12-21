# Slice 7 — RaidGame Native Class Layer (exe C++ foundation)

**Target:** native `ARaidGameMode` / `ARaidGameState` / `ARaidGameSession` / `ARaidDropPodControl` (exe side).
**Status:** native class-registration layer mapped via the new name→VA bridge. This answers Slice 6's open item
"native ARaidGameMode lifecycle disassembly" at the **class-structure** level. Full per-class vtable/lifecycle
overrides = the next layer down (see Open items).
**Method:** 100% read-only. `scripts/native_names` (Rust PE string→VA locator) + `scripts/ghidra-query`
against the completed Ghidra DB (`target-eae97d2fc03d`). The game exe was never touched.

> **How the name→VA bridge works (the missing piece):** SUBSYSTEM-MAP lists native class *names* but no
> *addresses*, and ghidra-query resolves only by address / Ghidra symbol / pointer-table. `native_names` parses
> the PE section table, scans `RaidGame-Win64-Shipping.exe` for a name (ASCII **and** UTF-16LE), and emits the
> virtual address of each hit (`image_base 0x140000000` + section RVA). Feeding those VAs to ghidra-query
> (data mode) returns `xrefs_to`, which lands on the real code. This is reusable for **every** future native
> pillar — it is the bridge from "we have a name" to "we have an address."

Raw evidence: `disasm/native_names-raidgame.json` (name→VA), `disasm/stage4-raidgame-names.json` (class-name
xrefs), `disasm/stage5-raidgame-ctor.json` (StaticClass stubs), `disasm/stage6-classreg.json` (registrar),
`disasm/stage7-raidgame-mode-ptrs.json` + `disasm/stage8-crosslink.json` (cross-links).

---

## 1. The native classes are real C++ classes, registered through one shared registrar

Each RaidGame native class has a lazy `StaticClass()` stub of the shape
`if (cached UClass* == 0) cached = Register("/Script/RaidGame", "<Name>", …); return cached;`.
All four funnel into the **same registrar `FUN_141ae4140`** (757 B, **3,491 callers**, 6 callees) — i.e. every
native class in the shipping exe is created through this one UE class-registration path. That makes it the
single choke point for "which native classes exist and how big are they."

| Native class | `StaticClass()` stub | cached UClass global | instance size | class flags | package |
|---|---|---|---|---|---|
| `ARaidGameMode` | `FUN_14a382c80` | `DAT_1458364e8` | **0x580** | 0x1000000c | /Script/RaidGame |
| `ARaidGameState` | `FUN_1418e5720` | `DAT_145836668` | **0x2e0** | 0x10000004 | /Script/RaidGame |
| `ARaidGameSession` | `FUN_14a3e49d0` | `DAT_145836658` | **0x340** | 0x10000004 | /Script/RaidGame |
| `ARaidDropPodControl` | `FUN_1418dc5e0` | `DAT_145836058` | **0x2a0** | 0x10000004 | /Script/RaidGame |

(`ARaidGameState`'s stub is called from ~8+ sites — `FUN_14181fa40`, `FUN_1418645c0`, `FUN_141864f40`,
`FUN_1417ddab0`, `FUN_1417cc720`, `FUN_141835c40`, … — consistent with game-state being touched all over the
raid code.)

## 2. Registrar ABI (`FUN_141ae4140`)

Decompiled shape (Ghidra param names kept):
```
FUN_141ae4140(package, class_name, out UClass**, arg4, instance_size, arg6, flags,
              arg8, arg9, arg10, arg11, arg12, arg13_fn, arg14_fn, arg15, arg16)
```
- Allocates the **UClass metadata object** (`FUN_141c2e5a0(&DAT_1458e7268, 0x230|0x2b0, 8, …)`), stores it in
  `*out` (`param_3`).
- `instance_size` (`param_5`) = the size of one instance of the class (the 0x580/0x2e0/0x340/0x2a0 above),
  handed to `FUN_141adacb0` (class finalisation).
- Calls two per-class function pointers: `lVar1 = (*arg14)()` and `plVar4 = (*arg13)()`; `plVar4` is attached
  to the new UClass via a vtable call `(**(*out + 0x2d0))(out, plVar4)`. **`arg13` is the per-class related /
  superclass reference** (see §3).
- `arg11 = FUN_1407e0420` on every class — the known `return 0` stub (DISASM-EVIDENCE §1, GetLambdaObject).
- `arg12 = FUN_142e36480` on every class — a small helper (`FUN_141530020(p2, p1+0x1a0,0,0)`).
- `arg9 = &DAT_1440414a8` and `arg14 = &LAB_14087ff00` are **common** across all four (shared metadata /
  common base hook), not per-class.

## 3. Cross-links — RaidGame natives attach to SIGISPlugin / RaidUseable natives

`arg13` (the per-class related/superclass reference) resolves to **other classes' `StaticClass()` stubs**:

| RaidGame class | `arg13` target | resolves to | size |
|---|---|---|---|
| `ARaidGameMode` | `FUN_140a5b7d0` | **`ASIGISGameMode`** (`/Script/SIGISPlugin`) | 0x460 |
| `ARaidGameState` | `FUN_140a5bfe0` | **`ASIGISGameState`** (`/Script/SIGISPlugin`) | 0x2a8 |
| `ARaidDropPodControl` | `FUN_1419067a0` | **`ARaidUseable`** (`/Script/RaidGame`) | 0x2a0 |
| `ARaidGameSession` | `0x1418e5e50` | **unwired** (`no_data` — placeholder) | — |

**Reading:** the RaidGame gameplay natives are layered on the **SIGISPlugin** natives — `ARaidGameMode` is tied
to `ASIGISGameMode`, `ARaidGameState` to `ASIGISGameState` (natural base/derived pairing), and
`ARaidDropPodControl` to `ARaidUseable` (the interact/use base). `ARaidGameSession`'s link is an unwired
placeholder — the same "registered-but-not-resolved" pattern as the §7 NO_HANDLER dispatch slots.

**Why this matters for the whole-game picture:** the gameplay class (RaidGame) and the backend/session class
(SIGISPlugin) are **not separate islands** — the native side wires them together at class-registration time.
That is the C++-level anchor for the Slice 2/3/5 finding that the backend (SIGIS/Nakama/PGOS) and the raid
gameplay are one integrated client.

## 4. Unwired / placeholder pointers (consistent with §7)

- `ARaidGameMode` registrar `arg4 = &LAB_1418e15f0` → `no_data` (Ghidra calls it an unrecoverable jump table,
  "too many branches"). Not resolvable statically in the completed analysis.
- `ARaidGameSession` `arg13 = 0x1418e5e50` → `no_data`.
- These match the established stub/placeholder pattern (DISASM-EVIDENCE §1 NO_HANDLER, §7). A replacement
  backend/reimplementation should treat them as not-wired-in-this-build rather than live.

## 5. What this does **not** yet cover (honest depth note)

This slice establishes the **class-structure layer**: which native classes exist, their sizes, their shared
registrar, and their cross-class links. It does **not** yet disassemble each class's full virtual-function
table / lifecycle overrides (`InitGame`, `StartPlay`, `PostLogin`, match start/end hooks). Those live behind
each UClass's vtable, set up by `FUN_141adacb0` inside the registrar — a further layer down.

Importantly, the **game-specific raid logic is already captured at the Blueprint/DataTable layer** (Slice 6:
matchmaking → DropPod → node system → EvacRaid → rewards). The native side is the C++ foundation + engine
plumbing + the class cross-links above. So the marginal value of full vtable RE is lower than for a
logic-heavy subsystem — but it is recoverable on demand via the same bridge (see Open items).

## Open items (Slice 7)
- **Resolve the full native inheritance chain** — follow `arg13` up: `ASIGISGameMode`'s own registrar passes
  `arg13 = &LAB_140a61190`; resolve it (and the chain above it) to confirm `ARaidGameMode → ASIGISGameMode →
  <base>`. Same for GameState / DropPodControl → RaidUseable.
- **Per-class vtable / lifecycle overrides** — locate each class's vtable (set up by `FUN_141adacb0`) and
  disassemble the overrides, if the game-mode lifecycle turns out to carry game-specific native logic beyond
  the BP layer.
- **`ARaidGameMode` `arg4` jump table** (`0x1418e15f0`) — raw-bytes inspection (it may be a real jump table
  Ghidra didn't define; the AIF orphan sweep may surface it).
- Scale the name→VA bridge to the other pillars (replication, combat, AI, GAS, UI) to pre-build their
  name→address indexes.