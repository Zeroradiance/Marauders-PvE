# Marauders PvE Mod – Upscaling & Frame Generation Research

## Overview

This document covers the technical feasibility of adding upscaling (DLSS, FSR 2, XeSS) and
Frame Generation (DLSS FG, FSR 3 FG) to **Marauders** via its **PvE mod**.

---

## Game & Engine Details

| Property | Value |
|---|---|
| Game | Marauders |
| Developer | Small Impact Games |
| Publisher | Team17 |
| Engine | Unreal Engine 4.27 |
| Default API | DirectX 11 |
| Alternate API | DirectX 12 (via `-dx12` launch arg) |
| Anti-cheat | Easy Anti-Cheat + Denuvo **Anti-Cheat** (NOT anti-tamper) |
| Anti-tamper | **None** – plain, unobfuscated UE4.27 binaries |
| Upcoming | Migration to UE5 (announced by devs) |

### Enabling DX12

- **Launch argument:** `-dx12`
- **Config:** `bPreferD3D12InGame=True` under `[D3DRHIPreference]` in
  `AppData\Local\RaidGame\Saved\Config\WindowsNoEditor\GameUserSettings.ini`

---

## Vulkan on Windows – Not Possible

- UE4/UE5 on **Windows** only supports **DX11** and **DX12**.
- There is **no Vulkan RHI** for Windows in Unreal Engine.
- Adding one would require writing a full RHI backend from scratch.
- On **Linux via Proton**, DX11 is already translated to Vulkan at runtime via DXVK.

---

## NVIDIA Official DLSS Plugin (UE 4.26+)

NVIDIA has provided an **official DLSS plugin for UE 4.26** since February 2021.

