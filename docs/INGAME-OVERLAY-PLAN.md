# In-game overlay plan — one keybind, one surface, F-keys gone

User goal (2026-12-24): the scattered F-key functions ("the f9 and other f key functions",
"how much AI options") come OUT of the mod's keybinds and INTO one in-game overlay behind
one keybind combination that can control everything. User decisions: the host is the GBE
overlay, built from the `Detanup01/gbe_fork` source, and we maintain our own build for
this project; the game only ever runs as a Windows DLL under Proton, so the Windows build
path is the normal path, not an exotic one.

## Inventory as-is (grepped 2026-12-24, mods/PvEDirector/Scripts)

F-keys (retire into the overlay):
- **F8** (splash.lua): auto-raid drive.
- **F9** (main.lua): debug toggle (splash.lua carries an F9 handler too).
- **F10** (main.lua): AI tuning panel — reads/writes `config/ai_tuning.txt`; the launcher's
  AI-options panel writes the same file (launcher.pyw ~1439), so the launcher and the
  in-raid panel already share one config contract.
- **F11** (main.lua): crew menu.

Keep as-is: **Enter** (title-drop door), and the letter QoL hotkeys — H/G crew hold/go,
N/M/B minimap, K/J inventory move/discard, F/R defuse, pity-bots key — because those are
in-raid *actions*, not settings.

Pre-launch options (raid conditions/length/gate, female share, window mode, skip intro, …)
stay in the launcher GUI + their config files.

## Decision + contract

- Host: extend the GBE overlay from `third-party/gbe_fork_src` (source clone, gitignored;
  `overlay_experimental` present). Own build maintained for this project.
- One keybind combination opens the page (the emu's SHIFT+TAB; configurable if the source
  allows).
- The page hosts the merged surface: AI tuning, debug toggle, crew menu, raid conditions /
  length / gate, auto-raid, upscaler settings (T9), and friends.
- Contract: the page writes the SAME `config/*.txt` + bridge files the mod/launcher already
  read; the mod reacts through its existing config reads. The emulator never learns raid
  logic — it hosts a settings UI; no new cross-binary coupling.
- F8/F9/F10/F11 handlers retire into the overlay; Enter + letter hotkeys stay.
- Launcher GUI stays pre-launch only (identity / server / package); overlay = live toggles.

## Build lane

The game loads a Windows steamclient64.dll under Proton, so our build must be a Windows
DLL. The fork ships Win + Linux premake scripts. Lane order: build the stock release DLL
from source as a baseline on this PC (cross-toolchain attempt first; if MSVC-only code
resists, record it honestly and reassess — never a dodge), then add our page on top, then
point the launcher's GBE swap at our build instead of the release's.

## Build feasibility (checked 2026-12-24)

- `premake5.lua` confirms linux-host → windows-target is a SUPPORTED path: the gmake
  action with MinGW compiles everything static, and the script even runs protoc under
  `wine` when host=linux / target=windows.
- The heavy part is the dependency pile that must be cross-built for the Windows target
  first: libssq, curl, protobuf + ~50 abseil libs, zlib, mbedtls, opus, portaudio, SDL3,
  and the overlay trio (ingame_overlay + System + mini_detour). `build_win_premake_deps.bat`
  is the Windows deps script; on a Linux host the deps need a cmake cross-build with a
  MinGW toolchain file.
- Toolchain on this PC: NO mingw-w64, NO premake5, and `sudo` needs a password → system
  pacman install is a user action, not agent-runnable. User-level path instead: portable
  toolchain under `third-party/` (gitignored). No sudo needed.
- **Acquired + proven 2026-12-24.** WinLibs 16.2.0 package (`third-party/mingw64`) turned
  out to be a WINDOWS-host toolchain — its own .exe binaries run under wine (the brief
  wine window the user saw). What we use from it is the TARGET side only:
  `x86_64-w64-mingw32/{include,lib,bin}` headers, crt objects and import libs. The
  compiler is this PC's native **clang + lld**: proven with
  `clang --target=x86_64-w64-windows-gnu -shared ... -isystem $M/include -B $M/bin
  -L $M/lib -L <gcc/16.2.0 dir> -fuse-ld=lld -lkernel32` → `smoke.dll: PE32+ DLL`
  (`third-party/dl/smoke.c`). premake5 5.0.0 (linux) at `third-party/premake5/premake5`
  satisfies the repo's `require("premake", ">=5.0.0-beta8")`.
