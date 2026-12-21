# Slice 25 — Phase 3: Cross-Reference Completeness (every callee accounted for)

**Status: ✅ DONE** — the `FUN_14*` game-code sweep is closed (Phase 2, slice24 §8); all 174 named non-`FUN_14*` callee pairs are classified with direct evidence (stage101/102); and the **5 `.data2` monster functions** (the §10 decomp-coverage gaps) are **characterized by manual disassembly reading** (stage77 + stage103, §4) — all 5 are engine/editor descriptor-registry table builders, no gameplay logic. Every callee in the repo is now decompiled-understood or explicitly classified.
**Goal:** for every callee referenced in every decompiled function in the repo, establish that it is either (a) decompiled and understood, or (b) explicitly classified as engine / import / CRT / protection / data — with evidence in the repo. No callee left "unaccounted."
**Evidence:** `disasm/stage101-phase3-named-gameband-callees.json`, `disasm/stage102-phase3-import-thunks.json`, `disasm/stage103-phase3-data2-monsters.json`; builds on the Phase 2 closure evidence (`stage65`–`stage100`, slice24) and the monster-function disasm/strings in `stage77`.

---

## 1. The two callee populations

Every `callees[]` entry across all evidence JSONs falls into exactly two populations:

| Population | Definition | Count | Status |
|---|---|---|---|
| **`FUN_14*` game-range** | callee name matches `^FUN_14` after `thunk_` resolution | 3,384 unique names | **Closed** — 3,381 decompiled; 3 = §10 monster functions (§4). Phase 2 convergence, slice24 §8. |
| **Named non-`FUN_14*`** | callee has a symbol name (import / CRT / class / protection) instead of a `FUN_` address label | 168 unique names / **174 name-entry pairs** | **Classified** — see §2–3. |

(The two populations are disjoint: a `thunk_FUN_*` callee resolves to a `FUN_14*` target and counts in the first population; a plain named callee counts in the second. No `thunk_X` callee exists whose target is not `FUN_*` — verified: zero `thunk_` names without a `FUN_` suffix.)

## 2. Named callees — the 33 in-image pairs (queried, direct evidence)

The 33 named callees whose `entry` is an in-image address were each queried through the full Ghidra engine (stage101 = the 8 "game-band" ones, stage102 = the 25 IAT/CRT-region ones). **All 33 decompiled. None is game code.** Classification:

### 2a. In-image IAT jump thunks — 19 (stage102)
6-byte (or small) stubs whose body is an indirect jump into a DLL import (Ghidra: *"Could not recover jumptable … Treating indirect jump as call"*). They are the exe's import-address-table mechanism, not logic:

`memcpy` `memmove` `memset` `memcmp` `strcmp` `wcsstr` `wcsrchr` `wcschr` `acos` `acosf` `cos` `atanf` `pow` `powf` `logf` `K32GetProcessMemoryInfo` `SHGetKnownFolderPath` `_Xlength_error` `__raise_securityfailure`

### 2b. Statically-linked VS CRT/STL library functions — 6 (stage102)
FLIRT "Library Function — Single Match" or inlined-CRT bodies from the statically-linked Visual Studio runtime; identified by Ghidra's library matcher, not game-authored:

