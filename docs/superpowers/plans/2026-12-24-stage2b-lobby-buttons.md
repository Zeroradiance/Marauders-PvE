# Stage 2B: the mod's menu buttons in Rust Implementation Plan

> **Changed after the game test (user, 2026-12-24):** the pause menu's Quit Game button and `quit.rs` were removed, to
> stay close to the original game. Task 5 below is history.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (inline; the user does not want nested sessions or subagent teams). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `pvemenu.lua`, `quit.lua` and `gamesettings.lua` become Rust, driven by the game's own widget events: no searches and no per-frame button polling.

**Architecture:** A click on a game button reaches `ProcessEvent` as the Blueprint event `BndEvt__Btn_Main_..._OnButtonClickedEvent`, and a new widget announces itself with `Construct`, so both are ordinary watches. Widgets needed later are kept as weak handles (the "registry"). Buttons are built with the game's reflected functions.

**Tech Stack:** as stage 2A; `FWeakObjectPtr` and `FText` from UEPseudo.

**Spec:** [2026-12-24-rust-rewrite-upscaling-design.md](../specs/2026-12-24-rust-rewrite-upscaling-design.md), "2. Rust mod" and "Native calls, not workarounds".

## Global Constraints

- "No C++ types cross" the boundary. Strings are UTF-8 pointer + length.
- "No half-ported system where Rust and Lua both drive the same thing." The cutover deletes the three Lua files in one commit.
- No `FindAllOf`/`FindFirstOf`; no object search by class. A `PveObj` is valid only during the running event; anything longer is a handle.
- Headers stay outside the repo; built DLLs are not committed.
- Branch `rust-rewrite`, never push. Never start the game without the user's go-ahead.

## Review Focus

1. A new lobby after a raid: the buttons come back once, never twice. (Test, Task 3.)
2. A handle whose widget died with a map change: resolves to nothing, nothing is touched. (Test, Task 2.)
3. A click on one of the game's own tabs or buttons: we do nothing. (Test, Task 3.)
4. One QUIT click then nothing: the label returns after 4 s and the next click asks again. (Test, Task 3.)
5. Settings opened before the lobby overlay exists: a log line, no crash. (Test, Task 4.)

## Behaviour to keep

As in the three Lua files (read them; they are the reference), with these values:
`CONFIRM_SECONDS = 4`, `LEAVE_SETTLE = 6`, `LEAVE_GIVE_UP = 45`, tab width `130`, our tab order after SOCIAL: SETTINGS, QUIT, PVE, CREW, SETTINGS (mod; CREW and it folded until PVE is clicked). All five are built in one go, so `insertAt` is not ported.

**One visible change:** the raid warning used `hints.flash` (Lua). Instead the pause button's ask label is `QUIT AND LOSE LOOT?` in a raid (the first wording was too long to read; user, 2026-12-24), `CLICK AGAIN TO QUIT` otherwise.

