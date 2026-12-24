# T9 Luma build findings (2026-12-24, agent + sub-session 1c260111)

## Source + patch state (banked)
- Base clone: `third-party/Luma-Framework/` (gitignored), upstream `Filippi/Luma-Framework`
  (double p; the single-p `Filippi` spelling in the SoH submodule pin + RenderPilot manifest is
  the dead one that caused every 404).
- Clone sits on the SoH submodule-pinned base `8f91e149` + the five SR patches applied via
  `git am` (HEAD `c05db66` "Unreal Engine: Super Resolution Sharpness setting for FSR").
  Patches also committed in-repo at `third-party/luma-patches/`.
- Submodules (reshade, DKUtil, safetyhook, zydis) are live public repos, NOT yet initialized.

## Prebuilt carrier (LIVE) — first-measurement path
- `matteo-pacini/LumaSongOfHorror` v1.2.0 release ships the full patched bundle:
  `Luma-Unreal Engine.addon` (10.2 MB prebuilt UE addon from the patched fork), `dxgi.dll`
  (ReShade renamed = proxy door), `d3dcompiler_47.dll`, `libxess.dll` + `libxess_dx11.dll`,
  `Luma/` shader mounts incl. UE4-specific `Luma_MotionVec_UE4_Decode.hlsl`.
- Downloaded to `third-party/Luma-Framework/dist/` (gitignored); extract under `dist/extracted/`.
- Filippi's own `Luma-Unreal_Engine.zip` (~126 MB, tags latest-89x) exists per earlier probes, but
  the releases API flaps (intermittent 404s on both list and per-tag endpoints); the SoH zip is
  the reliable carrier and is strictly better (patched build).

## Load door
- Shipping format (package.ps1 + zip layout): `dxgi.dll` proxy + `.addon` at root + `Luma/`
  mount, next to the game exe.
- Repo's UE4SS door is a `dwmapi.dll` proxy (`tools/ue4ss/dwmapi.dll` + UE4SS.dll, deployed by
  pvemode.py) — a different slot; coexistence plausible. Before deploying: confirm the game bin
  has no existing `dxgi.dll`; deploy must be removable (no existing file = clean undo).

## Cross-build toolchain (rebuild lane — fallback only)
- This box HAS clang + clang-cl, lld-link, ninja; NO msbuild/dotnet/cmake/xwin/mingw-w64.
- vcxproj targets the v145 MSVC toolset; SR SDKs (FidelityFX, NGX, XeSS, NVAPI, WDK) are
  vendored in-tree; only the four submodules are missing.
- Toolchain RESOLVED 2026-12-24: the portable llvm-mingw toolchain in-repo
  (`~/Projects/marauders/toolchain/llvm-mingw-20261215...`, clang 23.1.8, target
  x86_64-w64-windows-gnu) HAS d3d11.h/dxgi.h AND `wrl/client.h` in its sysroot — the WRL blocker
  was only about wine's headers, not this toolchain. `native/build.sh` already codifies it as the
  compiler fallback. The rebuild lane compiles HERE: a self-authored UE4SS native SR mod (WRL and
  raw pointers both available; FSR/FSR4/XeSS SDKs vendored in the Luma clone), or even the patched
  Luma source via its clang-oriented patch 0001.
- First-measurement prebuilt door stays retired (Denuvo-hostile across relaunches, above).

## UnityUpscalerBridge verdict (user hypothesis 2026-12-24)
- README verified live: finds a Unity game's AA step and hands it to OptiScaler; works on games
  that only ship TAA; needs Unity 2019+ with a BepInEx/ASI loader.
- The PATTERN (find the AA step → hand it to an upscaler, even when the game ships none) is
  exactly our gap and is vindicated. But the implementation is welded to Unity's managed render
  pipelines (HDRP/URP/built-in); UE has no such layer — adapting = writing the UE-side hooks from
  scratch.
- The UE-side twin already exists and is further along: Luma (hooks DX11 generically) + this
  prebuilt patched UE addon. Verdict: do not adapt the Unity bridge; deploy Luma.

## Door trial verdict (2026-12-24, live boot cycle)
- Boot 1 (full prebuilt Luma set): tolerated, lobby rendered, but NO ReShade/dxgi log anywhere →
  the proxy was silently skipped; image unchanged.
- Adding a `d3d11.dll` proxy variant (dxgi binary renamed): boot crash, exit 66. Removed.
- Adding `d3dcompiler_47.dll` at game-dir root: boot crash (UE dialog). Removed.
- Relaunch with the original set: still crashed (exit 3) → crashes tracked relaunch cycles, not
  the extra files.