| Symbol | Size | Library match / role |
|---|---|---|
| `atexit` | 23 B | VS2019 CRT — wrapper over `_onexit` |
| `_Init_thread_footer` | 105 B | VS2019 CRT — thread-init footer (SRWLock + TLS counter + `WakeAllConditionVariable`) |
| `__chkstk` | 78 B | VS2005–2012 CRT — stack probe |
| `capture_current_context` | 109 B | VS CRT library function |
| `` `eh_vector_constructor_iterator' `` | 112 B | VS2017/2019 STL — vector constructor iterator |
| `__security_check_cookie` | 30 B | inlined CRT — stack-cookie check → `__raise_securityfailure` on mismatch |

### 2c. Named game-band functions — 8 (stage101)
The 8 named callees sitting at game-band / 0x143-region addresses that the `FUN_14*`-only Phase 2 closure check could not see. Each queried by entry address; all decompiled:

| Symbol | Addr | Size | Classification |
|---|---|---|---|
| `CoCreateGuid` | 0x141a653f0 | 7 B | **IAT jump thunk** → COM `CoCreateGuid` import |
| `malloc` | 0x141954e90 | 7 B | **IAT jump thunk** → CRT `malloc` import |
| `OutputDebugStringW` | 0x141a6e770 | 7 B | **IAT jump thunk** → Win32 import |
| `createDefaultClient` | 0x14391477f | 6 B | **IAT jump thunk** → `Nakama::createDefaultClient` (nakama-cpp client lib; cross-link slice5 REST/JSON backend + slice18 DLL pass) |
| `_tzset` | 0x143cfec40 | 7 B | **IAT jump thunk** → CRT `_tzset` import |
| `_guard_check_icall` | 0x1407e0290 | 3 B | **Protection stub** — empty CFG guard (`return;`); Control Flow Guard icall validation |
| `CXMLParserRoot::CXMLParserRoot` | 0x143d171c0 | 51 B | **VS CRT/STL library function** (FLIRT single match, VS2010/2012/2015) — XML-parser-root constructor (sets vtable `PTR_FUN_144fb4ba8`, inits sub-object) |
| `` `vector_destructor_iterator' `` | 0x1407e0230 | 83 B | **VS CRT/STL library function** (FLIRT single match, VS2017/2019) — destroys vector elements via a deleter functor |

**Net: 0 of the 33 in-image named callees are game code.** 24 are import thunks (19 IAT + 5 of the game-band), 1 is a protection stub, 8 are statically-linked CRT/STL library functions (6 + 2). All decompiled and captured.

## 3. Named callees — the 141 EXTERNAL DLL-import pairs (135 unique names)

The remaining 141 name-entry pairs have `EXTERNAL:*` entries — Ghidra external-symbol references to functions **not present in this exe's image** (they live in DLLs the exe imports). They cannot be decompiled from this exe and are accounted for by classification. Categories (full 135-name list in §5 appendix):

- **CRT** — math (`acos`/`pow`/`modf`/`truncf`/`_finite`/`_fpclass`/`_isnan`/`rand`), memory/string (`malloc`/`free`/`Malloc`/`Free`/`strchr`/`strcmp`/`strncmp`/`strncpy`/`strrchr`/`strstr`/`wcsncmp`/`wcsncpy`/`_strtoi64`/`_wcstoi64`/`_wcstoui64`/`wcstod`/`wcstoul`/`_wtof`/`_wtoi`), locale/geo (`GetACP`/`GetGeoInfoW`/`GetLocaleInfoEx`/`GetUserGeoID`/`GetUserDefaultLocaleName`/`GetUserPreferredUILanguages`/`__timezone`/`__tzname`/`GetDynamicTimeZoneInformation`), CRT internals (`__stdio_common_vsprintf`/`__stdio_common_vswprintf`/`_invalid_parameter_noinfo_noreturn`/`_Throw_C_error`/`_Cnd_*`/`_Mtx_*`/`abort`).
- **Win32** — synchronization (`AcquireSRWLock*`/`ReleaseSRWLock*`/`*CriticalSection`/`InitializeSRWLock`/`SleepConditionVariableSRW`/`SetCriticalSectionSpinCount`), process/thread/module (`GetCurrentProcess`/`GetCurrentProcessId`/`GetCurrentThreadId`/`GetModuleHandle*`/`GetProcAddress`/`GetModuleFileNameW`/`GetCommandLineW`/`GetSystemInfo`/`GetSystemTime*`/`GlobalMemoryStatusEx`/`K32GetProcessMemoryInfo`→in-image thunk/`QueryPerformanceCounter`/`SwitchToThread`/`Sleep`/`GetLogicalProcessorInformationEx`/`IsProcessorFeaturePresent`/`VerifyVersionInfoW`/`VerSetConditionMask`), COM/UI (`CoTaskMemFree`/`GetForegroundWindow`/`GetWindowThreadProcessId`/`MapVirtualKeyW`/`DispatchMessageW`/`PeekMessageW`/`TranslateMessage`/`GetUserNameW`), TLS (`TlsAlloc`/`TlsFree`/`TlsGetValue`/`TlsSetValue`), `GetLastError`, `GetCurrentDirectoryW`.
- **AWS SDK C++** (`AWSCredentials`/`ClientConfiguration`/`DynamoDBClient`/`aws_mem_acquire`/`aws_mem_release`/`DateTime`/`FromString`/`Millis` — cross-link slice18/19).
- **EOS SDK / matchmaking** (`EOS_Connect_GetLoggedInUserByIndex`/`EOS_ProductUserId_ToString`/`AsyncCallerContext`/`StartMatchmakingRequest`/`StartMatchBackfillRequest` + destructors; session setters `SetConfigurationName`/`SetGameSessionArn`/`SetPlayerId`/`SetTicketId`/`SetTeam`/`SetS`).
- **Steam** (`SteamAPI_Init`/`SteamInternal_ContextInit`).
- **Game-DLL member functions** (imported from another game module, not in this exe): `AddLatencyInMs`/`AddPlayerAttributes`/`AddPlayers`/`AddSDM`/`AddSL`/`computePenetration`/`findOverlapHeightField`/`findOverlapTriangleMesh`/`getTriangle`/`getWorldBounds`/`pointDistance`/`Player`/`~Player`/`AttributeValue`/`~AttributeValue`.
- **Protection** (`_invoke_watson` — CRT/watson error reporting; `_guard_check_icall` CFG is in-image, §2c).