| Property | Value |
|---|---|
| Supported engines | UE 4.26, 4.27, 5.x (DLSS 4.5 targets UE 5.5–5.9) |
| Supported RHIs | D3D11, D3D12, Vulkan |
| Requirements | Windows 10 64-bit, RTX GPU, driver 461.40+ |
| Features | Super Resolution (Quality/Balanced/Performance/Ultra Performance), DLAA, Reflex Low Latency, Frame Generation, Multi Frame Generation, Ray Reconstruction, NVIDIA Image Scaling |
| Source | [Unreal Marketplace](https://www.unrealengine.com/marketplace/en-US/product/nvidia-dlss) → NVIDIA download page |

### Why it doesn't directly help the PvE mod

This is a **compile-time plugin** — it gets integrated into the game's project by the
*developer* before they build and ship the binary. It hooks into the engine's rendering
pipeline at the C++ level. You cannot drop the plugin files next to a shipping EXE.

### Why it *does* matter

The fact that the official plugin works on UE 4.26/4.27 confirms that **all the engine
infrastructure NVIDIA needs is already present** — the plugin just wires it up at build
time. The runtime injection tools (OptiScaler, Luma, gtfhtngy's FrameGen) are doing
the same wiring at runtime instead. This is strong evidence that the injection approach
should work.

---

## Upscaling (DLSS / FSR 2 / XeSS)

### Why it's non-trivial

Marauders ships with **no native upscaler** (no DLSS, no FSR, no XeSS).
OptiScaler alone cannot work because it intercepts an *existing* upscaler call.

### Solutions

| Tool | Approach | Status for Marauders |
|---|---|---|
| **NVIDIA official plugin** | Compile-time, developer-integrated | Only if Small Impact Games adds it in a future update |
| **Luma Framework** | Generic UE4 mod – replaces TAA pipeline with DLSS/FSR 2 | Untested; targets DX11 UE4 games |
| **OptiScaler (UE4 path)** | Spoofs DLSS inputs / takes over `r.ScreenPercentage` | Most promising; needs testing vs. UE 4.27 |
| **AMDLSS** (GitHub) | Combines Luma's UE mod + HelixSR scaler | Experimental |
| **FSR 1 (spatial)** | External sharpening, no temporal data | Easy fallback, lower quality |

### Tracked in PvE Mod Repo

- **Issue #628** – Upscaling (DLSS/FSR/XeSS)
- **Issue #648** – DX12 testing (confirmed: DX12 alone doesn't help without an upscaler input)

---

## Frame Generation

### Primary Option: DX12 DLSS FrameGen Injector

- **Repo:** `gtfhtngy/dx12-dlss-framegen-injector` (GitHub)
- **How:** `winmm.dll` proxy hooks DX12/DXGI calls, feeds camera matrices, depth,
  and motion vectors to **NVIDIA Streamline** SDK.
- **Requirements:** DX12 mode, NVIDIA GPU (for DLSS FG), single-player/offline.
- **Confirmed working on:**

| Game | Engine | API |
|---|---|---|
| Scarlet Nexus | UE4.26 | DX12 |
| Code Vein | UE4.25 | DX12 |
| Captain Tsubasa: World Fighters | UE5 | DX12 |

- **For Marauders:** Untested. Auto-detection of UE4 view-buffer layouts may need
  a small patch for the 4.27 layout.

### Cross-GPU / Non-NVIDIA Options

| Tool | Notes |
|---|---|
| **OptiScaler OptiFG** (v0.7+) | FSR 3 FG / XeFG / FSR 4 FG; experimental, can hang |
| **Nukem's dlssg-to-fsr3** | Converts DLSS FG → FSR 3 FG (cross-GPU) |
| **DXL** (Nexus Mods) | DLSS FG with overlay toggle (2×/3×/4×) |

---

## Motion Vectors & Required Inputs

UE4 **already generates all required data every frame** for its TAA reprojection pass:

| Input | Source in UE4 | DLSS-G | FSR 3 FG |
|---|---|---|---|
| Depth buffer | Z-prepass | ✅ Mandatory | ✅ Mandatory |
| Motion vectors | Velocity buffer (RG16F, base pass) | ✅ Mandatory | ✅ Mandatory |
| Camera matrices | View uniform buffer | ✅ Mandatory | ✅ Mandatory |
| HUD-less color | Scene render target | Recommended | — |
| UI color + alpha | Post-process composite | Recommended | — |

The injector's job is **buffer discovery**, not data generation. The challenge is
pattern-matching the correct GPU resources in the DX12 command stream, which can
differ between UE4 minor versions.

---

## Modding Infrastructure

### UE4SS (v3.0.1)

The PvE mod's injection layer:

- `UE4SS.dll` + `dwmapi.dll` injected into the game process
- Lua mods loaded from `Mods/` (PvE logic in `mods/PvEDirector/Scripts/`)
- Helper DLLs: `pvenet.dll` (local server), `pvepatch.dll` (patching)
- **BPModLoader** available – mounts cooked Blueprint `.pak` files
  (Issue #636 – testing in progress)

### Why injection is already solved

- The PvE mod is **fully offline** – no anti-cheat active.
- No anti-tamper / Denuvo obfuscation on the binaries.
- UE4SS already demonstrates DLL injection works.
- The mod team controls the launcher → can bundle any additional DLLs.

---

## Remaining Unknowns / TODOs

1. **Test OptiScaler UE4 path** against Marauders' UE 4.27 build (Issue #628)
2. **Test Luma Framework** generic UE4 mod on Marauders DX11
3. **Test DX12 FrameGen injector** – verify UE 4.27 buffer layout compatibility
4. **BPModLoader** – confirm it works for UI/actor mods (Issue #636)
5. **UE5 migration** – when devs move to UE5, native DLSS/FSR/XeSS support becomes
   a simple plugin enable in the project settings
6. **Check if NVIDIA official plugin** could be compiled into a custom build of the
   game (theoretical – requires access to source project)

---

## Conclusion

All the infrastructure (injection, offline mode, no anti-tamper) is already in place.
The NVIDIA official DLSS plugin for UE 4.26/4.27 confirms the engine has all the
necessary hooks — the runtime injectors are simply replicating that wiring post-ship.
The remaining work is purely **technical compatibility testing** – confirming that the
specific injector's buffer-layout detection matches Marauders' UE 4.27 view buffers.
No fundamental blockers exist.     


# Goldberg Steam Emulator & Marauders Reverse Engineering

## Goldberg Steam Emulator (GSE)

Open-source (LGPL-3.0) tool that emulates Steam's online/API features, allowing Steam games to run **without the Steam client** — in single-player or over LAN for multiplayer — on Windows and Linux.

### How It Works

- Swaps the game's `steam_api.dll` / `steam_api64.dll` (or `libsteam_api.so` on Linux) for its own
- Adds a `steam_appid.txt` file containing the game's App ID
- For older pre-2016 DLLs: generate a `steam_interfaces.txt` using the included `generate_interfaces_file.exe` tool

### Important Notes

- **Not a DRM breaker** — only fakes the Steam API; additional DRM (e.g., SteamStub) must be removed separately
- **Original development stopped** around May 2023; active forks maintain it now

---

## Active Forks

| | **gbe_fork** (Detanup01) | **gse_fork** (alex47exe) |
|---|---|---|
| GitHub | `Detanup01/gbe_fork` | `alex47exe/gse_fork` |
| Stars / Downloads | ~3k ★, 373 forks | ~429 ★, ~17.5k downloads |
| Last release | Sep 27, 2026 | Nov 10, 2026 |
| What it is | Main community fork of the original | Improved fork of gbe_fork with reworked file structure, in-game overlay (achievement pop-ups), and extra tools |

### Which to Use

- **gbe_fork** — the de-facto default; most helper tools (GSE-Generator, SteamAutoCrack, etc.) bundle it by default; most guides point to it
- **gse_fork** — superset of gbe_fork; use if you want achievement notification overlays in-game; anything that works on gbe_fork generally works on gse_fork

All other forks are either minor derivatives (`gbe_fork-plus`, `gbe-steamrt`, `sysfce2/Steam_goldberg_emulator`) or already archived.

---

## Marauders & GSE Compatibility

### Why GSE Won't Enable Multiplayer for Marauders

- The **Marauders PvE mod** (by HaywireHayley) is explicitly **single-player only** — no multiplayer networking layer implemented
- Marauders itself uses **EasyAntiCheat** and **Epic Online Services (EOS)** for multiplayer — GSE has no support for EAC or EOS
- Marauders **abandoned EOS** after it proved "really broken" and built its own backend on **AWS (Aurora, DynamoDB, AppSync) + Nakama** (Heroic Labs' real-time multiplayer service)
- The game is **server-based**, not P2P — actual game data flows through Nakama WebSocket connections to their AWS backend, not through Steam Networking Sockets

### Where GSE *Could* Still Help

- **API surface reference** — If Marauders calls any Steamworks functions (matchmaking, lobbies, auth tickets, friends list), GSE's source shows how those interfaces are structured and what the expected call patterns are. Useful when decompiling the client and seeing `steam_api.dll` imports
- **Auth flow** — GSE shows how Steam auth tickets are generated and validated. If the client still calls `ISteamUser::GetAuthTicketForWebApi` before connecting to Nakama, understanding that flow helps figure out what the client expects before it talks to the server

### What Would Actually Help More

| Resource | Why |
|---|---|
| **Nakama's open-source server** | Since Marauders runs Nakama, studying its protocol (protobuf messages, room ops, match ops) is where server work should focus |
| **Packet capture** (mitmproxy / Fiddler) | Run the client with a proxy and watch WebSocket traffic to their Nakama backend — ground truth for the protocol |
| **eos-proxy** (`yesyes0649/eos-proxy`) | Interesting as a pattern for intercepting/replacing a networking DLL's auth flow, but likely a dead end since Marauders moved off EOS entirely |

### Summary

GSE is a **reference for the Steam API calls the client makes**, not a networking foundation for a Marauders server. The actual multiplayer infrastructure is Nakama + AWS, which is where the reverse engineering effort should be directed.   