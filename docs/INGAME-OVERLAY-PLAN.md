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

## Sequencing

First live-boot test of `pve-launcher` (game closed) → overlay build lane. Everything
else (GUI port, social rail) keeps its own slot on the board.