No unnamed system-range callees were observed in any wave or stage (slice24 §3).

## 4. The 5 `.data2` monster functions — manual disassembly reading (RECOVERY COMPLETE)

`DISASM-EVIDENCE.md` §10 lists **5** "monster functions" (136–394 KB, all in `.data2`) that the auto-decompiler cannot emit C for ("complexity wall, not an analysis defect"), with recovery path = targeted manual disassembly reading. **That reading is now done** (stage77 disasm/strings for the 3 callees; stage103 for the 2 non-callees). Result: **all 5 are compiler-unrolled engine/editor descriptor-registry table builders — not gameplay logic.** Their meaningful content is the captured string tables; the decompiler wall is *data volume*, not algorithmic complexity.

### 4a. Shared structural signature (the 3 closure-check callees)

`FUN_141ae8d20`, `FUN_141b48f70`, `FUN_141b90620` open with an identical compiler-generated prologue and share one structure:

```
MOV [RSP+8],RCX
MOV EAX,<frame size>      ; 0x11608 / 0xd9d8 / 0x80b8
CALL __chkstk             ; stack probe (0x143f60970)
SUB RSP,RAX               ; 71,176 / 55,768 / 32,952-byte stack frame
```

Evidence they are **data-table builders, not logic**:

| Metric (first 20k disasm lines) | ae8d20 | b48f70 | b90620 |
|---|---|---|---|
| MOV instructions | 12,898 (64%) | 13,971 (70%) | 13,774 (69%) |
| CALL instructions | 1,403 (7%) | 1,551 (8%) | 1,587 (8%) |
| string-region LEAs (0x1446/0x1447) | 187 | 206 | 208 |
| alloc-hub `FUN_1407f1030` calls | 187 | 206 | 211 |

The **1:1 string-LEA ↔ alloc-hub-call correlation** is decisive: the function allocates exactly one descriptor entry per engine name string. The repeated body pattern is *index compute (`IMUL`) → bounds check (`CMP`/`JLE`) → alloc-helper `CALL` → array write* — table/array construction. A middle-chunk sample (idx 10000 of b90620) shows the same pattern, so it holds through the body.

### 4b. Per-function identification (from captured strings)