**Stays in Lua:** what CREW and SETTINGS (mod) open (`main.lua`'s menus, not ported yet). `main.lua` hooks the same click event and runs its own toggle when the tab's `Which_CoreMenuState` is theirs.

Our tabs are told apart by `Which_CoreMenuState`: `99` game SETTINGS, `100` QUIT, `101` PVE, `102` CREW, `103` mod SETTINGS. The other buttons (title screen, pause menu) by their handle.

## The interface, version 2

Added to `PveApi` (`PVE_ABI_VERSION 2u`), with the Rust side in brackets:

```c
int32_t  (*get)(PveObj self, PveStr path, PveValue* ret);   /* "Slot.Padding.Left"  [Game::get] */
int32_t  (*set)(PveObj self, PveStr name, const PveValue* value);  /* [Game::set] */
int32_t  (*name)(PveObj self, PveValue* ret);               /* ret: PVE_STR          [Game::name] */
uint64_t (*keep)(PveObj self);                               /* weak handle, 0 = none [Game::keep] */
PveObj   (*resolve)(uint64_t handle);                        /* 0 once it died        [Game::resolve] */
```

New value kinds for arguments and `set`: `PVE_VEC2 = 6` (two floats packed in `v.i`), `PVE_PROP = 7` (`v.obj` points at `{PveObj obj; PveStr path}`; the property's value is copied, structs included). Text properties accept and return `PVE_STR`; byte and enum properties take `PVE_INT`. Returned strings live in the bridge until its next call; Rust copies at once.

---

### Task 1: See the events in the game (gate)

**Files:** Modify `crates/pve-mod/src/lib.rs`.

- [ ] **Step 1:** Temporary probe in `start`: watch `Construct` on `MM_CoreMM_TabBtns_C`, `SIGIS_LoginWidget_C`, `SIGIS_MainOverlay_C`, `SIGIS_Exit_Widget_C`; `ExitMenu_Open` on the last; `BndEvt__Btn_Main_K2Node_ComponentBoundEvent_0_OnButtonClickedEvent__DelegateSignature` on `MM_CoreMM_TabBtns_C` and `MM_GenericSmallBtn01_C`; each handler logs `probe: <class>:<function>`.
- [ ] **Step 2:** `scripts/build-mod.sh`. **Ask the user**, then one run: title screen, lobby, click a top tab, join a raid, Esc, click a pause button, quit.
- [ ] **Step 3:** `grep "probe:" backend/last_game.log`. Expected: every watch at least once. Record in this plan which did not fire and whether the lobby tick (`MM_CoreMissions_C:ReceiveTick`) runs on the title screen. A missing click or `Construct` event means stop and rethink with the user.
- [ ] **Step 4:** Remove the probe.

**Task 1 result (2026-12-24, two runs): passed.** `Construct` fires for the tab, login, overlay and pause-menu
widgets; the click event fires for top tabs and small buttons; `MM_CoreMissions_C:ReceiveTick` runs on the title
screen. `ExitMenu_Open` never reaches `ProcessEvent` (Blueprint-internal call): Task 5 adds the pause button after
the menu's `Construct`, and only the 4 s timeout resets its label.

### Task 2: Bridge and fake grow

**Files:** Modify `native/pve-bridge-cpp/include/pve_abi.h`, `src/{calls.cpp,calls.hpp,dllmain.cpp}`, `crates/pve-mod/src/{abi.rs,game.rs}`.

**Produces:**
```rust
pub enum Value<'e> { /* as now, plus */ Vec2(f32, f32), Prop(Obj<'e>, &'static str) }
impl Game {
    pub fn get<'e>(&'e self, on: Obj<'e>, path: &str) -> Result<Value<'e>, CallError>;
    pub fn set<'e>(&'e self, on: Obj<'e>, name: &str, value: Value<'e>) -> Result<(), CallError>;
    pub fn name<'e>(&'e self, on: Obj<'e>) -> String;
    pub fn keep(&self, obj: Obj<'_>) -> Option<Handle>;
    pub fn resolve<'e>(&'e self, handle: Handle) -> Option<Obj<'e>>;
}
```
The fake holds named objects with properties, handles that a test can kill (`fake::destroy(id)`), and records `set` calls.

- [ ] **Step 1:** Failing tests in `game.rs`: `get_reads_a_property`, `set_is_recorded`, `vec2_and_prop_arguments_arrive`, `dead_handle_resolves_to_none`, `version_1_is_refused`.
- [ ] **Step 2:** `cargo test -p pve-mod --offline`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement both sides. In C++, `get` walks struct properties along the dots; `set` and `PVE_PROP` use `CopyCompleteValue` or the existing `fill`; handles are `FWeakObjectPtr` in a map.
- [ ] **Step 4:** Tests PASS and `scripts/build-mod.sh` succeeds. Commit `mod: bridge reads and writes properties, keeps weak handles`.

### Task 3: The lobby's top bar

**Files:** Create `crates/pve-mod/src/{widgets.rs,lobbybar.rs}`.

**Produces:**
```rust
// widgets.rs, shared by Tasks 3-5
pub fn create<'e>(game, player: Obj<'e>, class_of: Obj<'e>) -> Option<Obj<'e>>;  // WidgetBlueprintLibrary:Create
pub fn set_label(game, button, text: &str);                                       // button.Txt_Main:SetText
pub fn copy_look(game, from, to);                                                 // the COPY list, then PreConstruct(false)
// lobbybar.rs
pub enum Click { Settings, Quit, None }
#[derive(Default)] pub struct LobbyBar;
impl LobbyBar {
    pub fn constructed<'e>(&mut self, game, tab: Obj<'e>);            // remembers the SOCIAL tab
    pub fn tick<'e>(&mut self, game, player: Obj<'e>, now: Instant);  // builds once; label timeout
    pub fn clicked<'e>(&mut self, game, tab: Obj<'e>, now: Instant) -> Click;
}
```
Building happens on the tick after `Construct`, not inside it (the bar is still adding its children then).

- [ ] **Step 1:** Failing tests: `builds_five_tabs_once_after_social` (labels, order, states 99-103, CREW and SETTINGS collapsed, every tab's `WidthToUse` 130), `a_new_lobby_gets_new_tabs`, `game_tabs_are_left_alone`, `pve_opens_and_folds`, `quit_asks_then_quits` (label `SURE?`), `ask_times_out_after_4s`.
- [ ] **Step 2:** `cargo test -p pve-mod --offline lobbybar`. Expected: FAIL.
- [ ] **Step 3:** Implement from `pvemenu.lua`, `quit.lua` `buildTab`, `gamesettings.lua` `buildTab`.
- [ ] **Step 4:** Tests PASS. Commit `mod: lobby tabs in Rust`.

### Task 4: The game's Settings, and the title screen button

**Files:** Create `crates/pve-mod/src/settings.rs`.

**Produces:**
```rust
#[derive(Default)] pub struct GameSettings;
impl GameSettings {
    pub fn constructed<'e>(&mut self, game, widget: Obj<'e>);  // overlay or login widget, by class watch
    pub fn tick<'e>(&mut self, game, player: Obj<'e>);         // builds the title button once
    pub fn clicked<'e>(&mut self, game, button: Obj<'e>);      // the title button only
    pub fn open<'e>(&mut self, game);                          // as gamesettings.lua `open`
}
```
Spacer through `GameplayStatics:SpawnObject`.

- [ ] **Step 1:** Failing tests: `title_button_added_after_play_once`, `title_click_opens_settings`, `open_shows_video_page_when_none_shown`, `open_without_overlay_logs_and_returns`.
- [ ] **Step 2-4:** as Task 3. Commit `mod: game settings outside raids in Rust`.

### Task 5: Quit from the pause menu

**Files:** Create `crates/pve-mod/src/quit.rs`.

**Produces:**
```rust
#[derive(Default)] pub struct Quit;
impl Quit {
    pub fn menu_opened<'e>(&mut self, game, menu: Obj<'e>);            // adds or resets the button
    pub fn clicked<'e>(&mut self, game, button: Obj<'e>, player: Obj<'e>, now: Instant);
    pub fn from_lobby<'e>(&mut self, game, player: Obj<'e>);           // QuitGame
    pub fn tick<'e>(&mut self, game, player: Obj<'e>, now: Instant);   // leaving a raid, label timeout
}
```
"In a raid" = the player's class name is not `MenuPlayerController_C`.

- [ ] **Step 1:** Failing tests: `pause_menu_gets_one_button`, `raid_quit_disconnects_then_quits_after_6s_in_menu`, `gives_up_after_45s`, `quit_outside_raid_is_immediate`.
- [ ] **Step 2-4:** as Task 3. Commit `mod: quit from the pause menu in Rust`.

### Task 6: Cut over

**Files:** Modify `crates/pve-mod/src/lib.rs`, `mods/PvEDirector/Scripts/main.lua`, `mods/PvEDirector/README.md`. Delete `pvemenu.lua`, `quit.lua`, `gamesettings.lua`.

- [ ] **Step 1:** Failing test in `lib.rs`: `events_reach_the_three_parts` (fake: a tab `Construct`, a tick, a click on the QUIT tab twice gives a `QuitGame` call).
- [ ] **Step 2:** Wire the watches. In `main.lua` remove the `quit`/`gamesettings`/`pvemenu` requires and ticks, keep the F9-F11 keys calling the toggles directly, and add the `RegisterHook` on the click event for states 102 and 103 (register it from the same retry loop as the tick hooks).
- [ ] **Step 3:** `cargo test --workspace --offline`, `lua -e` load check of `main.lua`, `git grep -nE 'require\("(quit|pvemenu|gamesettings)"\)'` empty.
- [ ] **Step 4:** **Ask the user**, then in the game: title SETTINGS opens and closes; lobby tabs appear once; CREW and SETTINGS open the mod's menus; QUIT asks then quits; in a raid the pause button quits and the XP is recorded; after that raid's lobby the tabs are there once. Compare `bridge/profile.txt` in the lobby with before.
- [ ] **Step 5:** Commit `mod: lobby buttons move from Lua to Rust`, update `docs/HANDOFF.md`.