- Stock boot (all Luma files staged out to `dist/staged/`): boots fine to title/lobby.
- Denuvo Anti-Cheat runtime logs written exactly on the crashed boots; payload obfuscated, not
  readable.
- Verdict: the drop-in ReShade-proxy door is unreliable/hostile on this machine across relaunches;
  stock is always safe. The Luma ROUTE stands, but the carrier shifts to our proven UE4SS native
  door (dwmapi proxy, Denuvo-tolerated): build the UE-side SR integration as a UE4SS native mod —
  the five SR patches are the exact hook spec. The rebuild lane (MSVC toolchain; clang-cl blocked
  by missing WRL headers) becomes primary.

## Scaffold pointers (for the UE4SS native SR mod build)
- UE4SS native ABI headers: `references/ue4ss-re-src/UE4SS/include/Mod/CppUserModBase.hpp`
- Live native-door proof: `native/cppmod-spike/` (built DLL + observation log; widget hooks fired
  in the lobby through the Denuvo-tolerated door)
- Build recipe pattern: `native/build.sh` (portable llvm-mingw fallback line)
- Hook spec: `third-party/luma-patches/0001-0005` + the UE integration
  `third-party/Luma-Framework/Source/Games/Unreal Engine/main.cpp`
- FSR/FSR4/XeSS SDKs vendored in the Luma clone (in-tree per sub-session recon)
- Load door: existing UE4SS dwmapi-proxy deployment (same slot the spike loaded through)

## Next steps
1. Scaffold + build the UE4SS native SR mod (render-res setting, upscale-below-output-res,
   sharpness RCAS per the patch spec) with the portable llvm-mingw toolchain.
2. Load through the UE4SS door, boot to lobby, screenshot-verify; measure in-raid alongside the
   lane-1 raid verify (FPS + screenshots with mod off/on).
3. Keep the prebuilt ReShade-proxy door retired; stock remains the safe fallback at all times.