| Function | Size | Stack frame | Strings | Content (engine/editor subsystem) |
|---|---|---|---|---|
| `FUN_141ae8d20` | 393,799 B | 0x11608 (71 KB) | 587 | **Engine-wide property/class/node descriptor registry** — `PhysicsVolume`, `NavigationSystem.NavArea_Default`, `SpotLightStatic`, `KismetMathLibrary.FRand`, `GameState.GameModeClass`, `EPET_Blueprint`; the only one containing the `GameplayDebugging`/`AIDebug`/`AnimCompress` tokens |
| `FUN_141b48f70` | 292,524 B | 0xd9d8 (56 KB) | 457 | **AI + animation-blueprint property/node registry** — `Character.IsJumping`, `SkeletalMeshComponent.SetAnimBlueprint`, `AIModule.AITypes`, `BlackboardKeyType_NativeEnum`, `Actor.SetActorRelativeRotation` |
| `FUN_141b90620` | 173,897 B | 0x80b8 (33 KB) | 269 | **Anim-blueprint graph-node + UMG property registry** — `EdGraphNode_Comment`, `K2Node_Comment`, `AnimBlueprintFactory`, `UserWidget.OnKeyDown/OnKeyUp/OnKeyboardFocus*`, `MeshComponent.Materials`, `Pawn.AutoPossess`, `ECollisionChannel`/`ECC_*` |
| `FUN_141c65ac0` | 140,903 B | (chkstk) | 581 | **Input / console-command registry** — `AnyKey`, `EscapeShort`, `Num 9` (key-bind / console-command names) |
| `FUN_141cedc70` | 136,206 B | (chkstk) | 445 | **UMG UI style / asset-icon registry** — `DefaultTextUnderline`, `ErrorReporting.WarningBackgroundColor`, `Icons/Edit/icon_Edit_Paste_16x` |

The 2 non-callees (c65ac0, cedc70) share the class (huge chkstk stack frame, data-dominant mix ~60%/~59% MOV, hundreds of engine/editor name strings) but use a somewhat different internal build mechanism (different prologue; `f1030` alloc-hub counts 57/0 vs the 1:1 correlation above) — they are still descriptor/registry builders whose content is the captured string table.

### 4c. Honest caveats + why this closes the gap

- **Disasm capture is capped at 20,000 lines** (`disasm_truncated=true`). For the largest (ae8d20, ~79k instructions) the captured prefix is ~25%; but the prologue signature, instruction mix, 1:1 string↔alloc correlation, and middle-chunk samples are representative of the whole. **Full disassembly remains re-queryable** from the persisted DB; the strings (the actual content) are captured in full (separate field, not truncated).
- **Correction to the prior loose attribution** (slice24 §3c said all 3 were "GameplayDebugging/AIDebug/AnimCompress" families): those tokens appear **only** in `FUN_141ae8d20`. The accurate per-function identifications are in §4b.
- **Status:** the 3 callee-monsters are the only non-decompiled items in the call-graph sweep; they are now **characterized by manual disassembly reading** (the §10 recovery path, executed). They contain **no gameplay logic** — they are engine/editor metadata descriptor registries (animation-blueprint editor, AI blackboard, UMG, input, engine properties). Auto-decompilation remains blocked by the decompiler's data-volume wall (3× attempted each: exhaustive pass, stage77, stage78), but the RE question "what are these?" is answered and their content is in the repo. **No gameplay-relevant information is lost.**

## 5. Appendix — the 135 EXTERNAL-only import names

<details>
<summary>Full list (alphabetical)</summary>

