# Stage 2A: Rust mod bridge and first port (upscale) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A small C++ UE4SS mod loads a Rust DLL, and Rust takes over `upscale.lua` with the Lua deleted.

**Architecture:** `main.dll` (C++, built against the real UE4SS headers) offers five functions over a plain C interface: log, find object, call function, watch a game function, and (by calling back) events. `pve_mod.dll` (Rust) holds all logic. The "timed tick" is a watch on the two `ReceiveTick` functions the Lua director already hooks, so everything runs on the game thread.

**Tech Stack:** UE4SS v3.0.1 (`d935b5b`), UEPseudo `d09b721`, clang-cl + lld-link + xwin (MSVC ABI), Rust 1.100.1 `x86_64-pc-windows-msvc`.

**Spec:** [2026-12-24-rust-rewrite-upscaling-design.md](../specs/2026-12-24-rust-rewrite-upscaling-design.md), "2. Rust mod" and "Native calls, not workarounds".

## Global Constraints

- "No C++ types cross" the boundary. Strings are UTF-8 pointer + length.
- "No half-ported system where Rust and Lua both drive the same thing." A port deletes its Lua in the same commit.
- "No public download containing Epic source or UEPseudo headers." Headers, SDKs and toolchains stay outside the repo (`../references/`, `../toolchain/`). Builds run on this PC, never on the public fork's CI.
- "Hooks only where no call or event gives the same result. No patching of the executable."
- Menu code reacts to the game's own events. No `FindAllOf`/`FindFirstOf` in Rust, and the C interface offers no object search by class.
- A `PveObj` is valid only during the event that is running. Rust never stores one.
- Built DLLs are not committed (`mods/PvEMod/dlls/` is ignored).
- Branch `rust-rewrite`, never push. Never start the game without the user's go-ahead.

## Review Focus

1. No player controller yet (loading screen): nothing is sent and nothing is remembered. Test in Task 3.
2. A console variable's old value cannot be read: apply the new one, but never "restore" an invented value. Test in Task 3.
3. `config/ai_tuning.txt` is missing, half written or garbled: defaults, no crash. Test in Task 3.
4. A bug panics inside the mod: the mod switches itself off and logs; the game keeps running. Test in Task 2.
5. DLLs missing or from different versions (fresh clone, stale build): the launcher says so, the mod refuses to start. Tests in Tasks 2 and 5.

## Files

| File | Holds |
|---|---|
| `scripts/setup-mod-toolchain.sh` | Fetches the build tools and headers into `../toolchain/`, `../references/` |
| `scripts/build-mod.sh` | Builds both DLLs into `mods/PvEMod/dlls/` |
| `native/pve-bridge-cpp/include/pve_abi.h` | The C interface |
| `native/pve-bridge-cpp/src/dllmain.cpp` | Mod lifecycle, loading `pve_mod.dll`, events |
| `native/pve-bridge-cpp/src/calls.cpp` | find object, call function (parameter marshalling) |
| `crates/pve-mod/src/abi.rs` | Rust mirror of `pve_abi.h` |
| `crates/pve-mod/src/game.rs` | Safe wrapper (`Game`, `Obj<'e>`, `Value`), test fake |
| `crates/pve-mod/src/lib.rs` | Exports, panic guard, watch dispatch |
| `crates/pve-mod/src/upscale.rs` | The first port |
| `mods/PvEMod/enabled.txt` | Makes UE4SS load the mod (no `mods.txt` edit needed) |

## The C interface (used by Tasks 2 and 4)

```c
#define PVE_ABI_VERSION 1u
typedef uintptr_t PveObj;                                   /* 0 = none */
typedef struct { const char* ptr; size_t len; } PveStr;     /* UTF-8, not NUL-terminated */
enum { PVE_NONE = 0, PVE_OBJ = 1, PVE_BOOL = 2, PVE_INT = 3, PVE_FLOAT = 4, PVE_STR = 5 };
typedef struct { uint32_t kind; uint32_t pad; union { PveObj obj; int64_t i; double f; PveStr str; } v; } PveValue; /* 24 bytes */
enum { PVE_OK = 0, PVE_NO_OBJECT = 1, PVE_NO_FUNCTION = 2, PVE_ARG_COUNT = 3, PVE_ARG_TYPE = 4, PVE_RET_TYPE = 5 };
typedef struct {
    uint32_t version;
    void     (*log)(PveStr line);
    PveObj   (*find_object)(PveStr path);
    int32_t  (*call)(PveObj self, PveStr function, const PveValue* args, size_t n, PveValue* ret);
    uint32_t (*watch)(PveStr class_name, PveStr function_name); /* 0 = failed; only during init */
} PveApi;

/* exported by pve_mod.dll */
int32_t pve_mod_init(const PveApi* api, PveStr dll_dir);    /* 0 = running */
void    pve_mod_event(uint32_t watch_id, PveObj self);
```

