# Slice 31 — PGOS SDK ABI (the game↔pgos_client.dll boundary)

**Date:** 2026-12-22 · **Status:** recovered from saved-C decomp + PE tables; proxy stub next.
**Why:** slice30 Route B1 (proxy `pgos_client.dll`, answered by the Rust backend) needs the exact ABI the
exe speaks. Recovered statically this session; no runtime pokes.

## 1. The dll's export surface is 7 names

`x86_64-w64-mingw32-objdump -p pgos_client.dll` export table (ordinal base 1):

| # | name | RVA |
|---|------|-----|
| 1 | DestroyDefaultSDKInstance | 0x662280 |
| 2 | FinishPgosSyncClientApiCall | 0x673780 |
| 3 | GetSDKInstance | 0x662210 |
| 4 | SendPgosClientApiCall | 0x6736d0 |
| 5 | SetPgosEventHandlerBool | 0x673900 |
| 6 | SetPgosEventHandlerOut | 0x673a40 |
| 7 | SetPgosEventHandlerVoid | 0x6737c0 |

The exe does **not** import any of them statically and only resolves two by name
(`GetProcAddress(hModule,"GetSDKInstance")`, `"DestroyDefaultSDKInstance"` in the loader
`FUN_140e8b710`, called from the TLS singleton accessor `FUN_140e78a90` with the global
`DAT_145806870`: `[0]=HMODULE, [1]=GetSDKInstance, [2]=DestroyDefaultSDKInstance`).
Everything else the game does reaches the dll through **function pointers on the SDK instance**.

## 2. The instance ABI (what the exe actually calls)

Per-API proxy-object constructors (`FUN_140dd6910`, `FUN_140dd6a90`, `FUN_140dd6c10`,
`FUN_140dd6d90`, `FUN_140dd6f10`, `FUN_140dd7090`, … — a family, one per API) do, identically:

```c
lVar2 = FUN_140e78a90();                 // loader struct (DAT_145806870)
plVar3 = (**(code **)(lVar2 + 8))();     // GetSDKInstance() -> SDK instance
puVar4 = (**(code **)(*plVar3 + 0x20))(plVar3, ENUM);  // instance vtable slot 4: create api-call(ENUM)
(**(code **)*puVar4)(puVar4, proxyObj + 0x18);         // handle vtable slot 0: attach callback object
```

- The **ENUM** is a small int per API (observed literals: 4, 0xd, 0xe, 0x10, 0x11, 1 …).
- The proxy object is 0xa0 bytes with its own vtable (`PTR_LAB_14425f1b8` family) and two
  per-API handler pointers at +0x10/+0x18 (`PTR_FUN_14425d6f0`/`730` family — .rdata slots whose
  values are exe functions, e.g. 0x14425d6f0 → FUN_140e309f0).
- `FUN_140e309f0` is an async-API UClass exec impl (the "CreatePGOS() API" error string is its
  no-SDK path): it repeats the same vtable[4]/vtable[0] sequence — so the UClass
  `PgosClientAPIGetFriendList`-style objects in `/Script/PgosSDKBp` are thin BP wrappers over
  this ABI, one UClass per API, registered by `FUN_141ae4140("/Script/PgosSDKBp", "<Name>", …)`.

## 3. What a proxy must implement

- `GetSDKInstance()` → a static instance whose vtable slot 4 (`+0x20`) returns a handle whose
  vtable slot 0 attaches the callback; every other instance slot should exist and return NULL
  (the exe treats NULL as "absent" and skips).
- The other 5 exports can log-and-no-op in a stub; milestone 1 routes the handle calls to the
  Rust backend and delivers responses through the callback object.
- Enum→API mapping and per-API payload schemas: read each UClass exec impl's ENUM literal and the
  .rdata handler pointers' target functions (decomp covers FUN_140e… ranges; .xtext has no TEXT
  flag so disassemble with `-j .xtext`).

## 3b. Runtime observation (logging stub, 2026-12-22 ~20:04)

`native/pgosproxy.c` swapped in for `pgos_client.dll` (real kept aside as `.real`); the stub's
vtables logged, then the game self-terminated (exit 5, wine 40010006) ~15-20 s after boot:

- `GetSDKInstance` ~92x (the exe polls the singleton per widget tick).
- `createCall` enums seen: 4, 0xe, 0x11, 0x10, 1, 0xd, 0x17, 0x12, 0xa, 0x1b, 0xc, 0x14, 0x5,
  0x19, 6 — each followed by `attach` whose cb vptr is the exe .rdata vtable
  0x14425D730 / D838 / D8F8 / D9C0 / DA18 / DB00 / DC70 / DEB8 / E1B8 / E268 / E3B0 / E690 /
  E760 (the per-API proxy-object vtables; entries point at exe code, e.g. 0x14425d730 →
  FUN_140e507c0, a mutex-guarded queue insert — the likely `onResponse` push).
- instance slots 0/1 NULL were tolerated early (the game ran on for 140 more log lines).
- enum 0x19 attached a cb whose vptr read as wchar garbage (0x006D006100000002) — that enum's
  second argument is not an object; signature differs per API family.
- death right after `createCall enum=6` with no attach: the exe's own fatal path (CRT/UE throw)
  after ~15-20 s of NULL/empty answers — the stub must deliver real responses to keep the game up.

**Milestone-1 next RE steps:** dump the cbObj vtable qwords at .rdata 0x14425D730 (and siblings)
→ the onResult/onError exe functions → their decomp gives the payload convention (likely
`vt[0](cbObj, data, len, key)` pushing into the FUN_140e507c0 queue); then the parser
(FUN_140e309f0 family) gives each API's JSON schema. Real dll restored in the game folder.

## 3c. Instance vtable, live (pvenet log-only probe, 2026-12-22 ~20:10)

`*(RVA 0x13195f8)` = the SDK instance GetSDKInstance returns; its vtable slots (dll RVAs):

```
 0:65d840  1:65e800  2:65eae0  3:65eca0  4:65ee60 (exe's createCall)  5:65f470
 6:65f6e0  7:65ef40  8:65efa0  9:103f278 10:66cd80 11:66c640 12:66b290
13:58060  14:103f2f8 15:66cdb0
```

Slot 4's body is a wrapper over 0x65f950 with a hidden wider signature — the dll's internal object
model does not map 1:1 onto the exe's 2-arg walk; milestone-1 delivery needs the handle-side vtable
too (attach stores the cb; delivery later calls cb vt slots 0-3 = the FUN_140e507c0 queue push /
FUN_140e509b0 pair seen at .rdata 0x14425d730).

## 3d. Lua-side runtime probe (pgosapi.lua, same launch)

- `FindAllOf("UClass"/"Class"/"ScriptClass")` return nil in this UE4SS build — no class enumeration
  from Lua; use StaticFindObject CDO probes instead.
- CDOs that resolve: `/Script/PgosSDKBp.Default__PgosSDKBp` and
  `/Script/PgosSDKBp.Default__PgosClientAPI` — the game's own PGOS API classes exist in the runtime
  SDK; the per-API UCLASSes (PgosClientAPIGetFriendList …) were not probed yet.

## 4. Repro

```sh
objdump -p pgos_client.dll | sed -n '/Export Table/,/^$/p'
objdump -p RaidGame-Win64-Shipping.exe | grep "DLL Name"   # no pgos_client: dynamic LoadLibrary
grep -Fn 'FUN_140e78a90()' exe-re-specs/disasm/full-decomp/decomp-all-000.jsonl  # ctor family
```