abort, AcquireSRWLockExclusive, AcquireSRWLockShared, AddLatencyInMs, AddPlayerAttributes, AddPlayers, AddSDM, AddSL, AsyncCallerContext, ~AttributeValue, AttributeValue, ~AWSCredentials, AWSCredentials, aws_mem_acquire, aws_mem_release, ~ClientConfiguration, ClientConfiguration, _Cnd_broadcast, _Cnd_init_in_situ, _Cnd_wait, computePenetration, CoTaskMemFree, DateTime, DeleteCriticalSection, DispatchMessageW, DynamoDBClient, EnterCriticalSection, EOS_Connect_GetLoggedInUserByIndex, EOS_ProductUserId_ToString, findOverlapHeightField, findOverlapTriangleMesh, _finite, _fpclass, free, Free, FromString, GetACP, GetCommandLineW, GetCurrentDirectoryW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetDynamicTimeZoneInformation, GetForegroundWindow, GetGeoInfoW, GetLastError, GetLocaleInfoEx, GetLogicalProcessorInformationEx, GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW, GetProcAddress, GetSystemInfo, GetSystemTime, GetSystemTimeAsFileTime, getTriangle, GetUserDefaultLocaleName, GetUserGeoID, GetUserNameW, GetUserPreferredUILanguages, GetWindowThreadProcessId, getWorldBounds, GlobalMemoryStatusEx, InitializeCriticalSection, InitializeSRWLock, _invalid_parameter_noinfo_noreturn, _invoke_watson, _isnan, IsProcessorFeaturePresent, iswalnum, iswalpha, iswdigit, iswspace, iswxdigit, LeaveCriticalSection, Malloc, MapVirtualKeyW, Millis, modf, _Mtx_init_in_situ, _Mtx_lock, _Mtx_unlock, PeekMessageW, ~Player, Player, pointDistance, QueryPerformanceCounter, rand, ReleaseSRWLockExclusive, ReleaseSRWLockShared, SetConfigurationName, SetCriticalSectionSpinCount, SetGameSessionArn, SetPlayerId, SetS, SetTeam, SetTicketId, Sleep, SleepConditionVariableSRW, ~StartMatchBackfillRequest, StartMatchBackfillRequest, ~StartMatchmakingRequest, StartMatchmakingRequest, __stdio_common_vsprintf, __stdio_common_vswprintf, SteamAPI_Init, SteamInternal_ContextInit, strchr, strncmp, strncpy, strrchr, strstr, _strtoi64, strtol, SwitchToThread, _Throw_C_error, __timezone, TlsAlloc, TlsFree, TlsGetValue, TlsSetValue, TranslateMessage, truncf, TryEnterCriticalSection, __tzname, VerifyVersionInfoW, VerSetConditionMask, wcsncmp, wcsncpy, wcstod, _wcstoi64, _wcstoui64, wcstoul, _wtof, _wtoi

</details>

## 6. Evidence index

| Stage | Files | Content |
|---|---|---|
| stage101 | `stage101-phase3-named-gameband-callees.json` | the 8 named game-band callees queried by entry address — 8/8 decompiled; classified: 5 IAT thunks + 1 protection stub + 2 CRT/STL library functions (§2c) |
| stage102 | `stage102-phase3-import-thunks.json` | the 25 in-image IAT/CRT-region named callees queried by entry address — 25/25 decompiled; classified: 19 IAT jump thunks + 6 CRT/STL library functions (§2a/2b) |
| stage103 | `stage103-phase3-data2-monsters.json` | the 2 non-callee `.data2` monsters (`FUN_141c65ac0`, `FUN_141cedc70`) queried by address — disasm (20k-line prefix) + full strings captured; characterized as input/console-command + UMG style/asset registries (§4b). The other 3 monsters' disasm/strings are in `stage77`. |

Each JSON: `results[]` with `query`, `name`, `address`, `size_bytes`, `decompile` (pseudo-C), `disasm`, `callees`, `callers`, `strings`, `xrefs_to_entry` — re-queryable from the persisted DB.

## 7. Phase 3 completeness statement

- **`FUN_14*` game code:** 3,384 unique callee names → 3,381 decompiled, 3 = §10 monsters. **Closed** (Phase 2, slice24 §8).
- **Named callees:** 174/174 pairs classified with direct evidence — 141 EXTERNAL DLL imports (§3, by-definition external), 33 in-image queried + decompiled (§2: 24 import thunks, 1 protection stub, 8 CRT/STL library functions). **0 game code hiding in the named-callee set.**
- **The 5 `.data2` monster functions:** **characterized by manual disassembly reading** (§4, the §10 recovery path executed). All 5 are compiler-unrolled engine/editor descriptor-registry table builders (engine properties, AI/anim-blueprint, UMG, input, icons) — **no gameplay logic**; content = the fully-captured string tables. Auto-decompilation stays blocked by the decompiler's data-volume wall (3× attempted each), but the RE question is answered and nothing gameplay-relevant is lost.
- **Conclusion:** every callee referenced in every decompiled function in the repo is now either decompiled-and-understood or explicitly classified with evidence. The 5 monster functions are characterized (not dropped, not "optional"); their disassembly + full string content is in the repo. **Phase 3 cross-reference completeness: DONE.**