Booleans travel in `v.i`. The interface grows (read/write property, post-call events) only when a port needs it; each change raises `PVE_ABI_VERSION`.

---

### Task 1: Build an empty C++ mod the game loads (the gate)

**Needs the user's OK first:** downloads, including Microsoft's C++ runtime and Windows SDK files under Microsoft's licence (xwin asks to accept it).

**Files:** Create `scripts/setup-mod-toolchain.sh`, `scripts/build-mod.sh`, `native/pve-bridge-cpp/src/dllmain.cpp`, `mods/PvEMod/enabled.txt`. Modify `.gitignore` (add `mods/PvEMod/dlls/`).

**Produces:** `scripts/build-mod.sh` with no arguments writes `mods/PvEMod/dlls/main.dll` (and, from Task 4, `pve_mod.dll`).

- [ ] **Step 1: Write `setup-mod-toolchain.sh`.** Safe to run twice. It gets:
  - `cargo install xwin --locked --root ../toolchain/xwin`, then `xwin --accept-license splat --output ../toolchain/xwin/sdk`.
  - A private Rust with the Windows target (Arch's `rustc` rejects the official Windows std, and this leaves the system Rust alone): `rustup-init` with `RUSTUP_HOME=../toolchain/rustup CARGO_HOME=../toolchain/cargo`, `--no-modify-path --default-toolchain 1.100.1 --target x86_64-pc-windows-msvc`.
  - Headers already on disk, checked and fetched only if missing: `../references/RE-UE4SS-d935b5b`, `../references/UEPseudo-d09b721` (commit `d09b7218`; HTTPS with `gh auth git-credential`; **do not fetch its `upstream` remote**, that is gigabytes of engine history), `../references/imgui-src` (v1.89), `../references/imguicolorTextEdit-src`.
- [ ] **Step 2: Make the import library.** In `build-mod.sh`: take every export name from `tools/ue4ss/UE4SS.dll` (`llvm-readobj --coff-exports`), write `target/mod/ue4ss.def` (`LIBRARY UE4SS`, `EXPORTS`, names), run `llvm-dlltool -m i386:x86-64 -d ... -l target/mod/ue4ss.lib`.
- [ ] **Step 3: Write a minimal `dllmain.cpp`:** `class PvEMod : public RC::CppUserModBase` with `on_unreal_init()` logging `[PvEMod] loaded` through `Output::send`, plus `start_mod` / `uninstall_mod` exports.
- [ ] **Step 4: Compile** with `clang-cl --target=x86_64-pc-windows-msvc /LD /MD /O2 /EHsc /std:c++latest /DUNICODE /D_UNICODE` and `lld-link`. Includes: `UE4SS/include`, `UE4SS/generated_include`, every `deps/first/*/include` of RE-UE4SS, `include` and `generated_include` of **UEPseudo** (its copy inside RE-UE4SS is empty), imgui, text editor, the xwin SDK as `/imsvc` and `/libpath:`. `/MD` because `UE4SS.dll` uses the dynamic runtime (`MSVCP140.dll`) and `std::function` crosses into it.
- [ ] **Step 5: Verify the file.**
  Run: `scripts/build-mod.sh && llvm-readobj --coff-exports --coff-imports mods/PvEMod/dlls/main.dll | grep -E "start_mod|uninstall_mod|UE4SS.dll"`
  Expected: both exports and the `UE4SS.dll` import are listed.
- [ ] **Step 6: Verify in the game (ask the user first).** Start through the launcher, quit at the menu.
  Run: `grep "PvEMod" backend/last_game.log`
  Expected: `[PvEMod] loaded`. No new crash, Lua mod still works.
- [ ] **Step 7: Commit** `mod: build an empty C++ mod against the real UE4SS headers`.

If the headers will not compile with clang-cl after honest effort, stop and ask the user (options: build on a Windows PC, or a private GitHub runner). Do not fall back to substitute headers.

### Task 2: Rust crate, safe wrapper and fake game

**Files:** Create `crates/pve-mod/{Cargo.toml,src/abi.rs,src/game.rs,src/lib.rs}`, `native/pve-bridge-cpp/include/pve_abi.h`. Modify `Cargo.toml` (workspace member).

**Produces:**
```rust
// Cargo: crate-type = ["cdylib", "rlib"], no dependencies
pub enum Value<'e> { None, Obj(Obj<'e>), Bool(bool), Int(i64), Float(f64), Str(String) }
pub struct Obj<'e>;                       // Copy; lifetime of the running event
pub enum CallError { NoObject, NoFunction, ArgCount, ArgType, RetType }
impl Game {
    pub unsafe fn new(api: *const PveApi) -> Option<Game>;   // None if version != PVE_ABI_VERSION
    pub fn log(&self, line: &str);
    pub fn find<'e>(&'e self, path: &str) -> Option<Obj<'e>>;
    pub fn call<'e>(&'e self, on: Obj<'e>, function: &str, args: &[Value<'e>]) -> Result<Value<'e>, CallError>;
    pub fn watch(&self, class: &str, function: &str) -> Option<u32>;
}
```
`#[cfg(test)] game::fake`: a `PveApi` of Rust `extern "C"` functions over thread-local state: which paths exist, scripted return value or error per function name, and a record of every call (function name, arguments) and log line.

- [ ] **Step 1: Failing tests** in `game.rs` and `lib.rs`:
  - `abi_layout_matches_header`: `size_of::<PveValue>() == 24`, `offset_of!(PveValue, v) == 8`.
  - `wrong_abi_version_refused`: fake with `version = 2` gives `Game::new == None`; `pve_mod_init` returns non-zero.
  - `call_passes_arguments_and_returns_value`: an `Obj`, `Int(0)`, `Str("a b")` arrive unchanged in the fake; a scripted `Float(1.5)` comes back.
  - `call_error_is_reported`: scripted `PVE_ARG_COUNT` gives `Err(CallError::ArgCount)`.
  - `panic_disables_mod`: an event handler that panics; `pve_mod_event` returns, one log line contains `disabled`, the next event does nothing.
- [ ] **Step 2:** `cargo test -p pve-mod --offline`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Both exports wrap their body in `catch_unwind`; state lives in one `Mutex`; the header gets `static_assert(sizeof(PveValue) == 24)`.
- [ ] **Step 4:** `cargo test -p pve-mod --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `mod: pve-mod crate with the C interface and a fake game`.

### Task 3: Upscale logic in Rust (not wired in yet)

**Files:** Create `crates/pve-mod/src/upscale.rs`.

**What it will call** (spec rule 4), all reflected, found by path:
`/Script/Engine.Default__KismetSystemLibrary` → `ExecuteConsoleCommand(world_context, command, player)`, `GetConsoleVariableFloatValue(...)`;
`/Script/Engine.Default__GameplayStatics` → `GetPlayerController(world_context, 0)`.
`GetConsoleVariableFloatValue` may or may not take a world context first in this build (unverified): call `[Obj(player), Str(name)]`, and on `ArgCount` call `[Str(name)]`.

**Produces:**
```rust
pub struct Settings { pub taau: f64, pub sharpen: f64, pub render_scale: f64, pub motion_blur: f64 } // Default 1, 0.5, 0, 1
pub fn parse_settings(text: &str) -> Settings;      // lines "Features:TAAU=1", "Features:SHARPEN=..", ".._SCALE", "Features:MOTION_BLUR"
pub fn wanted(s: &Settings) -> [(&'static str, Option<f64>); 4];  // None = the game's own
#[derive(Default)] pub struct Upscale;
impl Upscale { pub fn tick<'e>(&mut self, game: &'e Game, context: Obj<'e>, now: std::time::Instant, settings_file: &std::path::Path); }
```

- [ ] **Step 1: Failing tests**, carrying over the behaviour of `upscale.lua`:
  - `defaults_and_clamps`: `Settings::default()` wants `r.TemporalAA.Upsampling=1`, `r.Tonemapper.Sharpen=0.5`, the other two `None`; sharpen 9 → 2, render scale 30 → 50 and 120 → 100, motion blur 0 → `r.MotionBlurQuality=0`.
  - `bad_settings_give_defaults`: missing file, `""`, `"Features:SHARPEN=abc\njunk\nFeatures:RENDER_SCALE="` all give the defaults.
  - `defaults_match_features_lua`: reads `../../mods/PvEDirector/Scripts/features.lua`; its `TAAU`, `SHARPEN`, `RENDER_SCALE`, `MOTION_BLUR` equal `Settings::default()`. (Two copies exist until the F10 menu is ported.)
  - `sends_only_changes_once_a_second`: first tick sends `r.TemporalAA.Upsampling 1` and `r.Tonemapper.Sharpen 0.5` with the player as context; a tick 0.5 s later does nothing; 1.1 s later, unchanged settings send nothing.
  - `restores_the_game_value`: old sharpen reads 0; after setting 0.5 then changing the file to `SHARPEN=0`, sends `r.Tonemapper.Sharpen 0` and logs `(the game's own again)`.
  - `unreadable_old_value_is_never_invented`: read returns an error; the value is applied, and turning it off sends nothing.
  - `no_player_controller`: `GetPlayerController` returns `None`; no command sent, and the next tick still sends everything.
- [ ] **Step 2:** `cargo test -p pve-mod --offline upscale`. Expected: FAIL.
- [ ] **Step 3: Implement.** Read the file only when the one-second gate opens. Numbers print with `{}` (`1`, `0.5`). Log `upscale: <cvar> <value>`.
- [ ] **Step 4:** `cargo test -p pve-mod --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `mod: upscale settings in Rust`.

### Task 4: The bridge implements the interface

**Files:** Modify `native/pve-bridge-cpp/src/dllmain.cpp`, `scripts/build-mod.sh`. Create `native/pve-bridge-cpp/src/calls.cpp`.

**Consumes:** `pve_abi.h`, the `pve_mod.dll` exports.

- [ ] **Step 1: `calls.cpp`.** `find_object`: `UObjectGlobals::StaticFindObject`. `call`: `GetFunctionByNameInChain`; zeroed parameter buffer covering every `CPF_Parm` property; fill the non-return ones in declaration order, checking the property class (`ObjectProperty`, `BoolProperty`, `IntProperty`, `FloatProperty`, `StrProperty`; anything else is `PVE_ARG_TYPE`); `ProcessEvent`; read the `CPF_ReturnParm` (no string returns: `PVE_RET_TYPE`); `DestroyValue_InContainer` on each parameter. On `PVE_ARG_COUNT` or `PVE_ARG_TYPE` log the function's real parameter list once.
- [ ] **Step 2: Loading and events** in `dllmain.cpp`. In `on_unreal_init`: load `pve_mod.dll` from the mod's `dlls` folder, call `pve_mod_init`, then register once with `Hook::RegisterProcessEventPreCallback`. `watch(class, function)` stores the two `FName`s; the callback compares the function's name, then its outer class's name (integer compares, no strings, no searches), skips class default objects, ignores re-entry (`thread_local` flag) and calls `pve_mod_event`. If `pve_mod.dll` is missing or init returns non-zero, log it and register nothing.
- [ ] **Step 3:** `build-mod.sh` also runs the private cargo: `cargo build -p pve-mod --release --target x86_64-pc-windows-msvc --offline` with `lld-link` and the xwin libraries, and copies `pve_mod.dll` beside `main.dll`.
- [ ] **Step 4:** `scripts/build-mod.sh` succeeds; `llvm-readobj --coff-exports mods/PvEMod/dlls/pve_mod.dll` lists `pve_mod_init` and `pve_mod_event`.
- [ ] **Step 5: Commit** `mod: bridge calls and events`.

### Task 5: Cut over upscale

**Files:** Modify `crates/pve-mod/src/lib.rs`, `crates/pve-launcher/src/main.rs` (`folder_offline`), `scripts/mode.ps1`, `mods/PvEDirector/Scripts/{main.lua,features.lua}`, `mods/PvEDirector/README.md`, `mods/README.md`. **Delete `mods/PvEDirector/Scripts/upscale.lua`.**

**Behaviour:** `pve_mod_init` reads the project folder from `<dll_dir>/pveproject.txt` (one line, `Z:/.../Marauders-PvE/`), then watches `MainPlayerController_C:ReceiveTick` and `MM_CoreMissions_C:ReceiveTick`; each event runs `Upscale::tick(self, Instant::now(), root/config/ai_tuning.txt)`.

- [ ] **Step 1: Failing tests.** `lib.rs`: `init_without_project_file_refuses`; `tick_event_applies_settings` (temp root + fake: one event sends the sharpen command). Launcher: `mod_files_get_project_path` (after `folder_offline`'s mod copy, `Mods/PvEMod/dlls/pveproject.txt` holds `wine_path(root) + "/"`) and `missing_mod_dll_is_reported` (no `main.dll`/`pve_mod.dll` in `mods/PvEMod/dlls` → message `PvE mod not built: run scripts/build-mod.sh`). Pull the copy step into a function taking paths if needed to test it.
- [ ] **Step 2:** `cargo test -p pve-mod -p pve-launcher --offline`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement**, add the same `pveproject.txt` line to `mode.ps1`, then delete `upscale.lua`, its three lines in `main.lua` (the `require("upscale")` call) and rename the profile label `C(upscale/voice)` to `C(voice)`. The four switches stay in `features.lua` and `tuning.lua`: Lua only shows and saves them; change their comments to `applied by pve-mod`.
- [ ] **Step 4:** `cargo test --workspace --offline` passes; `python3 scripts/luacheck.py mods/PvEDirector/Scripts/main.lua` is clean; `git grep -n 'require("upscale")'` is empty.
- [ ] **Step 5: Verify in the game (ask the user first).** `scripts/build-mod.sh`, start, in a raid open F10 and set Sharpen to 1.0, then 0; set Render scale to 70, then 0; quit.
  Run: `grep "upscale" backend/last_game.log`
  Expected: `upscale: r.Tonemapper.Sharpen 1`, `... 0 (the game's own again)`, `upscale: r.ScreenPercentage 70`, restore line. No `ArgCount` line repeating. Picture visibly changes (user's judgement). A change applies within about 2 s (F10 saves after a short delay).
- [ ] **Step 6: Commit** (one commit, Rust wiring and Lua deletion together) `mod: upscaling moves from Lua to Rust`.

### Task 6: Name-to-address list

Spec: "write out every reflected native function with its address (relative to the exe base) and the exe hash". Later ports need it.

**Files:** Create `native/pve-bridge-cpp/src/dump.cpp`. Modify `dllmain.cpp`.

- [ ] **Step 1:** If `<project>/bridge/dump_functions.txt` exists at the first watched event, delete it and write `<project>/bridge/functions.tsv`: a header line with the exe's SHA-256, then `full function name \t address - module base (hex)` for every native `UFunction` (`UObjectGlobals::ForEachUObject`, `GetFunc`). Skip functions whose pointer lies outside the exe.
- [ ] **Step 2:** `scripts/build-mod.sh` succeeds.
- [ ] **Step 3: In the game (ask the user first;** can share Task 5's session). Expected: thousands of lines including `/Script/Engine.KismetSystemLibrary:ExecuteConsoleCommand`; the hash equals `sha256sum` of the game's exe.
- [ ] **Step 4: Commit** `mod: dump reflected function addresses`.

---

**Added after this plan was written:** `upscale.lua` has an `UNLIMITED_FPS` setting (`t.MaxFPS 0`, sent again when the
game puts its cap back). The Rust port must keep it; `scripts/test_upscale.lua` shows the behaviour.

## Order of later ports

Each gets its own short plan. Smaller and self-contained first; bots, rivals and the minimap last.

| Stage | Ports | Bridge grows by |
|---|---|---|
| 2B | Lobby tab buttons: `pvemenu`, `quit`, `gamesettings` (all search `MM_CoreMM_TabBtns_C`) | read/write property; a widget registry fed by `Construct`/`Destruct` events; click events |
| 2C | Login and overlay: `guild`, `lobbylabel`, `mappick`, `pveregion`, `pvesocial` | arrays and structs |
| 2D | Stash and inventory: `invsync`, `invqol`, `invkeys`, `lobby` | |
| 2E | Title and launch: `splash`, `launch`, `loading`, `crewlobby` | post-call events |
| 2F | Small raid systems: `climb`, `headfit`, `tiers`, `impactsound`, `hitzones`, `nodeodds`, `fov`, `recoil`, `selfcare`, `keys`, `levelprops`, ... | hooks on native functions |
| 2G | Settings and UI: `tuning`, `features`, `ui`, `hints` (ends the two copies of defaults) | |
| 2H | Mid-size: `loadout`, `space`, `missions`, `hire`, `crew`, `defuse`, ... | |
| 2I | `bots`, `rivals*`, `minimap`, then `main.lua` itself | |

**The menu freezes (135-180 ms)** come from repeated searches by many menu modules, so they shrink stage by stage and end only after 2E. The registry in 2B is the fix: the bridge reports each widget's `Construct` and `Destruct` (seen going through `ProcessEvent` in `native/cppmod-spike/spike2-observations-2026-12-23.log`), and Rust keeps the live ones instead of searching. After each menu stage, compare `bridge/profile.txt` in the lobby. Lua modules that `require` each other (`lobbylabel` → `mappick`, `guild`; `quit` → `pvemenu`) move together.
