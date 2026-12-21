# Slice 28 — Naming Walkthrough (T3, grep-only pass)

**Scope:** map the saved-C pseudo-C text (232,874 functions, `disasm/full-decomp/decomp-all-00{0..4}.jsonl`)
against every name anchor the binary carries, WITHOUT Ghidra — grep-only, machine-light, per the T3 board row.
Purpose: establish (a) where names survive in a stripped shipping binary, (b) how many functions are directly
nameable, (c) the name→address mapping method, and (d) the pak-side bridge. This is the survey that feeds
T6 (cross-reference / understanding pass) and the per-subsystem naming decomposition.

**Method:** all findings below come from `grep -oP` / `grep -c` over the five saved-C shards + the
pak-extracted name/function censuses. No Ghidra, no DB. Reproducible with the exact commands given inline.

---

## 1. Where names survive in a stripped binary

The shipping exe is stripped — Ghidra's `FUN_<addr>` / `DAT_<addr>` names are address-derived, not original.
But three name-bearing surfaces survive inside the decompiled C text:

1. **UE4 assertion / ensure strings.** `check()` / `ensureMsgf()` / `verify()` compile into calls that embed
   the source file path, the `Class::method` spelling, and a message. Example (shard 1, record `FUN_1410ca580`):
   `FUN_1419f2ac0("U:\\Unreal\\RaidEngine\\Engine\\Source\\Runtime\\Engine\\Classes\\Curves/RealCurve.h",0x47,
   L"Pure virtual not implemented (%s)",L"FRealCurve::AddKey")`.
2. **Embedded class / widget / API names.** UClass descriptor + reflection + log strings carry `Raid*`,
   `Pgos*`, and engine class names verbatim (see §3–§5).
3. **Engine module source paths.** `U:\Unreal\RaidEngine\Engine\Source\Runtime\*` paths appear in assertion
   strings, exposing the engine module tree (§6).

## 2. The directly-nameable subset

`grep -cP '[A-Z][A-Za-z0-9_]+::[A-Za-z0-9_]+'` per shard — records whose C text contains a `Class::method` name:

| Shard | Records with `Class::method` |
|---|---|
| decomp-all-000 | 570 |
| decomp-all-001 | 523 |
| decomp-all-002 | 335 |
| decomp-all-003 | 629 |
| decomp-all-004 | 751 |
| **Total** | **2,808** |

That is **2,808 / 232,874 ≈ 1.2%** of functions with a direct name anchor. The remaining ~98.8% are
address-named only — naming them requires the call-graph / reflection-name work of T6, not grep.

## 3. `Class::method` inventory — 1,929 unique

`grep -ohP '[A-Z][A-Za-z0-9_]+::[A-Za-z0-9_]+'` over all five shards, `sort -u`:

- **1,929 unique** `Class::method` names total.
- **387 game-specific** (prefix `Raid*` or `Pgos*`): 12 `Raid*`-only + 375 `Pgos*`-only.
- **1,542 engine / other** (UE4 framework, AWS SDK, PhysX, etc.).

The 12 game `Raid*`-only methods (all hit/collision callbacks — the gameplay hot path):
`ARaidAIController::OnTargetPerceptionUpdate`, `ARaidGrenadeProjectile::OnBImpact/OnImpact`,
`ARaidProjectile::OnRealAnyHit/OnRealExit/OnRealImpact`, `ARaidShipProjectile::OnBImpact/OnImpact`,
`ARaidSpaceshipInside::LevelShown`, `ARaidSpaceship::OnLootBodyEndOverlap/OnLootBodyOverlap/OnShipHit`.

## 4. `Pgos*` surface — 636 unique compound names

The Tencent PGOS frontend (crew/social/matchmaking, slice16) dominates the game-side naming:

| Domain | Count |
|---|---|
| Chat / conversation / message | 66 |
| Social (friend/contact) | 31 |
| UI widgets (Widget/Panel/View/Button/Dialog/Entry/List/Frame/Box/Bar/Container/Editor) | 152 |
| Overlay / Weaver | 57 |
| **Unique `Pgos*` compound names** | **636** |

Representative classes: `UPgosChatManager`, `UPgosAccountServiceDialog`, `UPgosFriendsPanel`,
`UPgosVoiceView`, `UPgosOverlay_FocusWidget`, `UPgosWeaverWebView`, `UPgosAvatarImagePickerBase`.

## 5. `PgosClientAPI*` endpoint surface — 218 unique