- Lane order therefore: clang+target-files toolchain (DONE) → deps cross-build (the long
  part: curl, protobuf+abseil, zlib, mbedtls, opus, portaudio, SDL3, libssq, overlay trio)
  → stock Windows DLL baseline (must behave identically to the release DLL we run today)
  → our options page on top → launcher GBE swap points at our build.
- Deps cross-build progress + our maintained-build fixes (all inside the gitignored
  clone; dep archives come from the fork's own `third-party/deps/common` submodule,
  cmake+7za from `third-party/deps/linux`):
  - installed: libssq, zlib, mbedtls, curl, **protobuf** (first dep fully installed).
  - toolchain appends `CMAKE_C{,XX}_FLAGS` instead of seeding `*_INIT`: deps may pass
    their own `-DCMAKE_CXX_FLAGS` (the overlay trio passes `-include sys/stat.h
    -fpermissive`), which wipes `*_INIT` entirely and leaves the compile without the
    mingw include dirs (`sys/stat.h` not found at try-compile).
  - overlay trio (`System`, `mini_detour`): `CMAKE_CXX_EXTENSIONS OFF` → `ON`. Strict
    `-std=c++17` (`__STRICT_ANSI__`) breaks the mingw-w64 headers under clang:
    `<string>`→`<cwchar>`→`wchar.h`→`corecrt_wconio.h`→`sec_api/wconio_s.h` hits
    `size_t`/`va_list` before they are declared. Proven by bisecting the exact failing
    make command (`-std=c++17` vs `gnu++17`; captured in
    `third-party/dl/system_string_cmd.txt`), not guessed.
  - mingw include dir case aliases (MSVC-style capitalized includes; Linux FS is
    case-sensitive): `Windows.h`→`windows.h`, `TlHelp32.h`→`tlhelp32.h` symlinks in
    `third-party/mingw64/x86_64-w64-mingw32/include/` (re-fetchable dir; re-create on
    toolchain re-download).
  - `System` dep source one-liners (extracted tree; re-apply if re-extracted):
    `DotNet.hpp` +`#include <cstdint>` (int32_t used without it under clang),
    `Library.cpp` `GetSymbol` explicit `(void *)` cast (clang 23 `-fpermissive` still
    rejects FARPROC→void*), `System.cpp` `(DWORD)(uintptr_t)` on the HANDLE→DWORD cast.
    All 13 TUs then syntax-check clean before relaunch.
  - `midlbase.h`: EMPTY stub in the mingw include dir. Windows SDK header mingw-w64
    does not ship; the overlay's `SimpleWindowsGamingInput.h` includes it but only
    uses `MIDL_INTERFACE`, which mingw's own `rpcndr.h:855` already defines. TU
    syntax-checked clean with the stub before relaunch. Re-create on toolchain
    re-download (same as the case-alias symlinks).
  - overlay `DX12Hook.cpp`: `DWORD waitResult` hoisted above the `goto cleanup`
    group with a `WAIT_OBJECT_0` sentinel (clang C++ forbids jumping over an
    initialized declaration; the `cleanup:` label never reads it). TU
    syntax-checked clean with the build's own `includes_CXX.rsp` (pass it as
    `@file` — shell-expanded quotes break the paths) before relaunch.
  - zlib: `ZLIB_BUILD_SHARED=OFF` + `ZLIB_BUILD_TESTING=OFF` (emu links only libzs.a;
    skips the .rc/windres target and the coverage tests).
  - protobuf: libatomic fallback disabled (its branch hardcodes a `libprotobuf`
    link that breaks configure order under clang cross; mingw has builtin atomics).
  - windres shim (`third-party/dl/windres-wrapper`) runs the package's windres.exe
    under wine for any remaining .rc files; cmake RC compiler points at it.
  - C++ header order verified by direct compile (`third-party/dl/smoke.cpp` →
    smoke_cpp.dll): C++ stdlib wrappers use `#include_next`, so the C++ dirs must
    precede the C include dir; C flags keep the C dir first. Both flag sets live in
    `cross-win-toolchain.cmake`.
  - abseil: dropped `$<$<BOOL:${LIBRT}>:-lrt>` from `absl/base/CMakeLists.txt`
    (under `build/deps/win/gmake/protobuf/build64/_deps/absl-src/`). Under cross,
    `find_library(LIBRT rt)` finds the HOST linux `/lib/librt.a` (our toolchain sets
    `FIND_ROOT_MODE_LIBRARY ONLY` but leaves `CMAKE_FIND_ROOT_PATH` empty, so ONLY has
    no root to apply), and the Windows-target lld then fails with
    `unable to find library -lrt` on the `protoc-gen-upb*` host exes. The tree is
    FetchContent-downloaded: if `build64` is ever wiped, re-apply this one-liner.
