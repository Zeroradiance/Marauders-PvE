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