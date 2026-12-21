# Slice 13 — Progression / Economy + Audio

**Target:** the progression/economy surface (XP, levels, prestige, unlocks, rewards, shops) and the Audio
surface (94 engine classes + game sound BP/save).
**Status:** both pillars surveyed. **Audio = engine-standard UE; Progression/economy = Blueprint logic over the
native `ASIGISPlayerState`.** This is the **re-progress-audio pillar's** foundation.
**Method:** 100% read-only. `scripts/native_names` + `scripts/ghidra-query` + `scripts/jsonx` + pak registry/census.

Raw evidence: `disasm/native_names-audio-prog.json` (0 native hits — the key negative result).

---

## 1. Audio — engine-standard UE, no game-specific native audio

`native_names` scans for `RaidAudio` / `RaidSound` / `RaidMusic` / `RaidVoice` → **0 native class hits**. The
SUBSYSTEM-MAP `ENGINE:Audio` bucket (94 classes) is all stock UE 4.26: `AAmbientSound`, `AAudioVolume`,
`UAudioComponent`, `UAudioBus`, `UAudioMixerBlueprintLibrary`, `UAnimNotify_PlaySound`, etc. The game's audio
content is **data + Blueprint**, not native code:

- **Sound assets:** SoundWaves / SoundCues / MetaSounds / Attenuations referenced as data (46 name hits) — the
  actual audio *content* lives in the pak (bulk data), driven by engine audio components.
- **BP audio surface:** `AudioSaveGame_C` (per-player audio settings save), `WB_Options_Audio` /
  `SG_AudioSettings` (the options UI), `BPi_ButtonSounds` (menu SFX), area-trigger ambience BPs
  (`EnterArea_TriggerSound_*`). All Blueprint over engine audio.
- **Voice:** `GetInGameActiveVoice` / `GetInGameVoiceToUse` BP functions — voice selection is Blueprint logic.

**Reading:** nothing in the audio pillar needs native RE for the whole-game picture — it is the engine audio
framework + pak sound data + a thin BP settings/save layer. Recoverable on demand (standard UE).

## 2. Progression / economy — Blueprint logic, no native classes

`native_names` scans for `RaidProgression` / `RaidXP` / `RaidSaveGame` / `RaidEconomy` / `RaidShop` /
`RaidTrader` / `RaidUnlock` → **0 native class hits**. Progression/economy is **entirely Blueprint**, split
across two native anchors:

### 2.1 The replicated state holder: `ASIGISPlayerState` (native, Slice 8)
`ASIGISPlayerState` (0x530, `/Script/SIGISPlugin`) is the replicated per-player object — the native anchor that
*carries* progression state across the network. The pak BP `MainPlayerState_C`
(`/Game/Blueprints/Player/MainPlayerState`) derives from it and holds the per-player progression fields.

### 2.2 The progression logic: SIGISPlugin main-menu EndMatch/Prestige widgets (BP bytecode)
The progression *rules* live in Blueprint functions under
`RaidGame/Plugins/SIGISPlugin/Content/Widgets/MainMenu/` (already extracted to `pak-extracted/functions/`):

| BP function | Widget package | What it computes |
|---|---|---|
| `CalculateEndMatchXP` | `SIGIS_EndMatch` | End-of-match XP award (ties to Slice 6 EndMatch → Rewards) |
| `CalculatePlayersLevelFromXP` | (EndMatch/main) | XP → level curve |
| `CalculateAndGiveNextLevelPrestigePoints` | `SIGIS_MainOverlay` | Prestige point award |
| `Calculate_HowManyPrestigePointsWouldGet` | `SIGIS_MainOverlay`, `SIGIS_Prestige_Widget` | Prestige preview |
| `AddXP`, `AddRecipeUnlocks`, `AddSkillIncreaseUnlocks` | (main overlay) | XP/unlock grant |
| `CanUnlock`, `CheckUnlockStates`, `ChapterUnlock` | (main overlay) | Unlock gating |
| `ApplyRewardsFromRaidMissions`, `CollectMissionReward` | (main overlay) | Mission reward payout |
| `BuyShipFromShipShop` | (ship shop) | Economy: ship purchase |

Progression state fields observed: `CurrentPrestigeLevel`, `CurrentPrestigeRank`, `CurrentGuildRank`,
`CoreMissionProgress`, `ChapterMissionProgress`, `CashReward`, `ArrayOfFactionRewards`, `CosmeticToUnlock`.

### 2.3 Local settings saves (BP SaveGame)
Per-player local settings persist via BP `USaveGame` subclasses under
`/Game/UI/Widgets/ExampleButton/SaveObjects/`: `AudioSaveGame_C`, `GeneralSaveGame_C`, `KBMSaveGame_C`
(keybindings), `UISaveGame_C`, `VideoSaveGame_C`. These are **local** (client settings), distinct from the
**server-authoritative** progression in `ASIGISPlayerState` + backend.

## 3. How this fits the whole-game picture

- **Slice 6** (raid lifecycle) ends at EndMatch → Rewards; **Slice 13** shows the reward/XP/prestige *math* is
  BP (`CalculateEndMatchXP`, prestige functions) applied over `ASIGISPlayerState`.
- **Slice 8** (`ASIGISPlayerState`) is the native replicated anchor; the progression fields ride on it.
- **Backend split:** progression (XP/level/prestige/unlocks/rewards) is **server-authoritative** (PlayerState +
  backend — Nakama/API GW per the network RE assessment); **local settings** (audio/video/keys/UI) are client
  SaveGame objects. This split matters for self-hosting: the authoritative progression must be reproduced
  server-side, the local saves are client-only.
- **Mod surface:** progression rules are **Blueprint** (data) — XP curves, unlock tables, prestige formulas are
  tunable in pak/BP, consistent with the GOAP-data (Slice 10) / ability-BP (Slice 11) / widget-BP (Slice 12)
  findings. No native progression code to patch.

## Open items (Slice 13)
- **`ASIGISPlayerState` field map** — resolve which progression fields it replicates (cross-ref the pak
  `MainPlayerState_C` BP) if the self-host backend needs the exact replicated schema.
- **XP/prestige curve values** — the BP functions compute from DataTables; pull the relevant tables
  (`pak-extracted/datatables/`) if exact curves are needed.
- **Backend progression endpoints** — how `ASIGISPlayerState` progression syncs to Nakama/API GW — cross-ref
  the network RE assessment (re-pgos / backend work).
- Scale the bridge to Rendering/Materials/FX + Physics (re-render-physics) next.