- Exact deps resume command (repro; the build blocks in premake5-deps.lua are gated by
  the arch option, so omitting `--64-build` silently no-ops in ~11ms):
  `../premake5/premake5 --os=windows --file=premake5-deps.lua gmake --64-build
  --custom-cmake=<clone>/third-party/deps/linux/cmake/bin/cmake
  --custom-extractor=<clone>/third-party/deps/linux/7za/7za
  --cmake-toolchain=<clone>/cross-win-toolchain.cmake --all-build`
  (`<clone>` = the gitignored `third-party/gbe_fork_src` clone; the deps/linux cmake+7za
  live INSIDE the clone, and premake does not validate `--custom-cmake`/`--custom-extractor`
  paths, so a wrong path only fails later at `sh`.)
- Stock Windows DLL baseline recipe (deps done, this is the next step):
  `../premake5/premake5 --os=windows gmake --cc=clang --genproto` then
  `PATH=<repo>/third-party/dl/crossbin:$PATH make -C build/project/gmake/win steamclient_experimental`.
  - `--cc=clang` selects premake's clang toolset; the generated Makefiles invoke plain
    `clang`/`clang++`, so `third-party/dl/crossbin/{clang,clang++}` PATH wrappers inject
    the cross-target + mingw-include flags (C order in `clang`, C++ order in `clang++`,
    mirroring `cross-win-toolchain.cmake`).
  - `--genproto` runs `install64/bin/protoc.exe` under wine (script auto-wraps on
    linux hosts); it needs the mingw runtime DLLs deployed beside it:
    `libstdc++-6.dll`, `libgcc_s_seh-1.dll` (from `third-party/mingw64/bin/`) and
    `libwinpthread-1.dll` (from `third-party/mingw64/x86_64-w64-mingw32/bin/`) copied
    into `build/deps/win/gmake/protobuf/install64/bin/`.
  - The DLL the launcher swaps today is `steamclient64.dll` from the
    `steamclient_experimental` project (pve-launcher main.rs copies it from
    `release/steamclient_experimental/` and points prefix `SteamClientDll64` at it);
    that project is the baseline target.
  - Pass `config=release_x64` to make: a bare project target defaults to
    `debug_arm64`. Output lands at `<clone>/build/win/gmake/release/steamclient_experimental/`
    (the make error paths show it relative to the deeper obj dir, which is easy to
    misread as `win/gmake/release/...` from the clone root).
