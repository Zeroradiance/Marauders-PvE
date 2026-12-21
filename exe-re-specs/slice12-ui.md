# Slice 12 — UMG UI Native + Blueprint Layer

**Target:** the UI surface — native `RaidHUD`, the engine UMG framework, and the pak-side widget/screen/menu
Blueprints (main menu, match HUD, options, admin, leaderboards).
**Status:** UI pillar surveyed end-to-end (exe natives + engine UMG baseline + pak widget inventory). This is
the **re-ui pillar's** foundation.
**Method:** 100% read-only. `scripts/native_names` + `scripts/ghidra-query` + `scripts/jsonx` (Rust evidence reader).

Raw evidence: `disasm/native_names-ui.json` (name→VA), `disasm/stage19-raidhud-xref.json`,
`disasm/stage20-raidhud-stub.json` (RaidHUD stub), `disasm/stage21-raidhud-super-ptr.json`.

---

## 1. The UI is overwhelmingly Blueprint — engine UMG is the framework

The engine's UMG classes are present in the exe as standard UE 4.26 reflection strings — `UserWidget`, `HUD`,
`CanvasPanel`, `Overlay`, `NamedSlot`, `WidgetComponent`, `WidgetBlueprintLibrary` (all engine-side). There is
**no game-specific native widget family**: `native_names` scans for `RaidWidget` / `RaidUserWidget` /
`RaidScreen` / `RaidMenu` (as a class) return **zero** native class registrations. So the UI framework is
**stock engine UMG**, and every game-specific widget is a **Blueprint** in the pak.

## 2. The one native UI actor: `RaidHUD`

| Native class | `StaticClass()` stub | cached UClass global | instance size | flags | `arg13` (super) |
|---|---|---|---|---|---|
| `ARaidHUD` | `FUN_1418eaba0` | `DAT_145836c28` | **0x860** | 0x1000000c | `&LAB_14087ff00` (null-super sentinel) |

`RaidHUD` registers through the same native registrar `FUN_141ae4140` (Slice 7), `/Script/RaidGame`. It is a
native **`AHUD`-derived actor** (the engine HUD class that owns the active player's on-screen UI) — the single
native anchor for the in-match UI. Its `arg13` is the null-super sentinel (same as the UObject bases in Slice
10), i.e. the registrar's superclass slot is not a further native class here; the engine `AHUD` lineage is
implicit. The **widget content** it drives is Blueprint (`MainHUD` / `MatchHUD`, §3).

> Note: `RaidMenu` string hits in `native_names-ui.json` are **non-exact** (substrings of longer reflection
> names, not a `RaidMenu` class). The main menu is entirely Blueprint (`/Game/ProMainMenu/...`).

## 3. The pak-side widget surface — 95 Blueprint widget classes + screens/menus

UI Blueprints live under `/Game/UI/`, `/Game/ProMainMenu/`, and `/Game/Blueprints/MainMenu/`. **95 distinct
`*Widget` Blueprint classes**, grouped by function:

| Area | Path | Examples |
|---|---|---|
| **In-match HUD** | `/Game/UI/` | `MainHUD_C`, `MatchHUD_C` (the two HUD roots the native `RaidHUD` drives) |
| **Options / settings** | `/Game/UI/Options/` | `WB_Options_Audio/Controls/Gameplay/Video/Misc/Social`, `SG_AudioSettings`, `SG_VideoSettings`, key-rebinding |
| **Leaderboards / events** | `/Game/UI/Leaderboards/`, `/Game/UI/Events/` | `LeaderboardWidget_C`, `Event_FullScreenLeaderboard_Widget_C` |
| **Main menu** | `/Game/ProMainMenu/...`, `/Game/Blueprints/MainMenu/` | `ABP_FAL_MainMenu_C`, menu buttons, `AfterLoginOpenMainMenu` |
| **Admin** | `/Game/UI/Widgets/Admin/` | `AdminManager_Widget_C`, crafting/inventory/gift/user-type tabs |
| **Equipment rigs** | `/Game/UI/Rigs/` | `Rig_BAFlakVest_Widget_C`, armor/cosmetic preview rigs |
| **Full-screen UI** | `/Game/UI/Screens/`, cinematics | `Screen01_C`, `DropPodBootScreen_C`, `PilotSeat_Screen_C` |

The **match HUD** (`MainHUD`/`MatchHUD`) is the in-match overlay; the **main menu** (`ProMainMenu`) is the
out-of-match front end (login → hangar → weapons → contracts). Both are pure Blueprint over engine UMG.

## 4. How this fits the whole-game picture

- **Slice 8** (player character) + **Slice 11** (GAS verbs) define *what* the player can do; the **HUD widgets**
  are how that state is *shown** — health/ammo/interact prompts driven by `RaidHUD` + `MatchHUD`.
- **Slice 6** (raid lifecycle) screens (loading → deploy → EndMatch → rewards) are Blueprint screens
  (`DropPodBootScreen`, `PilotSeat_Screen`, loading-screen animations `Anim_StartMatchLoadingScreen` etc.).
- **Backend-facing UI** (leaderboards, events, admin, tournaments) is Blueprint over the same UMG framework and
  reads/writes through the backend layer (Nakama/API GW — the network RE assessment).
- **Mod surface:** all widgets are **Blueprints** (data) — UI reskins/additions are pak operations, consistent
  with the GOAP-data (Slice 10) and ability-BP (Slice 11) findings. The only native UI code is the `RaidHUD`
  actor shell.

## Open items (Slice 12)
- **`ARaidHUD` vtable/behavior** — resolve `FUN_1418eaba0`'s cached UClass `DAT_145836c28` vtable to see the
  native HUD hooks (what native logic runs per-frame vs pure BP) if the pillar needs it.
- **`MainHUD`/`MatchHUD` widget graphs** — the BP widget logic (Kismet bytecode) is in `pak-extracted/functions/`;
  disassemble specific HUD widgets if a particular readout needs tracing.
- **Widget↔backend binding** — how leaderboard/admin widgets call the backend (Nakama/API GW) — cross-ref the
  network RE assessment.
- Scale the bridge to Progression/economy + Audio (re-progress-audio) next.