The full online API surface, recoverable by grep alone — this is the contract a self-hosted PGOS replacement
must satisfy (slice16's "bypass/replace, not replicate" now has a concrete endpoint list):

- **Social:** AddFriend / AcceptFriendRequest / RejectFriendRequest / AddToBlocklist / GetReceivedFriendRequests …
- **Groups / parties / lobbies:** CreateGroup / CreateParty / CreateLobby / DismissGroup / TransferPartyLeader /
  BatchGetGroupDetail / RequestSwitchTeamSlot …
- **Matchmaking / battle:** CancelMatchmaking / AcceptMatchedBattle / DescribeMatchmaking / DescribeBattleSessions /
  DescribePlayerBattleSession / GetBattleData …
- **Mail:** GetMailList / GetMailBadgeNum / ClaimMailAttachmentById / DeleteReadMailByCategory …
- **Store / economy:** GetStore / GetStoreWithPlatform / CreateStoreOrder / CommitStoreOrder / PurchaseStoreItem /
  QueryStoreOrder / CheckBeforePlatformPurchase / SyncPlayerPlatformInventory / GetInventory …
- **KV data (player/group custom state):** GetMyKVData / GetPlayerKVData / BatchGetPlayerKVData / GetAllOfMyKVData /
  SetGroupPlayerCustomData …
- **Progression:** GetGoalsSchedule / BatchGetGoalTiers / ClaimGoalRewards / ClaimTierRewards / ClaimScheduleRewards …
- **Account:** AutoLogin / GetPlayerProfile / SetPrivacyItem / BatchAccountIDToPlayerID …

## 6. Engine module tree (from embedded source paths)

`U:\Unreal\RaidEngine\Engine\Source\Runtime\*` + `Engine\Plugins\*` (shard 1, 156 + 24 path refs).
Modules observed: **Slate** (SWindowTitleBar, SListView, SComboBox, SSpinBox, STableRow, STreeView, STileView,
SMenuAnchor), **Engine** (RealCurve, UnrealType, NetworkPredictionInterface, SoundEffectPreset, AnimBoneCompressionCodec),
**D3D12RHI** (D3D12Resources, D3D12Residency, D3D12RHIPrivate), **D3D11RHI**, **AnimationCore** (NodeHierarchy, Constraint),
**ClothingSystemRuntimeInterface**, **UMG** (ListViewBase), **MovieScene**, **MediaAssets**, **NavigationSystem**,
and plugins **ResonanceAudio** (ambisonic binaural decoder, graph manager, SH HRIR, partitioned FFT) +
**OnlineFramework** (Rejoin, Party/SocialChatChannel).

The build-machine project root is literally `U:\Unreal\RaidEngine` — the engine fork is named **RaidEngine**.

## 7. Graphics / RHI references (early T9 recon)

Shard-1 counts: `RDG` 580, `RDG_EVENTS` 290, `D3D11RHI` 139, `D3D12RHI` 124, `D3D11Texture` 55, `RHIThreadTotal` 48,
`D3D12Viewport` 14, `D3D11Viewport` 14, `D3D12Adapter` 13, `D3D11RenderTarget` 11, `D3D12RenderTarget` 10.
**The binary carries BOTH D3D11 and D3D12 RHI paths** — the T9 (upscaling) question is which RHI the shipping
build actually presents through, and whether an upscaler hooks the swapchain or the post-process graph.

## 8. Hottest data references (global / vtable anchors)

`grep -ohP 'DAT_1[0-9a-f]+'` over all shards, ranked by reference count (top 8):
`DAT_14587a050` (23,391), `DAT_1457d2080` (14,244), `DAT_1440413c0` (12,059), `DAT_145883af8` (4,770),
`DAT_1459cb418` (4,497), `DAT_145883b00` (3,039), `DAT_145a19ea0` (2,591), `DAT_1458aee40` (2,571).
These sit in the `.data`/`.rdata` range (0x144–0x145…) — global objects / vtables. `DAT_145883af8–b10` is the
already-identified ballistics/physics global trio (slice22). The top three are candidates for T6 identification.

## 9. Worked name→address examples (the mapping method)

Grep a `Class::method` name → the containing record's `"name"` field IS the native function:

- `ARaidProjectile::OnRealImpact` → **`FUN_141893cd0`** (shard 1).
- `FRealCurve::AddKey` → **`FUN_1410ca580`** (shard 1, 62 bytes — a pure-virtual stub).

Caveat: the record containing the name is not always the method's own implementation — assertion strings can
appear in a thunk or a neighbouring inline. Each mapping needs a one-line read to confirm (cheap; no Ghidra).

## 10. Pak-side bridge

- `pak-extracted/names/names_out/names_census.jsonl` — **177,051** UE name-table entries (`{name, occurrences, packages}`),
  e.g. `/Script/CoreUObject` (27,100), `Class` (27,100). This is the pak's FName registry.
- `pak-extracted/functions/functions_out/functions.jsonl` — **10,174** Kismet/blueprint function records
  (`{package, func, bytecode, …}`) — UE script VM bytecode, NOT native addresses.

**The bridge is UE reflection, not addresses.** Pak blueprints reference native classes by reflection name
(`/Script/RaidGame.ARaidPlayerCharacter` etc.); the exe's reflection descriptors carry the same names. So a pak
blueprint ↔ exe native pairing is done by matching reflection names across `names_census.jsonl` ↔ the exe's
`Class::method` / descriptor strings — which is exactly T6's consolidation job.

## 11. Limitations (honest)

- Only ~1.2% of functions have a direct grep name anchor; the rest need T6 call-graph/reflection work.
- Name→address mappings are per-function and need a one-line confirmation read (§9 caveat).
- The 218 `PgosClientAPI*` names are endpoint *labels*; their request/response payloads are not in these strings.
- This pass is grep-only by design (T3 constraint). Anything needing Ghidra (vtable walks, xrefs) is T6.

## 12. Next steps

1. **T6** consumes this: tie `Class::method` ↔ pak reflection names ↔ call-graph registries into the subsystem map.
2. Per-subsystem naming decomposition (chat / social / store / combat / ship) can be split across contributors —
   each is an independent grep lane over the same shards.
3. T9 (upscaling) starts from §7: confirm the active RHI, then locate the swapchain / post-process hook point.

---

**Evidence:** all five `disasm/full-decomp/decomp-all-00{0..4}.jsonl` shards; `pak-extracted/names/names_out/names_census.jsonl`;
`pak-extracted/functions/functions_out/functions.jsonl`. Commands are inline and reproducible. No Ghidra used.