- **Stock Windows DLL baseline LINKED 2026-12-24.** Result:
  `build/win/gmake/release/steamclient_experimental/steamclient64.dll`, `file` =
  `PE32+ executable for MS Windows 6.00 (DLL), x86-64`, 23,385,600 B (release on
  disk: 22,596,008 B). Fixes needed to reach the link, all inside the gitignored
  clone (re-apply on re-clone; volatile trees noted):
  - `overlay_experimental/steam_overlay.cpp`: right after `#ifdef EMU_OVERLAY`,
    `#if defined(__MINGW32__) || defined(__MINGW64__)` → `#define
    _POSIX_THREAD_SAFE_FUNCTIONS 200112L` `#endif`. mingw's `time.h:304` hides the
    `localtime_r`/`gmtime_r`/`ctime_r` inline shims (which just wrap the `_s`
    functions) behind that guard, and the emu never defines a POSIX feature macro,
    so the non-`_MSC_VER` branch died with `localtime_r` undeclared at 4 sites.
    The guard is the narrowest lever: stdlib.h's only other gate is an additive
    `rand_r` macro; `_POSIX_C_SOURCE` would also move `_mingw.h`/`math.h`.
  - mingw include case alias: `DbgHelp.h`→`dbghelp.h` (`crash_printer/win.cpp`
    includes the MSVC-style capitalization). Same re-create-on-re-download rule
    as the other aliases.
  - `build/deps/win/gmake/sdl/install64/lib`: symlink `libSDL3-static.a`→
    `libSDL3.a`. premake wants `SDL3-static` on windows; our static SDL3
    cross-build installs plain `libSDL3.a` (verified a static ar archive — no DLL
    anywhere in the sdl build tree). Re-create after any deps rebuild.
  - `premake5.lua` hunks: (a) `-Wl,--exclude-libs,ALL` gated behind
    `os.target() ~= "windows"` — ELF-only ld flag, lld-COFF rejects it outright,
    and PE never exports static-lib symbols implicitly; (b) `common_link_win`
    OS-specific names lowercased (`ws2_32`, `iphlpapi`, `wldap32`, `winmm`,
    `bcrypt`, `dbghelp`, `xinput`, `gdi32`, `dwmapi`, `opengl32`) — lld's `-l`
    search is case-sensitive on Linux and mingw's files are lowercase (MSVC's own
    import libs are lowercase too, so Windows stays safe); (c) gmake-filtered
    `linkoptions` `-lwinpthread -luuid -lole32 -lsetupapi`: static winpthread
    resolves the mingw libstdc++ mutex/condition_variable references (incl.
    `pthread_cond_timedwait64` and `sched_yield`, proven with llvm-nm against
    `libwinpthread.a`), `uuid` provides the `FOLDERID_*` GUID data, `ole32`
    provides `CoTaskMemFree`, `setupapi` the `SetupDi*` enumeration. The `vs`
    action is untouched by all three hunks.
  - crossbin wrappers now `exec /usr/bin/clang[++]` by absolute path: a PATH
    lookup resolves back to the wrapper itself (it's first on PATH) → infinite
    exec recursion → E2BIG "Argument list too long".
- **Live-verified 2026-12-24 ~03:58.** Launcher swap landed first (`gbe_dll_src`
  prefers our build, falls back to the release): `pve-launcher run` booted the game
  with our DLL. Evidence: prefix `steamemu/steamclient64.dll` = 23,385,600 B (ours),
  wine log shows `[S_API] SteamAPI_Init(): Loaded 'C:\steamemu\steamclient64.dll'
  OK.`, log still growing at check time, and the user confirmed they were in the
  game. Gotcha: host `pgrep` cannot see the wine game PID (pressure-vessel PID
  namespace) and `xdotool search` found no window — liveness came from user
  testimony + log growth, not process search.
- Import-surface parity vs the release DLL (`llvm-objdump -p` diff): ours adds the
  `api-ms-win-crt-*` API sets (native on Win10+/Proton — no deployment needed) and
  `dxgi.dll`; links `XINPUT1_3` where the release links `XINPUT1_4`. All system
  DLLs; the xinput variant is noted, revisit only if gamepad input misbehaves at
  playtest (mingw ships `libxinput1_4.a` if a switch ever becomes necessary).

## Options-page contract (extracted 2026-12-24 from the mod Lua)

- Host: the GBE overlay's ImGui surface (`overlay_experimental/steam_overlay.cpp`).
  Its stock "Global Settings" window is minimal (username / language / save); our page
  rides the same overlay keybind as an additional window/section.
- PROJECT root: the mod resolves the install folder via `require("pveproject")` — a
  GENERATED, uncommitted file in `mods/PvEDirector/Scripts/`, written by the Rust
  launcher (`main.rs:584`, `return "<wine path>"`) or `scripts/mode.ps1` on Windows.
  The page must resolve the root the same way (read that generated file / an
  equivalent bridge), never hardcode.
- Config surface the page writes (the mod reacts through its existing reads; the DLL
  hosts settings UI only, no raid logic):
  - `config/ai_tuning.txt` — AI tuning values (F10 panel; the launcher AI panel shares
    the file; settings are addressed like `Crews:BARON`, `Spawns:CREW_SIZE.2`).
  - `config/ai_presets.txt` — user presets.
  - `config/settings_schema.json` — the machine-readable schema that drives the F10
    menu; the page renders from this same schema (one source of truth for controls,
    ranges, defaults) instead of duplicating control lists.
  - `config/raid_length.txt`, `config/gate_time.txt`, `config/female_share.txt` —
    raid conditions (single-value lines; LENGTH/GATE are named lists in tuning.lua).
  - `config/skip_intro.txt` — splash skip.
  - `bridge/auto_play.txt`, `bridge/auto_raid.txt` — one-shot action flags
    (auto-raid reads `bridge/auto_raid.txt` at `splash.lua:958`; consumed + removed).
  - Upscaler: T9 cvars (upscaling, sharpen, render scale, motion blur — `main.lua:702`
    compares them once a second); the page sets the same cvars the F10 upscaler path
    uses.
- After the page covers F8 (auto-raid), F9 (debug), F10 (AI tuning), F11 (crew), those
  handlers retire; Enter and the letter QoL hotkeys stay.

### Options page v1 (linked 2026-12-24)

- Canonical source is TRACKED at `third-party/gbe_overlay_page/marauders_options.{h,cpp}`
  (the clone is gitignored). After a re-clone: copy both files into
  `<clone>/overlay_experimental/` (the premake `overlay_experimental/**` glob picks them
  up on regenerate), then re-apply the two-hunk hook in `steam_overlay.cpp`:
  `#include "marauders_options.h"` beside the other `dll/` includes, and
  `marauders_options::Render();` as the first statement inside the main overlay window's
  `if (ImGui::Begin(windowTitle...)) {` block (~line 1937) so the page rides the overlay
  keybind.
- v1 scope: raid conditions (raid length / gate time / female share — the same
  single-value `config/*.txt` lines tuning.lua's writeLine uses), skip-intro checkbox
  (presence = skip), arm-auto-raid one-shot (`bridge/auto_raid.txt`), and AI preset
  apply from `config/settings_schema.json` presets (writes `config/ai_tuning.txt` as
  `id=value` lines). Project root resolved at runtime from the generated
  `pveproject.lua` beside the host exe's `Mods/` dir — the mod's own contract, no
  hardcoding.
- Gotchas proven the hard way: the project's imgui (dep `ingame_overlay`, 1.92.9) is
  the C API inside `namespace ImGui` — `Combo`, not a `ComboBox` wrapper; CRT streams
  take the UTF-8 byte path (wine paths here are ASCII), wide conversion only for
  `GetFileAttributesW`/`DeleteFileW`.
- Still open after v1: upscaler cvars (T9 path), crew/debug menu surfaces, schema-driven
  per-setting rows beyond presets, F-key handler retirement in the mod Lua.

### Overlay enable door + diagnostics (2026-12-24)

- The overlay is OFF by default: `dll/dll/settings.h` sets `disable_overlay = true`, and
  the parser only flips it from `[overlay::general] enable_experimental_overlay` in
  `steam_settings/configs.overlay.ini` (settings_parser.cpp:1659). Without that ini the
  overlay — and our page riding it — never activates, with ANY DLL. Proven by isolation
  boots: the stock release DLL also shows nothing on shift+Tab without the ini.
- The launcher's stock-restore path `rmtree`s the whole `steam_settings` dir on game
  exit/recover (crates/pve-launcher `folder_online`), so a one-time hand-written ini is
  wiped. `gbe_steam` now writes `configs.overlay.ini` on EVERY boot — the door is part
  of the launcher, not a leftover file.
- Toggle combo default is SHIFT+TAB; the `ingame_overlay` dep detects keys by polling
  key state, so taps may need holding.
- VERDICT (2026-12-24, decisive evidence pass): **the game never loads our
  steamclient64.dll in offline mode.** Proof: a debug build with a load-time marker
  global (base.cpp, `GBE_LOAD_MARKER.txt` written beside the DLL on load) plus
  `STEAM_LOG_*.log` was placed in BOTH candidate load paths (game `Binaries/Win64` and
  prefix `C:\steamemu`), the game booted and ran normally (UE4SS.log beating), and
  NEITHER marker NOR log appeared — while a release build's `strings` proves the logging
  code is in the binary. The game simply never dlopens steam_api64/steamclient64 offline,
  so the GBE overlay door is dead for this game regardless of ini/hotkey. The earlier
  "live-verified on our DLL" meant the DLL was present and swapped in, not executed.
- Consequence: the options page cannot ride the GBE overlay. The working door is the
  UE4SS C++ mod surface (native control plane, pattern already live-verified in this
  repo) with its own ImGui window — page v2 lanes there. The GBE swap + ini door-write
  stay in the launcher as harmless attribution; the diagnostic premake/base.cpp changes
  live in the gitignored clone and are noted above.

### UE4SS GUI-surface door test (2026-12-24) — blocked in this install

- Built `native/pveoptions_door/dllmain.cpp` (CI `cppmod-options-door.yml`, MSVC,
  imgui v1.89 statically linked — the exact version the shipped loader's internal
  imgui is built from, UE4SS d935b5b `deps/third/CMakeLists.txt`). The mod shares the
  loader's live context via the two exported bridge symbols
  (`get_current_imgui_context` / `get_current_imgui_allocator_functions`, verified
  present by objdump) and draws a gated floating window from `on_update()`.
  UE4SSProgram.hpp is NOT included (it drags polyhook headers CI lacks); the two
  statics are declared directly. Artifact ships at `mods/PveOptionsDoor/dlls/main.dll`.
- Live result: mod loads ("Starting C++ mod 'PveOptionsDoor'"), context shared, draw
  calls run from the 200 Hz program loop, game stays stable — but NO window appears on
  screen, and neither does UE4SS's own GUI window.
- Gate found and fixed: the ImGui render thread only starts with
  `GuiConsoleEnabled=1` + `GuiConsoleVisible=1` (UE4SSProgram.cpp:204-208); config
  shipped both 0. Flipped both + `GraphicsAPI=dx11` (opengl/GLFW is the fragile choice
  under wine). Render thread gate now open; still nothing visible.
- Verdict: UE4SS's DX11 GUI backend window never surfaces under Wineland in this
  install (no backend/window lines in UE4SS.log, clean wine stderr, no on-screen
  window; host xdotool is blind to game windows here so window-existence can't be
  confirmed either way). The C++ door's object-access surface still works for
  headless logic; the RENDER surface is the blocked part.
- Named open lane: "in-game UI door". Options: (a) deeper wine-side debugging of the
  UE4SS DX11 backend window creation; (b) ride the UMG widget surface the upstream mod
  already uses (Lua/UObject route, holding state per the away-from-Lua plan); (c)
  external surface (launcher egui GUI lane) for settings. Keep evidence-first; one
  decisive pass per theory, no fix-restart cycles.

### Theory (a) decisive pass (2026-12-24 ~04:36-04:40 CET) — DEFERRED, not closed

- The launcher's `run` re-stages the whole offline layout by itself (dwmapi.dll proxy +
  UE4SS.dll + the full Mods set incl. PvEDirector/PvEBridge/PveNativeSpike/PveSR + the
  repo's `config/UE4SS-settings.ini`); hand-staging the door mod is redundant but
  harmless. Fresh facts from this boot:
  - **UE4SS.log timestamps are UTC** (banner 03:36:54 UTC = 04:36:54 CET). Read the log
    against local time accordingly; an earlier "stale log" scare was this offset.
  - Live ini confirmed in the staged copy: `GuiConsoleEnabled = 1`,
    `GuiConsoleVisible = 1`, `GraphicsAPI = dx11`.
  - Door mod behaves exactly as the prior test: `Starting C++ mod 'PveOptionsDoor'`,
    `DOOR: PveOptionsDoor up, imgui context shared`, `DOOR: flag present, drawing
    floating window`; game stable at the splash.
- The shipped backend is **silent by design**: `GUI/DX11.cpp` logs nothing on device/
  swapchain creation success or failure; `GUI.cpp` only logs when the render thread
  gets a null debugging_ui. UE4SS.log can neither confirm nor refute popup creation.
- Visual observation was blocked this pass: the display was asleep (first full capture
  was black); after waking it with synthetic input the desktop showed the SDDM **lock
  screen** (the user is asleep) with the game running behind it. KWin exposes no D-Bus
  window list (no `windowList` method on `org.kde.KWin`), and host xdotool is blind to
  the sandboxed wine windows — no window-enumeration path exists while locked.
- The earlier "popup never appeared" negative evidence (door1/door2 shots) was a
  **letterboxed crop of the game window**, not a full desktop; a 1280x800 popup at
  (100,100) could never show in those crops. The absence was never actually proven.
- VERDICT: theory (a) is **deferred pending an unlocked session**. The only remaining
  decisive check is one full-desktop capture on an unlocked session with the game at
  splash/lobby; no further boot is spent on it before then. The game instance started
  for this pass was closed; the folder keeps the staged offline layout (the launcher
  re-stages on every run anyway).
- The lane moves to theory (c) meanwhile: the external egui surface is the only door
  that needs no compositor cooperation, and it rides the pending Rust GUI port (egui)
  lane. The options-page contract (same `config/*.txt` + `bridge/*` files) is
  door-agnostic and rides whichever door lands.

### Rust GUI port — `crates/pve-gui` (theory c carrier, in progress 2026-12-24)

- Contract lib first (`src/lib.rs`), mirroring `third-party/gbe_overlay_page/
  marauders_options.cpp` 1:1: raid length/gate/female-share writes, presence-based
  skip-intro, one-shot `bridge/auto_raid.txt`, schema-driven presets writing
  `config/ai_tuning.txt` (`id=value`, truncating). 5 unit tests green. Root is a
  parameter (the launcher's `config/game_path.txt` bridge), never hardcoded.
- egui window (`src/main.rs`, behind the `gui` feature, eframe 0.27) mirrors the C++
  page section-for-section; compiles clean and smoke-ran 8 s without crashing on this
  PC (window stack initializes; on-screen confirmation waits for the same unlock as
  theory (a), since the session locks overnight).
- Still open on the lane: Steam-identity section + Fika-style save/package picker +
  GBE toggles (they wait on the backend feeds: slice30 / h3 ws push), then the
  F8–F11 retirement in the mod Lua once a door is confirmed.

## Overlay lane RESOLVED — v4 MSVC CI carrier LIVE (2026-12-24 ~17:00)

The SHIFT+TAB in-game overlay is no longer blocked on the GBE emu overlay (dead upstream,
Detanup01/gbe_fork#652) nor on local cross-compiles. Verdict chain, in order:

1. **v1** (vendored `ingame_overlay` from the gbe fork): crashed the game during renderer
   detection — crash_2026_12_24_15_31_36.dmp; fault inside the v1 dll. Upstream #652 is the
   first sign of the same problem.
2. **v2/v3** (locally llvm-mingw C++ builds riding UE4SS): crashed the game **even fully
   idle** — three dumps (15_43_40 / 15_47_46 / 15_50_58), identical execute-AV signature
   0x14c0dd0 in no module; the noop-idle DLL proved mere presence of the llvm-mingw-built
   C++ DLL is fatal, while MSVC-built mods (door) and C-style llvm-mingw mods (PveSR/
   PveNativeSpike) coexist fine. Root-caused far enough: toolchain emits Itanium mangling,
   shipped UE4SS.dll exports MSVC names; the runtime-GetProcAddress bridge fixed linking but
   NOT the crash. Decided not to chase further — carrier pivot.
3. **Door-only soak** passed 3.5+ min to lobby with stable frames and the door tab drawing —
   the game + UE4SS + MSVC C++ mods are healthy without the overlay.
4. **v4 carrier**: overlay source rewritten to the door's exact proven MSVC shape
   (`native/pveoverlay/dllmain.cpp`: real UE4SS headers, linked `register_tab`, widgets-only
   tab page, `GetAsyncKeyState` SHIFT+TAB edge poll with 400 ms debounce, no keyboard hook)
   and built by `.github/workflows/cppmod-pveoverlay.yml` — MSVC on windows-latest, same
   recipe as the door workflow (UE4SS v3.0.1 release DLL → dumpbin def → lib; RE-UE4SS at
   d935b5b; imgui v1.89). CI green, artifact `pve-overlay` (PveOverlay.dll).

Live at 17:01 CET: UE4SS logs `Starting C++ mod 'PveOverlay'`; `bridge/pveoverlay.log` shows
`dll attached` / `mod door alive (on_unreal_init)` / `tab registered`; game stable at the main
menu with door + overlay + all prior mods on; no new crash dumps; the **`Marauders Overlay`
tab is present in the UE4SS Debugging Tools tab bar** (verified by pixel-scan of a capture).

Remaining proof (one step): UE4SS draws a registered tab's CONTENT only while it is the
selected tab (`GUI.cpp:204` `BeginTabItem` gate), so the panel render + the SHIFT+TAB show/hide
toggle need one tab-selection click. On this KDE, ydotool **keyboard** injection lands
(proven: SHIFT+TAB toggled the UE4SS window), but **absolute** pointer moves do not land
(verified by cursor-visible captures; relative moves move the cursor, physical mouse works —
the user selected the door tab the same way). Once the tab is selected, `render_page` logs
`gate present, drawing` and the SHIFT+TAB toggle line, and the panel widgets draw inside the
tab page.

## Sequencing

First live-boot test of `pve-launcher` (game closed) → overlay build lane. Everything
else (GUI port, social rail) keeps its own slot on the board.