## Built-in cvar path LIVE-VERIFIED 2026-12-24 (the vanilla-parity baseline under the SR mod)
- The upstream mod already ships the engine's OWN upscaling surface (`mods/PvEDirector/Scripts/
  upscale.lua`, #628): `r.ScreenPercentage` (render scale 50-100), `r.TemporalAA.Upsampling`
  (TAAU — UE 4.26 upsamples the resolution scale inside TAA), `r.Tonemapper.Sharpen` 0-2,
  `r.MotionBlurQuality`. Upstream tested in game 2026-12-05: TAAU at 67% clean where the game's
  plain spatial upscale speckled; sharpen 0.8 crisped native. Console-only, no third-party files,
  Denuvo-safe by construction.
- Saved settings live in `config/ai_tuning.txt` (tab-qualified `Features:ID=value` lines, written
  by the F10 Features tab / launcher SETTINGS page; the mod re-asserts changed values once a second).
- Set `Features:RENDER_SCALE=67`, `Features:TAAU=1`, `Features:SHARPEN=0.5` (TAAU had been saved 0)
  and relaunched via `pvemode.py direct-run`. UE4SS.log (guest clock = UTC, host = CET+1) shows all
  three applied this boot: `upscale: r.ScreenPercentage 67 / r.TemporalAA.Upsampling 1 /
  r.Tonemapper.Sharpen 0.5`. Game booted clean to title; capture `capture/sr-67-taaU-lobby.png`.
- Consequence for the SR mod: the cvar knobs are the game's own and stay vanilla; the native mod's
  job is the layer the engine lacks — a real FSR-class upscale pass (EASU/RCAS on the below-native
  buffer) with the presets' quality, i.e. exactly what Luma's UE integration adds over TAAU.

## PveSR door bisection 2026-12-24 — exe IAT patching is the crash cause, not the door
- PveSR (native SR mod, increment 1) built locally with portable llvm-mingw (clang++, `-static`
  C++ runtime so the DLL needs only msvcrt+kernel32 like the spike; UE4SS ABI carried as a local
  inline copy of CppUserModBase.hpp because MSVC-mangled RC_UE4SS_API symbols cannot link from
  libc++ on this PC; GUI/Input headers stubbed — the real ones drag MSVC-only STL + ImGui).
- Boot A (IAT patch of the exe's GetProcAddress slot ACTIVE): UE4SS "Failed to load dll ... 0x7e"
  first build (missing libc++.dll — fixed by -static); second build with the patch: FATAL ERROR +
  crash_2026_12_23_23_48_27.dmp; wine trace shows repeated EnumProcessModulesEx right before the
  fault = Denuvo AC scanning modules after the exe's import table was touched.
- Boot B (patch gated off behind bridge/pvesr_iat_on.txt): mod loads (pvesr.log: attached + gated
  off), game renders ~54 fps, upscale cvars applied, NO new dump. Door verdict: UE4SS native door
  loads and runs PveSR; patching anything inside the game exe is hostile (matches the Denuvo
  kill-class memory: loader-loaded DLLs tolerated, exe patches die).
- Next capture door candidates that never touch the exe: inline hook inside DXVK's d3d11.dll
  (system module, not scanned like the exe), or UE-side object access via the proven ProcessEvent
  callback vectors to reach the renderer; decide by one boot cycle each.

## PveSR ABI verdict + MSVC CI fix + hook retest 2026-12-24 (night)
- The exit-5 boots were NOT the d3d11 inline hook: the hook-OFF boot also crashed after
  "mod door alive" (crash_2026_12_23_23_59_53.dmp); the 23:57/58/59 crash trio all had PveSR
  registered. The clean ~54 fps boot predates registration.
- The two newest UE4CC crash folders (host 00:28/00:29 = guest 23:28/29) carry a
  Luma-Unreal Engine -> MSVCP140 null-read stack via dxgi, and ReShade.log's mtime matches:
  those are the retired ReShade/Luma carrier era, separate from the PveSR era. No Luma files
  exist on disk now.
- Root-cause class: shipped UE4SS v3.0.1 is MSVC-built (`StringType` = MSVC `std::wstring`,
  48 B layout). The local llvm-mingw/libc++ build has a different `std::wstring` layout (plus
  b35c8f2 vs shipped-vintage header drift), so the loader misreads members/virtuals after
  on_unreal_init -> access violation. Same class NATIVE-CONTROL-PLANE.md already rejected for
  hand-rolled shims; the hook was never the culprit.
- Fix: `.github/workflows/pvesr.yml` mirrors cppmod-spike.yml (v3.0.1 release zip + RE-UE4SS
  sources at d935b5b, the exact shipped SHA + ModByDaylight/UnrealFramework pseudo-headers with
  the TArray patch + imgui v1.89/TextEditor + MSVC cl). CI green in 45 s (run 51469394791);
  artifact deployed as mods/PveSR/dlls/main.dll; imports mangled
  `??0CppUserModBase@RC@@QEAA@XZ` from UE4SS.dll = ABI pairing with the loader.
- Verified boot (hook OFF): UE4SS.log "Starting C++ mod 'PveSR'"; pvesr.log door alive; ~56 fps
  under the 60 frame cap; NO new dump. Verified boot (hook ON): plus "PVESR: inline hook on
  d3d11 D3D11CreateDevice OK"; still clean, NO dump.
- Open gap: the game's D3D11CreateDevice call fires before the on_update hook install, so no
  capture line yet. Increment-2 door candidates: hook at d3d11 load time via
  LdrRegisterDllNotification from DllMain, or the swapchain Present route (swapchain ->
  GetDevice yields both pointers at present time, which the FSR pass needs anyway).

## Early-capture attempts inc 1.5/1.6 2026-12-24 (night) — both crash at RHI init; door parked
- inc 1.5 (hand-rolled 5-byte E9 trampoline, hooked from DllMain before RHI init): hooks
  install clean, but the first real D3D11CreateDevice call jumps to garbage
  (EXCEPTION_ACCESS_VIOLATION 0xfffffffffbabbaf5, host 01:12:51) — the copied 5 bytes span
  a rel32 branch inside DXVK's export prolog. The inc-1 hook-on boot survived only because
  its hook installed AFTER the sole creation call had already fired.
- inc 1.6 (vendored MinHook, TsudaKageyu/minhook, MIT, instruction-boundary safe): both
  MinHook hooks live from DllMain; still crashes before on_unreal_init (host 01:17:28,
  EXCEPTION_ACCESS_VIOLATION writing 0x6fff00c9e628; stack d3d11+1cdc8 <- d3d11+1bb3a <-
  main.dll+1128 (our detour) <- game). Fault is a write inside DXVK's create path; the RVA
  objdump dive was inconclusive (prefix d3d11 ranges printed empty).
- Verdict: early CreateDevice-hook door is unstable against this DXVK build. Parked. Gate
  file bridge/pvesr_hook_on.txt removed; shipped config = hook OFF = the verified clean
  MSVC-build path (~56 fps under the 60 cap, no dumps).
- Next capture-door candidates (scoped increments): (a) swapchain Present vtable hook —
  data patch, no instruction-boundary hazard, and the FSR pass needs the swapchain at
  present time anyway; (b) UE-side object access to the renderer via the proven
  ProcessEvent vectors; (c) continue RE of the DXVK create path.
- CI note: .github/workflows/pvesr.yml compiles dllmain.cpp + MinHook sources (hook.c,
  trampoline.c, buffer.c, hde/hde32.c, hde64.c) under MSVC against the d935b5b headers.